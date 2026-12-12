#![allow(clippy::unwrap_used, clippy::expect_used)]

use werdy_bench::{Scale, history, run};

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
