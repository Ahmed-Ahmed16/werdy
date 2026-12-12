//! Checks that the fast report and streak (#448) give the same numbers as a
//! plain computation from public functions, one cell at a time.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use werdy_bench::{Scale, history, today};
use werdy_core::{
    CategoryKey, DayFill, Deed, DeedDay, DeedId, FinishedStreak, MissedDeed, OwnerRecords, Period,
    Report, Score, ScoreBands, ScoreValue, SeriesEntry, SlotDeed, SlotKey, SlotScore, StreakDay,
    WerdyDay, build_report, score, slot_scores,
};

const PERIODS: [Period; 5] = [
    Period::ThreeDays,
    Period::Week,
    Period::Month,
    Period::SixMonths,
    Period::Year,
];

fn add(left: ScoreValue, right: ScoreValue) -> ScoreValue {
    ScoreValue::from_ratio(
        left.numerator() * right.denominator() + right.numerator() * left.denominator(),
        left.denominator() * right.denominator(),
    )
    .unwrap()
}

/// Half up rounding of the percent, capped at 100.
fn percent(earned: ScoreValue, due: usize) -> Option<u8> {
    (due > 0).then(|| {
        let scale = earned.denominator() * due as u128;
        let rounded = (200 * earned.numerator() + scale) / (2 * scale);
        u8::try_from(rounded.min(100)).unwrap()
    })
}

#[derive(Clone, Copy, Default)]
struct Sum {
    earned: Option<ScoreValue>,
    due: usize,
}

impl Sum {
    fn add(&mut self, value: ScoreValue) {
        self.earned = Some(add(self.earned.unwrap_or(ScoreValue::ZERO), value));
        self.due += 1;
    }

    fn score(self) -> Score {
        let earned = self.earned.unwrap_or(ScoreValue::ZERO);
        Score {
            earned,
            due: self.due,
            percent: percent(earned, self.due),
        }
    }
}

/// One due cell, worked out alone: the score of one deed on one day.
fn cell(records: &OwnerRecords<'_>, deed: &Deed, day: WerdyDay) -> Option<ScoreValue> {
    if !deed.is_due_on(day, &records.calendar, records.marks) {
        return None;
    }
    let alone = OwnerRecords {
        deeds: std::slice::from_ref(deed),
        marks: records.marks,
        day_notes: records.day_notes,
        deed_notes: records.deed_notes,
        calendar: records.calendar.clone(),
    };
    let single = score(&alone, &[day], day.next().unwrap()).unwrap();
    assert_eq!(single.due, 1);
    Some(single.earned)
}

fn lost(value: ScoreValue) -> ScoreValue {
    ScoreValue::from_ratio(value.denominator() - value.numerator(), value.denominator()).unwrap()
}

fn full(value: ScoreValue) -> bool {
    value.numerator() == value.denominator()
}

/// Per deed in a slot: its score, its days not done and its lost value.
type SlotDeedSums = BTreeMap<DeedId, (Sum, usize, ScoreValue)>;

