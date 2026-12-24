#![allow(clippy::unwrap_used, clippy::expect_used)]

use werdy_bench::{Scale, history, quran_log_sizes, run};

#[test]
fn small_history_has_the_asked_size() {
    let records = history(Scale::SMALL).unwrap();
    assert_eq!(records.deeds.len(), 6);
    assert_eq!(records.deed_notes.len(), 10);
    // About nine in ten deed days carry a mark.
    assert!(records.marks.len() > 6 * 30 * 8 / 10);
    assert!(records.marks.len() < 6 * 30);
}

#[test]
fn every_timed_path_runs_on_a_small_history() {
    let timings = run(Scale::SMALL, 1).unwrap();
    assert!(timings.len() >= 10);
}

#[test]
fn quran_logs_are_measured_in_every_copy_a_device_keeps() {
    let sizes = quran_log_sizes(30).unwrap();

    assert_eq!(sizes.logs, 90);
    // The records are saved twice, once escaped, and the sync state holds the
    // rows as well, so every copy grows with each log.
    assert!(sizes.records > sizes.logs * 100);
    assert!(sizes.checkpoint_records > sizes.records);
    assert!(sizes.engine > sizes.logs * 100);
}
