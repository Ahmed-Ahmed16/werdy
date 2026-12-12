//! The printable tracker (issue 172): every deed on the sheet in a range of
//! days, as a grid of rows by day with each mark filled in.
//!
//! The grid reads the same rules as the daily sheet, so a deed shows on a
//! day of the tracker exactly when it shows on that day's sheet. Custom deeds
//! count like starter deeds: the grid knows no difference.

use std::collections::BTreeMap;

use crate::{CalendarSettings, Deed, DeedId, Error, Mark, Marks, SlotKey, WerdyDay};

/// The longest range one tracker covers, a long month plus a margin.
pub const MAX_TRACKER_DAYS: usize = 31;

/// One square of the tracker.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackerCell {
    /// The deed is not on that day's sheet: the square is shaded.
    NotOnSheet,
    /// On the sheet with no mark: an empty square to fill in by hand.
    Open,
    Done,
    Partial,
    Missed,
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

/// Builds the tracker for `days`. A deed that is on the sheet on none of
/// them is left out. Rows follow `slot_order`, then the order of `deeds`,
/// like the daily sheet; a slot missing from `slot_order` comes last.
pub fn tracker_grid(
    deeds: &[Deed],
    marks: &Marks,
    days: &[WerdyDay],
    slot_order: &[SlotKey],
    calendar: &CalendarSettings,
) -> TrackerGrid {
    let mut ordered: BTreeMap<(usize, usize), TrackerRow> = BTreeMap::new();
    for (index, deed) in deeds.iter().enumerate() {
        let mut slot = None;
        let cells: Vec<TrackerCell> = days
            .iter()
            .map(|&day| {
                let Some((rule, _)) = deed.sheet_rule_on(day, calendar, marks) else {
                    return TrackerCell::NotOnSheet;
                };
                slot.get_or_insert_with(|| rule.slot.clone());
                match marks.get(&(deed.id, day)).map(|entry| entry.mark) {
                    None => TrackerCell::Open,
                    Some(Mark::Missed) => TrackerCell::Missed,
                    Some(mark) if mark.is_complete(rule) => TrackerCell::Done,
                    Some(mark) if mark.value(rule) > 0.0 => TrackerCell::Partial,
                    Some(_) => TrackerCell::Missed,
                }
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
            (place, index),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        CategoryKey, DeedRule, Fraction, HijriOffset, MarkEntry, Schedule, Target, Weekday,
    };

    fn day(d: u8) -> WerdyDay {
        WerdyDay::new(2026, 12, d).expect("valid day")
    }

    fn calendar() -> CalendarSettings {
        CalendarSettings::new(HijriOffset::PLUS_ONE)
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

    fn mark(marks: &mut Marks, id: u64, on: WerdyDay, mark: Mark) {
        marks.insert((DeedId(id), on), MarkEntry::new(mark, on));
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
    fn every_mark_lands_in_its_square() -> Result<(), Error> {
        let days = tracker_days(day(1), day(5))?;
        let target = Target::new(10, "pages")?;
        let deeds = [deed(
            1,
            day(1),
            rule("fajr", Schedule::EveryDay, Some(target)),
        )];
        let mut marks = Marks::new();
        mark(&mut marks, 1, day(1), Mark::Done);
        mark(&mut marks, 1, day(2), Mark::Partial(Fraction::HALF));
        mark(&mut marks, 1, day(3), Mark::Missed);
        mark(&mut marks, 1, day(4), Mark::Count(10));
        let grid = tracker_grid(&deeds, &marks, &days, &[], &calendar());
        assert_eq!(
            grid.rows[0].cells,
            [
                TrackerCell::Done,
                TrackerCell::Partial,
                TrackerCell::Missed,
                TrackerCell::Done,
                TrackerCell::Open,
            ]
        );
        Ok(())
    }

    #[test]
    fn a_count_of_zero_is_missed_and_a_short_count_is_partial() -> Result<(), Error> {
        let days = tracker_days(day(1), day(2))?;
        let target = Target::new(10, "pages")?;
        let deeds = [deed(
            1,
            day(1),
            rule("fajr", Schedule::EveryDay, Some(target)),
        )];
        let mut marks = Marks::new();
        mark(&mut marks, 1, day(1), Mark::Count(0));
        mark(&mut marks, 1, day(2), Mark::Count(3));
        let grid = tracker_grid(&deeds, &marks, &days, &[], &calendar());
        assert_eq!(
            grid.rows[0].cells,
            [TrackerCell::Missed, TrackerCell::Partial]
        );
        Ok(())
    }

    #[test]
    fn days_off_the_sheet_are_shaded() -> Result<(), Error> {
        // 2026-12-07 is a Monday.
        assert_eq!(day(7).weekday(), Weekday::Monday);
        let days = tracker_days(day(7), day(10))?;
        let mondays = Schedule::Weekdays([Weekday::Monday, Weekday::Thursday].into());
        let deeds = [deed(1, day(1), rule("day", mondays, None))];
        let grid = tracker_grid(&deeds, &Marks::new(), &days, &[], &calendar());
        assert_eq!(
            grid.rows[0].cells,
            [
                TrackerCell::Open,
                TrackerCell::NotOnSheet,
                TrackerCell::NotOnSheet,
                TrackerCell::Open,
            ]
        );
        Ok(())
    }

    #[test]
    fn a_deed_created_inside_the_range_starts_on_its_day() -> Result<(), Error> {
        let days = tracker_days(day(1), day(3))?;
        let deeds = [deed(1, day(2), rule("fajr", Schedule::EveryDay, None))];
        let grid = tracker_grid(&deeds, &Marks::new(), &days, &[], &calendar());
        assert_eq!(
            grid.rows[0].cells,
            [
                TrackerCell::NotOnSheet,
                TrackerCell::Open,
                TrackerCell::Open
            ]
        );
        Ok(())
    }

    #[test]
    fn deeds_never_on_the_sheet_are_left_out() -> Result<(), Error> {
        let days = tracker_days(day(1), day(3))?;
        let mut archived = deed(2, day(1), rule("fajr", Schedule::EveryDay, None));
        archived.archive(day(1))?;
        let deeds = [
            deed(1, day(1), rule("fajr", Schedule::EveryDay, None)),
            archived,
            deed(3, day(20), rule("fajr", Schedule::EveryDay, None)),
        ];
        let grid = tracker_grid(&deeds, &Marks::new(), &days, &[], &calendar());
        let ids: Vec<DeedId> = grid.rows.iter().map(|row| row.deed_id).collect();
        assert_eq!(ids, [DeedId(1)]);
        Ok(())
    }

    #[test]
    fn rows_follow_the_slot_order_then_the_deed_order() -> Result<(), Error> {
        let days = tracker_days(day(1), day(1))?;
        let deeds = [
            deed(1, day(1), rule("night", Schedule::EveryDay, None)),
            deed(2, day(1), rule("custom", Schedule::EveryDay, None)),
            deed(3, day(1), rule("fajr", Schedule::EveryDay, None)),
            deed(4, day(1), rule("night", Schedule::EveryDay, None)),
        ];
        let order = [SlotKey::new("fajr"), SlotKey::new("night")];
        let grid = tracker_grid(&deeds, &Marks::new(), &days, &order, &calendar());
        let ids: Vec<u64> = grid.rows.iter().map(|row| row.deed_id.0).collect();
        // The custom slot is missing from the order, so it comes last.
        assert_eq!(ids, [3, 1, 4, 2]);
        Ok(())
    }
}
