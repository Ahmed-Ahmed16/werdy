use crate::{
    DayBoundaryPlan, Error, FlagState, Fraction, LoggedDay, OwnerRecords, WerdyDay,
    day_has_any_note, is_flagged, is_under_logged,
};

const FLAG_HISTORY_DAYS: u16 = 366;

/// Settings for the rule, taken from cohort settings data.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlagSettings {
    fraction: Fraction,
    run_days: usize,
}

impl FlagSettings {
    /// Checks the percentage and the number of days needed to flag a student.
    pub fn new(under_logged_percent: u8, run_days: u16) -> Result<Self, Error> {
        if !(1..=FLAG_HISTORY_DAYS).contains(&run_days) {
            return Err(Error::InvalidFlagRun);
        }
        Ok(Self {
            fraction: Fraction::from_ratio(u128::from(under_logged_percent), 100)?,
            run_days: usize::from(run_days),
        })
    }
}

/// A student's latest run of under logged days.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FlagProgress {
    pub state: FlagState,
    pub under_logged_days: u64,
    pub latest_finished_day: Option<WerdyDay>,
    /// First under logged day within the history checked.
    pub run_start: Option<WerdyDay>,
    /// The history limit was reached, so the count is a lower bound.
    pub run_may_continue: bool,
}

/// Reads marks, due deeds and notes for the latest finished days. The first
/// observed day bounds the run even when a later upload replaces the window.
pub fn flag_progress(
    records: &OwnerRecords<'_>,
    plan: Option<&DayBoundaryPlan>,
    settings: FlagSettings,
    now: i64,
) -> Result<FlagProgress, Error> {
    let latest = match plan {
        Some(plan) => plan.latest_finished(now)?,
        None => None,
    };
    flag_progress_through(records, plan, settings, latest)
}

/// The same rule as [`flag_progress`], judged as if `latest` were the latest
/// finished day. The flag scanner uses it for days it missed.
pub fn flag_progress_through(
    records: &OwnerRecords<'_>,
    plan: Option<&DayBoundaryPlan>,
    settings: FlagSettings,
    latest: Option<WerdyDay>,
) -> Result<FlagProgress, Error> {
    let mut progress = FlagProgress {
        state: is_flagged(plan.is_some(), &[], settings.fraction, settings.run_days)?,
        under_logged_days: 0,
        latest_finished_day: None,
        run_start: None,
        run_may_continue: false,
    };
    let Some(plan) = plan else {
        return Ok(progress);
    };
    progress.latest_finished_day = latest;
    let Some(mut day) = progress.latest_finished_day else {
        return Ok(progress);
    };
    let mut latest_run = Vec::new();
    for _ in 0..FLAG_HISTORY_DAYS {
        if day < plan.first_day {
            break;
        }
        let counts = logged_day(records, day)?;
        if !is_under_logged(&counts, settings.fraction) {
            break;
        }
        if latest_run.len() < settings.run_days {
            latest_run.push(counts);
        }
        progress.under_logged_days += 1;
        progress.run_start = Some(day);
        if day == plan.first_day {
            break;
        }
        day = day.previous()?;
    }
    if progress.under_logged_days == u64::from(FLAG_HISTORY_DAYS)
        && let Some(start) = progress.run_start
        && start > plan.first_day
    {
        // One earlier day distinguishes an exact run at the limit from a longer one.
        progress.run_may_continue =
            is_under_logged(&logged_day(records, start.previous()?)?, settings.fraction);
    }
    latest_run.reverse();
    progress.state = is_flagged(true, &latest_run, settings.fraction, settings.run_days)?;
    Ok(progress)
}

fn logged_day(records: &OwnerRecords<'_>, day: WerdyDay) -> Result<LoggedDay, Error> {
    let mut due = 0_u32;
    let mut marked = 0;
    for deed in records.deeds {
        if deed.is_due_on(day, &records.calendar, records.marks) {
            due = due.checked_add(1).ok_or(Error::ScoreOverflow)?;
            marked += u32::from(records.marks.contains_key(&(deed.id, day)));
        }
    }
    Ok(LoggedDay {
        due,
        marked,
        has_note: day_has_any_note(records, day),
    })
}
