//! Store tokens let a screen skip a load while the store still holds what it
//! saved (#447).

use std::collections::BTreeSet;

use werdy_core::DeedId;
use werdy_store::{
    FileStore, MemoryStore, OwnerData, Store, TextWatch, merge_records, merge_records_into, to_json,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn records(last_deed_id: u64) -> OwnerData {
    OwnerData {
        last_deed_id,
        ..OwnerData::default()
    }
}

#[test]
fn a_memory_store_token_moves_only_on_a_save() -> TestResult {
    let store = MemoryStore::default();
    let empty = store.records_token();
    assert_eq!(store.records_token(), empty);
    assert_eq!(store.saved_token(), None);
    store.save(&records(1))?;
    let saved = store.saved_token();
    assert!(saved.is_some());
    assert_ne!(saved, empty);
    assert_eq!(store.records_token(), saved);
    store.save(&records(1))?;
    assert_ne!(store.records_token(), saved);
    Ok(())
}

#[test]
fn a_file_store_sees_a_write_by_another_handle() -> TestResult {
    let folder = std::env::temp_dir().join(format!("werdy-token-{}", std::process::id()));
    let path = folder.join("records.json");
    let (this, other) = (FileStore::new(path.clone()), FileStore::new(path));
    this.save(&records(1))?;
    let saved = this.saved_token();
    assert!(saved.is_some());
    assert_eq!(this.records_token(), saved);
    other.save(&records(2))?;
    assert_ne!(this.records_token(), saved);
    assert_eq!(this.saved_token(), None, "the save no longer stands");
    assert_eq!(this.load()?, Some(records(2)));
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

#[test]
fn the_same_text_read_again_keeps_the_token() {
    let watch = TextWatch::default();
    let first = watch.read(Some("a"));
    assert_eq!(watch.read(Some("a")), first);
    assert_ne!(watch.read(Some("b")), first);
    assert_ne!(watch.read(None), first);
    watch.wrote("c");
    let saved = watch.saved();
    assert!(saved.is_some());
    assert_eq!(Some(watch.read(Some("c"))), saved);
    watch.read(Some("d"));
    assert_eq!(watch.saved(), None);
}

#[test]
fn saved_json_text_loads_as_the_records() -> TestResult {
    let store = MemoryStore::default();
    let data = records(7);
    store.save_json(&data, &to_json(&data)?)?;
    assert_eq!(store.load()?, Some(data));
    Ok(())
}

#[test]
fn merging_into_the_stored_copy_matches_merging_a_copy() -> TestResult {
    let badges = |names: &[&str]| -> Option<BTreeSet<String>> {
        Some(names.iter().map(|name| (*name).to_owned()).collect())
    };
    for (stored_badges, local_badges, merged_badges) in [
        (None, None, None),
        (badges(&["a"]), None, badges(&["a"])),
        (None, badges(&["b"]), badges(&["b"])),
        (badges(&["a"]), badges(&["b", "a"]), badges(&["a", "b"])),
    ] {
        let base_3 = records(3);
        let base_5 = records(5);
        let stored = OwnerData {
            seen: werdy_store::SeenState {
                last_seen_version: Some("0.8.1".to_owned()),
                celebrated_badges: stored_badges,
                ..base_3.seen.clone()
            },
            deleted_deeds: [DeedId(3)].into(),
            ..base_3
        };
        let local = OwnerData {
            seen: werdy_store::SeenState {
                celebrated_badges: local_badges,
                last_seen_version: Some("0.8.5".to_owned()),
                ..base_5.seen.clone()
            },
            ..base_5
        };
        let merged = merge_records_into(stored.clone(), &local)?;
        assert_eq!(merged.seen.celebrated_badges, merged_badges);
        assert_eq!(merged.seen.last_seen_version.as_deref(), Some("0.8.5"));
        assert_eq!(merged, merge_records(&stored, &local)?);
    }
    Ok(())
}
