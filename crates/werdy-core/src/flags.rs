//! Under logged days and the cohort flag (decision 0053).
//!
//! These rules only read counts and times the caller already has. They do no
//! I/O and read no clock: the caller passes the current time, decides which
//! days are finished, and passes them oldest first.

use std::cmp::Ordering;

use crate::{DayNote, DeedNote, Error, Fraction, WerdyDay, mark::compare_rationals};

/// Length of one estimated day, in milliseconds: 24 hours.
pub const DAY_MILLIS: i64 = 24 * 60 * 60 * 1000;

/// What one finished werdy day holds, as counts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LoggedDay {
    /// Deeds due on the day.
    pub due: u32,
    /// Due deeds that carry a mark: Done, Partial or Missed.
    pub marked: u32,
    /// True when the day has any note: a day note or a deed note, with any
    /// credit, including none. [`has_note`] works it out.
    pub has_note: bool,
}

/// Result of the flag check for one student.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FlagState {
    /// The latest finished days are a full run of under logged days.
    Flagged,
    /// At least one of the latest finished days is not under logged, or there
    /// are not yet enough finished days for a run.
    NotFlagged,
    /// The student's phone has never uploaded day boundaries, so the server
    /// can not tell which days finished.
    Unknown,
}

/// Tells whether a finished day is under logged.
///
/// A day is under logged when it has due deeds, has no note, and the share of
/// due deeds with a mark is below `fraction`. With a fraction of one half,
/// exactly half marked is not under logged, and 2 of 5 marked is. The
/// comparison is exact, with no floats. A day with no due deeds is never under
/// logged. A count of marks above the due count is read as fully marked.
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
/// The caller passes:
/// * `has_uploaded`: true once the student's phone has uploaded day
///   boundaries at least once. When it is false the result is
///   [`FlagState::Unknown`], whatever `days` holds, an empty list included.
/// * `days`: the student's finished days, oldest first. These are the days
///   whose uploaded end time has passed, followed by the days the 24 hour
///   estimate adds past the last uploaded end (see
///   [`estimated_finished_days`]). Days before the first upload have no known
///   boundary and are left out, so a student who uploaded for the first time
///   recently has a short list and is not flagged until a full run finishes.
/// * `fraction` and `run_days`: the settings from decision 0053, one half and
///   2 days today.
///
/// The student is flagged when the latest `run_days` days are all under
/// logged. So one later day that is not under logged clears the flag. A day
/// with a note breaks a run, and so does a day with no due deeds, since
/// neither is under logged. Fewer finished days than `run_days`, an empty list
/// included, is not flagged.
///
/// Returns `Error::InvalidFlagRun` when `run_days` is zero, since a run of no
/// days would flag every student. This check comes first, so it also applies
/// to a student who never uploaded.
pub fn is_flagged(
    has_uploaded: bool,
    days: &[LoggedDay],
    fraction: Fraction,
    run_days: usize,
) -> Result<FlagState, Error> {
    if run_days == 0 {
        return Err(Error::InvalidFlagRun);
    }
    if !has_uploaded {
        return Ok(FlagState::Unknown);
    }
    let latest = &days[days.len().saturating_sub(run_days)..];
    let full_run = latest.len() == run_days;
    if full_run && latest.iter().all(|day| is_under_logged(day, fraction)) {
        Ok(FlagState::Flagged)
    } else {
        Ok(FlagState::NotFlagged)
    }
}

/// Counts the days the 24 hour estimate finishes past the last uploaded day.
///
/// Both inputs are UTC times in milliseconds since 1970-01-01:
/// `last_uploaded_end` is the end time of the last day boundary the phone
/// uploaded, and `now` is the current time. Estimated day `k` ends `k` times
/// [`DAY_MILLIS`] after `last_uploaded_end`, and counts as finished once `now`
/// reaches its end. A `now` at or before `last_uploaded_end` adds none. The
/// subtraction saturates, so extreme times never overflow or panic.
pub fn estimated_finished_days(last_uploaded_end: i64, now: i64) -> u64 {
    let elapsed = now.saturating_sub(last_uploaded_end).max(0);
    (elapsed / DAY_MILLIS).unsigned_abs()
}

/// Tells whether a werdy day has any note, for [`LoggedDay::has_note`].
///
/// `legacy` is the day note on `day` from decision 0028, if any; it carries no
/// day of its own, so the caller passes the one stored for `day`.
/// `deed_notes` may hold notes on any days: only those on `day` count. Any
/// note counts, with any credit, none included (decision 0054, D3).
pub fn has_note(day: WerdyDay, legacy: Option<&DayNote>, deed_notes: &[DeedNote]) -> bool {
    legacy.is_some() || deed_notes.iter().any(|note| note.day() == day)
}
