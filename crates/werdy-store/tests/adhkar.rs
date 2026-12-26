//! The adhkar record on this phone (issue #528).

use std::cell::Cell;
use std::rc::Rc;

use werdy_core::{ListDhikr, ListProgress, WerdyDay};
use werdy_store::{AdhkarPhone, AdhkarPrefs, AdhkarRecord, MemoryText, StoreError, TextStore};

#[cfg(not(target_arch = "wasm32"))]
use werdy_store::TextFile;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn day(number: u8) -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 12, number)
}

fn list() -> [ListDhikr; 2] {
    [("a", 3), ("b", 100)].map(|(key, target)| ListDhikr {
        key: key.to_owned(),
        target,
        required: true,
        open: false,
    })
}

/// One tap on a dhikr of the morning list, as the reader saves it.
fn tap(phone: &AdhkarPhone, today: WerdyDay, key: &str) -> Result<AdhkarRecord, StoreError> {
    let (record, saved) = phone.update(today, |record| {
        let morning = record.lists.entry("morning".to_owned()).or_default();
        morning.tap(&list(), key);
    });
    saved.map(|()| record)
}

fn morning(record: &AdhkarRecord) -> ListProgress {
    record.lists.get("morning").cloned().unwrap_or_default()
}

fn count_of_a(record: &AdhkarRecord) -> u32 {
    morning(record).count(&list()[0])
}

/// A store that can be made to refuse reads, writes or both, as a blocked or
/// full browser storage does.
#[derive(Default)]
struct Blockable {
    text: MemoryText,
    blocked: Cell<bool>,
    full: Cell<bool>,
    unreadable: Cell<bool>,
}

impl TextStore for Blockable {
    fn read(&self) -> Result<Option<String>, StoreError> {
        if self.blocked.get() || self.unreadable.get() {
            return Err(StoreError::Backend("blocked".to_owned()));
        }
        self.text.read()
    }

    fn write(&self, text: &str) -> Result<(), StoreError> {
        if self.blocked.get() || self.full.get() {
            return Err(StoreError::Backend("full".to_owned()));
        }
        self.text.write(text)
    }

    fn remove(&self) -> Result<(), StoreError> {
        self.text.remove()
    }
}

#[test]
fn counts_steps_and_choices_come_back_after_a_reload() -> TestResult {
    let store = Rc::new(MemoryText::default());
    let phone = AdhkarPhone::new(store.clone());
    tap(&phone, day(24)?, "a")?;
    let (saved, result) = phone.update(day(24)?, |record| {
        record.prefs.tashkil = Some(false);
        record.prefs.text_step = Some(4);
        let morning = record.lists.entry("morning".to_owned()).or_default();
        morning.toggle_read(&list(), "b");
    });
    result?;

    let reloaded = AdhkarPhone::new(store).load(day(24)?);
    assert_eq!(reloaded, saved);
    assert_eq!(count_of_a(&reloaded), 1);
    assert_eq!(morning(&reloaded).resume(&list()), Some("a"));
    Ok(())
}

#[test]
fn another_day_starts_fresh_and_keeps_the_choices() -> TestResult {
    let phone = AdhkarPhone::new(Rc::new(MemoryText::default()));
    let chosen = AdhkarPrefs {
        tashkil: Some(false),
        text_step: Some(0),
    };
    tap(&phone, day(24)?, "a")?;
    phone
        .update(day(24)?, |record| record.prefs = chosen.clone())
        .1?;

    let next = phone.load(day(25)?);
    assert_eq!(next.day, day(25)?);
    assert!(next.lists.is_empty());
    assert_eq!(next.prefs, chosen);
    // The day before is another day too.
    assert!(phone.load(day(23)?).lists.is_empty());
    Ok(())
}

