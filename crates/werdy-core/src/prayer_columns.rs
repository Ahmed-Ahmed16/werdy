//! Columns of the prayer grid on the reports page.
//!
//! Up to a month the grid has a column per day. A longer period would need
//! more columns than a phone can show, so six months get a column per week
//! and a year a column per calendar month, each scored on its own.

use crate::report::prayer_grid;
use crate::{Error, PrayerSource, Report, Score, SlotKey, WerdyDay};

/// Longest period drawn with a column per day.
const DAY_COLUMNS_MAX: usize = 31;
/// Longest period drawn with a column per week.
const WEEK_COLUMNS_MAX: usize = 200;
/// Up to this many day columns, every column shows its date.
const LABEL_EVERY_DAY_MAX: usize = 10;
/// Past that, every this many columns shows its date.
const DAY_LABEL_STEP: usize = 5;
const WEEK_DAYS: usize = 7;

/// What one grid column covers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GridStep {
    /// One day.
    Day,
    /// Seven days, counted back from the period's last day.
    Week,
    /// One Gregorian month, or the part of it inside the period.
    Month,
}

/// One column of the prayer grid.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GridColumn {
    /// Days in this column, oldest first. Never empty.
    pub days: Vec<WerdyDay>,
    /// Number drawn above the column, or none to leave it blank: the day of
    /// the month for a day column, else the Gregorian month number.
    pub label: Option<u8>,
}

/// The grid's columns for a period.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GridLayout {
    /// What each column covers.
    pub step: GridStep,
    /// Columns, oldest first.
    pub columns: Vec<GridColumn>,
}

/// Splits the period's days, oldest first, into grid columns.
///
/// A day column shows its date when the period has at most ten days, else
/// every fifth column does, counted back from the newest. Week columns end on
/// the last day, so a short week is the oldest one, and name the month of
/// their first day where it changes. Month columns name their month.
pub fn grid_layout(days: &[WerdyDay]) -> GridLayout {
    if days.len() <= DAY_COLUMNS_MAX {
        let every = if days.len() <= LABEL_EVERY_DAY_MAX {
            1
        } else {
            DAY_LABEL_STEP
        };
        let last = days.len().saturating_sub(1);
        let columns = days
            .iter()
            .enumerate()
            .map(|(index, day)| GridColumn {
                days: vec![*day],
                label: last
                    .saturating_sub(index)
                    .is_multiple_of(every)
                    .then_some(day.date_parts().2),
            })
            .collect();
        return GridLayout {
            step: GridStep::Day,
            columns,
        };
    }
    let (step, groups): (GridStep, Vec<Vec<WerdyDay>>) = if days.len() <= WEEK_COLUMNS_MAX {
        let mut weeks: Vec<Vec<WerdyDay>> =
            days.rchunks(WEEK_DAYS).map(<[WerdyDay]>::to_vec).collect();
        weeks.reverse();
        (GridStep::Week, weeks)
    } else {
        let mut months: Vec<Vec<WerdyDay>> = Vec::new();
        for day in days {
            match months.last_mut() {
                Some(month)
                    if month.last().map(|last| last.year_month()) == Some(day.year_month()) =>
                {
                    month.push(*day);
                }
                _ => months.push(vec![*day]),
            }
        }
        (GridStep::Month, months)
    };
    let mut previous = None;
    let columns = groups
        .into_iter()
        .map(|days| {
            let month = days.first().map(|day| day.year_month().1);
            let label = match step {
                GridStep::Week if month == previous => None,
                _ => month,
            };
            previous = month;
            GridColumn { days, label }
        })
        .collect();
    GridLayout { step, columns }
}

/// One prayer's score in each grid column.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrayerColumns {
    /// The prayer, as given by the caller.
    pub prayer: SlotKey,
    /// One score per column, in the order given.
    pub scores: Vec<Score>,
}

/// Uses the due deeds and weights from each column's days. The prayer grid
/// picks each day's deed (decision 0049). Rows keep the caller's order and skip a
/// prayer none of whose deeds is in this report. Returns `ScoreOverflow` if a
/// total cannot fit.
pub fn prayer_column_scores(
    report: &Report,
    prayers: &[PrayerSource],
    columns: &[Vec<WerdyDay>],
) -> Result<Vec<PrayerColumns>, Error> {
    let mut rows: Vec<PrayerColumns> = prayer_grid(report, prayers, &[])?
        .into_iter()
        .map(|row| PrayerColumns {
            prayer: row.prayer,
            scores: Vec::with_capacity(columns.len()),
        })
        .collect();
    for days in columns {
        for (row, scored) in rows.iter_mut().zip(prayer_grid(report, prayers, days)?) {
            row.scores.push(scored.score);
        }
    }
    Ok(rows)
}
