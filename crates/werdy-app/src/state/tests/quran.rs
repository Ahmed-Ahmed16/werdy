//! What the Quran page saves (issue #530): one "memorised before" log.

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use werdy_core::{HalfAyahs, Mark, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind};
use werdy_store::{MemoryStore, QuranPlan, Store};

use super::{BrokenStore, SwitchingStore, TestResult, started, today};
use crate::state::{Answered, SaveStatus};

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

    let first = HalfAyahs::new([0..14]);
    let answered = state.save_memorised_before(&store, None, first.clone());
    assert_eq!(answered, Answered::Saved);
    state.save_to(&store);
    state.save_memorised_before(&store, Some(&first), HalfAyahs::new([0..20]));
    state.save_to(&store);

    assert_eq!(saved(&store)?, [before(HalfAyahs::new([0..20]))?]);
    assert_eq!(state.memorised_before(), Some(&HalfAyahs::new([0..20])));
    assert_eq!(state.quran_records().logs.len(), 1);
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

/// Another tab or phone answers while the question is open here.
fn answer_elsewhere(store: &MemoryStore, held: HalfAyahs, at: u64) -> TestResult {
    let mut elsewhere = store.load()?.ok_or("nothing saved")?;
    elsewhere.set_quran_log(QuranLogId::BEFORE, Some(before(held)?), at)?;
    store.save(&elsewhere)?;
    Ok(())
}

/// Saving from a question that opened with `opened_with`, after `newer`
/// arrived: nothing is written, and saving again on purpose works.
fn saving_over(
    store: &MemoryStore,
    state: &mut crate::state::AppState,
    opened_with: Option<HalfAyahs>,
    chosen: HalfAyahs,
    newer: HalfAyahs,
) -> TestResult {
    let answered = state.save_memorised_before(store, opened_with.as_ref(), chosen.clone());
    state.save_to(store);

    assert_eq!(saved(store)?, [before(newer.clone())?]);
    assert_eq!(answered, Answered::Changed);
    assert_eq!(state.memorised_before(), Some(&newer), "it is shown");

    let answered = state.save_memorised_before(store, Some(&newer), chosen.clone());
    state.save_to(store);
    assert_eq!(answered, Answered::Saved);
    assert_eq!(saved(store)?, [before(chosen)?]);
    Ok(())
}

#[test]
fn saving_an_empty_question_never_erases_an_answer_that_arrived_meanwhile() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.save_to(&store);
    let newer = HalfAyahs::new([0..14]);
    answer_elsewhere(&store, newer.clone(), 1)?;

    saving_over(&store, &mut state, None, HalfAyahs::default(), newer)
}

#[test]
fn saving_choices_never_replaces_an_answer_that_arrived_meanwhile() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.save_to(&store);
    let newer = HalfAyahs::new([0..14]);
    answer_elsewhere(&store, newer.clone(), 1)?;

    saving_over(&store, &mut state, None, HalfAyahs::new([0..30]), newer)
}

#[test]
fn a_reopened_question_never_replaces_a_newer_answer() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let opened_with = HalfAyahs::new([0..20]);
    state.save_memorised_before(&store, None, opened_with.clone());
    state.save_to(&store);
    let newer = HalfAyahs::new([0..14]);
    answer_elsewhere(&store, newer.clone(), u64::MAX / 2)?;

    saving_over(
        &store,
        &mut state,
        Some(opened_with),
        HalfAyahs::new([0..30]),
        newer,
    )
}

#[test]
fn nothing_is_saved_when_the_records_cannot_be_read() -> TestResult {
    let mut state = started(&MemoryStore::default())?;

    let answered = state.save_memorised_before(&BrokenStore, None, HalfAyahs::new([0..14]));

    assert_eq!(answered, Answered::NotSaved);
    assert_eq!(state.save_status, SaveStatus::LoadFailed);
    assert_eq!(state.memorised_before(), None);
    Ok(())
}

#[test]
fn an_answer_is_not_written_into_an_account_that_switched_while_reading() -> TestResult {
    let store = SwitchingStore::default();
    let mut state = started(&store)?;
    state.save_to(&store);
    store.switches_on_load.set(true);

    let answered = state.save_memorised_before(&store, None, HalfAyahs::new([0..14]));
    state.save_to(&store);

    assert_eq!(saved(&store.inner)?, []);
    assert_eq!(answered, Answered::NotSaved);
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

    // The question opens with it, so a new answer is meant to replace it.
    state.reload_from(&store);
    let shown = state.memorised_before().cloned();
    state.save_memorised_before(&store, shown.as_ref(), HalfAyahs::new([0..30]));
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
