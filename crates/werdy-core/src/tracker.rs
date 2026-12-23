//! The printable tracker (issue 172): every deed scored in a range of days,
//! as a grid of rows by day with each mark filled in.
//!
//! A square is scored as the reports score it: the same day status and the
//! same credited value. So a square is shaded on a day the deed is not
//! scored, which includes an unmarked once a week or when it comes up day
//! that the daily sheet still lists as open. Custom deeds count like starter
//! deeds: the grid knows no difference.

use std::collections::BTreeMap;

use crate::score::due_value;
use crate::{DayStatus, Deed, DeedId, Error, Fraction, OwnerRecords, SlotKey, WerdyDay};

/// The longest range one tracker covers, a long month plus a margin.
pub const MAX_TRACKER_DAYS: usize = 31;

/// One square of the tracker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackerCell {
    /// The deed is not scored that day: not on the sheet, or a once a week
    /// or when it comes up deed with no mark that day. The square is shaded.
    NotOnSheet,
    /// Due today or later with no mark: an empty square to fill in by hand.
    Open,
    Done,
    Partial,
    /// Due on a finished day and worth nothing: marked missed, a count of
    /// zero, or left unmarked, as the score counts it.
    Missed,
    /// A note's excuse credit is worth more than the mark, so the score
    /// counts the note (decisions 0028 and 0054).
    Excused,
}

/// One deed and its squares, one per day of the range.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackerRow {
    pub deed_id: DeedId,
    /// The time slot of the deed on the first day it is on the sheet.
    pub slot: SlotKey,
    pub cells: Vec<TrackerCell>,
}

/// The whole tracker: the days across, the deeds down.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackerGrid {
    pub days: Vec<WerdyDay>,
    pub rows: Vec<TrackerRow>,
}

/// The days from `first` to `last`, both included.
///
/// # Errors
/// `Error::InvalidTrackerRange` when `last` is before `first` or the range is
/// longer than `MAX_TRACKER_DAYS`.
pub fn tracker_days(first: WerdyDay, last: WerdyDay) -> Result<Vec<WerdyDay>, Error> {
    let length = last.days_since_unix_epoch() - first.days_since_unix_epoch() + 1;
    let fits = usize::try_from(length).is_ok_and(|length| (1..=MAX_TRACKER_DAYS).contains(&length));
    if !fits {
        return Err(Error::InvalidTrackerRange);
    }
    let mut days = vec![first];
    let mut day = first;
    while day < last {
        day = day.next()?;
        days.push(day);
    }
    Ok(days)
}

/// Builds the tracker for `days`, scoring each square as the reports do.
/// `today` is the current werdy day: an unmarked due deed is missed on a day
/// before it and open from it on. A deed scored on none of the days is left
/// out. Rows follow `slot_order`, then the order of the deeds; slots missing
/// from `slot_order` come last, in key order.
pub fn tracker_grid(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
    slot_order: &[SlotKey],
    today: WerdyDay,
) -> TrackerGrid {
    let mut ordered: BTreeMap<(usize, SlotKey, usize), TrackerRow> = BTreeMap::new();
    for (index, deed) in records.deeds.iter().enumerate() {
        let mut slot = None;
        let cells: Vec<TrackerCell> = days
            .iter()
            .map(|&day| {
                let cell = tracker_cell(records, deed, day, today);
                if cell != TrackerCell::NotOnSheet
                    && let Some(rule) = deed.rule_on(day)
                {
                    slot.get_or_insert_with(|| rule.slot.clone());
                }
                cell
            })
            .collect();
        let Some(slot) = slot else {
            continue;
        };
        let place = slot_order
            .iter()
            .position(|candidate| *candidate == slot)
            .unwrap_or(slot_order.len());
        ordered.insert(
            (place, slot.clone(), index),
            TrackerRow {
                deed_id: deed.id,
                slot,
                cells,
            },
        );
    }
    TrackerGrid {
        days: days.to_vec(),
        rows: ordered.into_values().collect(),
    }
}

