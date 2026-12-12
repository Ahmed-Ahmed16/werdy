//! Streak rules from decision 0068 (#426, #428).

use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, DayFill, DayNote, Deed, DeedId, DeedNote, DeedRule, Error,
    ExcuseCredit, FinishedStreak, Mark, MarkEntry, NoteId, OwnerRecords, Schedule, SlotKey,
    StreakDay, StreakEvent, WerdyDay, streak,
};

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

fn day(month: u8, number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, month, number)
}

fn deeds(count: u64, created_on: WerdyDay) -> Vec<Deed> {
    (1..=count)
        .map(|id| {
            Deed::new(
                DeedId(id),
                created_on,
                DeedRule {
                    schedule: Schedule::EveryDay,
                    target: None,
                    category: CategoryKey::new("other"),
                    slot: SlotKey::new("any_time"),
                },
            )
        })
        .collect()
}

/// Marks the first `filled` of `count` deeds on a day: the first one Missed
/// (an honest Missed fills the day too), the rest Done.
fn fill(marks: &mut Marks, on: WerdyDay, filled: u64) {
    for id in 1..=filled {
        let mark = if id == 1 { Mark::Missed } else { Mark::Done };
        marks.insert((DeedId(id), on), MarkEntry::new(mark, on));
    }
}

struct Book {
    deeds: Vec<Deed>,
    marks: Marks,
    day_notes: BTreeMap<WerdyDay, DayNote>,
    deed_notes: Vec<DeedNote>,
}

impl Book {
    fn new(count: u64, created_on: WerdyDay) -> Self {
        Self {
            deeds: deeds(count, created_on),
            marks: Marks::new(),
            day_notes: BTreeMap::new(),
            deed_notes: Vec::new(),
        }
    }

    /// Fills `filled` of the deeds on every day in the list.
    fn fill_days(&mut self, days: &[WerdyDay], filled: u64) {
        for on in days {
            fill(&mut self.marks, *on, filled);
        }
    }

    fn records(&self) -> OwnerRecords<'_> {
        OwnerRecords {
            deeds: &self.deeds,
            marks: &self.marks,
            day_notes: &self.day_notes,
            deed_notes: &self.deed_notes,
            calendar: CalendarSettings::default(),
        }
    }
}

fn october(numbers: std::ops::RangeInclusive<u8>) -> Result<Vec<WerdyDay>, Error> {
    numbers.map(|number| day(10, number)).collect()
}

#[test]
fn eight_of_ten_filled_counts_and_seven_does_not() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&[day(10, 1)?], 8);
    book.fill_days(&[day(10, 2)?], 7);
    let records = book.records();

    assert_eq!(
        DayFill::on(&records, day(10, 1)?),
        DayFill { filled: 8, due: 10 }
    );
    assert!(DayFill::on(&records, day(10, 1)?).counts());
    assert!(!DayFill::on(&records, day(10, 2)?).counts());
    Ok(())
}

#[test]
fn a_day_with_no_due_deed_never_counts() {
    assert!(!DayFill { filled: 0, due: 0 }.counts());
}

#[test]
fn an_honest_missed_fills_the_day() -> Result<(), Error> {
    let mut book = Book::new(5, day(10, 1)?);
    for id in 1..=4 {
        book.marks.insert(
            (DeedId(id), day(10, 1)?),
            MarkEntry::new(Mark::Missed, day(10, 1)?),
        );
    }
    assert!(DayFill::on(&book.records(), day(10, 1)?).counts());
    Ok(())
}

#[test]
fn a_note_with_credit_fills_the_deeds_it_covers() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&[day(10, 1)?], 6);
    book.deed_notes.push(DeedNote::new(
        NoteId(1),
        day(10, 1)?,
        "ill",
        ExcuseCredit::Half,
        vec![DeedId(7), DeedId(8)],
        day(10, 1)?,
    )?);
    assert_eq!(
        DayFill::on(&book.records(), day(10, 1)?),
        DayFill { filled: 8, due: 10 }
    );
    Ok(())
}

#[test]
fn a_note_without_credit_fills_nothing() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&[day(10, 1)?], 6);
    book.deed_notes.push(DeedNote::new(
        NoteId(1),
        day(10, 1)?,
        "ill",
        ExcuseCredit::None,
        vec![DeedId(7), DeedId(8)],
        day(10, 1)?,
    )?);
    assert!(!DayFill::on(&book.records(), day(10, 1)?).counts());
    Ok(())
}

#[test]
fn a_legacy_day_note_with_credit_fills_every_due_deed() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&[day(10, 1)?], 1);
    book.day_notes.insert(
        day(10, 1)?,
        DayNote::new("travel", ExcuseCredit::Full, day(10, 1)?)?,
    );
    assert_eq!(
        DayFill::on(&book.records(), day(10, 1)?),
        DayFill {
            filled: 10,
            due: 10
        }
    );
    Ok(())
}

