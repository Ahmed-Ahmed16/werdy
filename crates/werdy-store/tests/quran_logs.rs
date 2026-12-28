//! Quran logs and the Quran plan in the stored records (#530).

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use std::collections::BTreeSet;
use std::ops::Range;

use serde_json::{Value, json};
use werdy_core::{
    CategoryKey, Deed, DeedId, DeedRule, HalfAyahs, QuranLog, QuranLogEntry, QuranLogId,
    QuranLogKind, Schedule, SlotKey, WerdyDay,
};
use werdy_store::{
    DeedKey, OwnerData, QuranPlan, SCHEMA_VERSION, from_json, merge_records, to_json,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const FIRST: QuranLogId = QuranLogId(0xa);
const SECOND: QuranLogId = QuranLogId(0xb);

fn day() -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 12, 20)
}

/// A memorised log of one range that filled the given deeds.
fn log(
    id: QuranLogId,
    range: Range<u32>,
    filled: &[DeedId],
) -> Result<QuranLogEntry, werdy_core::Error> {
    let log = QuranLog {
        kind: QuranLogKind::Memorised,
        day: Some(day()?),
        ranges: HalfAyahs::new([range]),
    };
    QuranLogEntry::new(id, log, filled.to_vec(), day()?)
}

fn before(range: Range<u32>) -> Result<QuranLogEntry, werdy_core::Error> {
    let log = QuranLog {
        kind: QuranLogKind::Before,
        day: None,
        ranges: HalfAyahs::new([range]),
    };
    QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), day()?)
}

fn deed(id: u64) -> Result<Deed, werdy_core::Error> {
    Ok(Deed::new(
        DeedId(id),
        day()?,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("quran"),
            slot: SlotKey::new("any_time"),
        },
    ))
}

fn ids(records: &OwnerData) -> Vec<QuranLogId> {
    records.quran_logs.iter().map(QuranLogEntry::id).collect()
}

#[test]
fn logs_and_the_plan_survive_a_save_and_a_load() -> TestResult {
    let mut records = OwnerData::default();
    records.replace_quran_log(SECOND, Some(log(SECOND, 20..30, &[])?), 5)?;
    records.replace_quran_log(QuranLogId::BEFORE, Some(before(0..10)?), 6)?;
    records.replace_quran_log(FIRST, None, 7)?;
    records.settings.quran_plan = QuranPlan {
        direction: Some("from_faatiha".to_owned()),
        new_paused: true,
    };

    let loaded = from_json(&to_json(&records)?)?;

    assert_eq!(loaded, records);
    assert_eq!(ids(&loaded), [QuranLogId::BEFORE, SECOND]);
    Ok(())
}

#[test]
fn a_file_from_before_logs_opens_unchanged() -> TestResult {
    let old = concat!(
        r#"{"schema_version":15,"deed_keys":[],"first_run_complete":true,"#,
        r#""first_run":{"location_choice":"undecided","step":"","pending_level":null,"#,
        r#""extra_level":null,"extra_ticks":[],"own_deed_ids":[],"setup_deed_ids":[]},"#,
        r#""chosen_sets":[],"starter_keys":[],"deeds":[],"last_deed_id":0,"#,
        r#""deleted_deeds":[],"names":[],"marks":[],"cleared_marks":[],"day_notes":[],"#,
        r#""cleared_notes":[],"dismissed_milestones":[],"last_welcome_day":null,"#,
        r#""last_seen_version":null,"settings":{"language":"ar","theme":"system","#,
        r#""palette":"gold","digits":"western","calendar":{"first_offset":1,"#,
        r#""later_offsets":[]},"location":null,"#,
        r#""prayer_method":"egyptian_general_authority","#,
        r#""reminders":{"slots":{},"deeds":{},"streak":false},"show_streak":true}}"#
    );

    let loaded = from_json(old)?;

    assert!(loaded.quran_logs.is_empty());
    assert_eq!(loaded.settings.quran_plan, QuranPlan::default());
    let written = old.replace(r#""schema_version":15"#, r#""schema_version":16"#);
    assert_eq!(to_json(&loaded)?, written);
    assert_eq!(SCHEMA_VERSION, 16);
    Ok(())
}

#[test]
fn a_broken_log_list_is_refused() -> TestResult {
    let mut records = OwnerData::default();
    records.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[])?), 5)?;
    records.replace_quran_log(SECOND, None, 6)?;
    let good: Value = serde_json::from_str(&to_json(&records)?)?;
    let row = good["quran_logs"][0].clone();
    let cases = [
        ("the same log twice", "quran_logs", json!([row, row])),
        (
            "live and deleted",
            "cleared_quran_logs",
            json!({ "0000000000000000000000000000000a": 6 }),
        ),
        (
            "a deleted log with no id",
            "cleared_quran_logs",
            json!({ "00000000000000000000000000000000": 6 }),
        ),
    ];
    for (label, key, value) in cases {
        let mut bad = good.clone();
        bad[key] = value;
        assert!(from_json(&bad.to_string()).is_err(), "{label}");
    }
    let mut bad = good.clone();
    bad["quran_logs"][0]["log"]["ranges"] = json!([[10, 0]]);
    assert!(from_json(&bad.to_string()).is_err(), "a reversed range");
    assert!(from_json(&good.to_string()).is_ok());
    Ok(())
}

