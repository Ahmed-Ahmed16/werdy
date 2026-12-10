//! Pure deed scoring and counts for the current werdy day.

#![forbid(unsafe_code)]

/// Error for invalid input, deed changes, or score overflow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Calendar day is invalid or outside the supported day count.
    InvalidDate,
    /// Fraction is outside zero to one, has zero denominator, or has nonfinite float input.
    FractionOutOfRange,
    /// The exact value, count or possible weight cannot fit.
    ScoreOverflow,
    /// Stored exact score has a zero denominator.
    InvalidScoreValue,
    /// Deed weight is outside one through five.
    InvalidWeight,
    /// Catch up must be for the previous werdy day.
    CatchUpNotYesterday,
    /// The deed was not due on the day to catch up.
    CatchUpNotDue,
    /// Catch up is turned off under the current deed rule.
    CatchUpDisabled,
    /// No part of the deed was caught up.
    CatchUpEmpty,
    /// The base mark already earns full credit.
    CatchUpAlreadyDone,
    /// Target amount must be at least one.
    InvalidTargetAmount,
    /// Target unit key is empty.
    EmptyTargetUnit,
    /// Rule change starts before the deed was created.
    RuleBeforeCreation,
    /// Rule change starts before the latest rule version.
    RuleBeforeLatest,
    /// Archive starts before the deed was created.
    ArchiveBeforeCreation,
    /// Deed was already archived.
    AlreadyArchived,
    /// Deed is not archived.
    NotArchived,
    /// Restore day comes before the archive day.
    RestoreBeforeArchive,
    /// Day note text is empty and no credit was chosen.
    EmptyDayNote,
    /// A note covers no deeds.
    NoteCoversNoDeeds,
    /// Note text exceeds the sync limit.
    NoteTooLong,
    /// Hijri offset is outside minus one to plus one day.
    InvalidHijriOffset,
    /// Hijri offset change starts before the latest change.
    OffsetBeforeLatest,
    /// Hijri range has a month outside 1 to 12 or days outside 1 to 30, or ends before it starts.
    InvalidHijriRange,
    /// Flag run length is outside the supported range.
    InvalidFlagRun,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::InvalidDate => "day is invalid or outside the supported range",
            Self::FractionOutOfRange => "fraction is not from zero to one",
            Self::ScoreOverflow => "exact score is too large",
            Self::InvalidScoreValue => "exact score denominator must be positive",
            Self::InvalidWeight => "weight must be from one to five",
            Self::CatchUpNotYesterday => "catch up is only available for yesterday",
            Self::CatchUpNotDue => "deed was not due on the day to catch up",
            Self::CatchUpDisabled => "catch up is turned off for this deed",
            Self::CatchUpEmpty => "catch up must cover part of the deed",
            Self::CatchUpAlreadyDone => "deed is already done",
            Self::InvalidTargetAmount => "target amount must be at least one",
            Self::EmptyTargetUnit => "target unit is empty",
            Self::RuleBeforeCreation => "rule change starts before the deed was created",
            Self::RuleBeforeLatest => "rule change starts before the latest rule",
            Self::ArchiveBeforeCreation => "archive starts before the deed was created",
            Self::AlreadyArchived => "deed was already archived",
            Self::NotArchived => "deed is not archived",
            Self::RestoreBeforeArchive => "restore starts before archive",
            Self::EmptyDayNote => "day note is empty and has no credit",
            Self::NoteCoversNoDeeds => "note covers no deeds",
            Self::NoteTooLong => "note text exceeds 8192 bytes",
            Self::InvalidHijriOffset => "Hijri offset must be from minus one to plus one day",
            Self::OffsetBeforeLatest => "Hijri offset change starts before the latest change",
            Self::InvalidHijriRange => "Hijri range is invalid",
            Self::InvalidFlagRun => "flag run is outside the supported range",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for Error {}

mod catch_up;
mod consistency;
mod day;
mod day_boundaries;
mod deed;
mod flag_progress;
mod flags;
mod habit_score;
mod hijri;
mod logged_on_time;
mod mark;
mod mark_split;
mod note;
mod pins;
mod prayer_columns;
mod prayer_score;
mod report;
mod score;
mod sheet;
#[cfg(feature = "serde")]
mod stored;
mod weight;

pub use catch_up::{CatchUp, can_catch_up, catch_up};
pub use consistency::{
    Consistency, DEFAULT_CONSISTENCY_WINDOW, consistency, kept_days, milestone_to_show,
    welcome_after_gap,
};
pub use day::{LATE_SIGN_UP_DAYS, Weekday, WerdyDay, first_markable_day};
pub use day_boundaries::{DayBoundary, DayBoundaryPlan, day_boundaries};
pub use deed::{
    CategoryKey, DayStatus, Deed, DeedId, DeedRule, Marks, Schedule, SlotKey, Target,
    active_deed_count, archived_deed_count, decrease_target_amount, delete_deed,
    increase_target_amount,
};
pub use flag_progress::{FlagProgress, FlagSettings, flag_progress, flag_progress_through};
pub use flags::{
    DAY_MILLIS, FlagState, LoggedDay, estimated_finished_days, has_note, is_flagged,
    is_under_logged,
};
pub use habit_score::{HabitPrayer, HabitScore, HabitSource, habit_scores};
pub use hijri::{CalendarSettings, HijriDate, HijriOffset, HijriRange};
pub use logged_on_time::{LoggedOnTime, logged_on_time};
pub use mark::{Fraction, Mark, MarkEntry, convert_mark_for_target};
pub use mark_split::{
    MarkSplit, SplitShares, before_logging, deed_split, first_marked_day, nothing_logged,
    prayer_split,
};
pub use note::{DayNote, DeedNote, ExcuseCredit, MAX_NOTE_BYTES, NoteId};
pub use pins::{Pin, PinAuthor, PinEvent, PinInfo, PinProjection, pinned_by, project_pins};
pub use prayer_columns::{
    GridColumn, GridLayout, GridStep, PrayerColumns, grid_layout, prayer_column_scores,
};
pub use prayer_score::{
    PrayerPeriod, PrayerScores, SunnahSource, group_sunnah, pooled_score, prayers_score,
    sunnah_score,
};
pub use report::{
    Band, DayDot, DeedDay, DeedRank, MissedDeed, Period, PrayerDay, PrayerRow, PrayerSource,
    PrayerTally, RankedDeeds, Report, ReportLead, ScoreBands, SeriesEntry, SlotDeed, SlotScore,
    build_report, categories_weakest_first, missed_prayers, percent_change, prayer_grid,
    ranked_deeds, report_lead, slot_order, slot_scores,
};
pub use score::{
    OwnerRecords, Score, ScoreValue, TodaySummary, day_has_any_note, day_has_late_note,
    finished_day_summary, score, should_prompt_for_note, today_summary, yellow_deeds_on,
};
pub use sheet::{DailySheet, RowTag, SheetRow, SheetSlot, daily_sheet};
pub use weight::Weight;