fn reference(records: &OwnerRecords<'_>, period: Period, steps: usize, now: WerdyDay) -> Report {
    let days = period.days(now, steps);
    let mut overall = Sum::default();
    let mut series_sums: BTreeMap<(i32, u8), Sum> = BTreeMap::new();
    let mut day_sums = Vec::new();
    let mut categories: BTreeMap<CategoryKey, Sum> = BTreeMap::new();
    let mut slots: BTreeMap<SlotKey, (Sum, SlotDeedSums)> = BTreeMap::new();
    let mut per_deed_sums: BTreeMap<DeedId, Sum> = BTreeMap::new();
    let mut per_deed_days: BTreeMap<DeedId, Vec<DeedDay>> = BTreeMap::new();
    for day in &days {
        let mut day_sum = Sum::default();
        series_sums.entry(day.year_month()).or_default();
        for deed in records.deeds {
            let Some(value) = cell(records, deed, *day) else {
                continue;
            };
            let rule = deed.rule_on(*day).unwrap();
            if *day < now {
                overall.add(value);
                day_sum.add(value);
                series_sums.entry(day.year_month()).or_default().add(value);
                per_deed_sums.entry(deed.id).or_default().add(value);
            }
            categories
                .entry(rule.category.clone())
                .or_default()
                .add(value);
            let slot = slots.entry(rule.slot.clone()).or_default();
            slot.0.add(value);
            let slot_deed = slot
                .1
                .entry(deed.id)
                .or_insert((Sum::default(), 0, ScoreValue::ZERO));
            slot_deed.0.add(value);
            if !full(value) {
                slot_deed.1 += 1;
                slot_deed.2 = add(slot_deed.2, lost(value));
            }
            let mark = records.marks.get(&(deed.id, *day));
            per_deed_days.entry(deed.id).or_default().push(DeedDay {
                day: *day,
                value: werdy_core::Fraction::from_ratio(value.numerator(), value.denominator())
                    .unwrap(),
                marked: mark.is_some(),
                added_later: mark.is_some_and(|entry| entry.is_late_for(*day))
                    || records
                        .day_notes
                        .get(day)
                        .is_some_and(|note| note.is_late_for(*day)),
            });
        }
        day_sums.push((*day, day_sum));
    }
    let bands = ScoreBands::default();
    let series = if matches!(period, Period::SixMonths | Period::Year) {
        series_sums
            .into_iter()
            .map(|((year, month), sum)| {
                let score = sum.score();
                SeriesEntry::Month {
                    year,
                    month,
                    score,
                    band: score.percent.map(|percent| bands.band(percent)),
                }
            })
            .collect()
    } else {
        day_sums
            .into_iter()
            .map(|(day, sum)| {
                let score = sum.score();
                SeriesEntry::Day {
                    day,
                    score,
                    band: score.percent.map(|percent| bands.band(percent)),
                }
            })
            .collect()
    };
    let mut missed: Vec<MissedDeed> = per_deed_days
        .iter()
        .filter_map(|(deed_id, cells)| {
            let mut days_not_done = 0;
            let mut total = ScoreValue::ZERO;
            for cell in cells {
                let value =
                    ScoreValue::from_ratio(cell.value.numerator(), cell.value.denominator())
                        .unwrap();
                if !full(value) {
                    days_not_done += 1;
                    total = add(total, lost(value));
                }
            }
            (days_not_done > 0).then_some(MissedDeed {
                deed_id: *deed_id,
                days_not_done,
                lost: total,
            })
        })
        .collect();
    missed.sort_by(|left, right| {
        right
            .lost
            .cmp(&left.lost)
            .then(left.deed_id.cmp(&right.deed_id))
    });
    let by_slot = slots
        .into_iter()
        .map(|(key, (sum, deeds))| {
            let mut deeds: Vec<SlotDeed> = deeds
                .into_iter()
                .map(|(deed_id, (sum, days_not_done, lost))| SlotDeed {
                    deed_id,
                    score: sum.score(),
                    days_not_done,
                    lost,
                })
                .collect();
            deeds.sort_by_key(|deed| (deed.score.percent, Reverse(deed.lost), deed.deed_id));
            (
                key,
                SlotScore {
                    score: sum.score(),
                    deeds,
                },
            )
        })
        .collect();
    let has_note = |day: &WerdyDay| {
        records.day_notes.contains_key(day)
            || records.deed_notes.iter().any(|note| note.day() == *day)
    };
    let late_note = |day: &WerdyDay| {
        records
            .day_notes
            .get(day)
            .is_some_and(|note| note.is_late_for(*day))
            || records
                .deed_notes
                .iter()
                .any(|note| note.day() == *day && note.is_late_for(*day))
    };
    Report {
        bands,
        overall: overall.score(),
        series,
        by_category: categories
            .into_iter()
            .map(|(key, sum)| (key, sum.score()))
            .collect(),
        by_slot,
        missed,
        per_deed: per_deed_sums
            .into_iter()
            .map(|(id, sum)| (id, sum.score()))
            .collect(),
        not_due: records
            .deeds
            .iter()
            .filter(|deed| !per_deed_days.contains_key(&deed.id))
            .map(|deed| deed.id)
            .collect(),
        per_deed_days,
        noted_days: days
            .iter()
            .copied()
            .filter(has_note)
            .collect::<BTreeSet<_>>(),
        late_noted_days: days.iter().copied().filter(late_note).collect(),
        days,
    }
}

fn check_reports(scale: Scale) {
    let owner = history(scale).unwrap();
    let records = owner.records();
    let now = today().unwrap();
    for period in PERIODS {
        for steps in 0..2 {
            let fast = build_report(&records, period, steps, now, ScoreBands::default()).unwrap();
            let plain = reference(&records, period, steps, now);
            assert_eq!(fast, plain, "{scale:?} {period:?} {steps}");
            let slots = slot_scores(&records, &period.days(now, steps)).unwrap();
            assert_eq!(slots, plain.by_slot, "{scale:?} {period:?} {steps}");
        }
    }
}

#[test]
fn reports_match_a_cell_by_cell_reference_on_a_small_history() {
    check_reports(Scale::SMALL);
}

#[test]
fn reports_match_a_cell_by_cell_reference_on_a_medium_history() {
    check_reports(Scale::MEDIUM);
}

/// The streak walk steps through each deed's marks in order. Every day it
/// judged must match `DayFill::on`, which looks each mark up, and a walk
/// that goes on with `advance` must end where a fresh walk ends.
#[test]
fn the_streak_walk_matches_day_by_day_fills_and_advance_matches_a_fresh_walk() {
    let owner = history(Scale::MEDIUM).unwrap();
    let records = owner.records();
    let first = *owner.marks.keys().map(|(_, day)| day).min().unwrap();
    let mut walked = FinishedStreak::through(&records, first);
    let mut day = first;
    for _ in 0..Scale::MEDIUM.days + 2 {
        let fresh = FinishedStreak::through(&records, day);
        walked.advance(&records, day);
        assert_eq!(walked, fresh, "{day:?}");
        let shown = fresh.with_today(day, DayFill::default()).last_days;
        if let Some((last, kind)) = shown.last() {
            let fill = DayFill::on(&records, *last);
            let expected = if fill.due == 0 {
                Some(StreakDay::Skipped)
            } else if fill.counts() {
                Some(StreakDay::Counted)
            } else {
                None
            };
            match expected {
                Some(expected) => assert_eq!(*kind, expected, "{last:?}"),
                None => assert!(matches!(kind, StreakDay::Grace | StreakDay::Missed)),
            }
        }
        day = day.next().unwrap();
    }
    // An earlier day than the walk's end changes nothing.
    let before = walked.clone();
    walked.advance(&records, first);
    assert_eq!(walked, before);
}