fn tracker_cell(
    records: &OwnerRecords<'_>,
    deed: &Deed,
    day: WerdyDay,
    today: WerdyDay,
) -> TrackerCell {
    let Some((rule, status)) = deed.sheet_rule_on(day, &records.calendar, records.marks) else {
        return TrackerCell::NotOnSheet;
    };
    let mark = records.marks.get(&(deed.id, day)).map(|entry| entry.mark);
    // Open this week and if it comes up days are never scored. A marked day
    // of those deeds is always Due.
    if status != DayStatus::Due {
        return TrackerCell::NotOnSheet;
    }
    let value = due_value(records, deed, day, rule);
    let mark_value = mark.map_or(Fraction::ZERO, |mark| mark.exact_value(rule));
    if value > mark_value {
        return TrackerCell::Excused;
    }
    match mark {
        None if day >= today => TrackerCell::Open,
        _ if value == Fraction::ONE => TrackerCell::Done,
        _ if value > Fraction::ZERO => TrackerCell::Partial,
        _ => TrackerCell::Missed,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::Amount;
    use crate::{
        CalendarSettings, CategoryKey, DayNote, DeedNote, DeedRule, ExcuseCredit, HijriOffset,
        Mark, MarkEntry, Marks, NoteId, Schedule, Target, Weekday,
    };

    fn day(d: u8) -> WerdyDay {
        WerdyDay::new(2026, 12, d).expect("valid day")
    }

    /// Every test looks at the first week of December from a later today.
    fn today() -> WerdyDay {
        day(20)
    }

    fn rule(slot: &str, schedule: Schedule, target: Option<Target>) -> DeedRule {
        DeedRule {
            slot: SlotKey::new(slot),
            schedule,
            target,
            category: CategoryKey::new("worship"),
        }
    }

    fn deed(id: u64, created: WerdyDay, rule: DeedRule) -> Deed {
        Deed::new(DeedId(id), created, rule)
    }

    fn daily(id: u64, slot: &str) -> Deed {
        deed(id, day(1), rule(slot, Schedule::EveryDay, None))
    }

    fn mark(marks: &mut Marks, id: u64, on: WerdyDay, mark: Mark) {
        marks.insert((DeedId(id), on), MarkEntry::new(mark, on));
    }

    #[derive(Default)]
    struct Sheet {
        deeds: Vec<Deed>,
        marks: Marks,
        day_notes: BTreeMap<WerdyDay, DayNote>,
        deed_notes: Vec<DeedNote>,
    }

    impl Sheet {
        fn grid(&self, first: u8, last: u8, order: &[SlotKey]) -> TrackerGrid {
            let records = OwnerRecords {
                deeds: &self.deeds,
                marks: &self.marks,
                day_notes: &self.day_notes,
                deed_notes: &self.deed_notes,
                calendar: CalendarSettings::new(HijriOffset::PLUS_ONE),
            };
            let days = tracker_days(day(first), day(last)).expect("valid range");
            tracker_grid(&records, &days, order, today())
        }

        fn cells(&self, first: u8, last: u8) -> Vec<TrackerCell> {
            self.grid(first, last, &[]).rows[0].cells.clone()
        }
    }

    #[test]
    fn range_is_inclusive_and_bounded() -> Result<(), Error> {
        assert_eq!(tracker_days(day(1), day(7))?.len(), 7);
        assert_eq!(tracker_days(day(5), day(5))?, vec![day(5)]);
        assert_eq!(tracker_days(day(1), day(31))?.len(), 31);
        assert_eq!(
            tracker_days(day(7), day(1)),
            Err(Error::InvalidTrackerRange)
        );
        let next_month = WerdyDay::new(2027, 1, 1)?;
        assert_eq!(
            tracker_days(day(1), next_month),
            Err(Error::InvalidTrackerRange)
        );
        Ok(())
    }

    #[test]
    fn every_mark_lands_in_its_square_and_a_finished_blank_is_missed() -> Result<(), Error> {
        let target = Target::new(10, "pages")?;
        let mut sheet = Sheet {
            deeds: vec![deed(
                1,
                day(1),
                rule("fajr", Schedule::EveryDay, Some(target)),
            )],
            ..Sheet::default()
        };
        mark(&mut sheet.marks, 1, day(1), Mark::Done);
        mark(&mut sheet.marks, 1, day(2), Mark::Partial(Fraction::HALF));
        mark(&mut sheet.marks, 1, day(3), Mark::Missed);
        mark(&mut sheet.marks, 1, day(4), Mark::Count(Amount::whole(10)));
        mark(&mut sheet.marks, 1, day(5), Mark::Count(Amount::whole(0)));
        mark(&mut sheet.marks, 1, day(6), Mark::Count(Amount::whole(3)));
        assert_eq!(
            sheet.cells(1, 7),
            [
                TrackerCell::Done,
                TrackerCell::Partial,
                TrackerCell::Missed,
                TrackerCell::Done,
                TrackerCell::Missed,
                TrackerCell::Partial,
                // Unmarked on a finished day: the score counts it missed.
                TrackerCell::Missed,
            ]
        );
        Ok(())
    }

    #[test]
    fn today_and_later_stay_open_until_marked() {
        let sheet = Sheet {
            deeds: vec![daily(1, "fajr")],
            ..Sheet::default()
        };
        assert_eq!(
            sheet.cells(19, 21),
            [TrackerCell::Missed, TrackerCell::Open, TrackerCell::Open]
        );
    }

    #[test]
    fn days_off_the_sheet_are_shaded() {
        assert_eq!(day(7).weekday(), Weekday::Monday);
        let mondays = Schedule::Weekdays([Weekday::Monday, Weekday::Thursday].into());
        let sheet = Sheet {
            deeds: vec![deed(1, day(1), rule("day", mondays, None))],
            ..Sheet::default()
        };
        assert_eq!(
            sheet.cells(7, 10),
            [
                TrackerCell::Missed,
                TrackerCell::NotOnSheet,
                TrackerCell::NotOnSheet,
                TrackerCell::Missed,
            ]
        );
    }

    #[test]
    fn once_a_week_is_scored_only_on_its_due_day() {
        // Saturday 2026-12-05 to Friday 2026-12-11.
        assert_eq!(day(5).weekday(), Weekday::Saturday);
        let mut sheet = Sheet {
            deeds: vec![deed(1, day(1), rule("day", Schedule::OnceAWeek, None))],
            ..Sheet::default()
        };
        let unmarked = sheet.cells(5, 11);
        let mut expected = vec![TrackerCell::NotOnSheet; 6];
        expected.push(TrackerCell::Missed);
        assert_eq!(unmarked, expected);
        mark(&mut sheet.marks, 1, day(7), Mark::Done);
        let marked = sheet.cells(5, 11);
        assert_eq!(marked[2], TrackerCell::Done);
        assert!(
            marked
                .iter()
                .filter(|cell| **cell == TrackerCell::Done)
                .count()
                == 1
        );
        assert!(!marked.contains(&TrackerCell::Missed));
    }

    #[test]
    fn when_it_comes_up_shows_only_its_marked_days() {
        let mut sheet = Sheet {
            deeds: vec![deed(1, day(1), rule("day", Schedule::WhenItComesUp, None))],
            ..Sheet::default()
        };
        mark(&mut sheet.marks, 1, day(2), Mark::Done);
        assert_eq!(
            sheet.cells(1, 3),
            [
                TrackerCell::NotOnSheet,
                TrackerCell::Done,
                TrackerCell::NotOnSheet
            ]
        );
    }

    #[test]
    fn a_note_credit_above_the_mark_prints_as_excused() -> Result<(), Error> {
        let mut sheet = Sheet {
            deeds: vec![daily(1, "fajr"), daily(2, "fajr")],
            ..Sheet::default()
        };
        // A day note with full credit covers every deed of day 1.
        sheet
            .day_notes
            .insert(day(1), DayNote::new("travel", ExcuseCredit::Full, day(1))?);
        // A deed note with half credit covers deed 2 only on day 2.
        sheet.deed_notes.push(DeedNote::new(
            NoteId(1),
            day(2),
            "ill",
            ExcuseCredit::Half,
            vec![DeedId(2)],
            day(2),
        )?);
        // Deed 1 done in full on day 1: the mark is worth as much as the note.
        mark(&mut sheet.marks, 1, day(1), Mark::Done);
        let grid = sheet.grid(1, 2, &[]);
        assert_eq!(grid.rows[0].cells, [TrackerCell::Done, TrackerCell::Missed]);
        assert_eq!(
            grid.rows[1].cells,
            [TrackerCell::Excused, TrackerCell::Excused]
        );
        Ok(())
    }

    #[test]
    fn a_note_without_credit_changes_nothing() -> Result<(), Error> {
        let mut sheet = Sheet {
            deeds: vec![daily(1, "fajr")],
            ..Sheet::default()
        };
        sheet
            .day_notes
            .insert(day(1), DayNote::new("busy", ExcuseCredit::None, day(1))?);
        assert_eq!(sheet.cells(1, 1), [TrackerCell::Missed]);
        Ok(())
    }

    #[test]
    fn a_deed_created_inside_the_range_starts_on_its_day() {
        let sheet = Sheet {
            deeds: vec![deed(1, day(2), rule("fajr", Schedule::EveryDay, None))],
            ..Sheet::default()
        };
        assert_eq!(
            sheet.cells(1, 3),
            [
                TrackerCell::NotOnSheet,
                TrackerCell::Missed,
                TrackerCell::Missed
            ]
        );
    }

    #[test]
    fn deeds_never_scored_are_left_out() -> Result<(), Error> {
        let mut archived = daily(2, "fajr");
        archived.archive(day(1))?;
        let sheet = Sheet {
            deeds: vec![
                daily(1, "fajr"),
                archived,
                deed(3, day(20), rule("fajr", Schedule::EveryDay, None)),
                deed(4, day(1), rule("fajr", Schedule::WhenItComesUp, None)),
            ],
            ..Sheet::default()
        };
        let ids: Vec<DeedId> = sheet
            .grid(1, 3, &[])
            .rows
            .iter()
            .map(|row| row.deed_id)
            .collect();
        assert_eq!(ids, [DeedId(1)]);
        Ok(())
    }

    #[test]
    fn rows_follow_the_slot_order_then_keep_each_slot_together() {
        let sheet = Sheet {
            deeds: vec![
                daily(1, "night"),
                daily(2, "custom_b"),
                daily(3, "fajr"),
                daily(4, "custom_a"),
                daily(5, "night"),
                daily(6, "custom_b"),
            ],
            ..Sheet::default()
        };
        let order = [SlotKey::new("fajr"), SlotKey::new("night")];
        let ids: Vec<u64> = sheet
            .grid(1, 1, &order)
            .rows
            .iter()
            .map(|row| row.deed_id.0)
            .collect();
        // Slots missing from the order come last, grouped, in key order.
        assert_eq!(ids, [3, 1, 5, 4, 2, 6]);
    }
}
