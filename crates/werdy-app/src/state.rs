//! App state: the owner's data, the day on screen, and what each tap does.
//! It calls werdy-core for every number and holds no scoring of its own.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use werdy_core::{DeedId, Error, Period, Report, Score, SlotKey, TodaySummary, WerdyDay};
use werdy_store::{DeedName, OwnerData};

pub mod derived;

use derived::{Memo, Versioned};

mod adhkar;
mod editor;
mod first_run;
mod import;
pub use import::{ImportChoices, ImportSource, NameChoice};
mod location;
mod marks;
mod navigation;
mod notes;
mod persistence;
mod quran;
mod quran_log;
mod reports;
mod sets;
mod settings;
mod sign_up_window;
mod starter_rules;
mod streak;

pub use adhkar::Offered;
use editor::DeedChange;
pub use editor::{EditorDraft, EditorError, stepped_target};
pub use location::LocationRequest;
#[cfg(test)]
pub use marks::parse_count;
pub use marks::{Tap, is_on, is_on_counted, parse_typed_count, shown_count};
pub use navigation::{Screen, SettingsPage, current_slot};
pub(crate) use notes::new_note_id;
pub use notes::{NoteError, NotePrompt};
pub use persistence::SaveStatus;
pub use quran::Answered;
pub use quran_log::{Effect, Job, Line, NewLog, PlanView, Removal, Undo, default_direction};
use settings::PendingSettings;
use starter_rules::apply_friday_selection_edit;
pub use streak::StreakMoment;
use streak::{has_history, settled_before_history};

/// Whether this copy lets a person write amounts such as 20.5 (#530). Off
/// until the owner says 0.9.5 is ready, since a merge publishes the web app.
/// The demo has its own store, so it is on there.
const WRITE_DECIMALS: bool = false;

/// Everything the screen shows, in one place.
#[derive(Clone, Debug, PartialEq)]
pub struct AppState {
    /// The owner's records and settings. Every change to them gives them a
    /// new revision, which drops the numbers in `derived`.
    pub data: Versioned<OwnerData>,
    /// The current werdy day.
    pub today: WerdyDay,
    /// The day on screen. Never after today.
    pub viewing: WerdyDay,
    /// `WRITE_DECIMALS`, which tests turn on.
    pub(crate) write_decimals: bool,
    pending_note_prompt: Option<NotePrompt>,
    /// Place order from the data file: time slots, then groups, then any time.
    pub slot_order: Vec<SlotKey>,
    /// Save state shown in a banner when something went wrong.
    pub save_status: SaveStatus,
    /// Screen on view.
    pub screen: Screen,
    /// Screen to return to after changing location.
    pub location_return: Screen,
    /// The tab that opened the Streak page, Today or Reports. Back returns there.
    pub streak_parent: Screen,
    /// Feedback for one browser location request.
    pub location_request: LocationRequest,
    /// Selected rolling report period.
    pub report_period: Period,
    /// Number of whole periods before the latest one.
    pub report_steps_back: usize,
    /// Welcome stays visible for this app opening only.
    pub welcome_visible: bool,
    /// Release notes waiting for dismissal on today's sheet.
    pub whats_new: Vec<crate::whats_new::ReleaseNotes>,
    /// Today when the owner chose to see only unmarked deeds. A new day clears it.
    unmarked_day: Option<WerdyDay>,
    kept_days_cache: RefCell<Option<(WerdyDay, usize)>>,
    /// Finished days of the streak, cleared with the kept day count, since
    /// both change only when a past day or a deed changes.
    streak_cache: RefCell<Option<(WerdyDay, werdy_core::FinishedStreak)>>,
    badges_cache: RefCell<Option<(WerdyDay, werdy_core::FinishedBadges)>>,
    /// Badges another tab earned while this one was open. Their moment
    /// belongs to that tab, so this one never shows it. Not saved.
    quiet_badges: BTreeSet<&'static str>,
    /// The badges settled here before this device had any history, as on a
    /// new device before sign in. Read again from the data at each start.
    baseline_before_history: bool,
    last_saved_data: OwnerData,
    /// The store's records token right after this screen saved
    /// `last_saved_data`. While the store still shows it, a save skips the
    /// load and uses `last_saved_data` (#447).
    saved_token: Option<u64>,
    pub(crate) records_generation: u64,
    pending_settings: PendingSettings,
    sets_dirty: bool,
    first_run_dirty: bool,
    deed_changes: BTreeMap<DeedId, DeedChange>,
    renamed_deeds: BTreeMap<DeedId, DeedName>,
    held_deed_ids: BTreeSet<DeedId>,
    pending_friday_upgrade: bool,
    checked_starter_rules_after_sync: bool,
    /// Numbers the screens show, built once per change of their inputs.
    derived: Derived,
}

/// The data revision, today, and the report period and steps back.
type ReportKey = (u64, WerdyDay, Period, usize);

/// Numbers worked out from the data. Each key holds every input of its
/// number, the data revision included, so a change to any input builds the
/// number again and nothing else does. Every component on screen reads the
/// same copy, instead of building its own on each render.
#[derive(Clone, Debug, Default, PartialEq)]
struct Derived {
    report: Memo<ReportKey, Result<Rc<Report>, Error>>,
    recent_week: Memo<(u64, WerdyDay), Result<Rc<Report>, Error>>,
    previous_score: Memo<ReportKey, Result<Score, Error>>,
    summary_today: Memo<(u64, WerdyDay), TodaySummary>,
    summary_past: Memo<(u64, WerdyDay), TodaySummary>,
    viewing_score: Memo<(u64, WerdyDay, WerdyDay), Result<Option<Score>, Error>>,
    streak: Memo<(u64, WerdyDay), werdy_core::Streak>,
    badges: Memo<(u64, WerdyDay), Rc<[werdy_core::Badge]>>,
    quran: Memo<u64, Rc<quran::QuranRecords>>,
}

impl AppState {
    /// Whether this person can write amounts that are not whole.
    pub fn writes_decimals(&self) -> bool {
        self.write_decimals || self.data.demo_generation.is_some()
    }

    /// How many decimal places an amount in `unit` may be written with.
    pub fn places(&self, unit: &str) -> u8 {
        if !self.writes_decimals() {
            return 0;
        }
        crate::editor_data::catalog()
            .ok()
            .and_then(|catalog| catalog.units.iter().find(|known| known.key == unit))
            .map_or(0, |known| known.places)
    }

    /// How many times each derived number was built, for tests.
    #[cfg(test)]
    pub(crate) fn derived_builds(&self) -> BTreeMap<&'static str, usize> {
        let derived = &self.derived;
        BTreeMap::from([
            (
                "report",
                derived.report.builds() + derived.recent_week.builds(),
            ),
            ("previous score", derived.previous_score.builds()),
            (
                "summary",
                derived.summary_today.builds() + derived.summary_past.builds(),
            ),
            ("day score", derived.viewing_score.builds()),
            ("streak", derived.streak.builds()),
            ("badges", derived.badges.builds()),
        ])
    }
}

#[cfg(test)]
mod decimal_tests;

#[cfg(test)]
mod friday_tests;

#[cfg(test)]
mod import_tests;

#[cfg(test)]
mod derived_tests;

#[cfg(test)]
mod tap_save_tests;

#[cfg(test)]
mod save_log_tests;

#[cfg(test)]
mod tests;
