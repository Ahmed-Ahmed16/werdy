//! What the Quran page saves (issue #530): one "memorised before" log.

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use werdy_core::{HalfAyahs, Mark, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind};
use werdy_store::{MemoryStore, QuranPlan, Store};

use super::{TestResult, started, today};

fn before(held: HalfAyahs) -> Result<QuranLogEntry, Box<dyn std::error::Error>> {
    let log = QuranLog {
        kind: QuranLogKind::Before,
        day: None,
        ranges: held,
    };
    Ok(QuranLogEntry::new(
        QuranLogId::BEFORE,
        log,
        Vec::new(),
        today()?,
    )?)
}

fn saved(store: &MemoryStore) -> Result<Vec<QuranLogEntry>, Box<dyn std::error::Error>> {
    Ok(store.load()?.ok_or("nothing saved")?.quran_logs)
}

#[test]
fn what_was_memorised_before_is_one_log_without_a_day_or_a_deed() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let deed = state.data.deeds[0].id;
    state.set_mark(deed, Some(Mark::Done));
    let marks = state.data.marks.clone();
    assert_eq!(state.memorised_before(), None);
    assert!(!state.quran_started());

    state.save_memorised_before(&store, HalfAyahs::new([0..14]));
    state.save_to(&store);
    state.save_memorised_before(&store, HalfAyahs::new([0..20]));
    state.save_to(&store);

    assert_eq!(saved(&store)?, [before(HalfAyahs::new([0..20]))?]);
    assert_eq!(state.memorised_before(), Some(&HalfAyahs::new([0..20])));
    assert_eq!(state.quran_logs().len(), 1);
    assert_eq!(state.data.marks, marks, "no deed is marked");
    assert!(state.quran_started());
    Ok(())
}

#[test]
fn skipping_saves_that_nothing_was_memorised_so_it_is_asked_once() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;

    state.skip_memorised_before(&store);
    state.save_to(&store);

    assert_eq!(saved(&store)?, [before(HalfAyahs::default())?]);
    assert_eq!(state.memorised_before(), Some(&HalfAyahs::default()));
    assert!(state.quran_started());
    Ok(())
}

// The question can be open while the answer from another tab or phone lands.
#[test]
fn skipping_never_replaces_an_answer_that_arrived_meanwhile() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.save_to(&store);
    let mut elsewhere = store.load()?.ok_or("nothing saved")?;
    elsewhere.set_quran_log(
        QuranLogId::BEFORE,
        Some(before(HalfAyahs::new([0..14]))?),
        1,
    )?;
    store.save(&elsewhere)?;

    state.skip_memorised_before(&store);
    state.save_to(&store);

    assert_eq!(saved(&store)?, [before(HalfAyahs::new([0..14]))?]);
    Ok(())
}

#[test]
fn a_new_answer_wins_over_a_saved_one_dated_ahead_of_this_phone() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.save_to(&store);
    let mut elsewhere = store.load()?.ok_or("nothing saved")?;
    let ahead = u64::MAX / 2;
    elsewhere.set_quran_log(
        QuranLogId::BEFORE,
        Some(before(HalfAyahs::new([0..14]))?),
        ahead,
    )?;
    store.save(&elsewhere)?;

    state.save_memorised_before(&store, HalfAyahs::new([0..30]));
    state.save_to(&store);

    let records = store.load()?.ok_or("nothing saved")?;
    assert_eq!(records.quran_logs, [before(HalfAyahs::new([0..30]))?]);
    assert!(records.quran_log_revisions[&QuranLogId::BEFORE] > ahead);
    Ok(())
}

#[test]
fn a_saved_plan_also_counts_as_having_started() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.data.settings.quran_plan = QuranPlan {
        direction: None,
        new_paused: true,
    };
    assert!(state.quran_started());
    Ok(())
}
