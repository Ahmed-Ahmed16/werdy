//! Under logged days and the cohort flag (decision 0053).
//!
//! These rules only read counts the caller already worked out. They do no I/O
//! and read no clock: the caller decides which days are finished and passes
//! them oldest first.

use std::cmp::Ordering;

use crate::{Error, Fraction, mark::compare_rationals};

/// What one finished werdy day holds, as counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoggedDay {
    /// Deeds due on the day.
    pub due: u32,
    /// Due deeds that carry a mark: Done, Partial or Missed.
    pub marked: u32,
    /// True when the day has any note: a day note or a deed note, with any
    /// credit, including none.
    pub has_note: bool,
}

/// One finished day as the server sees it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FinishedDay {
    /// The server knows the day finished. A day past the last uploaded day
    /// boundary counts here too, finished on the 24 hour estimate.
    Known(LoggedDay),
    /// The server can not tell, because the phone has never uploaded day
    /// boundaries.
    Unknown,
}

/// Result of the flag check for one student.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlagState {
    /// The latest finished days are a full run of under logged days.
    Flagged,
    /// At least one of the latest finished days is not under logged, or there
    /// are not yet enough finished days for a run.
    NotFlagged,
    /// The latest days hold an unknown day and no day that clears the flag.
    Unknown,
}

/// Tells whether a finished day is under logged.
///
/// A day is under logged when it has due deeds, has no note, and the share of
/// due deeds with a mark is below `fraction`. With a fraction of one half,
/// exactly half marked is not under logged. The comparison is exact, with no
/// floats. A day with no due deeds is never under logged. A count of marks
/// above the due count is read as fully marked.
pub fn is_under_logged(day: &LoggedDay, fraction: Fraction) -> bool {
    if day.due == 0 || day.has_note {
        return false;
    }
    compare_rationals(
        u128::from(day.marked),
        u128::from(day.due),
        fraction.numerator(),
        fraction.denominator(),
    ) == Ordering::Less
}

/// Tells whether a student is flagged.
///
/// `days` are the student's finished days, oldest first. The student is
/// flagged when the latest `run_days` days are all under logged, so one later
/// day that is not under logged clears the flag, and a day with a note breaks
/// a run. If those latest days hold an unknown day and no day that clears the
/// flag, the result is unknown. Fewer finished days than `run_days`, an empty
/// list included, is not flagged.
///
/// Returns `Error::InvalidFlagRun` when `run_days` is zero, since a run of no
/// days would flag every student.
pub fn is_flagged(
    days: &[FinishedDay],
    fraction: Fraction,
    run_days: usize,
) -> Result<FlagState, Error> {
    if run_days == 0 {
        return Err(Error::InvalidFlagRun);
    }
    let latest = &days[days.len().saturating_sub(run_days)..];
    let mut saw_unknown = false;
    for day in latest {
        match day {
            FinishedDay::Known(logged) if !is_under_logged(logged, fraction) => {
                return Ok(FlagState::NotFlagged);
            }
            FinishedDay::Known(_) => {}
            FinishedDay::Unknown => saw_unknown = true,
        }
    }
    if saw_unknown {
        Ok(FlagState::Unknown)
    } else if latest.len() < run_days {
        Ok(FlagState::NotFlagged)
    } else {
        Ok(FlagState::Flagged)
    }
}