#[test]
fn five_counted_days_make_a_streak_of_five() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=5)?, 9);
    let today = streak(&book.records(), day(10, 6)?);

    assert_eq!(today.current, 5);
    assert_eq!(today.best, 5);
    assert!(!today.today_counts);
    Ok(())
}

#[test]
fn today_adds_one_once_it_reaches_eighty_percent() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=5)?, 9);
    book.fill_days(&[day(10, 6)?], 7);
    assert_eq!(streak(&book.records(), day(10, 6)?).current, 5);

    book.fill_days(&[day(10, 6)?], 8);
    let today = streak(&book.records(), day(10, 6)?);
    assert_eq!(today.current, 6);
    assert!(today.today_counts);
    assert_eq!(today.today, DayFill { filled: 8, due: 10 });
    Ok(())
}

#[test]
fn an_empty_today_never_breaks_the_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=5)?, 10);
    let today = streak(&book.records(), day(10, 6)?);
    assert_eq!(today.current, 5);
    assert_eq!(today.today, DayFill { filled: 0, due: 10 });
    Ok(())
}

#[test]
fn a_grace_day_keeps_the_streak_without_adding_to_it() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=3)?, 10);
    book.fill_days(&october(5..=6)?, 10);
    let today = streak(&book.records(), day(10, 7)?);

    assert_eq!(today.current, 5);
    assert!(!today.grace_free);
    assert_eq!(
        today
            .last_days
            .iter()
            .map(|entry| entry.1)
            .collect::<Vec<_>>(),
        [
            StreakDay::Counted,
            StreakDay::Counted,
            StreakDay::Counted,
            StreakDay::Grace,
            StreakDay::Counted,
            StreakDay::Counted,
        ]
    );
    Ok(())
}

#[test]
fn a_second_bad_day_within_six_days_ends_the_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=3)?, 10);
    book.fill_days(&october(5..=8)?, 10);
    book.fill_days(&october(10..=11)?, 10);
    let today = streak(&book.records(), day(10, 12)?);

    assert_eq!(today.current, 2);
    assert_eq!(today.best, 7);
    Ok(())
}

#[test]
fn grace_comes_back_after_seven_days() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=3)?, 10);
    book.fill_days(&october(5..=10)?, 10);
    book.fill_days(&october(12..=13)?, 10);
    let today = streak(&book.records(), day(10, 14)?);

    assert_eq!(today.current, 11);
    assert!(!today.grace_free);
    Ok(())
}

#[test]
fn two_bad_days_in_a_row_end_the_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=4)?, 10);
    book.fill_days(&october(7..=8)?, 10);
    let today = streak(&book.records(), day(10, 9)?);

    assert_eq!(today.current, 2);
    assert_eq!(today.best, 4);
    // The grace day on the 5th still counts as used in this 7 day span.
    assert!(!today.grace_free);
    Ok(())
}

#[test]
fn a_day_with_no_due_deed_is_skipped() -> Result<(), Error> {
    let mut book = Book::new(1, day(10, 1)?);
    if let Some(only) = book.deeds.first_mut() {
        *only = Deed::new(
            DeedId(1),
            day(10, 1)?,
            DeedRule {
                schedule: Schedule::Weekdays(
                    [werdy_core::Weekday::Thursday, werdy_core::Weekday::Saturday].into(),
                ),
                target: None,
                category: CategoryKey::new("other"),
                slot: SlotKey::new("any_time"),
            },
        );
    }
    // 2026-10-01 is a Thursday and 2026-10-03 a Saturday; Friday has no due deed.
    book.fill_days(&[day(10, 1)?, day(10, 3)?], 1);
    let today = streak(&book.records(), day(10, 4)?);

    assert_eq!(today.current, 2);
    assert!(today.grace_free);
    Ok(())
}

#[test]
fn days_before_the_first_mark_never_break_the_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(9, 20)?);
    book.fill_days(&october(1..=3)?, 10);
    let today = streak(&book.records(), day(10, 4)?);

    assert_eq!(today.current, 3);
    assert!(today.grace_free);
    assert!(
        today
            .last_days
            .iter()
            .all(|entry| entry.1 != StreakDay::Missed)
    );
    Ok(())
}

#[test]
fn a_late_mark_on_yesterday_restores_the_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=4)?, 10);
    book.fill_days(&october(6..=7)?, 10);
    book.fill_days(&october(9..=9)?, 10);
    assert_eq!(streak(&book.records(), day(10, 10)?).current, 1);

    book.fill_days(&[day(10, 8)?], 10);
    assert_eq!(streak(&book.records(), day(10, 10)?).current, 8);
    Ok(())
}