#[test]
fn bad_data_starts_fresh() -> TestResult {
    let today = serde_json::to_string(&day(24)?)?;
    let bad = [
        "not json".to_owned(),
        "{}".to_owned(),
        "[1, 2]".to_owned(),
        r#"{"day": "today"}"#.to_owned(),
        format!(r#"{{"day": {today}, "lists": {{"morning": {{"counts": {{"a": -1}}}}}}}}"#),
    ];
    for text in bad {
        let store = Rc::new(MemoryText::default());
        store.write(&text)?;
        let phone = AdhkarPhone::new(store);
        let record = phone.load(day(24)?);
        assert!(record.lists.is_empty(), "{text}");
        assert_eq!(record.prefs, AdhkarPrefs::default(), "{text}");
        assert_eq!(count_of_a(&tap(&phone, day(24)?, "a")?), 1, "{text}");
    }
    Ok(())
}

#[test]
fn unknown_keys_are_ignored_and_a_count_over_the_target_reads_as_the_target() -> TestResult {
    let today = serde_json::to_string(&day(24)?)?;
    let store = Rc::new(MemoryText::default());
    store.write(&format!(
        r#"{{"day": {today}, "later": true,
            "lists": {{"morning": {{"counts": {{"a": 999, "gone": 2}}, "later": 1}}}}}}"#
    ))?;
    let record = AdhkarPhone::new(store).load(day(24)?);
    assert_eq!(count_of_a(&record), 3);
    assert_eq!(morning(&record).read_and_total(&list()), (1, 2));
    Ok(())
}

#[test]
fn a_refused_save_keeps_counting_from_memory_until_one_works() -> TestResult {
    for blocked in [false, true] {
        let store = Rc::new(Blockable::default());
        let phone = AdhkarPhone::new(store.clone());
        store.blocked.set(blocked);
        store.full.set(true);
        for count in 1..=2 {
            assert!(tap(&phone, day(24)?, "a").is_err());
            assert_eq!(count_of_a(&phone.load(day(24)?)), count, "{blocked}");
        }

        store.blocked.set(false);
        store.full.set(false);
        tap(&phone, day(24)?, "a")?;
        let reloaded = AdhkarPhone::new(store).load(day(24)?);
        assert_eq!(count_of_a(&reloaded), 3, "{blocked}");
    }
    Ok(())
}

#[test]
fn two_readers_of_one_store_each_start_from_what_is_stored() -> TestResult {
    let store = Rc::new(MemoryText::default());
    let one = AdhkarPhone::new(store.clone());
    let other = AdhkarPhone::new(store);
    tap(&one, day(24)?, "a")?;
    tap(&other, day(24)?, "a")?;
    assert_eq!(count_of_a(&tap(&one, day(24)?, "a")?), 3);
    Ok(())
}

#[test]
fn clearing_forgets_the_stored_and_the_unsaved_counts() -> TestResult {
    let store = Rc::new(Blockable::default());
    let phone = AdhkarPhone::new(store.clone());
    tap(&phone, day(24)?, "a")?;
    store.full.set(true);
    assert!(tap(&phone, day(24)?, "a").is_err());

    phone.clear()?;
    assert!(phone.load(day(24)?).lists.is_empty());
    Ok(())
}

/// The file Android uses. The test folder sits in the system temp folder.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_record_survives_in_a_file_and_leaves_no_temporary_one() -> TestResult {
    let folder = std::env::temp_dir().join(format!(
        "werdy-adhkar-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos(),
    ));
    // The folder does not exist yet, as on a fresh install.
    let path = folder.join("adhkar.json");
    let phone = AdhkarPhone::new(Rc::new(TextFile::new(path.clone())));
    assert!(phone.load(day(24)?).lists.is_empty(), "no file yet");

    tap(&phone, day(24)?, "a")?;
    tap(&phone, day(24)?, "a")?;
    let reopened = AdhkarPhone::new(Rc::new(TextFile::new(path)));
    assert_eq!(count_of_a(&reopened.load(day(24)?)), 2);
    let files: Vec<_> = std::fs::read_dir(&folder)?
        .map(|entry| entry.map(|entry| entry.file_name()))
        .collect::<Result<_, _>>()?;
    assert_eq!(files, ["adhkar.json"]);

    reopened.clear()?;
    reopened.clear()?;
    assert!(reopened.load(day(24)?).lists.is_empty(), "cleared");
    std::fs::remove_dir_all(folder)?;
    Ok(())
}

/// How far the second dhikr, the one said 100 times, is in a list.
fn count_of_b(record: &AdhkarRecord, key: &str) -> u32 {
    let progress = record.lists.get(key).cloned().unwrap_or_default();
    progress.count(&list()[1])
}