#[test]
fn a_replaced_log_needs_its_own_id() -> TestResult {
    let mut records = OwnerData::default();

    let wrong = records.replace_quran_log(FIRST, Some(log(SECOND, 0..10, &[])?), 5);

    assert!(wrong.is_err());
    assert!(records.replace_quran_log(QuranLogId(0), None, 5).is_err());
    assert_eq!(records, OwnerData::default());
    Ok(())
}

#[test]
fn a_deed_a_log_filled_keeps_its_identity() -> TestResult {
    let mut records = OwnerData::default();
    records.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[DeedId(4)])?), 5)?;
    records.sync.deed_keys.insert(
        DeedId(4),
        DeedKey {
            install: "phone".to_owned(),
            sequence: 1,
        },
    );

    assert!(records.retained_deed_ids().contains(&DeedId(4)));
    let loaded = from_json(&to_json(&records)?)?;
    assert_eq!(loaded.sync.deed_keys, records.sync.deed_keys);
    Ok(())
}

#[test]
fn a_log_follows_a_starter_alias() -> TestResult {
    let mut records = OwnerData::default();
    records.keep_starter_deed_alias(DeedId(2), DeedId(1));

    records.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[DeedId(2)])?), 5)?;

    let filled = |records: &OwnerData| records.quran_logs[0].filled().to_vec();
    assert_eq!(filled(&records), [DeedId(1)]);
    assert_eq!(records.quran_logs[0].source_filled(), [DeedId(2)]);
    assert_eq!(filled(&from_json(&to_json(&records)?)?), [DeedId(1)]);
    Ok(())
}

#[test]
fn merging_two_copies_of_a_starter_deed_moves_what_logs_filled() -> TestResult {
    let mut records = OwnerData {
        deeds: vec![deed(1)?, deed(2)?],
        ..OwnerData::default()
    };
    for id in [1, 2] {
        records
            .setup
            .starter_keys
            .insert(DeedId(id), "quran_memorising".to_owned());
    }
    records.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[DeedId(2)])?), 5)?;

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    assert_eq!(records.quran_logs[0].filled(), [DeedId(1)]);
    Ok(())
}

#[test]
fn two_copies_keep_both_logs() -> TestResult {
    let mut stored = OwnerData::default();
    stored.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[])?), 5)?;
    let mut local = OwnerData::default();
    local.replace_quran_log(SECOND, Some(log(SECOND, 20..30, &[])?), 4)?;

    let merged = merge_records(&stored, &local)?;

    assert_eq!(ids(&merged), [FIRST, SECOND]);
    Ok(())
}

#[test]
fn the_later_change_to_a_log_wins_from_either_copy() -> TestResult {
    let mut kept = OwnerData::default();
    kept.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[])?), 5)?;
    let mut deleted = kept.clone();
    deleted.replace_quran_log(FIRST, None, 8)?;
    let mut edited = kept.clone();
    edited.replace_quran_log(FIRST, Some(log(FIRST, 0..20, &[])?), 9)?;

    for (label, stored, local, winner) in [
        ("a later deletion", &kept, &deleted, &deleted),
        (
            "an earlier copy of a deleted log",
            &deleted,
            &kept,
            &deleted,
        ),
        ("an edit after the deletion", &deleted, &edited, &edited),
        ("a deletion before the edit", &edited, &deleted, &edited),
    ] {
        let merged = merge_records(stored, local)?;
        assert_eq!(merged.quran_logs, winner.quran_logs, "{label}");
        assert_eq!(
            merged.cleared_quran_logs, winner.cleared_quran_logs,
            "{label}"
        );
    }
    Ok(())
}

// A person's edit must win the merge even when this phone's clock is behind
// the one that wrote the saved log.
#[test]
fn an_edit_on_a_slow_clock_is_still_newer_than_the_saved_log() -> TestResult {
    let mut stored = OwnerData::default();
    stored.replace_quran_log(QuranLogId::BEFORE, Some(before(0..10)?), 1_000)?;
    let mut edited = stored.clone();

    edited.set_quran_log(QuranLogId::BEFORE, Some(before(0..20)?), 5)?;

    assert_eq!(edited.quran_log_revisions[&QuranLogId::BEFORE], 1_001);
    let merged = merge_records(&stored, &edited)?;
    assert_eq!(merged.quran_logs, [before(0..20)?]);

    // A deletion, and a log made again after it, move on from each other too.
    edited.set_quran_log(QuranLogId::BEFORE, None, 5)?;
    assert_eq!(edited.cleared_quran_logs[&QuranLogId::BEFORE], 1_002);
    edited.set_quran_log(QuranLogId::BEFORE, Some(before(0..30)?), 5)?;
    assert_eq!(edited.quran_log_revisions[&QuranLogId::BEFORE], 1_003);
    Ok(())
}

#[test]
fn an_edit_takes_the_phone_time_when_it_is_later() -> TestResult {
    let mut records = OwnerData::default();
    records.replace_quran_log(FIRST, Some(log(FIRST, 0..10, &[])?), 1_000)?;

    records.set_quran_log(FIRST, Some(log(FIRST, 0..20, &[])?), 2_000)?;

    assert_eq!(records.quran_log_revisions[&FIRST], 2_000);
    Ok(())
}