#[test]
fn best_streak_survives_an_ended_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=9)?, 10);
    book.fill_days(&october(12..=13)?, 10);
    let today = streak(&book.records(), day(10, 14)?);

    assert_eq!(today.current, 2);
    assert_eq!(today.best, 9);
    Ok(())
}

#[test]
fn no_marks_means_no_streak() -> Result<(), Error> {
    let book = Book::new(10, day(10, 1)?);
    let today = streak(&book.records(), day(10, 6)?);
    assert_eq!(today.current, 0);
    assert_eq!(today.best, 0);
    assert!(today.last_days.is_empty());
    Ok(())
}

#[test]
fn last_days_hold_at_most_seven_finished_days_oldest_first() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=20)?, 10);
    let today = streak(&book.records(), day(10, 21)?);

    assert_eq!(today.current, 20);
    assert_eq!(
        today
            .last_days
            .iter()
            .map(|entry| entry.0)
            .collect::<Vec<_>>(),
        october(14..=20)?
    );
    Ok(())
}

#[test]
fn no_grace_day_is_offered_without_a_streak_to_save() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=3)?, 10);
    let today = streak(&book.records(), day(10, 6)?);

    assert_eq!(today.current, 0);
    assert_eq!(today.best, 3);
    assert!(!today.grace_free);
    Ok(())
}

#[test]
fn the_finished_days_plus_today_match_the_whole_walk() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=4)?, 10);
    book.fill_days(&[day(10, 5)?], 9);
    let finished = FinishedStreak::through(&book.records(), day(10, 5)?);

    assert_eq!(
        finished.with_today(day(10, 5)?, DayFill::on(&book.records(), day(10, 5)?)),
        streak(&book.records(), day(10, 5)?)
    );
    assert_eq!(streak(&book.records(), day(10, 5)?).current, 5);
    Ok(())
}

#[test]
fn the_newest_event_is_a_grace_day_that_kept_the_streak() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=5)?, 9);
    book.fill_days(&[day(10, 7)?], 9);
    let finished = FinishedStreak::through(&book.records(), day(10, 8)?);
    assert_eq!(
        finished.last_event(),
        Some(StreakEvent::Grace { day: day(10, 6)? })
    );
    assert_eq!(finished.run(), 6);
    Ok(())
}

#[test]
fn the_newest_event_is_the_end_of_a_streak_with_its_length() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(1..=5)?, 9);
    // Day 6 takes the grace day, day 7 ends the five day streak.
    book.fill_days(&[day(10, 8)?], 9);
    let finished = FinishedStreak::through(&book.records(), day(10, 9)?);
    assert_eq!(
        finished.last_event(),
        Some(StreakEvent::Ended {
            day: day(10, 7)?,
            length: 5
        })
    );
    assert_eq!(finished.run(), 1);
    assert_eq!(finished.best(), 5);
    Ok(())
}

#[test]
fn a_missed_day_with_no_streak_is_no_event() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&[day(10, 1)?], 2);
    let finished = FinishedStreak::through(&book.records(), day(10, 4)?);
    assert_eq!(finished.last_event(), None);
    Ok(())
}

#[test]
fn unfilled_lists_the_due_deeds_without_a_mark_or_a_covering_note() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&[day(10, 1)?], 6);
    book.deed_notes.push(DeedNote::new(
        NoteId(1),
        day(10, 1)?,
        "ill",
        ExcuseCredit::Half,
        vec![DeedId(7), DeedId(8)],
        day(10, 1)?,
    )?);
    let unfilled = DayFill::unfilled(&book.records(), day(10, 1)?);
    let fill = DayFill::on(&book.records(), day(10, 1)?);
    assert_eq!(unfilled.len(), fill.due - fill.filled);
    assert!(!unfilled.contains(&DeedId(7)) && !unfilled.contains(&DeedId(8)));
    Ok(())
}

/// A walk that goes on with `advance` ends where a fresh walk ends (#448),
/// through grace days, ended streaks and gaps with no mark.
#[test]
fn advancing_a_walk_matches_a_fresh_walk() -> Result<(), Error> {
    let mut book = Book::new(10, day(10, 1)?);
    book.fill_days(&october(3..=9)?, 9);
    book.fill_days(&october(12..=14)?, 10);
    book.fill_days(&[day(10, 16)?, day(10, 20)?], 5);
    let records = book.records();
    let mut walked = FinishedStreak::through(&records, day(10, 1)?);
    for number in 1..=25 {
        let today = day(10, number)?;
        walked.advance(&records, today);
        assert_eq!(
            walked,
            FinishedStreak::through(&records, today),
            "{today:?}"
        );
    }
    // A day before the walk's end changes nothing.
    let before = walked.clone();
    walked.advance(&records, day(10, 10)?);
    assert_eq!(walked, before);
    Ok(())
}