/// What an earlier run left stored: both lists read in part and both choices.
fn stored_by_an_earlier_run(today: WerdyDay) -> Result<Rc<Blockable>, StoreError> {
    let store = Rc::new(Blockable::default());
    AdhkarPhone::new(store.clone())
        .update(today, |record| {
            record.prefs.tashkil = Some(false);
            record.prefs.text_step = Some(4);
            for key in ["morning", "evening"] {
                let progress = record.lists.entry(key.to_owned()).or_default();
                progress.toggle_read(&list(), "b");
            }
        })
        .1?;
    Ok(store)
}

#[test]
fn an_outage_keeps_the_stored_counts_and_choices() -> TestResult {
    for read_before in [true, false] {
        let store = stored_by_an_earlier_run(day(24)?)?;
        let phone = AdhkarPhone::new(store.clone());
        if read_before {
            phone.load(day(24)?);
        }
        let known = if read_before { 100 } else { 0 };

        store.blocked.set(true);
        // What was read stays on screen.
        assert_eq!(count_of_b(&phone.load(day(24)?), "evening"), known);
        assert!(tap(&phone, day(24)?, "a").is_err());
        // A tap that counts nothing leaves the evening list untouched.
        let (record, saved) = phone.update(day(24)?, |record| {
            record.prefs.text_step = Some(1);
            let evening = record.lists.entry("evening".to_owned()).or_default();
            evening.tap(&list(), "gone");
        });
        assert!(saved.is_err());
        assert_eq!(count_of_b(&record, "evening"), known);

        store.blocked.set(false);
        tap(&phone, day(24)?, "a")?;
        let stored = AdhkarPhone::new(store).load(day(24)?);
        assert_eq!(count_of_a(&stored), 2, "{read_before}");
        assert_eq!(count_of_b(&stored, "evening"), 100, "{read_before}");
        // A list touched in memory wins over the stored one.
        assert_eq!(count_of_b(&stored, "morning"), known, "{read_before}");
        // A choice made in memory wins, and one not made stays.
        assert_eq!(stored.prefs.text_step, Some(1), "{read_before}");
        assert_eq!(stored.prefs.tashkil, Some(false), "{read_before}");
    }
    Ok(())
}

#[test]
fn a_store_never_read_is_not_written_over() -> TestResult {
    let store = stored_by_an_earlier_run(day(24)?)?;
    let before = store.text.read()?;
    store.unreadable.set(true);
    let phone = AdhkarPhone::new(store.clone());
    assert!(tap(&phone, day(24)?, "a").is_err());
    assert_eq!(store.text.read()?, before);
    assert_eq!(count_of_a(&phone.load(day(24)?)), 1, "counted in memory");
    Ok(())
}

#[test]
fn a_day_change_during_an_outage_drops_only_the_older_counts() -> TestResult {
    let store = stored_by_an_earlier_run(day(24)?)?;
    let phone = AdhkarPhone::new(store.clone());
    store.blocked.set(true);
    assert!(tap(&phone, day(24)?, "a").is_err());
    store.blocked.set(false);

    // Another tab reads the evening list on the next day.
    let other = AdhkarPhone::new(store.clone());
    other
        .update(day(25)?, |record| {
            let evening = record.lists.entry("evening".to_owned()).or_default();
            evening.tap(&list(), "a");
        })
        .1?;

    let record = tap(&phone, day(25)?, "a")?;
    assert_eq!(count_of_a(&record), 1, "the older tap is dropped");
    assert!(
        record.lists.contains_key("evening"),
        "today's stored list stays"
    );
    assert_eq!(count_of_b(&record, "morning"), 0);
    assert_eq!(record.prefs.text_step, Some(4));
    Ok(())
}

/// A file that is not text is bad data, not a refusal, so it is replaced.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_file_that_is_not_text_starts_fresh() -> TestResult {
    let folder = std::env::temp_dir().join(format!(
        "werdy-adhkar-bytes-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos(),
    ));
    std::fs::create_dir(&folder)?;
    let path = folder.join("adhkar.json");
    std::fs::write(&path, [0xff, 0xfe, 0x00])?;
    let phone = AdhkarPhone::new(Rc::new(TextFile::new(path)));
    assert_eq!(count_of_a(&tap(&phone, day(24)?, "a")?), 1);
    std::fs::remove_dir_all(folder)?;
    Ok(())
}
