//! Pure deed scoring and counts for the current werdy day.

#![forbid(unsafe_code)]

/// Error for invalid input, deed changes, or score overflow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// Calendar day is invalid or outside the supported day count.
    InvalidDate,
    /// Fraction is outside zero to one, has zero denominator, or has nonfinite float input.
    FractionOutOfRange,
    /// Exact score cannot fit within u128 values.
    ScoreOverflow,
    /// Stored exact score has a zero denominator.
    InvalidScoreValue,
    /// Target amount must be above zero.
    InvalidTargetAmount,
    /// Stored amount is not in its one accepted form.
    InvalidAmount,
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
    /// Tracker range ends before it starts or is longer than the limit.
    InvalidTrackerRange,
    /// Surah, juz or page starts of a mushaf do not add up.
    InvalidMushaf,
    /// A Quran log has a wrong id, day, range list or deed list.
    InvalidQuranLog,
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::InvalidDate => "day is invalid or outside the supported range",
            Self::FractionOutOfRange => "fraction is not from zero to one",
            Self::ScoreOverflow => "exact score is too large",
            Self::InvalidScoreValue => "exact score denominator must be positive",
            Self::InvalidTargetAmount => "target amount must be above zero",
            Self::InvalidAmount => "amount is not in an accepted form",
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
            Self::InvalidTrackerRange => "tracker range is empty or too long",
            Self::InvalidMushaf => "mushaf layout is invalid",
            Self::InvalidQuranLog => "Quran log is invalid",
        };
        formatter.write_str(text)
    }
}

impl std::error::Error for Error {}

mod adhkar;
mod amount;
mod badges;
mod consistency;
mod day;
mod day_boundaries;
mod deed;
mod flag_progress;
mod flags;
mod habit_score;
mod hijri;
mod import;
mod logged_on_time;
mod mark;
mod mark_split;
mod note;
mod prayer;
mod prayer_columns;
mod prayer_score;
mod quran;
mod quran_fill;
mod quran_log;
mod quran_page;
mod report;
mod score;
mod sheet;
#[cfg(feature = "serde")]
mod stored;
mod streak;
mod tracker;

pub use adhkar::{ListDhikr, ListProgress, without_tashkil};
pub use amount::Amount;
pub use badges::{BADGES, Badge, BadgeIcon, BadgeKind, BadgeRule, FinishedBadges, badges};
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
pub use hijri::{CalendarSettings, HijriDate, HijriOffset, HijriRange, RAMADAN};
pub use import::{
    BadLine, BadReason, IMPORT_END, IMPORT_MAX_BYTES, IMPORT_MAX_LINES, IMPORT_START,
    ImportConflict, ImportDay, ImportDeed, ImportFill, ImportPreview, ImportRefused, ImportValue,
    convert, normalise_name, read_import, read_import_amounts, read_import_daily, similar_deed,
};
pub use logged_on_time::{LoggedOnTime, logged_on_time};
pub use mark::{Fraction, Mark, MarkEntry, convert_mark_for_target};
pub use mark_split::{
    MarkSplit, SplitShares, before_logging, deed_split, first_marked_day, nothing_logged,
    prayer_split,
};
pub use note::{DayNote, DeedNote, ExcuseCredit, MAX_NOTE_BYTES, NoteId};
pub use prayer::Prayer;
pub use prayer_columns::{
    GridColumn, GridLayout, GridStep, PrayerColumns, grid_layout, prayer_column_scores,
};
pub use prayer_score::{
    PrayerPeriod, PrayerScores, SunnahSource, group_sunnah, pooled_score, prayers_score,
    sunnah_score,
};
pub use quran::{
    Direction, HalfAyahs, LogFill, Mushaf, PageHalf, QURAN_HALF_AYAHS, QuranLog, QuranLogKind,
    Revision, mark_after_delete, memorised,
};
pub use quran_fill::{Fill, PagesDeed, Passage, count_behind_logs, fill, out_of_reach};
pub use quran_log::{MAX_FILLED_DEEDS, MAX_LOG_RANGES, QuranLogEntry, QuranLogId, check_log};
pub use quran_page::{Held, MemorisedPick, QuranCell, days_since, freshness, suggested_log_kind};
pub use report::{
    Band, DayDot, DeedDay, DeedRank, MissedDeed, Period, PrayerDay, PrayerRow, PrayerSource,
    PrayerTally, RankedDeeds, Report, ReportLead, ScoreBands, SeriesEntry, SlotDeed, SlotScore,
    build_report, categories_weakest_first, missed_prayers, percent_change, prayer_grid,
    ranked_deeds, report_lead, slot_scores,
};
pub use score::{
    OwnerRecords, Score, ScoreValue, TodaySummary, day_has_any_note, day_has_late_note,
    finished_day_summary, score, should_prompt_for_note, today_summary, yellow_deeds_on,
};
pub use sheet::{DailySheet, RowTag, SheetRow, SheetSlot, daily_sheet};
pub use streak::{
    DayFill, FinishedStreak, GRACE_SPAN_DAYS, LAST_DAYS_SHOWN, STREAK_LINE_PERCENT, Streak,
    StreakDay, StreakEvent, streak,
};
pub use tracker::{
    MAX_TRACKER_DAYS, TrackerCell, TrackerGrid, TrackerRow, tracker_days, tracker_grid,
};
