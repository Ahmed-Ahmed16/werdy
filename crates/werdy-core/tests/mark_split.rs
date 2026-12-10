//! How due days split between done, partial, missed and not yet logged,
//! for the Reports page bars and tiles. Days before the owner's first mark
//! read as not logged yet, not as missed, because setup deeds start a week
//! before first run (decision 0050).

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    DayDot, DeedDay, DeedId, Error, Fraction, MarkSplit, PrayerDay, PrayerRow, Report, Score,
    ScoreBands, ScoreValue, SlotKey, SplitShares, Weight, WerdyDay, before_logging, deed_split,
    first_marked_day, nothing_logged, prayer_split,
};

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 11, number)
}

fn cell(number: u8, dot: DayDot, unmarked: bool, congregation: bool) -> Result<PrayerDay, Error> {
    Ok(PrayerDay {
        day: day(number)?,
        deed_id: Some(DeedId(1)),
        dot,
        unmarked,
        congregation,
        added_later: false,
        noted: false,
    })
}

fn empty_score() -> Score {
    Score {
        earned: ScoreValue::default(),
        due: 0,
        possible: 0,
        percent: None,
    }
}

fn row(days: Vec<PrayerDay>) -> PrayerRow {
    PrayerRow {
        prayer: SlotKey::new("fajr"),
        days,
        score: empty_score(),
    }
}

#[test]
fn the_first_marked_day_is_the_earliest_mark() -> Result<(), Error> {
    assert_eq!(first_marked_day([day(9)?, day(4)?, day(7)?]), Some(day(4)?));
    assert_eq!(first_marked_day([]), None);
    Ok(())
}

#[test]
fn days_before_the_first_mark_are_before_logging() -> Result<(), Error> {
    assert!(before_logging(day(3)?, Some(day(4)?)));
    assert!(!before_logging(day(4)?, Some(day(4)?)));
    assert!(!before_logging(day(5)?, Some(day(4)?)));
    assert!(before_logging(day(5)?, None));
    Ok(())
}

#[test]
fn a_period_is_unlogged_until_a_mark_falls_in_or_before_it() -> Result<(), Error> {
    let days = [day(1)?, day(2)?, day(3)?];
    assert!(nothing_logged(&days, None));
    assert!(nothing_logged(&days, Some(day(4)?)));
    assert!(!nothing_logged(&days, Some(day(3)?)));
    assert!(!nothing_logged(&days, Some(day(1)?)));
    assert!(nothing_logged(&[], Some(day(1)?)));
    Ok(())
}

#[test]
fn unmarked_prayers_before_the_first_mark_are_not_logged_not_missed() -> Result<(), Error> {
    let prayers = row(vec![
        cell(1, DayDot::Missed, true, false)?,
        cell(2, DayDot::Missed, true, false)?,
        cell(3, DayDot::Done, false, false)?,
        cell(4, DayDot::Missed, true, false)?,
    ]);
    let split = prayer_split(&prayers, Some(day(3)?));
    assert_eq!(
        split,
        MarkSplit {
            done: 1,
            partial: 0,
            alone: 0,
            missed: 1,
            not_logged: 2,
        }
    );
    assert_eq!(split.due(), 4);
    Ok(())
}

#[test]
fn prayer_split_keeps_partial_alone_and_skips_not_due_days() -> Result<(), Error> {
    let prayers = row(vec![
        cell(1, DayDot::Partial, false, true)?,
        cell(2, DayDot::Missed, false, true)?,
        cell(3, DayDot::Missed, false, false)?,
        cell(4, DayDot::NotDue, false, false)?,
    ]);
    let split = prayer_split(&prayers, Some(day(1)?));
    assert_eq!(
        split,
        MarkSplit {
            done: 0,
            partial: 1,
            alone: 1,
            missed: 1,
            not_logged: 0,
        }
    );
    Ok(())
}

#[test]
fn shares_are_whole_percents_that_add_to_one_hundred() {
    let split = MarkSplit {
        done: 1,
        partial: 1,
        alone: 0,
        missed: 1,
        not_logged: 0,
    };
    let shares = split.shares();
    assert_eq!(
        shares,
        Some(SplitShares {
            done: 34,
            partial: 33,
            alone: 0,
            missed: 33,
            not_logged: 0,
        })
    );
}

#[test]
fn nothing_due_has_no_shares() {
    assert_eq!(MarkSplit::default().shares(), None);
}

#[test]
fn logged_shares_leave_out_days_before_the_first_mark() {
    let split = MarkSplit {
        done: 1,
        partial: 0,
        alone: 0,
        missed: 0,
        not_logged: 6,
    };
    assert_eq!(
        split.logged_shares(),
        Some(SplitShares {
            done: 100,
            ..SplitShares::default()
        })
    );
}

#[test]
fn nothing_logged_has_no_logged_shares() {
    let split = MarkSplit {
        not_logged: 3,
        ..MarkSplit::default()
    };
    assert_eq!(split.logged_shares(), None);
}

fn report_with(entries: BTreeMap<DeedId, Vec<DeedDay>>) -> Report {
    Report {
        bands: ScoreBands::default(),
        days: Vec::new(),
        overall: empty_score(),
        series: Vec::new(),
        by_category: BTreeMap::new(),
        by_slot: BTreeMap::new(),
        missed: Vec::new(),
        per_deed: BTreeMap::new(),
        per_deed_days: entries,
        not_due: Vec::new(),
        noted_days: BTreeSet::new(),
        late_noted_days: BTreeSet::new(),
    }
}

fn entry(number: u8, value: Fraction, marked: bool) -> Result<DeedDay, Error> {
    Ok(DeedDay {
        day: day(number)?,
        value,
        weight: Weight::DEFAULT,
        marked,
        added_later: false,
    })
}

#[test]
fn deed_split_counts_the_other_deeds_and_skips_the_given_ones() -> Result<(), Error> {
    let mut entries = BTreeMap::new();
    entries.insert(
        DeedId(1),
        vec![
            entry(1, Fraction::ZERO, false)?,
            entry(2, Fraction::ONE, true)?,
            entry(3, Fraction::HALF, true)?,
            entry(4, Fraction::ZERO, false)?,
        ],
    );
    entries.insert(DeedId(2), vec![entry(2, Fraction::ONE, true)?]);
    let report = report_with(entries);
    let skip = BTreeSet::from([DeedId(2)]);
    assert_eq!(
        deed_split(&report, &skip, Some(day(2)?)),
        MarkSplit {
            done: 1,
            partial: 1,
            alone: 0,
            missed: 1,
            not_logged: 1,
        }
    );
    Ok(())
}

#[test]
fn deed_split_of_an_empty_report_is_empty() {
    let report = report_with(BTreeMap::new());
    assert_eq!(
        deed_split(&report, &BTreeSet::new(), None),
        MarkSplit::default()
    );
}
