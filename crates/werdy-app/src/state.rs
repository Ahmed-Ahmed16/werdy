//! App state: the owner's data, the day on screen, and what each tap does.
//! It calls werdy-core for every number and holds no scoring of its own.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use werdy_core::{
    CategoryKey, DailySheet, DayNote, Deed, DeedId, DeedNote, DeedRule, Error, ExcuseCredit,
    HijriOffset, Mark, MarkEntry, NoteId, Period, Report, Schedule, Score, ScoreBands, SlotKey,
    Target, TodaySummary, Weekday, WerdyDay, build_report, convert_mark_for_target, daily_sheet,
    delete_deed, finished_day_summary, kept_days, milestone_to_show, score, today_summary,
    welcome_after_gap,
};
use werdy_store::{
    ClockTime, DeedName, Digits, Location, OwnerData, Palette, PrayerMethod, Settings,
    SlotReminder, Store, Theme, merge_records, merge_records_into,
};

pub mod derived;

use derived::{Memo, Versioned};

/// Keeps the owner's past day in view, or follows today when today moves.
pub fn viewing_after_today_change(
    old_today: WerdyDay,
    new_today: WerdyDay,
    viewed: WerdyDay,
) -> WerdyDay {
    if viewed == old_today {
        new_today
    } else {
        viewed.min(new_today)
    }
}

/// Approximate local time slots until real prayer times arrive in ticket #11.
pub fn current_slot(hour: u8, minute: u8) -> &'static str {
    // TODO(#11): replace fixed bounds with computed prayer times.
    let time = u16::from(hour) * 60 + u16::from(minute);
    match time {
        240..360 => werdy_core::Prayer::Fajr.key(),
        360..720 => "morning",
        720..930 => werdy_core::Prayer::Dhuhr.key(),
        930..1080 => werdy_core::Prayer::Asr.key(),
        1080..1170 => werdy_core::Prayer::Maghrib.key(),
        1170..1320 => werdy_core::Prayer::Isha.key(),
        _ => "night",
    }
}

/// One of the three mark buttons on a deed row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tap {
    /// The check button.
    Done,
    /// The half circle button.
    Partial,
    /// The cross button.
    Missed,
}

/// Returns the mark after a tap. Tapping the button that is already on clears it.
pub fn tapped(current: Option<Mark>, tap: Tap) -> Option<Mark> {
    if is_on(current, tap) {
        return None;
    }
    Some(match tap {
        Tap::Done => Mark::Done,
        Tap::Partial => Mark::partial_without_target(),
        Tap::Missed => Mark::Missed,
    })
}

/// Returns the mark after a done or missed tap on a deed with a target (ADR 0040).
/// Done stores the target as the count. Tapping the button that is on clears it.
pub fn tapped_counted(current: Option<Mark>, tap: Tap, target: u32) -> Option<Mark> {
    if is_on_counted(current, tap, target) {
        return None;
    }
    match tap {
        Tap::Done => Some(Mark::Count(target)),
        // A counted deed has no partial button; a typed count is its partial.
        Tap::Partial => current,
        Tap::Missed => Some(Mark::Missed),
    }
}

/// Returns the mark after a done or missed tap made while the count field is
/// open. The tap sets its mark and never clears the deed (#353). A tap drops
/// the typed draft; with the keyboard the draft is saved when focus reaches
/// the button, and the press then works on that saved count. A mark that already shows the tapped button as on stays,
/// so a count over the target or a typed zero is kept.
pub fn set_counted(current: Option<Mark>, tap: Tap, target: u32) -> Option<Mark> {
    if is_on_counted(current, tap, target) {
        return current;
    }
    match tap {
        Tap::Done => Some(Mark::Count(target)),
        Tap::Partial => current,
        Tap::Missed => Some(Mark::Missed),
    }
}

/// Says whether done or missed shows as on for a deed with a target.
/// A count at or above the target shows as done.
pub fn is_on_counted(current: Option<Mark>, tap: Tap, target: u32) -> bool {
    match (current, tap) {
        (Some(Mark::Count(count)), Tap::Done) => count >= target && count > 0,
        _ => is_on(current, tap),
    }
}

/// Says whether a mark button shows as on for this mark.
pub fn is_on(current: Option<Mark>, tap: Tap) -> bool {
    matches!(
        (current, tap),
        (Some(Mark::Done), Tap::Done)
            | (Some(Mark::Partial(_)), Tap::Partial)
            | (Some(Mark::Missed | Mark::Count(0)), Tap::Missed)
    )
}

/// Returns the count a counted deed shows for this mark.
pub fn shown_count(current: Option<Mark>) -> u32 {
    match current {
        Some(Mark::Count(count)) => count,
        _ => 0,
    }
}

/// Accepts ASCII and Arabic Indic digits with optional outer whitespace.
/// The plus button saturates at the same u32 limit.
pub fn parse_count(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0_u32, |count, digit| {
        let digit = match digit {
            '0'..='9' => u32::from(digit) - u32::from('0'),
            '٠'..='٩' => u32::from(digit) - u32::from('٠'),
            _ => return None,
        };
        count.checked_mul(10)?.checked_add(digit)
    })
}

/// Whether the owner's last change could be made and saved.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SaveStatus {
    /// Everything is saved.
    Saved,
    /// The last save failed. The next change tries again.
    SaveFailed,
    /// Saved data could not be read, so nothing is written over it.
    LoadFailed,
    /// Today's date could not be read, so a change was not made.
    DateFailed,
}

/// One page under Settings, opened from a row of the Settings home.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SettingsPage {
    Notifications,
    Appearance,
    Location,
    Install,
    Account,
}

/// Screen selected in the navigation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    FirstRunSets,
    FirstRunOwnDeeds,
    FirstRunLocation,
    FirstRunWatcher,
    FirstRunSummary,
    SetPicker,
    /// Daily sheet.
    Sheet,
    /// Reports for finished days.
    Reports,
    /// Deed list.
    Deeds,
    /// Support: who follows me and whom I follow.
    Support,
    /// One cohort's dashboard and its students (decision 0053), opened from
    /// I follow on the Support tab.
    SupportDashboard,
    /// Device settings: the list of pages.
    Settings,
    /// One page of Settings.
    SettingsPage(SettingsPage),
    /// Streak and badges, opened from the chip on today's sheet (0068).
    Streak,
    /// New or existing deed editor.
    Editor(Option<DeedId>),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum LocationRequestState {
    #[default]
    Idle,
    Finding(u64, Option<PrayerMethod>),
    Failed(&'static str),
}

/// Keeps a late browser answer from replacing a place chosen by the owner.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LocationRequest {
    last_id: u64,
    state: LocationRequestState,
}

impl LocationRequest {
    pub fn start(&mut self) -> Option<u64> {
        if self.is_finding() {
            return None;
        }
        self.last_id = self.last_id.wrapping_add(1);
        self.state = LocationRequestState::Finding(self.last_id, None);
        Some(self.last_id)
    }

    pub fn is_finding(&self) -> bool {
        matches!(self.state, LocationRequestState::Finding(_, _))
    }

    pub fn is_current(&self, id: u64) -> bool {
        matches!(self.state, LocationRequestState::Finding(current, _) if current == id)
    }

    pub fn succeed(&mut self, id: u64) -> bool {
        if !self.is_current(id) {
            return false;
        }
        self.state = LocationRequestState::Idle;
        true
    }

    pub fn fail(&mut self, id: u64) -> bool {
        self.fail_with(id, "location-error")
    }

    pub fn fail_to_save(&mut self, id: u64) -> bool {
        self.fail_with(id, "location-save-error")
    }

    fn fail_with(&mut self, id: u64, key: &'static str) -> bool {
        if !self.is_current(id) {
            return false;
        }
        self.state = LocationRequestState::Failed(key);
        true
    }

    pub fn cancel(&mut self) {
        self.state = LocationRequestState::Idle;
    }

    pub fn save_error(&mut self) {
        self.state = LocationRequestState::Failed("location-save-error");
    }

    pub fn error_key(&self) -> Option<&'static str> {
        match self.state {
            LocationRequestState::Failed(key) => Some(key),
            _ => None,
        }
    }
}

/// Editable fields. A new deed starts daily, at any time, with no target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EditorDraft {
    pub name: String,
    /// Name shown when editing began, including its translation.
    pub original_name: Option<String>,
    pub category: CategoryKey,
    pub slot: SlotKey,
    pub schedule: Schedule,
    pub target_enabled: bool,
    pub target_amount: u32,
    pub target_unit: String,
    pub reminder: Option<ClockTime>,
}

impl Default for EditorDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            original_name: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
            schedule: Schedule::EveryDay,
            target_enabled: false,
            target_amount: 1,
            target_unit: "times".to_owned(),
            reminder: None,
        }
    }
}

impl EditorDraft {
    pub fn weekdays(&mut self) {
        self.schedule = Schedule::Weekdays(BTreeSet::new());
    }

    pub fn toggle_weekday(&mut self, weekday: Weekday) {
        if let Schedule::Weekdays(days) = &mut self.schedule
            && !days.insert(weekday)
        {
            days.remove(&weekday);
        }
    }

    fn rule(&self) -> Result<DeedRule, EditorError> {
        if matches!(&self.schedule, Schedule::Weekdays(days) if days.is_empty()) {
            return Err(EditorError::NoWeekday);
        }
        let target = self
            .target_enabled
            .then(|| Target::new(self.target_amount, &self.target_unit))
            .transpose()
            .map_err(|_| EditorError::InvalidTarget)?;
        Ok(DeedRule {
            schedule: self.schedule.clone(),
            target,
            category: self.category.clone(),
            slot: self.slot.clone(),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditorError {
    EmptyName,
    NameTooLong,
    NoWeekday,
    InvalidTarget,
    MissingDeed,
    LockedDeed,
    StarterAlreadyTracked,
    RuleChange,
    DeleteNotConfirmed,
}

impl std::fmt::Display for EditorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for EditorError {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoteError {
    Invalid(Error),
    TooLong,
    MissingNote,
    Unavailable,
    NotEligible,
}

impl From<Error> for NoteError {
    fn from(error: Error) -> Self {
        match error {
            Error::NoteTooLong => Self::TooLong,
            error => Self::Invalid(error),
        }
    }
}

impl std::fmt::Display for NoteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(error) => error.fmt(formatter),
            Self::TooLong => formatter.write_str("note text exceeds 8192 bytes"),
            Self::MissingNote => formatter.write_str("note no longer exists on this day"),
            Self::Unavailable => formatter.write_str("could not save the note"),
            Self::NotEligible => formatter.write_str("note can only add deeds marked Partial"),
        }
    }
}

impl std::error::Error for NoteError {}

pub(crate) fn new_note_id(records: &OwnerData) -> Result<NoteId, NoteError> {
    let mut bytes = [0; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| NoteError::Unavailable)?;
    let id = NoteId(u128::from_le_bytes(bytes));
    if id.0 <= u128::from(u64::MAX)
        || records.deed_notes.iter().any(|note| note.id() == id)
        || records.cleared_deed_notes.contains_key(&id)
    {
        return Err(NoteError::Unavailable);
    }
    Ok(id)
}

pub struct NoteSigns {
    pub present: bool,
    pub late: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NotePrompt {
    pub day: WerdyDay,
    pub deed: DeedId,
}

/// One pending change to a deed until storage accepts it.
#[derive(Clone, Debug, PartialEq)]
enum DeedChange {
    Upsert {
        deed: Box<Deed>,
        name: DeedName,
        created: bool,
    },
    FridaySelectionEdit {
        before: Box<Deed>,
        after: Box<Deed>,
    },
    Delete,
}

fn apply_friday_selection_edit(stored: &Deed, before: &Deed, after: &Deed) -> Option<Deed> {
    if stored == before {
        return Some(after.clone());
    }
    // Merge at both sets of rule dates so a later target edit cannot undo the cutover.
    let days: BTreeMap<_, _> = after
        .rule_versions()
        .map(|(day, _)| (day, false))
        .chain(stored.rule_versions().map(|(day, _)| (day, true)))
        .collect();
    let mut previous_rule = None;
    let mut revised =
        stored.with_rule_edits(days.into_iter().filter_map(|(day, saved_date)| {
            let mut rule = stored.rule_on(day)?.clone();
            let original = before.rule_on(day)?;
            let edited = after.rule_on(day)?;
            if original.schedule != edited.schedule {
                if rule.schedule == original.schedule {
                    rule.schedule = edited.schedule.clone();
                } else if original.schedule.without_weekday(Weekday::Friday).as_ref()
                    == Some(&edited.schedule)
                    && let Some(schedule) = rule.schedule.without_weekday(Weekday::Friday)
                {
                    rule.schedule = schedule;
                }
            }
            if rule.slot == original.slot {
                rule.slot.clone_from(&edited.slot);
            }
            // An unnecessary future version would block an owner edit today.
            if !saved_date && previous_rule.as_ref() == Some(&rule) {
                return None;
            }
            previous_rule = Some(rule.clone());
            Some((day, rule))
        }))?;
    if let Some(start) = before.archived_from()
        && stored.archived_from() == Some(start)
        && after.archived_from().is_none()
    {
        let end = after
            .past_archives()
            .last()
            .filter(|&&(archived, _)| archived == start)
            .map_or(start, |&(_, restored)| restored);
        revised.restore(end).ok()?;
    }
    Some(revised)
}

#[derive(Clone, Debug, Default, PartialEq)]
struct PendingSettings {
    language: Option<String>,
    digits: Option<Digits>,
    theme: Option<Theme>,
    palette: Option<Palette>,
    show_streak: Option<bool>,
    location: Option<Option<Location>>,
    prayer_method: Option<PrayerMethod>,
    offsets: BTreeMap<WerdyDay, HijriOffset>,
    slot_reminders: BTreeMap<SlotKey, Option<SlotReminder>>,
    deed_reminders: BTreeMap<DeedId, Option<ClockTime>>,
    streak_reminder: Option<bool>,
}

impl PendingSettings {
    fn apply_to(&self, settings: &mut Settings) {
        if let Some(language) = &self.language {
            settings.language.clone_from(language);
        }
        if let Some(digits) = self.digits {
            settings.digits = digits;
        }
        if let Some(theme) = self.theme {
            settings.theme = theme;
        }
        if let Some(palette) = self.palette {
            settings.palette = palette;
        }
        if let Some(shown) = self.show_streak {
            settings.show_streak = shown;
        }
        if let Some(location) = &self.location {
            settings.location.clone_from(location);
        }
        if let Some(method) = self.prayer_method {
            settings.prayer_method = method;
        }
        settings.calendar.merge_changes(&self.offsets);
        for (slot, reminder) in &self.slot_reminders {
            match reminder {
                Some(reminder) => {
                    settings
                        .reminders
                        .slots
                        .insert(slot.clone(), reminder.clone());
                }
                None => {
                    settings.reminders.slots.remove(slot);
                }
            }
        }
        for (id, reminder) in &self.deed_reminders {
            match reminder {
                Some(time) => {
                    settings.reminders.deeds.insert(*id, *time);
                }
                None => {
                    settings.reminders.deeds.remove(id);
                }
            }
        }
        if let Some(on) = self.streak_reminder {
            settings.reminders.streak = on;
        }
    }
}

/// How many days a grace day or fresh start stays news (0068).
const STREAK_MOMENT_DAYS: i64 = 7;

/// A line on Today about the newest turn the streak took (0068, #432).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreakMoment {
    /// The grace day on `day` kept the streak, now `current` days.
    Grace { day: WerdyDay, current: usize },
    /// The streak of `length` days ended on `day`; the best is `best`.
    FreshStart {
        day: WerdyDay,
        length: usize,
        best: usize,
    },
}

impl StreakMoment {
    /// The finished day the moment is about.
    pub fn day(self) -> WerdyDay {
        match self {
            Self::Grace { day, .. } | Self::FreshStart { day, .. } => day,
        }
    }
}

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
}

impl AppState {
    /// The account coordinator already preserved edits made during the request.
    /// Do not merge server revisions against phone times here.
    pub fn accept_sync(&mut self, records: OwnerData, held_deed_ids: &BTreeSet<DeedId>) {
        *self.data = records;
        self.held_deed_ids.clone_from(held_deed_ids);
        self.last_saved_data.clone_from(&self.data);
        self.saved_token = None;
        self.pending_settings = PendingSettings::default();
        self.sets_dirty = false;
        self.first_run_dirty = false;
        self.deed_changes.clear();
        self.renamed_deeds.clear();
        self.adopt_first_run_view();
        self.invalidate_kept_days();
        self.save_status = SaveStatus::Saved;
        crate::platform::reschedule_reminders(&self.data);
    }

    pub fn accept_successful_sync(
        &mut self,
        records: OwnerData,
        store: &dyn Store,
        held_deed_ids: &BTreeSet<DeedId>,
    ) {
        let had_history = has_history(&self.data);
        if self.owner_changed(store) {
            self.replace_owner(
                Some(records),
                store.owner_generation(),
                held_deed_ids.clone(),
            );
        } else {
            self.accept_sync(records, held_deed_ids);
        }
        if !self.checked_starter_rules_after_sync {
            self.checked_starter_rules_after_sync = true;
            self.move_level_deeds_to_groups(store, held_deed_ids);
        }
        self.apply_friday_jumuah(store, held_deed_ids);
        self.settle_arrived_and_save(had_history, store);
    }

    /// Loads saved data. Empty storage opens setup. Unreadable data is never overwritten.
    pub fn start(store: &dyn Store, today: WerdyDay, slot_order: Vec<SlotKey>) -> Self {
        let loaded = store.load();
        let mut state = Self::from_loaded(loaded, store.owner_generation(), today, slot_order);
        state.held_deed_ids = store.held_deed_ids();
        state
    }

    fn from_loaded(
        loaded: Result<Option<OwnerData>, werdy_store::StoreError>,
        records_generation: u64,
        today: WerdyDay,
        slot_order: Vec<SlotKey>,
    ) -> Self {
        let (mut data, save_status) = match loaded {
            Ok(Some(data)) => (data, SaveStatus::Saved),
            Ok(None) => (OwnerData::default(), SaveStatus::Saved),
            Err(error) => {
                crate::platform::log_error("load failed", &error);
                (OwnerData::default(), SaveStatus::LoadFailed)
            }
        };
        let last_saved_data = data.clone();
        let baseline_before_history = settled_before_history(&data);
        let migrated = crate::starter::migrate_legacy_prayers(&mut data);
        let screen = Self::first_run_view(&data);
        let mut state = Self {
            data: Versioned::new(data),
            today,
            viewing: today,
            pending_note_prompt: None,
            slot_order,
            save_status,
            screen,
            location_return: Screen::Deeds,
            streak_parent: Screen::Sheet,
            location_request: LocationRequest::default(),
            report_period: Period::Week,
            report_steps_back: 0,
            welcome_visible: false,
            whats_new: Vec::new(),
            unmarked_day: None,
            kept_days_cache: RefCell::new(None),
            streak_cache: RefCell::new(None),
            badges_cache: RefCell::new(None),
            quiet_badges: BTreeSet::new(),
            baseline_before_history,
            last_saved_data,
            saved_token: None,
            records_generation,
            pending_settings: PendingSettings::default(),
            sets_dirty: migrated,
            first_run_dirty: false,
            deed_changes: BTreeMap::new(),
            renamed_deeds: BTreeMap::new(),
            held_deed_ids: BTreeSet::new(),
            pending_friday_upgrade: false,
            checked_starter_rules_after_sync: false,
            derived: Derived::default(),
        };
        state.backfill_setup_deed_ids();
        state
    }

    /// The first run screen to resume. A step saved before #422, like
    /// "level" or "extras", opens the sets step again.
    fn first_run_view(data: &OwnerData) -> Screen {
        if data.first_run_complete {
            return Screen::Sheet;
        }
        match data.first_run.step.as_str() {
            "own_deeds" => Screen::FirstRunOwnDeeds,
            "location" => Screen::FirstRunLocation,
            "watcher" => Screen::FirstRunWatcher,
            "summary" => Screen::FirstRunSummary,
            _ => Screen::FirstRunSets,
        }
    }

    fn adopt_first_run_view(&mut self) {
        if self.data.first_run_complete {
            return;
        }
        self.backfill_setup_deed_ids();
        self.screen = Self::first_run_view(&self.data);
    }

    /// Returns the sheet for the day on screen.
    pub fn sheet(&self) -> DailySheet {
        let mut sheet = daily_sheet(
            &self.data.deeds,
            &self.data.marks,
            self.viewing,
            &self.slot_order,
            self.data.settings.calendar.clone(),
        );
        let prayers = crate::starter::fard_prayer_sources(&self.data);
        let on_time: Vec<_> = prayers.iter().filter_map(|source| source.on_time).collect();
        let congregation: Vec<_> = prayers
            .iter()
            .flat_map(|source| source.congregation.iter().copied())
            .collect();
        crate::sheet_view::prayers_first(&mut sheet, &on_time, &congregation);
        sheet
    }

    /// Returns the sheet in the sections the screen shows, and whether its
    /// Dhuhr section is the Jumuah section. On a Friday that section joins
    /// the Friday group and takes the Jumuah name. `sheet` keeps each deed in
    /// its own place.
    pub fn sheet_sections(&self) -> (DailySheet, bool) {
        let mut sheet = self.sheet();
        let deeds = crate::starter::friday_section_deeds(&self.data);
        let jumuah = crate::sheet_view::jumuah_section(&sheet, &deeds);
        crate::sheet_view::friday_as_one_section(&mut sheet, &deeds);
        (sheet, jumuah)
    }

    /// Returns the sheet as shown: only unmarked deeds while that filter is on.
    pub fn sheet_on_screen(&self) -> DailySheet {
        let (sheet, _) = self.sheet_sections();
        if self.showing_unmarked() {
            sheet.unmarked_only()
        } else {
            sheet
        }
    }

    /// Says whether the sheet shows only unmarked deeds. Only today can.
    pub fn showing_unmarked(&self) -> bool {
        self.is_today() && self.unmarked_day == Some(self.today)
    }

    /// Turns the unmarked filter on or off. Does nothing on a past day.
    pub fn toggle_unmarked(&mut self) {
        if !self.is_today() {
            return;
        }
        self.unmarked_day = if self.showing_unmarked() {
            None
        } else {
            Some(self.today)
        };
    }

    /// Returns the highest reached private milestone that is still new.
    /// The 0026 milestone notice as today's sheet shows it. The streak
    /// replaces it while the streak shows, and it comes back when the owner
    /// turns the streak off (decision 0068).
    pub fn sheet_milestone(&self) -> Option<usize> {
        if self.streak_shown() {
            None
        } else {
            self.milestone_notice()
        }
    }

    /// Whether the streak and badges show, for the owner and their watchers.
    pub fn streak_shown(&self) -> bool {
        self.data.settings.show_streak
    }

    /// The owner has the streak on and has not yet seen how it
    /// works.
    pub fn streak_intro_due(&self) -> bool {
        self.streak_shown() && !self.data.streak_intro_seen
    }

    /// Remembers that the owner has seen how the streak works.
    pub fn mark_streak_intro_seen(&mut self) {
        self.data.streak_intro_seen = true;
    }

    /// Turns the streak and badges on or off. The switch syncs, so it also
    /// reaches the owner's other phones and their watchers.
    pub fn set_show_streak(&mut self, shown: bool) {
        self.data.settings.show_streak = shown;
        self.pending_settings.show_streak = Some(shown);
        if !shown && self.screen == Screen::Streak {
            self.screen = self.streak_parent;
        }
    }

    pub fn milestone_notice(&self) -> Option<usize> {
        let data = crate::consistency_data::notices().ok()?;
        if data
            .milestones
            .iter()
            .all(|level| self.data.dismissed_milestones.contains(level))
        {
            return None;
        }
        let cached = *self.kept_days_cache.borrow();
        let kept = if let Some((day, kept)) = cached {
            if day == self.today {
                kept
            } else {
                self.count_kept_days()
            }
        } else {
            self.count_kept_days()
        };
        milestone_to_show(kept, &data.milestones, &self.data.dismissed_milestones)
    }

    fn count_kept_days(&self) -> usize {
        let kept = kept_days(&self.data.records(), self.today);
        self.kept_days_cache.replace(Some((self.today, kept)));
        kept
    }

    /// Puts in records that came from elsewhere, such as a watched sheet, and
    /// drops every count worked out from the old ones.
    pub fn replace_data(&mut self, data: OwnerData) {
        *self.data = data;
        self.invalidate_kept_days();
    }

    fn invalidate_kept_days(&self) {
        self.kept_days_cache.replace(None);
        self.streak_cache.replace(None);
        self.badges_cache.replace(None);
    }

    /// The owner's streak as of today, from the whole record (0068).
    pub fn streak(&self) -> werdy_core::Streak {
        let key = (self.data.revision(), self.today);
        self.derived.streak.get(key, || {
            let records = self.data.records();
            let fill = werdy_core::DayFill::on(&records, self.today);
            self.finished_streak().with_today(self.today, fill)
        })
    }

    /// The streak over the finished days, walked once per day and kept until
    /// a past day changes.
    fn finished_streak(&self) -> werdy_core::FinishedStreak {
        if let Some((day, finished)) = self.streak_cache.borrow().as_ref()
            && *day == self.today
        {
            return finished.clone();
        }
        let finished = werdy_core::FinishedStreak::through(&self.data.records(), self.today);
        self.streak_cache
            .replace(Some((self.today, finished.clone())));
        finished
    }

    /// Every badge in table order, as of today (0068).
    pub fn badges(&self) -> Rc<[werdy_core::Badge]> {
        let key = (self.data.revision(), self.today);
        self.derived.badges.get(key, || self.build_badges().into())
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

    fn build_badges(&self) -> Vec<werdy_core::Badge> {
        let records = self.data.records();
        let prayers = crate::starter::fard_prayer_sources(&self.data);
        let streak = self.finished_streak();
        let cached = self
            .badges_cache
            .borrow()
            .as_ref()
            .filter(|(day, _)| *day == self.today)
            .map(|(_, finished)| finished.clone());
        let finished = cached.unwrap_or_else(|| {
            let finished = werdy_core::FinishedBadges::through(&records, self.today, &prayers);
            self.badges_cache
                .replace(Some((self.today, finished.clone())));
            finished
        });
        finished.with_today(&streak, &records, self.today, &prayers)
    }

    /// The earned badge whose moment this device has not shown yet, if any.
    /// None while the streak is off, and before the badges first ran here.
    /// Only a badge earned today or yesterday (a day stays open until Fajr)
    /// gets a moment: an older one arrived with history, for example after
    /// signing in on a new device, and is not news.
    pub fn badge_moment(&self) -> Option<&'static werdy_core::BadgeKind> {
        if !self.streak_shown() {
            return None;
        }
        // Data that never settled its badges (another account signed in
        // during this session) counts nothing as shown. Only badges from
        // yesterday or today can show, so an old record still opens calmly.
        self.waiting_badges().into_iter().next()
    }

    /// Earned badges whose moment this device has not shown yet, in table
    /// order, leaving out those another tab earned.
    fn waiting_badges(&self) -> Vec<&'static werdy_core::BadgeKind> {
        let celebrated = self.data.celebrated_badges.as_ref();
        let yesterday = self.today.previous().unwrap_or(self.today);
        self.badges()
            .iter()
            .filter(|badge| badge.earned_on.is_some_and(|day| day >= yesterday))
            .filter(|badge| celebrated.is_none_or(|shown| !shown.contains(badge.kind.id)))
            .filter(|badge| !self.quiet_badges.contains(badge.kind.id))
            .map(|badge| badge.kind)
            .collect()
    }

    /// Reloads a save another tab made. A badge that save earned gets its
    /// moment in the tab that earned it, not here too: one moment per
    /// device (0068).
    pub fn reload_from_another_tab(&mut self, store: &dyn Store) {
        let waiting: BTreeSet<&str> = self.waiting_badges().iter().map(|kind| kind.id).collect();
        self.reload_from(store);
        let arrived: Vec<&'static str> = self
            .waiting_badges()
            .iter()
            .map(|kind| kind.id)
            .filter(|id| !waiting.contains(id))
            .collect();
        self.quiet_badges.extend(arrived);
    }

    /// The grace day or fresh start line on Today (0068). Like the milestone
    /// notice, it stays until dismissed, and once dismissed on this device
    /// it never comes back. The newest turn of the finished days wins. It
    /// waits while a badge moment is about to open, and a turn a week old
    /// or older arrived with history and is not news.
    pub fn streak_moment(&self) -> Option<StreakMoment> {
        let badge_waiting = self.data.first_run_complete && self.badge_moment().is_some();
        if !self.streak_shown() || badge_waiting {
            return None;
        }
        let finished = self.finished_streak();
        let event = finished.last_event()?;
        let day = event.day();
        if self.data.streak_moment_seen.is_some_and(|seen| day <= seen) {
            return None;
        }
        let age = self
            .today
            .days_since_unix_epoch()
            .saturating_sub(day.days_since_unix_epoch());
        if age >= STREAK_MOMENT_DAYS {
            return None;
        }
        // The same numbers as the streak card, today included.
        let streak = self.streak();
        match event {
            werdy_core::StreakEvent::Grace { day } => {
                (streak.current > 0).then_some(StreakMoment::Grace {
                    day,
                    current: streak.current,
                })
            }
            // Once a new streak is under way, today included, the fresh
            // start is old news.
            werdy_core::StreakEvent::Ended { day, length } => {
                (streak.current == 0).then_some(StreakMoment::FreshStart {
                    day,
                    length,
                    best: streak.best,
                })
            }
        }
    }

    /// Remembers on this device that the moment of `day` was seen, so it
    /// and every older one stay away for good.
    pub fn dismiss_streak_moment(&mut self, day: WerdyDay) {
        self.data.streak_moment_seen = self.data.streak_moment_seen.max(Some(day));
    }

    /// Remembers on this device that a badge's moment was shown.
    pub fn celebrate_badge(&mut self, id: &str) {
        self.data
            .celebrated_badges
            .get_or_insert_with(BTreeSet::new)
            .insert(id.to_owned());
    }

    /// The first time the badges run on this device, marks every badge
    /// already earned as shown, so a long record opens calmly (0068).
    pub fn settle_badges_on_open(&mut self, store: &dyn Store) {
        if self.data.celebrated_badges.is_some() {
            return;
        }
        self.data.celebrated_badges = Some(self.earned_badge_ids());
        self.baseline_before_history = !has_history(&self.data);
        self.save_to(store);
    }

    fn earned_badge_ids(&self) -> BTreeSet<String> {
        self.badges()
            .iter()
            .filter(|badge| badge.earned())
            .map(|badge| badge.kind.id.to_owned())
            .collect()
    }

    /// When the badges first settled on a device with no history, the
    /// first history that arrives from elsewhere, such as an account after
    /// sign in, counts as there at that settle: its badges open calmly.
    /// Badges earned after it arrives still get their moment (0068).
    /// `had_history` says whether this device had a history of its own
    /// before. Says whether the celebrated set changed.
    fn settle_history_that_arrived(&mut self, had_history: bool) -> bool {
        if !self.baseline_before_history {
            return false;
        }
        if had_history {
            // The owner began a history here first.
            self.baseline_before_history = false;
            return false;
        }
        if !has_history(&self.data) {
            return false;
        }
        self.baseline_before_history = false;
        let earned = self.earned_badge_ids();
        let celebrated = self
            .data
            .celebrated_badges
            .get_or_insert_with(BTreeSet::new);
        let before = celebrated.len();
        celebrated.extend(earned);
        celebrated.len() != before
    }

    /// Settles history that arrived from elsewhere and saves the result at
    /// once, so a tab closed before its next save cannot bring those
    /// moments back.
    fn settle_arrived_and_save(&mut self, had_history: bool, store: &dyn Store) {
        if self.settle_history_that_arrived(had_history) {
            self.save_to(store);
        }
    }

    pub fn dismiss_milestone(&mut self, level: usize) {
        self.data.dismissed_milestones.insert(level);
    }

    /// Selects update notes. First run records the build without showing a card.
    pub fn show_whats_new_on_open(&mut self, store: &dyn Store) {
        self.whats_new.clear();
        if !self.data.first_run_complete {
            self.dismiss_whats_new(store);
            return;
        }
        let Ok(releases) = crate::whats_new::load() else {
            return;
        };
        self.whats_new = crate::whats_new::notes_to_show(
            &releases,
            self.data.last_seen_version.as_deref(),
            crate::whats_new::CURRENT_VERSION,
            crate::whats_new::MAX_VERSIONS,
        );
        if self.whats_new.is_empty() {
            self.dismiss_whats_new(store);
        }
    }

    /// Records this build without lowering a version saved by a newer build.
    /// Saves only when the seen version moves, so a normal open writes nothing.
    pub fn dismiss_whats_new(&mut self, store: &dyn Store) {
        let before = self.data.last_seen_version.clone();
        self.acknowledge_whats_new();
        if self.data.last_seen_version != before {
            self.save_to(store);
        }
    }

    pub fn acknowledge_whats_new(&mut self) {
        self.whats_new.clear();
        self.data.last_seen_version = werdy_store::greater_app_version(
            self.data.last_seen_version.as_deref(),
            Some(crate::whats_new::CURRENT_VERSION),
        );
    }

    /// Records a welcome before the first sheet renders on this opening.
    pub fn show_welcome_on_open(&mut self, store: &dyn Store) {
        if !self.data.first_run_complete {
            return;
        }
        let Some(gap) = crate::consistency_data::notices()
            .ok()
            .map(|data| data.welcome_gap_days)
        else {
            return;
        };
        if self.data.last_welcome_day == Some(self.today)
            || !welcome_after_gap(&self.data.records(), self.today, gap)
        {
            return;
        }
        self.data.last_welcome_day = Some(self.today);
        self.save_to(store);
        self.welcome_visible = true;
    }

    /// Returns done, partial and open or missed counts for the day on screen.
    pub fn summary(&self) -> TodaySummary {
        if self.is_today() {
            return self.summary_today();
        }
        let key = (self.data.revision(), self.viewing);
        self.derived.summary_past.get(key, || {
            finished_day_summary(
                &self.data.deeds,
                &self.data.marks,
                self.viewing,
                &self.data.settings.calendar,
            )
        })
    }

    /// Today's live counts, even when the sheet is viewing a past day.
    pub fn summary_today(&self) -> TodaySummary {
        let key = (self.data.revision(), self.today);
        self.derived.summary_today.get(key, || {
            today_summary(
                &self.data.deeds,
                &self.data.marks,
                self.today,
                &self.data.settings.calendar,
            )
        })
    }

    /// Core score for the viewed finished day. Today has no score.
    pub fn viewing_score(&self) -> Result<Option<Score>, Error> {
        if self.is_today() {
            return Ok(None);
        }
        let key = (self.data.revision(), self.viewing, self.today);
        self.derived.viewing_score.get(key, || {
            score(&self.data.records(), &[self.viewing], self.today).map(Some)
        })
    }

    /// Note attached to the viewed day.
    pub fn viewing_note(&self) -> Option<&DayNote> {
        self.data.day_notes.get(&self.viewing)
    }

    pub fn deed_notes_on(&self, day: WerdyDay) -> impl Iterator<Item = &DeedNote> {
        self.data
            .deed_notes
            .iter()
            .filter(move |note| note.day() == day)
    }

    pub fn note_prompt(&self) -> Option<NotePrompt> {
        self.pending_note_prompt.filter(|prompt| {
            prompt.day == self.viewing
                && self.screen == Screen::Sheet
                && werdy_core::should_prompt_for_note(&self.data.records(), prompt.deed, prompt.day)
        })
    }

    /// The note on the day that already covers the deed, if any.
    pub fn note_covering(&self, day: WerdyDay, deed: DeedId) -> Option<NoteId> {
        self.deed_notes_on(day)
            .find(|note| note.covers(deed))
            .map(DeedNote::id)
    }

    /// Yellow deeds on the day that no note covers yet, for the hint in the
    /// day notes list.
    pub fn yellow_without_note(&self, day: WerdyDay) -> Vec<DeedId> {
        self.note_candidates(day)
            .into_iter()
            .filter(|deed| self.note_covering(day, *deed).is_none())
            .collect()
    }

    pub fn dismiss_note_prompt(&mut self) {
        self.pending_note_prompt = None;
    }

    pub fn add_prompted_deed(&mut self, prompt: NotePrompt, id: NoteId) -> Result<(), NoteError> {
        if self.note_prompt() != Some(prompt) {
            return Err(NoteError::NotEligible);
        }
        let note = self.deed_note_on(prompt.day, id)?;
        let credit = note.credit();
        let text = note.text().to_owned();
        let mut deeds = note.deeds().to_vec();
        deeds.push(prompt.deed);
        self.save_deed_note(prompt.day, Some(id), &text, credit, deeds)?;
        self.dismiss_note_prompt();
        Ok(())
    }

    pub fn note_candidates(&self, day: WerdyDay) -> Vec<DeedId> {
        werdy_core::yellow_deeds_on(&self.data.records(), day)
    }

    pub fn note_signs(&self, day: WerdyDay) -> NoteSigns {
        let records = self.data.records();
        NoteSigns {
            present: werdy_core::day_has_any_note(&records, day),
            late: werdy_core::day_has_late_note(&records, day),
        }
    }

    pub fn save_deed_note(
        &mut self,
        day: WerdyDay,
        id: Option<NoteId>,
        text: &str,
        credit: ExcuseCredit,
        mut deeds: Vec<DeedId>,
    ) -> Result<NoteId, NoteError> {
        if day > self.today {
            return Err(Error::InvalidDate.into());
        }
        let existing = id.map(|id| self.deed_note_on(day, id)).transpose()?;
        let eligible = self.note_candidates(day);
        deeds.sort_unstable();
        deeds.dedup();
        if deeds
            .iter()
            .any(|id| !eligible.contains(id) && !existing.is_some_and(|note| note.covers(*id)))
        {
            return Err(NoteError::NotEligible);
        }
        if let Some(note) = existing
            && note.text() == text
            && note.credit() == credit
            && note.deeds() == deeds
        {
            return Ok(note.id());
        }
        let id = id.map_or_else(|| new_note_id(&self.data), Ok)?;
        let note = DeedNote::new(id, day, text, credit, deeds, self.today)?;
        self.write_deed_note(day, id, Some(note))?;
        Ok(id)
    }

    pub fn delete_deed_note(&mut self, day: WerdyDay, id: NoteId) -> Result<(), NoteError> {
        self.deed_note_on(day, id)?;
        self.write_deed_note(day, id, None)
    }

    fn deed_note_on(&self, day: WerdyDay, id: NoteId) -> Result<&DeedNote, NoteError> {
        self.deed_notes_on(day)
            .find(|note| note.id() == id)
            .ok_or(NoteError::MissingNote)
    }

    fn write_deed_note(
        &mut self,
        day: WerdyDay,
        id: NoteId,
        note: Option<DeedNote>,
    ) -> Result<(), NoteError> {
        self.data
            .set_deed_note(id, note, crate::platform::change_time())
            .map_err(|_| NoteError::Unavailable)?;
        if day < self.today {
            self.invalidate_kept_days();
        }
        Ok(())
    }

    /// Saves a changed note with the current day as its entry day.
    pub fn save_day_note(
        &mut self,
        day: WerdyDay,
        text: &str,
        credit: ExcuseCredit,
    ) -> Result<(), NoteError> {
        if text.len() > werdy_sync::MAX_NOTE_BYTES {
            return Err(NoteError::TooLong);
        }
        if self
            .data
            .day_notes
            .get(&day)
            .is_some_and(|note| note.text() == text && note.credit() == credit)
        {
            return Ok(());
        }
        let note = DayNote::new(text, credit, self.today)?;
        self.data
            .set_day_note(day, Some(note), crate::platform::change_time());
        if day < self.today {
            self.invalidate_kept_days();
        }
        Ok(())
    }

    /// Deletes a note on its chosen day.
    pub fn delete_day_note(&mut self, day: WerdyDay) {
        self.data
            .set_day_note(day, None, crate::platform::change_time());
        if day < self.today {
            self.invalidate_kept_days();
        }
    }

    /// Builds the selected report from saved records before it is rendered.
    /// The latest week is the same report as the week beside the sheet, so
    /// both share one copy.
    pub fn report(&self) -> Result<Rc<Report>, Error> {
        let (period, steps_back) = (self.report_period, self.report_steps_back);
        if (period, steps_back) == (Period::Week, 0) {
            return self.recent_week();
        }
        let key = (self.data.revision(), self.today, period, steps_back);
        self.derived
            .report
            .get(key, || self.build_report(period, steps_back))
    }

    /// Latest finished week for the summary beside the daily sheet.
    pub fn recent_week(&self) -> Result<Rc<Report>, Error> {
        let key = (self.data.revision(), self.today);
        self.derived
            .recent_week
            .get(key, || self.build_report(Period::Week, 0))
    }

    fn build_report(&self, period: Period, steps_back: usize) -> Result<Rc<Report>, Error> {
        build_report(
            &self.data.records(),
            period,
            steps_back,
            self.today,
            ScoreBands::default(),
        )
        .map(Rc::new)
    }

    /// Overall score for the finished period immediately before the selected one.
    pub fn previous_report_score(&self) -> Result<Score, Error> {
        let (period, steps_back) = (self.report_period, self.report_steps_back);
        let key = (self.data.revision(), self.today, period, steps_back);
        self.derived.previous_score.get(key, || {
            let days = period.days(self.today, steps_back.saturating_add(1));
            score(&self.data.records(), &days, self.today)
        })
    }

    /// Opens one screen.
    pub fn show_screen(&mut self, screen: Screen) {
        if self.screen == Screen::FirstRunLocation && screen != Screen::FirstRunLocation {
            self.location_request.cancel();
        }
        if screen == Screen::FirstRunLocation
            && matches!(
                self.screen,
                Screen::Sheet | Screen::Settings | Screen::SettingsPage(_)
            )
        {
            self.location_return = self.screen;
        } else if screen == Screen::FirstRunLocation {
            self.location_return = Screen::Deeds;
        }
        if screen == Screen::Streak && matches!(self.screen, Screen::Sheet | Screen::Reports) {
            self.streak_parent = self.screen;
        }
        // A history entry can point at the Streak page after the switch went off.
        let screen = if screen == Screen::Streak && !self.streak_shown() {
            self.streak_parent
        } else {
            screen
        };
        if self.screen != screen {
            // The prompt belongs to the mark just made on the sheet (#258).
            self.pending_note_prompt = None;
        }
        self.screen = screen;
        if !self.data.first_run_complete {
            let step = match screen {
                Screen::FirstRunSets => "sets",
                Screen::FirstRunOwnDeeds => "own_deeds",
                Screen::FirstRunLocation => "location",
                Screen::FirstRunWatcher => "watcher",
                Screen::FirstRunSummary => "summary",
                _ => return,
            };
            if self.data.first_run.step != step {
                self.data.first_run.step = step.to_owned();
                self.first_run_dirty = true;
            }
        }
    }

    pub fn choose_first_run_location(&mut self, choice: werdy_store::LocationChoice) {
        self.clear_location();
        self.data.first_run.location_choice = choice;
        self.first_run_dirty = true;
    }

    pub fn set_location(&mut self, location: Location) -> Result<(), EditorError> {
        let method = crate::location::method_for_country(location.country.as_deref().unwrap_or(""))
            .map_err(|_| EditorError::RuleChange)?;
        if !self.data.first_run_complete && location.city_key.is_some() {
            self.data.first_run.location_choice = werdy_store::LocationChoice::Manual;
            self.first_run_dirty = true;
        }
        self.data.settings.prayer_method = method;
        self.pending_settings.prayer_method = Some(method);
        self.pending_settings.location = Some(Some(location.clone()));
        self.data.settings.location = Some(location);
        Ok(())
    }

    pub fn accept_location(&mut self, id: u64, location: Location) -> Result<bool, EditorError> {
        let LocationRequestState::Finding(current, method) = self.location_request.state else {
            return Ok(false);
        };
        if current != id {
            return Ok(false);
        }
        self.set_location(location)?;
        self.location_request.succeed(id);
        if let Some(method) = method {
            self.set_prayer_method(method);
        }
        Ok(true)
    }

    pub fn set_prayer_method(&mut self, method: PrayerMethod) {
        if let LocationRequestState::Finding(_, chosen) = &mut self.location_request.state {
            *chosen = Some(method);
        }
        self.data.settings.prayer_method = method;
        self.pending_settings.prayer_method = Some(method);
    }

    pub fn clear_location(&mut self) {
        self.location_request.cancel();
        self.data.settings.location = None;
        self.pending_settings.location = Some(None);
    }

    pub fn finish_first_run(&mut self, screen: Screen) {
        if !self.data.first_run_complete {
            // A late sign up may still mark the week before today (#170).
            self.redate_setup_deeds(werdy_core::first_markable_day(self.today), self.today);
        }
        self.data.first_run_complete = true;
        self.data.first_run = Default::default();
        self.first_run_dirty = true;
        self.screen = screen;
    }

    /// Adds or removes one ready set on the first run sets step.
    /// Academy level sets are not offered there (#422). A level that an
    /// older first run already added can still be removed.
    pub fn toggle_first_run_set(&mut self, key: &str) -> Result<(), EditorError> {
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        let Some(set) = catalog.set(key) else {
            return Err(EditorError::RuleChange);
        };
        if self.screen != Screen::FirstRunSets
            || (set.level.is_some() && !self.data.chosen_sets.contains(key))
        {
            return Err(EditorError::RuleChange);
        }
        self.toggle_set(key)
    }

    /// Leaves the sets step for own deeds.
    pub fn continue_first_run_sets(&mut self) {
        self.show_screen(Screen::FirstRunOwnDeeds);
    }

    pub fn watch_only_first_run(&mut self) -> Result<(), EditorError> {
        let previous = self.clone();
        let result = (|| {
            for key in self.data.chosen_sets.clone() {
                self.toggle_set(&key)?;
            }
            for id in self.data.first_run.own_deed_ids.clone() {
                if self.data.cohort_locked_deeds.contains(&id)
                    || self.data.marks.keys().any(|(deed_id, _)| *deed_id == id)
                {
                    continue;
                }
                self.delete_deed_confirmed(id, true)?;
                self.data.first_run.own_deed_ids.remove(&id);
                self.data.first_run.setup_deed_ids.remove(&id);
            }
            self.finish_first_run(Screen::Settings);
            Ok(())
        })();
        if result.is_err() {
            *self = previous;
        }
        result
    }

    pub fn add_first_run_deed(
        &mut self,
        name: &str,
        slot: &str,
    ) -> Result<Option<DeedId>, EditorError> {
        if self.screen != Screen::FirstRunOwnDeeds || self.data.first_run_complete {
            return Err(EditorError::RuleChange);
        }
        if name.trim().is_empty() {
            return Ok(None);
        }
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        if !catalog.slots.iter().any(|key| key == slot) {
            return Err(EditorError::RuleChange);
        }
        let id = self.save_deed(
            None,
            &EditorDraft {
                name: name.to_owned(),
                slot: SlotKey::new(slot),
                ..EditorDraft::default()
            },
        )?;
        self.data.first_run.own_deed_ids.insert(id);
        self.data.first_run.setup_deed_ids.insert(id);
        self.first_run_dirty = true;
        Ok(Some(id))
    }

    pub fn remove_first_run_deed(&mut self, id: DeedId) -> Result<(), EditorError> {
        if self.screen != Screen::FirstRunOwnDeeds
            || !self.data.first_run.own_deed_ids.contains(&id)
            || self.data.marks.keys().any(|(deed_id, _)| *deed_id == id)
        {
            return Err(EditorError::RuleChange);
        }
        self.delete_deed_confirmed(id, true)?;
        self.data.first_run.own_deed_ids.remove(&id);
        self.data.first_run.setup_deed_ids.remove(&id);
        self.first_run_dirty = true;
        Ok(())
    }

    pub fn back_first_run_own_deeds(&mut self) {
        self.show_screen(Screen::FirstRunSets);
    }

    pub fn continue_first_run_own_deeds(&mut self) {
        self.show_screen(Screen::FirstRunLocation);
    }

    /// Next on the own deeds step. A name still in the box when Next is
    /// pressed is added first, so a deed typed without pressing Add is not
    /// lost. If it cannot be added, the step stays open with the error.
    pub fn finish_first_run_own_deeds(
        &mut self,
        typed_name: &str,
        slot: &str,
    ) -> Result<(), EditorError> {
        self.add_first_run_deed(typed_name, slot)?;
        self.continue_first_run_own_deeds();
        Ok(())
    }
    pub fn back_first_run_location(&mut self) {
        self.show_screen(Screen::FirstRunOwnDeeds);
    }
    pub fn continue_first_run_location(&mut self, watcher_step: bool) {
        self.show_screen(if watcher_step {
            Screen::FirstRunWatcher
        } else {
            Screen::FirstRunSummary
        });
    }
    pub fn skip_first_run_location(&mut self, watcher_step: bool) {
        self.choose_first_run_location(werdy_store::LocationChoice::Undecided);
        self.continue_first_run_location(watcher_step);
    }
    pub fn back_first_run_watcher(&mut self) {
        self.show_screen(Screen::FirstRunLocation);
    }
    pub fn continue_first_run_watcher(&mut self) {
        self.show_screen(Screen::FirstRunSummary);
    }
    pub fn back_first_run_summary(&mut self, watcher_step: bool) {
        self.show_screen(if watcher_step {
            Screen::FirstRunWatcher
        } else {
            Screen::FirstRunLocation
        });
    }

    pub fn first_run_summary_rows(&self) -> Result<Vec<(String, usize)>, EditorError> {
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        let live_ids: BTreeSet<_> = self
            .data
            .deeds
            .iter()
            .filter(|deed| !deed.is_archived_on(self.today))
            .filter(|deed| !self.data.deleted_deeds.contains(&deed.id))
            .map(|deed| deed.id)
            .collect();
        let mut counted = BTreeSet::new();
        let mut rows = Vec::new();
        for set in &catalog.sets {
            if self.data.chosen_sets.contains(&set.key) {
                let count = self.count_first_run_set(set, &live_ids, &mut counted);
                rows.push((set.key.clone(), count));
            }
        }
        let own = live_ids.difference(&counted).count();
        if own > 0 {
            rows.push(("first-run-own-row".to_owned(), own));
        }
        Ok(rows)
    }

    fn count_first_run_set(
        &self,
        set: &werdy_data::StarterSet,
        live_ids: &BTreeSet<DeedId>,
        counted: &mut BTreeSet<DeedId>,
    ) -> usize {
        self.data
            .starter_keys
            .iter()
            .filter(|(id, key)| {
                live_ids.contains(id) && set.deeds.contains(key) && counted.insert(**id)
            })
            .count()
    }

    pub fn toggle_set(&mut self, key: &str) -> Result<(), EditorError> {
        let previous = self.clone();
        let result = self.toggle_set_inner(key);
        if result.is_err() {
            *self = previous;
        }
        result
    }

    fn toggle_set_inner(&mut self, key: &str) -> Result<(), EditorError> {
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        if catalog.set(key).is_none() {
            return Err(EditorError::RuleChange);
        }
        let mut selected = self.data.chosen_sets.clone();
        if !selected.insert(key.to_owned()) {
            selected.remove(key);
        }
        let wanted = crate::starter::selected_deeds(catalog, &selected);
        // Deselecting a deed can delete the starter key that identifies a held copy.
        let held_keys = self
            .held_deed_ids
            .iter()
            .filter_map(|id| self.data.starter_keys.get(id).cloned())
            .collect();
        self.remove_unselected_deeds(&wanted)?;
        let mut ordinary_keys = wanted.clone();
        for entry in &catalog.friday.adds {
            ordinary_keys.remove(&entry.deed);
        }
        let restored = self.restore_selected_deeds(&ordinary_keys)?;
        let mut added = Vec::new();
        for key in crate::starter::missing_deeds(catalog, &self.data, &selected) {
            if ordinary_keys.contains(&key) {
                let id =
                    crate::starter::add_starter_deed(&mut self.data, catalog, &key, self.today)
                        .ok_or(EditorError::RuleChange)?;
                added.push(id);
            }
        }
        let activated = restored.into_iter().chain(added.iter().copied()).collect();
        let changes = crate::starter::apply_selected_friday_jumuah(
            &mut self.data,
            catalog,
            self.today,
            crate::starter::FridaySelection {
                wanted: &wanted,
                activated: &activated,
                held_keys: &held_keys,
            },
        )
        .ok_or(EditorError::RuleChange)?;
        for id in changes.edited {
            self.record_friday_selection_edit(id);
        }
        for id in added.into_iter().chain(changes.created) {
            self.record_new_starter(id)?;
        }
        self.data.chosen_sets = selected;
        self.sets_dirty = true;
        Ok(())
    }

    fn record_new_starter(&mut self, id: DeedId) -> Result<(), EditorError> {
        let deed = self
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .ok_or(EditorError::MissingDeed)?;
        let name = self.data.names.get(&id).ok_or(EditorError::MissingDeed)?;
        let change = DeedChange::Upsert {
            deed: Box::new(deed.clone()),
            name: name.clone(),
            created: true,
        };
        if !self.data.first_run_complete {
            self.data.first_run.setup_deed_ids.insert(id);
            self.first_run_dirty = true;
        }
        self.deed_changes.insert(id, change);
        Ok(())
    }

    fn restore_selected_deeds(
        &mut self,
        wanted: &BTreeSet<String>,
    ) -> Result<Vec<DeedId>, EditorError> {
        let restore: Vec<_> = self
            .data
            .starter_keys
            .iter()
            .filter(|(_, key)| wanted.contains(*key))
            .filter(|(id, _)| !self.data.cohort_locked_deeds.contains(id))
            .filter_map(|(id, _)| {
                self.data
                    .deeds
                    .iter()
                    .find(|deed| deed.id == *id && deed.is_archived_on(self.today))
                    .map(|_| *id)
            })
            .collect();
        let mut restored = Vec::new();
        for id in restore {
            if !self.starter_restore_conflicts(id) {
                self.restore_deed(id)?;
                restored.push(id);
            }
        }
        Ok(restored)
    }

    fn remove_unselected_deeds(&mut self, wanted: &BTreeSet<String>) -> Result<(), EditorError> {
        let remove: Vec<_> = self
            .data
            .starter_keys
            .iter()
            .filter(|(_, key)| !wanted.contains(*key))
            .filter(|(id, _)| !self.data.cohort_locked_deeds.contains(id))
            .filter(|(id, _)| !self.is_support_deed(**id))
            .filter_map(|(id, _)| {
                self.data
                    .deeds
                    .iter()
                    .find(|deed| deed.id == *id && !deed.is_archived_on(self.today))
                    .map(|_| *id)
            })
            .collect();
        for id in remove {
            let has_past_due = self
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .is_some_and(|deed| {
                    let mut day = deed.created_on();
                    while day < self.today {
                        if deed.is_due_on(day, &self.data.settings.calendar, &self.data.marks) {
                            return true;
                        }
                        let Ok(next) = day.next() else { break };
                        day = next;
                    }
                    false
                });
            // An unmarked setup deed has no real history yet: finishing first
            // run redates it, so removing it during setup deletes it (#422).
            let setup_only =
                !self.data.first_run_complete && self.data.first_run.setup_deed_ids.contains(&id);
            if (has_past_due && !setup_only)
                || self.data.marks.keys().any(|(deed_id, _)| *deed_id == id)
            {
                self.archive_deed(id)?;
            } else {
                self.delete_deed_confirmed(id, true)?;
                self.data.starter_keys.remove(&id);
                self.data.first_run.setup_deed_ids.remove(&id);
            }
        }
        Ok(())
    }

    /// Selects a period and returns to its latest window.
    pub fn select_report_period(&mut self, period: Period) {
        self.report_period = period;
        self.report_steps_back = 0;
    }

    /// Moves one whole period into the past.
    pub fn show_previous_period(&mut self) {
        self.report_steps_back = self.report_steps_back.saturating_add(1);
    }

    /// Moves one whole period toward yesterday, stopping at the latest window.
    pub fn show_next_period(&mut self) {
        self.report_steps_back = self.report_steps_back.saturating_sub(1);
    }

    /// Says whether the day on screen is today.
    pub fn is_today(&self) -> bool {
        self.viewing == self.today
    }

    /// Returns the stored name of a deed.
    pub fn deed_name(&self, deed_id: DeedId) -> Option<&DeedName> {
        self.data.names.get(&deed_id)
    }

    pub fn draft_for(&self, id: DeedId) -> Option<EditorDraft> {
        let deed = self.data.deeds.iter().find(|deed| deed.id == id)?;
        let rule = deed.rule_on(self.today)?;
        let name = match self.data.names.get(&id)? {
            DeedName::Text(text) | DeedName::Key(text) => text.clone(),
        };
        Some(EditorDraft {
            name,
            original_name: None,
            reminder: self.data.settings.reminders.deeds.get(&id).copied(),
            category: rule.category.clone(),
            slot: rule.slot.clone(),
            schedule: rule.schedule.clone(),
            target_enabled: rule.target.is_some(),
            target_amount: rule.target.as_ref().map_or(1, Target::amount),
            target_unit: rule
                .target
                .as_ref()
                .map_or_else(|| "times".to_owned(), |target| target.unit().to_owned()),
        })
    }

    fn check_deed_editable(&self, id: DeedId) -> Result<(), EditorError> {
        if self.data.cohort_locked_deeds.contains(&id) {
            return Err(EditorError::LockedDeed);
        }
        Ok(())
    }

    pub fn save_deed(
        &mut self,
        id: Option<DeedId>,
        draft: &EditorDraft,
    ) -> Result<DeedId, EditorError> {
        if let Some(id) = id {
            self.check_deed_editable(id)?;
        }
        let name = draft.name.trim();
        if name.is_empty() {
            return Err(EditorError::EmptyName);
        }
        if name.len() > werdy_sync::MAX_NAME_BYTES {
            return Err(EditorError::NameTooLong);
        }
        let rule = draft.rule()?;
        let created = id.is_none();
        let mut rule_changed = false;
        let id = if let Some(id) = id {
            let deed = self
                .data
                .deeds
                .iter_mut()
                .find(|deed| deed.id == id)
                .ok_or(EditorError::MissingDeed)?;
            let old_rule = deed.rule_on(self.today);
            if old_rule != Some(&rule) {
                let old_target = old_rule.and_then(|rule| rule.target.clone());
                let new_target = rule.target.clone();
                deed.change_rule(self.today, rule)
                    .map_err(|_| EditorError::RuleChange)?;
                rule_changed = true;
                if old_target.is_some() != new_target.is_some()
                    && let Some(entry) = self.data.marks.get(&(id, self.today)).copied()
                {
                    let mark = convert_mark_for_target(
                        entry.mark,
                        old_target.as_ref(),
                        new_target.as_ref(),
                    );
                    self.data.set_mark(
                        id,
                        self.today,
                        Some(MarkEntry::new(mark, self.today)),
                        crate::platform::change_time(),
                    );
                }
            }
            id
        } else {
            let id = self.data.next_deed_id();
            if id.0 <= self.data.last_deed_id
                || self.data.deleted_deeds.contains(&id)
                || self.data.deeds.iter().any(|deed| deed.id == id)
            {
                return Err(EditorError::RuleChange);
            }
            self.data.last_deed_id = id.0;
            self.data.deeds.push(Deed::new(id, self.today, rule));
            id
        };
        let name = match self.data.names.get(&id) {
            Some(DeedName::Key(key))
                if draft.original_name.as_deref() == Some(name) || key == name =>
            {
                DeedName::Key(key.clone())
            }
            _ => DeedName::Text(name.to_owned()),
        };
        let created = created
            || matches!(
                self.deed_changes.get(&id),
                Some(DeedChange::Upsert { created: true, .. })
            );
        if self.data.names.get(&id) != Some(&name) {
            self.data.names.insert(id, name.clone());
            if !created {
                self.renamed_deeds.insert(id, name.clone());
            }
        }
        if self.data.settings.reminders.deeds.get(&id).copied() != draft.reminder {
            self.set_deed_reminder(id, draft.reminder);
        }
        if (created || rule_changed)
            && let Some(deed) = self.data.deeds.iter().find(|deed| deed.id == id)
        {
            self.deed_changes.insert(
                id,
                DeedChange::Upsert {
                    deed: Box::new(deed.clone()),
                    name,
                    created,
                },
            );
        }
        Ok(id)
    }

    pub fn archive_deed(&mut self, id: DeedId) -> Result<(), EditorError> {
        self.check_deed_editable(id)?;
        let deed = self
            .data
            .deeds
            .iter_mut()
            .find(|deed| deed.id == id)
            .ok_or(EditorError::MissingDeed)?;
        deed.archive(self.today)
            .map_err(|_| EditorError::RuleChange)?;
        self.record_upsert(id);
        Ok(())
    }

    pub fn restore_deed(&mut self, id: DeedId) -> Result<(), EditorError> {
        self.check_deed_editable(id)?;
        if self.starter_restore_conflicts(id) {
            return Err(EditorError::StarterAlreadyTracked);
        }
        let deed = self
            .data
            .deeds
            .iter_mut()
            .find(|deed| deed.id == id)
            .ok_or(EditorError::MissingDeed)?;
        deed.restore(self.today)
            .map_err(|_| EditorError::RuleChange)?;
        self.record_upsert(id);
        Ok(())
    }

    fn is_support_deed(&self, id: DeedId) -> bool {
        self.data
            .deed_keys
            .get(&id)
            .is_some_and(|key| key.install.starts_with(werdy_store::WATCHER_INSTALL_PREFIX))
    }

    /// A restored starter would count beside another active copy of the same
    /// starter until the next sync. The server gives personal copies the
    /// shared days, but a local edit to a Support header would be sent as
    /// the owner's intent, so both directions are refused on the device.
    /// A copy that starts on a later day, or whose past archive ends on a
    /// later day, counts too, since the day can change before the next sync.
    fn starter_restore_conflicts(&self, id: DeedId) -> bool {
        let Some(key) = self.data.starter_keys.get(&id) else {
            return false;
        };
        self.data.deeds.iter().any(|deed| {
            deed.id != id
                && self.data.starter_keys.get(&deed.id) == Some(key)
                && deed.is_active_on_or_after(self.today)
        })
    }

    pub fn delete_deed_confirmed(
        &mut self,
        id: DeedId,
        confirmed: bool,
    ) -> Result<(), EditorError> {
        if !confirmed {
            return Err(EditorError::DeleteNotConfirmed);
        }
        self.check_deed_editable(id)?;
        if !self.data.deeds.iter().any(|deed| deed.id == id) {
            return Err(EditorError::MissingDeed);
        }
        let unsaved = matches!(
            self.deed_changes.get(&id),
            Some(DeedChange::Upsert { created: true, .. })
        );
        let data = &mut *self.data;
        delete_deed(&mut data.deeds, &mut data.marks, id);
        self.set_deed_reminder(id, None);
        self.invalidate_kept_days();
        self.data.names.remove(&id);
        self.renamed_deeds.remove(&id);
        self.data.starter_keys.remove(&id);
        self.data.friday_upgrade_handled.remove(&id);
        self.data
            .mark_revisions
            .retain(|(deed_id, _), _| *deed_id != id);
        self.data
            .cleared_marks
            .retain(|(deed_id, _), _| *deed_id != id);
        if unsaved {
            self.deed_changes.remove(&id);
        } else {
            self.data.deleted_deeds.insert(id);
            self.deed_changes.insert(id, DeedChange::Delete);
        }
        Ok(())
    }

    /// Returns the mark for a deed on the day on screen.
    pub fn mark(&self, deed_id: DeedId) -> Option<Mark> {
        self.data
            .marks
            .get(&(deed_id, self.viewing))
            .map(|entry| entry.mark)
    }

    /// Moves to the day before. Stays put at the day count limit.
    pub fn show_previous_day(&mut self) {
        if let Ok(day) = self.viewing.previous() {
            self.viewing = day;
            self.pending_note_prompt = None;
        }
    }

    /// Moves to the next day, but never past today.
    pub fn show_next_day(&mut self) {
        if let Ok(day) = self.viewing.next()
            && day <= self.today
        {
            self.viewing = day;
            self.pending_note_prompt = None;
        }
    }

    /// Moves to a specific day on the sheet, clamped so viewing never passes
    /// today. Dismisses any pending note prompt when the day changes.
    pub fn select_day(&mut self, day: WerdyDay) {
        let clamped = day.min(self.today);
        if self.viewing != clamped {
            self.viewing = clamped;
            self.dismiss_note_prompt();
        }
    }

    /// Jumps back to today.
    pub fn show_today(&mut self) {
        self.select_day(self.today);
    }

    /// Reads a fresh day without moving a past day the owner chose.
    pub fn update_today(&mut self, today: WerdyDay) {
        let rule_day = self.today.max(today);
        let moved = today != self.today;
        self.viewing = viewing_after_today_change(self.today, today, self.viewing);
        self.today = today;
        if moved {
            self.unmarked_day = None;
            self.invalidate_kept_days();
        }
        if moved && !self.data.first_run_complete {
            self.redate_setup_deeds(today, rule_day);
        }
    }

    /// Moves level deeds that still sit in any time into their groups, once
    /// (decision 0045), and saves them as deed edits so sync sends them.
    pub fn move_level_deeds_to_groups(
        &mut self,
        store: &dyn Store,
        held_deed_ids: &BTreeSet<DeedId>,
    ) {
        if self.save_status == SaveStatus::LoadFailed {
            return;
        }
        let Ok(catalog) = crate::editor_data::catalog() else {
            return;
        };
        let moved = crate::starter::move_level_deeds_to_groups(
            &mut self.data,
            catalog,
            self.today,
            held_deed_ids,
        );
        if moved.is_empty() {
            return;
        }
        for id in moved {
            self.record_upsert(id);
        }
        self.save_to(store);
    }

    /// Saves Friday rule edits and new Jumuah deeds for sync (decision 0059).
    pub fn apply_friday_jumuah(&mut self, store: &dyn Store, held_deed_ids: &BTreeSet<DeedId>) {
        if self.save_status == SaveStatus::LoadFailed {
            return;
        }
        self.pending_friday_upgrade = true;
        self.save_to_with_friday_holds(store, held_deed_ids);
    }

    /// `apply_friday_jumuah` for the first state at start. A sheet that was
    /// upgraded before, which is every open after the first, needs no second
    /// load, merge and compare of the whole history (#444): the rules run on
    /// this state's own copy, and only a change goes on to the full save.
    pub fn apply_friday_jumuah_on_open(
        &mut self,
        store: &dyn Store,
        held_deed_ids: &BTreeSet<DeedId>,
    ) {
        if self.save_status == SaveStatus::LoadFailed {
            return;
        }
        if self.has_unsaved_changes() || self.friday_rules_change_records(store, held_deed_ids) {
            self.apply_friday_jumuah(store, held_deed_ids);
            return;
        }
        // What the full save does after it finds nothing to write.
        let had_history = has_history(&self.data);
        self.settle_history_that_arrived(had_history);
        self.adopt_first_run_view();
    }

    /// Runs the Friday rules on this state's records, which match the saved
    /// records, and says whether they changed anything. A change is undone,
    /// so the full save can apply it on top of what is saved.
    fn friday_rules_change_records(
        &mut self,
        store: &dyn Store,
        held_deed_ids: &BTreeSet<DeedId>,
    ) -> bool {
        let Ok(catalog) = crate::editor_data::catalog() else {
            return true;
        };
        let mut held = store.held_deed_ids();
        held.extend(held_deed_ids);
        let changes =
            crate::starter::apply_friday_jumuah(&mut self.data, catalog, self.today, &held);
        crate::starter::copy_hidden_friday_marks(
            &mut self.data,
            catalog,
            &held,
            crate::platform::change_time(),
        );
        let changed = !changes.edited.is_empty()
            || !changes.created.is_empty()
            || self.data != self.last_saved_data;
        if changed {
            (*self.data).clone_from(&self.last_saved_data);
        }
        changed
    }

    fn backfill_setup_deed_ids(&mut self) {
        if self.data.first_run_complete
            || !self.data.first_run.setup_deed_ids.is_empty()
            || self.data.first_run.own_deed_ids.is_empty()
        {
            return;
        }
        // Older saves tracked own deeds but had no separate setup ids.
        let data = &mut *self.data;
        data.first_run.setup_deed_ids = data.first_run.own_deed_ids.clone();
        if let Ok(catalog) = crate::editor_data::catalog() {
            let selected = crate::starter::selected_deeds(catalog, &data.chosen_sets);
            data.first_run.setup_deed_ids.extend(
                data.starter_keys
                    .iter()
                    .filter(|(_, key)| selected.contains(*key))
                    .map(|(id, _)| *id),
            );
        }
        self.first_run_dirty = true;
    }

    /// Restarts unmarked setup deeds on `first_day`, keeping rules queued after `rule_day`.
    fn redate_setup_deeds(&mut self, first_day: WerdyDay, rule_day: WerdyDay) {
        self.backfill_setup_deed_ids();
        let ids: BTreeSet<_> = self
            .data
            .deeds
            .iter()
            .filter(|deed| self.data.first_run.setup_deed_ids.contains(&deed.id))
            .filter(|deed| deed.archived_from().is_none())
            .filter(|deed| !self.data.marks.keys().any(|(id, _)| *id == deed.id))
            .map(|deed| deed.id)
            .collect();
        // A source with recorded history keeps its original switch day.
        let fixed_replacements: BTreeSet<_> = crate::editor_data::catalog()
            .into_iter()
            .flat_map(|catalog| &catalog.friday.adds)
            .filter(|entry| {
                self.data
                    .starter_keys
                    .iter()
                    .any(|(source, key)| !ids.contains(source) && entry.for_deeds.contains(key))
            })
            .map(|entry| &entry.deed)
            .collect();
        for &id in &ids {
            let keep_start = self
                .data
                .starter_keys
                .get(&id)
                .is_some_and(|key| fixed_replacements.contains(key));
            if let Some(deed) = self.data.deeds.iter_mut().find(|deed| deed.id == id)
                && let Some(rule) = deed.rule_on(rule_day).cloned()
            {
                let start = if keep_start {
                    first_day.max(deed.created_on())
                } else {
                    first_day
                };
                let mut restarted = Deed::new(id, start, rule);
                // An upgrade on Friday can already have Saturday's rule queued.
                if deed
                    .rule_versions()
                    .filter(|(day, _)| *day > rule_day)
                    .all(|(day, rule)| restarted.change_rule(day, rule.clone()).is_ok())
                {
                    *deed = restarted;
                    self.record_upsert(id);
                }
            }
        }
    }

    /// Applies a change only after today's date is read, so marks use that day.
    pub fn change_on_day(
        &mut self,
        today: Result<WerdyDay, werdy_core::Error>,
        change: impl FnOnce(&mut Self),
    ) -> bool {
        match today {
            Ok(today) => {
                self.update_today(today);
                change(self);
                true
            }
            Err(_) => {
                self.save_status = SaveStatus::DateFailed;
                false
            }
        }
    }

    /// Applies a mark button tap on the day on screen.
    pub fn tap(&mut self, deed_id: DeedId, tap: Tap) {
        if tap == Tap::Partial && self.is_binary_congregation(deed_id) {
            return;
        }
        let mark = tapped(self.mark(deed_id), tap);
        self.set_mark(deed_id, mark);
    }

    /// Whether the catalog limits this deed to done and missed congregation marks.
    pub fn is_binary_congregation(&self, id: DeedId) -> bool {
        self.data.starter_keys.get(&id).is_some_and(|key| {
            crate::editor_data::catalog()
                .is_ok_and(|catalog| crate::starter::is_binary_congregation(catalog, key))
        })
    }

    /// Applies a done or missed tap on a deed with a target, on the day on screen.
    pub fn tap_counted(&mut self, deed_id: DeedId, tap: Tap, target: u32) {
        let mark = tapped_counted(self.mark(deed_id), tap, target);
        self.set_mark(deed_id, mark);
    }

    /// Applies a done or missed tap made while the deed's count field is open.
    /// A mark that stays the same is not written again, so a past day's on
    /// time entry keeps its entry day (ADR 0021).
    pub fn set_counted(&mut self, deed_id: DeedId, tap: Tap, target: u32) {
        let current = self.mark(deed_id);
        let mark = set_counted(current, tap, target);
        if mark != current {
            self.set_mark(deed_id, mark);
        }
    }

    /// Invalid text leaves the old mark intact. Zero records an explicit miss.
    pub fn type_count(&mut self, deed_id: DeedId, text: &str) -> bool {
        let Some(count) = parse_count(text) else {
            return false;
        };
        self.set_mark(deed_id, Some(Mark::Count(count)));
        true
    }

    /// Switches the interface language and keeps it in settings.
    pub fn set_language(&mut self, code: &str) {
        if matches!(code, "ar" | "en") {
            code.clone_into(&mut self.data.settings.language);
            self.pending_settings.language = Some(code.to_owned());
        }
    }

    pub fn set_digits(&mut self, digits: Digits) {
        self.data.settings.digits = digits;
        self.pending_settings.digits = Some(digits);
    }

    pub fn set_palette(&mut self, palette: Palette) {
        self.data.settings.palette = palette;
        self.pending_settings.palette = Some(palette);
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.data.settings.theme = theme;
        self.pending_settings.theme = Some(theme);
    }

    #[cfg(any(test, target_os = "android", target_arch = "wasm32"))]
    pub fn set_slot_reminder(&mut self, slot: SlotKey, reminder: Option<SlotReminder>) {
        match &reminder {
            Some(reminder) => {
                self.data
                    .settings
                    .reminders
                    .slots
                    .insert(slot.clone(), reminder.clone());
            }
            None => {
                self.data.settings.reminders.slots.remove(&slot);
            }
        }
        self.pending_settings.slot_reminders.insert(slot, reminder);
    }

    /// Turns the after Isha "keep your streak" reminder on or off (#431).
    #[cfg(any(test, target_os = "android", target_arch = "wasm32"))]
    pub fn set_streak_reminder(&mut self, on: bool) {
        self.data.settings.reminders.streak = on;
        self.pending_settings.streak_reminder = Some(on);
    }

    /// Whether a prayer reminder the owner turned on waits for a saved
    /// location. The streak reminder (#431) waits for the Isha reminder
    /// first, so it never asks for a location on its own: it is on by
    /// default, and the button would show for everyone.
    #[cfg(any(test, target_os = "android"))]
    pub fn reminders_need_location(&self) -> bool {
        let settings = &self.data.settings;
        settings.location.is_none()
            && settings
                .reminders
                .slots
                .values()
                .any(|rule| matches!(rule, SlotReminder::Prayer { .. }))
    }

    /// What the streak reminder waits for, if anything (#431). The switch
    /// row is hidden while the streak is off, so that check stays out.
    #[cfg(any(test, target_os = "android", target_arch = "wasm32"))]
    pub fn streak_reminder_wait(&self) -> Option<werdy_reminders::StreakReminderWait> {
        werdy_reminders::streak_reminder_wait(&self.data.settings)
    }

    fn set_deed_reminder(&mut self, id: DeedId, reminder: Option<ClockTime>) {
        match reminder {
            Some(time) => {
                self.data.settings.reminders.deeds.insert(id, time);
            }
            None => {
                self.data.settings.reminders.deeds.remove(&id);
            }
        }
        self.pending_settings.deed_reminders.insert(id, reminder);
    }

    pub fn set_hijri_offset(&mut self, offset: HijriOffset) -> Result<(), Error> {
        self.data
            .settings
            .calendar
            .change_offset(self.today, offset)?;
        self.pending_settings.offsets.insert(self.today, offset);
        // The Hijri date decides the Ramadan badge, so its cache is stale.
        self.invalidate_kept_days();
        Ok(())
    }

    fn set_mark(&mut self, deed_id: DeedId, mark: Option<Mark>) {
        let day = self.viewing;
        let before = werdy_core::should_prompt_for_note(&self.data.records(), deed_id, day);
        // The entry day is today, so core can flag a late mark (ADR 0021).
        self.data.set_mark(
            deed_id,
            self.viewing,
            mark.map(|mark| MarkEntry::new(mark, self.today)),
            crate::platform::change_time(),
        );
        self.pending_note_prompt = (!before
            && werdy_core::should_prompt_for_note(&self.data.records(), deed_id, day))
        .then_some(NotePrompt { day, deed: deed_id });
        if self.viewing < self.today {
            self.invalidate_kept_days();
        }
    }

    fn record_upsert(&mut self, id: DeedId) {
        let created = matches!(
            self.deed_changes.get(&id),
            Some(DeedChange::Upsert { created: true, .. })
        );
        if let Some(deed) = self.data.deeds.iter().find(|deed| deed.id == id)
            && let Some(name) = self.data.names.get(&id)
        {
            self.deed_changes.insert(
                id,
                DeedChange::Upsert {
                    deed: Box::new(deed.clone()),
                    name: name.clone(),
                    created,
                },
            );
        }
    }

    fn record_friday_selection_edit(&mut self, id: DeedId) {
        if matches!(self.deed_changes.get(&id), Some(DeedChange::Upsert { .. })) {
            self.record_upsert(id);
        } else if let Some(after) = self.data.deeds.iter().find(|deed| deed.id == id) {
            if let Some(DeedChange::FridaySelectionEdit { after: pending, .. }) =
                self.deed_changes.get_mut(&id)
            {
                (**pending).clone_from(after);
            } else if let Some(before) =
                self.last_saved_data.deeds.iter().find(|deed| deed.id == id)
            {
                self.deed_changes.insert(
                    id,
                    DeedChange::FridaySelectionEdit {
                        before: Box::new(before.clone()),
                        after: Box::new(after.clone()),
                    },
                );
            }
        }
    }

    fn rebase_new_deeds(&mut self, stored: &OwnerData) -> bool {
        let collisions: Vec<_> = self
            .deed_changes
            .iter()
            .filter_map(|(id, change)| {
                (matches!(change, DeedChange::Upsert { created: true, .. })
                    && (stored.deeds.iter().any(|deed| deed.id == *id)
                        || stored.deleted_deeds.contains(id)
                        || stored.deed_keys.contains_key(id)))
                .then_some(*id)
            })
            .collect();
        for old_id in collisions {
            let new_id = DeedId(self.data.next_deed_id().0.max(stored.next_deed_id().0));
            if new_id == old_id || new_id.0 <= self.data.last_deed_id.max(stored.last_deed_id) {
                return false;
            }
            self.move_deed_id(old_id, new_id);
        }
        if self.sets_dirty {
            self.keep_saved_friday_replacements(stored);
        }
        true
    }

    fn keep_saved_friday_replacements(&mut self, stored: &OwnerData) {
        let Ok(catalog) = crate::editor_data::catalog() else {
            return;
        };
        for replacement in &catalog.friday.adds {
            let Some(&created_id) = self.deed_changes.iter().find_map(|(id, change)| {
                (matches!(change, DeedChange::Upsert { created: true, .. })
                    && self.data.starter_keys.get(id) == Some(&replacement.deed))
                .then_some(id)
            }) else {
                continue;
            };
            let Some(kept) = stored.deeds.iter().find(|deed| {
                stored.starter_keys.get(&deed.id) == Some(&replacement.deed)
                    && !stored.deleted_deeds.contains(&deed.id)
                    && !self.data.deleted_deeds.contains(&deed.id)
                    && deed.is_active_on_or_after(self.today)
            }) else {
                continue;
            };
            self.keep_saved_friday_source_rules(stored, &replacement.for_deeds);
            self.reuse_saved_friday_deed(created_id, kept, stored);
        }
    }

    fn keep_saved_friday_source_rules(&mut self, stored: &OwnerData, source_keys: &[String]) {
        // A saved cutover already chose a start day for this pair.
        let data = &mut *self.data;
        for deed in &mut data.deeds {
            if matches!(
                self.deed_changes.get(&deed.id),
                Some(DeedChange::FridaySelectionEdit { .. })
            ) && data
                .starter_keys
                .get(&deed.id)
                .is_some_and(|key| source_keys.contains(key))
                && let Some(saved) = stored.deeds.iter().find(|saved| saved.id == deed.id)
                && stored.friday_upgrade_handled.contains(&deed.id)
                && !self
                    .last_saved_data
                    .friday_upgrade_handled
                    .contains(&deed.id)
            {
                *deed = saved.clone();
                self.deed_changes.remove(&deed.id);
            }
        }
    }

    fn reuse_saved_friday_deed(&mut self, created_id: DeedId, kept: &Deed, stored: &OwnerData) {
        // Move local marks and notes to the existing deed, then keep its saved edits.
        self.move_deed_id(created_id, kept.id);
        self.deed_changes.remove(&kept.id);
        if let Some(deed) = self.data.deeds.iter_mut().find(|deed| deed.id == kept.id) {
            *deed = kept.clone();
        }
        self.data.names.remove(&kept.id);
        if let Some(name) = stored.names.get(&kept.id) {
            self.data.names.insert(kept.id, name.clone());
        }
        self.data.deed_keys.remove(&kept.id);
        if let Some(key) = stored.deed_keys.get(&kept.id) {
            self.data.deed_keys.insert(kept.id, key.clone());
        }
        self.set_deed_reminder(
            kept.id,
            stored.settings.reminders.deeds.get(&kept.id).copied(),
        );
        self.pending_settings.deed_reminders.remove(&kept.id);
    }

    fn move_deed_id(&mut self, old_id: DeedId, new_id: DeedId) {
        let own_moved = self.data.first_run.own_deed_ids.remove(&old_id);
        let setup_moved = self.data.first_run.setup_deed_ids.remove(&old_id);
        if own_moved {
            self.data.first_run.own_deed_ids.insert(new_id);
        }
        if setup_moved {
            self.data.first_run.setup_deed_ids.insert(new_id);
        }
        if own_moved || setup_moved {
            self.first_run_dirty = true;
        }
        if let Some(key) = self.data.deed_keys.remove(&old_id) {
            self.data.deed_keys.insert(new_id, key);
        }
        self.invalidate_kept_days();
        self.data.last_deed_id = self.data.last_deed_id.max(new_id.0);
        let reminder = self.data.settings.reminders.deeds.remove(&old_id);
        self.pending_settings.deed_reminders.remove(&old_id);
        self.set_deed_reminder(new_id, reminder);
        if let Some(deed) = self.data.deeds.iter_mut().find(|deed| deed.id == old_id) {
            deed.id = new_id;
        }
        if let Some(name) = self.data.names.remove(&old_id) {
            self.data.names.insert(new_id, name);
        }
        if let Some(key) = self.data.starter_keys.remove(&old_id) {
            self.data.starter_keys.insert(new_id, key);
        }
        if self.data.level_group_move_handled.remove(&old_id) {
            self.data.level_group_move_handled.insert(new_id);
        }
        if self.data.friday_upgrade_handled.remove(&old_id) {
            self.data.friday_upgrade_handled.insert(new_id);
        }
        self.move_mark_ids(old_id, new_id);
        for note in &mut self.data.deed_notes {
            note.move_deed_id(old_id, new_id);
        }
        self.data.resolve_note_deeds();
        if let Some(DeedChange::Upsert { mut deed, name, .. }) = self.deed_changes.remove(&old_id) {
            deed.id = new_id;
            self.deed_changes.insert(
                new_id,
                DeedChange::Upsert {
                    deed,
                    name,
                    created: true,
                },
            );
        }
    }

    fn move_mark_ids(&mut self, old_id: DeedId, new_id: DeedId) {
        let days: Vec<_> = self
            .data
            .marks
            .keys()
            .filter_map(|(id, day)| (*id == old_id).then_some(*day))
            .collect();
        for day in days {
            if let Some(entry) = self.data.marks.remove(&(old_id, day)) {
                self.data.marks.insert((new_id, day), entry);
            }
            if let Some(revision) = self.data.mark_revisions.remove(&(old_id, day)) {
                self.data.mark_revisions.insert((new_id, day), revision);
            }
        }
        let cleared: Vec<_> = self
            .data
            .cleared_marks
            .keys()
            .filter_map(|(id, day)| (*id == old_id).then_some(*day))
            .collect();
        for day in cleared {
            if let Some(revision) = self.data.cleared_marks.remove(&(old_id, day)) {
                self.data.cleared_marks.insert((new_id, day), revision);
            }
        }
    }

    fn apply_deed_changes(&self, merged: &mut OwnerData) -> Result<(), werdy_store::StoreError> {
        for (id, change) in &self.deed_changes {
            match change {
                DeedChange::Upsert { deed, name, .. } if !merged.deleted_deeds.contains(id) => {
                    if let Some(existing) =
                        merged.deeds.iter_mut().find(|existing| existing.id == *id)
                    {
                        *existing = *deed.clone();
                    } else {
                        merged.deeds.push(*deed.clone());
                        merged.names.insert(*id, name.clone());
                    }
                    if let Some(key) = self.data.starter_keys.get(id) {
                        merged.starter_keys.insert(*id, key.clone());
                    }
                }
                DeedChange::FridaySelectionEdit { before, after } => {
                    if let Some(existing) =
                        merged.deeds.iter_mut().find(|existing| existing.id == *id)
                    {
                        *existing = apply_friday_selection_edit(existing, before, after).ok_or(
                            werdy_store::StoreError::Corrupt(
                                werdy_store::Corruption::FridayDeedRules,
                            ),
                        )?;
                    }
                }
                DeedChange::Delete => {
                    merged.deleted_deeds.insert(*id);
                    delete_deed(&mut merged.deeds, &mut merged.marks, *id);
                    merged.names.remove(id);
                    merged.starter_keys.remove(id);
                    merged
                        .mark_revisions
                        .retain(|(deed_id, _), _| deed_id != id);
                    merged.cleared_marks.retain(|(deed_id, _), _| deed_id != id);
                }
                _ => {}
            }
        }
        for (id, key) in &self.data.starter_keys {
            merged
                .starter_keys
                .entry(*id)
                .or_insert_with(|| key.clone());
        }
        merged.last_deed_id = merged.last_deed_id.max(self.data.last_deed_id);
        let live_ids: BTreeSet<_> = merged.deeds.iter().map(|deed| deed.id).collect();
        for (id, name) in &self.renamed_deeds {
            if live_ids.contains(id) {
                merged.names.insert(*id, name.clone());
            }
        }
        merged.starter_keys.retain(|id, _| live_ids.contains(id));
        merged.merge_deed_keys(&self.data)
    }

    // Shared storage may contain another tab's edits that this screen has not seen.
    pub(crate) fn has_unsaved_changes(&self) -> bool {
        self.save_status == SaveStatus::SaveFailed
            || self.data != self.last_saved_data
            || self.pending_settings != PendingSettings::default()
            || self.first_run_dirty
            || self.sets_dirty
            || !self.deed_changes.is_empty()
            || !self.renamed_deeds.is_empty()
            || self.pending_friday_upgrade
    }

    /// The records with only the marks and notes this screen changed since
    /// its last save. The history is compared in order, not copied (#447).
    fn local_records_for_merge(&mut self) -> OwnerData {
        // One mutable borrow of the versioned data (#461); the history goes
        // back before this returns, and the save replaces the data anyway.
        let data = &mut *self.data;
        // Lift the history out so the copy holds only the small parts.
        let history = (
            std::mem::take(&mut data.marks),
            std::mem::take(&mut data.mark_revisions),
            std::mem::take(&mut data.cleared_marks),
            std::mem::take(&mut data.day_notes),
            std::mem::take(&mut data.note_revisions),
            std::mem::take(&mut data.cleared_notes),
            std::mem::take(&mut data.deed_notes),
            std::mem::take(&mut data.deed_note_revisions),
            std::mem::take(&mut data.cleared_deed_notes),
        );
        let mut local = data.clone();
        (
            data.marks,
            data.mark_revisions,
            data.cleared_marks,
            data.day_notes,
            data.note_revisions,
            data.cleared_notes,
            data.deed_notes,
            data.deed_note_revisions,
            data.cleared_deed_notes,
        ) = history;
        let (data, saved) = (&self.data, &self.last_saved_data);
        let mut marks = BTreeSet::new();
        changed_keys(&data.marks, &saved.marks, &mut marks);
        changed_keys(&data.mark_revisions, &saved.mark_revisions, &mut marks);
        changed_keys(&data.cleared_marks, &saved.cleared_marks, &mut marks);
        local.marks = entries(&data.marks, &marks);
        local.mark_revisions = entries(&data.mark_revisions, &marks);
        local.cleared_marks = entries(&data.cleared_marks, &marks);
        let mut days = BTreeSet::new();
        changed_keys(&data.day_notes, &saved.day_notes, &mut days);
        changed_keys(&data.note_revisions, &saved.note_revisions, &mut days);
        changed_keys(&data.cleared_notes, &saved.cleared_notes, &mut days);
        local.day_notes = entries(&data.day_notes, &days);
        local.note_revisions = entries(&data.note_revisions, &days);
        local.cleared_notes = entries(&data.cleared_notes, &days);
        let mut notes = BTreeSet::new();
        changed_keys(
            &data.deed_note_revisions,
            &saved.deed_note_revisions,
            &mut notes,
        );
        changed_keys(
            &data.cleared_deed_notes,
            &saved.cleared_deed_notes,
            &mut notes,
        );
        local.deed_notes = data
            .deed_notes
            .iter()
            .filter(|note| notes.contains(&note.id()))
            .cloned()
            .collect();
        local.deed_note_revisions = entries(&data.deed_note_revisions, &notes);
        local.cleared_deed_notes = entries(&data.cleared_deed_notes, &notes);
        local
    }

    pub(crate) fn owner_changed(&self, store: &dyn Store) -> bool {
        self.records_generation != store.owner_generation()
    }

    fn replace_owner(
        &mut self,
        stored: Option<OwnerData>,
        generation: u64,
        held_deed_ids: BTreeSet<DeedId>,
    ) {
        // Keep the request counter so a reply from the former account cannot
        // complete a fresh location request with the same number.
        let screen = self.screen;
        let mut location_request = self.location_request;
        location_request.cancel();
        let baseline_before_history = self.baseline_before_history;
        *self = Self::from_loaded(
            Ok(stored),
            generation,
            self.today,
            std::mem::take(&mut self.slot_order),
        );
        self.held_deed_ids = held_deed_ids;
        self.location_request = location_request;
        self.baseline_before_history |= baseline_before_history;
        if self.data.first_run_complete
            && matches!(
                screen,
                Screen::Sheet
                    | Screen::Reports
                    | Screen::Deeds
                    | Screen::Support
                    | Screen::Settings
                    | Screen::SettingsPage(_)
            )
        {
            self.screen = screen;
        }
    }

    /// Loads the store, unless it still holds exactly what this screen saved
    /// last. Then that copy stands in for the load, so one tap does not parse
    /// the whole history again (#447). The token is read first, so a sign in
    /// or sign out in another copy still shows as an owner change.
    fn load_unless_saved(
        &self,
        store: &dyn Store,
    ) -> Result<Option<OwnerData>, werdy_store::StoreError> {
        let token = store.records_token();
        if token.is_some() && token == self.saved_token && !self.owner_changed(store) {
            return Ok(Some(self.last_saved_data.clone()));
        }
        store.load()
    }

    /// Saves the data, unless saved data could not be read at start.
    pub fn save_to(&mut self, store: &dyn Store) {
        self.save_to_with_friday_holds(store, &BTreeSet::new());
    }

    fn save_to_with_friday_holds(&mut self, store: &dyn Store, held_deed_ids: &BTreeSet<DeedId>) {
        if self.save_status == SaveStatus::LoadFailed {
            return;
        }
        let mut settled = false;
        self.save_status = match self.load_unless_saved(store) {
            Ok(stored) => {
                if self.owner_changed(store) {
                    let had_history = has_history(&self.data);
                    self.replace_owner(stored, store.owner_generation(), store.held_deed_ids());
                    self.settle_arrived_and_save(had_history, store);
                    return;
                }
                if stored
                    .as_ref()
                    .is_some_and(|data| self.adopt_demo_reset(data))
                {
                    return;
                }
                if let Some(ref data) = stored
                    && !self.rebase_new_deeds(data)
                {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                }
                let local = stored.as_ref().map(|_| self.local_records_for_merge());
                // The Friday check below compares with the stored copy, so
                // only then is it kept; otherwise the merge takes it.
                let (merged, stored) = match (stored, local) {
                    (Some(data), Some(local)) if !self.pending_friday_upgrade => {
                        (merge_records_into(data, &local), None)
                    }
                    (Some(data), Some(local)) => (merge_records(&data, &local), Some(data)),
                    (stored, _) => (Ok(OwnerData::clone(&self.data)), stored),
                };
                let Ok(mut merged) = merged else {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                };
                self.pending_settings.apply_to(&mut merged.settings);
                merged.first_run_complete |= self.data.first_run_complete;
                if self.first_run_dirty {
                    merged.first_run = self.data.first_run.clone();
                }
                if self.sets_dirty {
                    merged.chosen_sets = self.data.chosen_sets.clone();
                }
                if self.apply_deed_changes(&mut merged).is_err() {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                }
                let live_ids: BTreeSet<_> = merged.deeds.iter().map(|deed| deed.id).collect();
                merged.marks.retain(|(id, _), _| live_ids.contains(id));
                merged
                    .mark_revisions
                    .retain(|(id, _), _| live_ids.contains(id));
                merged
                    .cleared_marks
                    .retain(|(id, _), _| live_ids.contains(id));
                // Another tab may already have upgraded this sheet and edited its replacement.
                let already_saved = if self.pending_friday_upgrade {
                    let Ok(catalog) = crate::editor_data::catalog() else {
                        self.save_status = SaveStatus::SaveFailed;
                        return;
                    };
                    let mut held = store.held_deed_ids();
                    held.extend(held_deed_ids);
                    let changes = crate::starter::apply_friday_jumuah(
                        &mut merged,
                        catalog,
                        self.today,
                        &held,
                    );
                    crate::starter::copy_hidden_friday_marks(
                        &mut merged,
                        catalog,
                        &held,
                        crate::platform::change_time(),
                    );
                    changes.edited.is_empty()
                        && changes.created.is_empty()
                        && &merged == stored.as_ref().unwrap_or(&self.last_saved_data)
                } else {
                    false
                };
                let history_changed = merged.marks != self.data.marks
                    || merged.day_notes != self.data.day_notes
                    || merged.deed_notes != self.data.deed_notes
                    || merged.deeds != self.data.deeds
                    || merged.settings.calendar != self.data.settings.calendar
                    || merged.starter_keys != self.data.starter_keys;
                let saved = if already_saved {
                    Ok(())
                } else {
                    store.save_for_owner(&merged, self.records_generation)
                };
                match saved {
                    Ok(()) => {
                        self.pending_friday_upgrade = false;
                        let adopt_first_run = !self.first_run_dirty;
                        if history_changed {
                            self.invalidate_kept_days();
                        }
                        let had_history = has_history(&self.data);
                        *self.data = merged;
                        self.last_saved_data.clone_from(&self.data);
                        self.saved_token = if already_saved {
                            None
                        } else {
                            store.saved_token()
                        };
                        settled = self.settle_history_that_arrived(had_history);
                        self.pending_settings = PendingSettings::default();
                        self.sets_dirty = false;
                        self.first_run_dirty = false;
                        self.deed_changes.clear();
                        self.renamed_deeds.clear();
                        if adopt_first_run {
                            self.adopt_first_run_view();
                        }
                        crate::platform::reschedule_reminders(&self.data);
                        SaveStatus::Saved
                    }
                    Err(error) => {
                        crate::platform::log_error("save failed", &error);
                        SaveStatus::SaveFailed
                    }
                }
            }
            Err(error) => {
                crate::platform::log_error("save failed to read the stored records", &error);
                SaveStatus::SaveFailed
            }
        };
        if settled {
            self.save_to(store);
        }
    }

    /// Reloads another tab's save and keeps local changes that are newer.
    pub fn reload_from(&mut self, store: &dyn Store) {
        if self.save_status == SaveStatus::LoadFailed {
            return;
        }
        match store.load() {
            Ok(stored) if self.owner_changed(store) => {
                let had_history = has_history(&self.data);
                self.replace_owner(stored, store.owner_generation(), store.held_deed_ids());
                self.settle_arrived_and_save(had_history, store);
            }
            Ok(Some(stored)) => {
                let had_history = has_history(&self.data);
                self.held_deed_ids = store.held_deed_ids();
                if !self.data.first_run_complete
                    && (stored.first_run_complete
                        || stored.first_run.step != self.data.first_run.step
                        || stored.first_run.location_choice != self.data.first_run.location_choice
                        || stored.settings.location != self.data.settings.location)
                {
                    self.location_request.cancel();
                }
                if self.adopt_demo_reset(&stored) {
                    return;
                }
                if !self.rebase_new_deeds(&stored) {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                }
                let local = self.local_records_for_merge();
                let Ok(mut merged) = merge_records(&stored, &local) else {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                };
                self.pending_settings.apply_to(&mut merged.settings);
                merged.first_run_complete |= self.data.first_run_complete;
                if self.first_run_dirty {
                    merged.first_run = self.data.first_run.clone();
                }
                if self.sets_dirty {
                    merged.chosen_sets = self.data.chosen_sets.clone();
                }
                if self.apply_deed_changes(&mut merged).is_err() {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                }
                self.saved_token = None;
                if merged == stored && !self.pending_friday_upgrade {
                    *self.data = stored;
                    self.last_saved_data.clone_from(&self.data);
                    self.invalidate_kept_days();
                    let settled = self.settle_history_that_arrived(had_history);
                    self.save_status = SaveStatus::Saved;
                    self.deed_changes.clear();
                    self.renamed_deeds.clear();
                    self.pending_settings = PendingSettings::default();
                    self.sets_dirty = false;
                    self.first_run_dirty = false;
                    self.adopt_first_run_view();
                    if settled {
                        self.save_to(store);
                    }
                } else {
                    *self.data = merged;
                    self.last_saved_data = stored;
                    self.invalidate_kept_days();
                    self.settle_history_that_arrived(had_history);
                    self.save_to(store);
                }
            }
            Ok(None) => {}
            Err(error) => {
                crate::platform::log_error("reload failed", &error);
                self.save_status = SaveStatus::LoadFailed;
            }
        }
    }

    fn adopt_demo_reset(&mut self, stored: &OwnerData) -> bool {
        if stored.demo_generation.is_none() || stored.demo_generation == self.data.demo_generation {
            return false;
        }
        *self.data = stored.clone();
        self.last_saved_data.clone_from(stored);
        self.saved_token = None;
        self.viewing = self.today;
        self.screen = Screen::Sheet;
        self.report_steps_back = 0;
        self.welcome_visible = false;
        self.whats_new.clear();
        self.pending_friday_upgrade = false;
        self.pending_settings = PendingSettings::default();
        self.sets_dirty = false;
        self.first_run_dirty = false;
        self.deed_changes.clear();
        self.renamed_deeds.clear();
        self.invalidate_kept_days();
        self.save_status = SaveStatus::Saved;
        true
    }
}

/// Whether the data holds any history: a mark or a note, which a note with
/// credit makes a record of its own.
fn has_history(data: &OwnerData) -> bool {
    !(data.marks.is_empty() && data.day_notes.is_empty() && data.deed_notes.is_empty())
}

/// Adds each key whose value differs between the two maps, or that only one
/// of them holds. Both maps are walked once, in key order.
fn changed_keys<K: Ord + Copy, V: PartialEq>(
    now: &BTreeMap<K, V>,
    saved: &BTreeMap<K, V>,
    changed: &mut BTreeSet<K>,
) {
    let mut now = now.iter().peekable();
    let mut saved = saved.iter().peekable();
    loop {
        match (now.peek(), saved.peek()) {
            (None, None) => return,
            (Some((key, _)), None) => {
                changed.insert(**key);
                now.next();
            }
            (None, Some((key, _))) => {
                changed.insert(**key);
                saved.next();
            }
            (Some((now_key, now_value)), Some((saved_key, saved_value))) => {
                match now_key.cmp(saved_key) {
                    std::cmp::Ordering::Less => {
                        changed.insert(**now_key);
                        now.next();
                    }
                    std::cmp::Ordering::Greater => {
                        changed.insert(**saved_key);
                        saved.next();
                    }
                    std::cmp::Ordering::Equal => {
                        if now_value != saved_value {
                            changed.insert(**now_key);
                        }
                        now.next();
                        saved.next();
                    }
                }
            }
        }
    }
}

/// The entries of `map` under the given keys.
fn entries<K: Ord + Copy, V: Clone>(map: &BTreeMap<K, V>, keys: &BTreeSet<K>) -> BTreeMap<K, V> {
    keys.iter()
        .filter_map(|key| map.get(key).map(|value| (*key, value.clone())))
        .collect()
}

/// The badges settled on this device before it had any history, so the
/// first history to arrive opens calmly (0068).
fn settled_before_history(data: &OwnerData) -> bool {
    data.celebrated_badges
        .as_ref()
        .is_some_and(BTreeSet::is_empty)
        && !has_history(data)
}

#[cfg(test)]
mod friday_tests;

#[cfg(test)]
mod derived_tests;

#[cfg(test)]
mod tap_save_tests;

#[cfg(test)]
mod save_log_tests;

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeSet;
    use werdy_core::{
        CategoryKey, DayNote, Deed, DeedId, DeedRule, Error, ExcuseCredit, HijriOffset, Mark,
        Period, Schedule, SlotKey, Target, WerdyDay,
    };
    use werdy_store::{
        Digits, Location, MemoryStore, OwnerData, PrayerMethod, Store, StoreError, Theme,
    };

    use super::{
        AppState, EditorDraft, EditorError, LocationRequest, SaveStatus, Screen, SettingsPage, Tap,
        is_on, is_on_counted, set_counted, tapped, tapped_counted,
    };
    use crate::starter::{five_prayers, slot_order};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn place_request_finds_then_accepts_location() -> TestResult {
        let mut request = LocationRequest::default();
        let id = request.start().ok_or("location request did not start")?;
        assert!(request.is_finding());
        assert!(request.start().is_none());
        assert!(request.succeed(id));
        assert!(!request.is_finding());
        assert_eq!(request.error_key(), None);
        Ok(())
    }

    #[test]
    fn place_request_error_shows_alert_and_retry_clears_it() -> TestResult {
        let mut request = LocationRequest::default();
        let id = request.start().ok_or("location request did not start")?;
        assert!(request.fail(id));
        assert!(!request.is_finding());
        assert_eq!(request.error_key(), Some("location-error"));
        assert!(request.start().is_some());
        assert!(request.is_finding());
        assert_eq!(request.error_key(), None);
        Ok(())
    }

    #[test]
    fn manual_choice_in_another_tab_cancels_pending_detection() -> TestResult {
        use werdy_store::LocationChoice;
        let store = MemoryStore::default();
        let mut first = AppState::start(&store, today()?, slot_order());
        first.show_screen(Screen::FirstRunLocation);
        first.choose_first_run_location(LocationChoice::Automatic);
        first.save_to(&store);
        let id = first
            .location_request
            .start()
            .ok_or("request did not start")?;
        let mut second = AppState::start(&store, today()?, slot_order());
        second.choose_first_run_location(LocationChoice::Manual);
        second.save_to(&store);
        first.reload_from(&store);
        assert_eq!(first.data.first_run.location_choice, LocationChoice::Manual);
        let gps = Location::new(None, None, 31.0, 32.0).ok_or("bad GPS place")?;
        assert!(!first.accept_location(id, gps)?);
        assert!(!first.location_request.fail(id));
        Ok(())
    }

    #[test]
    fn a_method_chosen_while_gps_is_pending_survives_the_reply_and_restart() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let id = state
            .location_request
            .start()
            .ok_or("request did not start")?;
        state.set_prayer_method(PrayerMethod::UmmAlQura);
        let gps = Location::new(None, None, 30.0, 31.0).ok_or("bad place")?;
        assert!(state.accept_location(id, gps.clone())?);
        state.save_to(&store);
        let settings = started(&store)?.data.settings.clone();
        assert_eq!(settings.location, Some(gps));
        assert_eq!(settings.prayer_method, PrayerMethod::UmmAlQura);
        Ok(())
    }

    #[test]
    fn chosen_city_ignores_late_place_answer() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let id = state
            .location_request
            .start()
            .ok_or("request did not start")?;
        let city = Location::new(
            Some("cairo".to_owned()),
            Some("EG".to_owned()),
            30.04,
            31.24,
        )
        .ok_or("bad city")?;
        state.location_request.cancel();
        state.set_location(city.clone())?;
        let gps = Location::new(None, None, 31.0, 32.0).ok_or("bad GPS place")?;
        assert!(!state.accept_location(id, gps)?);
        assert!(!state.location_request.fail(id));
        assert_eq!(state.data.settings.location, Some(city));
        assert_eq!(state.location_request.error_key(), None);
        Ok(())
    }

    /// Store whose load and save always fail, like blocked browser storage.
    struct BrokenStore;

    impl Store for BrokenStore {
        fn load(&self) -> Result<Option<OwnerData>, StoreError> {
            Err(StoreError::Corrupt(werdy_store::Corruption::Json(
                "test".to_owned(),
            )))
        }

        fn save(&self, _data: &OwnerData) -> Result<(), StoreError> {
            Err(StoreError::Backend("test".to_owned()))
        }
    }

    fn today() -> Result<WerdyDay, Error> {
        WerdyDay::new(2026, 10, 27)
    }

    fn started(store: &dyn Store) -> Result<AppState, Error> {
        if store.load().ok().flatten().is_none()
            && let Ok(data) = five_prayers(today()?)
        {
            let _ = store.save(&data);
        }
        Ok(AppState::start(store, today()?, slot_order()))
    }

    fn sheet_ids(state: &AppState) -> Vec<DeedId> {
        state
            .sheet_on_screen()
            .slots
            .iter()
            .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
            .collect()
    }

    #[test]
    fn unmarked_filter_shows_only_open_deeds_today_and_turns_off_again() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let all = sheet_ids(&state);
        state.tap(DeedId(1), Tap::Done);
        state.tap(DeedId(2), Tap::Missed);

        state.toggle_unmarked();
        assert!(state.showing_unmarked());
        let open = sheet_ids(&state);
        assert!(!open.contains(&DeedId(1)) && !open.contains(&DeedId(2)));
        assert_eq!(open.len(), all.len() - 2);
        assert_eq!(open.len(), state.summary().open);

        state.toggle_unmarked();
        assert!(!state.showing_unmarked());
        assert_eq!(sheet_ids(&state), all);
        Ok(())
    }

    #[test]
    fn unmarked_filter_stays_off_when_today_moves_forward_and_back() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.toggle_unmarked();
        assert!(state.showing_unmarked());

        state.update_today(today()?.next()?);
        state.update_today(today()?);

        assert!(!state.showing_unmarked());
        Ok(())
    }

    #[test]
    fn unmarked_filter_belongs_to_today_only() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.toggle_unmarked();
        state.show_previous_day();
        assert!(!state.showing_unmarked());
        state.toggle_unmarked();
        assert!(!state.showing_unmarked());

        state.show_today();
        state.update_today(today()?.next()?);
        assert!(!state.showing_unmarked());
        Ok(())
    }

    #[test]
    fn whats_new_first_run_records_version_and_stays_hidden_after_finish() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        state.show_whats_new_on_open(&store);
        assert!(state.whats_new.is_empty());
        assert_eq!(
            store
                .load()?
                .ok_or("missing records")?
                .last_seen_version
                .as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        state.finish_first_run(Screen::Sheet);
        state.show_whats_new_on_open(&store);
        assert!(state.whats_new.is_empty());
        Ok(())
    }
    #[test]
    fn whats_new_legacy_user_sees_notes_until_dismissed() -> TestResult {
        let store = MemoryStore::default();
        store.save(&five_prayers(today()?)?)?;
        let mut state = started(&store)?;
        state.show_whats_new_on_open(&store);
        assert!(!state.whats_new.is_empty());
        assert_eq!(state.data.last_seen_version, None);
        state.dismiss_whats_new(&store);
        assert!(state.whats_new.is_empty());
        let mut next = started(&store)?;
        next.show_whats_new_on_open(&store);
        assert!(next.whats_new.is_empty());
        assert_eq!(
            next.data.last_seen_version.as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        Ok(())
    }
    #[test]
    fn whats_new_newer_seen_version_is_never_lowered() -> TestResult {
        for complete in [false, true] {
            let store = MemoryStore::default();
            let mut data = five_prayers(today()?)?;
            data.first_run_complete = complete;
            data.last_seen_version = Some("99.0.0".into());
            store.save(&data)?;
            let mut state = started(&store)?;
            state.show_whats_new_on_open(&store);
            assert!(state.whats_new.is_empty());
            state.dismiss_whats_new(&store);
            assert_eq!(
                store
                    .load()?
                    .ok_or("missing records")?
                    .last_seen_version
                    .as_deref(),
                Some("99.0.0")
            );
        }
        Ok(())
    }
    #[test]
    fn welcome_is_saved_once_per_day_after_gap() -> TestResult {
        let store = MemoryStore::default();
        let mut data = five_prayers(today()?)?;
        let first = WerdyDay::new(2026, 10, 20)?;
        for deed in &mut data.deeds {
            if let Some(rule) = deed.rule_on(today()?).cloned() {
                *deed = werdy_core::Deed::new(deed.id, first, rule);
            }
        }
        data.set_mark(
            DeedId(1),
            first,
            Some(werdy_core::MarkEntry::new(Mark::Missed, first)),
            1,
        );
        store.save(&data)?;
        let mut first_open = started(&store)?;
        first_open.show_welcome_on_open(&store);
        assert!(first_open.welcome_visible);
        let mut second_open = started(&store)?;
        second_open.show_welcome_on_open(&store);
        assert!(!second_open.welcome_visible);
        assert_eq!(second_open.data.last_welcome_day, Some(today()?));
        Ok(())
    }

    #[test]
    fn kept_day_milestone_can_be_dismissed_across_openings() -> TestResult {
        let store = MemoryStore::default();
        let mut data = five_prayers(today()?)?;
        let first = WerdyDay::new(2026, 10, 20)?;
        for deed in &mut data.deeds {
            if let Some(rule) = deed.rule_on(today()?).cloned() {
                *deed = werdy_core::Deed::new(deed.id, first, rule);
            }
        }
        for number in 20..=26 {
            let day = WerdyDay::new(2026, 10, number)?;
            for deed in &data.deeds {
                data.marks.insert(
                    (deed.id, day),
                    werdy_core::MarkEntry::new(Mark::Missed, day),
                );
            }
        }
        store.save(&data)?;
        let mut app = started(&store)?;
        assert_eq!(app.milestone_notice(), Some(7));
        app.dismiss_milestone(7);
        app.save_to(&store);
        assert_eq!(started(&store)?.milestone_notice(), None);
        Ok(())
    }

    #[test]
    fn new_records_from_elsewhere_drop_the_cached_streak() -> TestResult {
        let store = MemoryStore::default();
        let mut data = five_prayers(today()?)?;
        let yesterday = today()?.previous()?;
        let first = yesterday.previous()?;
        for deed in &mut data.deeds {
            if let Some(rule) = deed.rule_on(today()?).cloned() {
                *deed = werdy_core::Deed::new(deed.id, first, rule);
            }
        }
        store.save(&data)?;
        let mut app = started(&store)?;
        let before = app.streak();
        assert_eq!(before.current, 0);
        for deed in &data.deeds {
            data.marks.insert(
                (deed.id, yesterday),
                werdy_core::MarkEntry::new(Mark::Done, yesterday),
            );
        }
        app.replace_data(data);
        assert_eq!(app.streak().current, 1);
        Ok(())
    }

    /// Five prayer deeds from `days` days ago, all Done on every past day in
    /// `marked` (counted back from yesterday).
    fn prayers_marked_back(
        days: i64,
        marked: i64,
    ) -> Result<OwnerData, Box<dyn std::error::Error>> {
        let today = today()?;
        let mut data = five_prayers(today)?;
        let mut first = today;
        for _ in 0..days {
            first = first.previous()?;
        }
        for deed in &mut data.deeds {
            if let Some(rule) = deed.rule_on(today).cloned() {
                *deed = werdy_core::Deed::new(deed.id, first, rule);
            }
        }
        let mut on = today;
        for _ in 0..marked {
            on = on.previous()?;
            for deed in &data.deeds {
                data.marks
                    .insert((deed.id, on), werdy_core::MarkEntry::new(Mark::Done, on));
            }
        }
        Ok(data)
    }

    fn mark_today_done(app: &mut AppState) {
        let today = app.today;
        let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
        for id in ids {
            app.data
                .marks
                .insert((id, today), werdy_core::MarkEntry::new(Mark::Done, today));
        }
    }

    #[test]
    fn badges_earned_before_the_feature_ran_are_celebrated_silently() -> TestResult {
        let store = MemoryStore::default();
        store.save(&prayers_marked_back(5, 5)?)?;
        let mut app = started(&store)?;
        assert_eq!(app.data.celebrated_badges, None);
        assert_eq!(
            app.badge_moment(),
            None,
            "an old badge stays quiet before the first settle"
        );
        app.settle_badges_on_open(&store);
        assert_eq!(
            app.data.celebrated_badges,
            Some(["record-3".to_owned()].into())
        );
        assert_eq!(app.badge_moment(), None);
        let reopened = started(&store)?;
        assert_eq!(reopened.data.celebrated_badges, app.data.celebrated_badges);
        Ok(())
    }

    #[test]
    fn badges_from_history_that_arrives_later_open_calmly() -> TestResult {
        let store = MemoryStore::default();
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);
        assert_eq!(app.data.celebrated_badges, Some(BTreeSet::new()));

        // The account's history lands after the first settle, as after a
        // sign in on a new device: record-3 was earned three days ago.
        let celebrated = app.data.celebrated_badges.clone();
        *app.data = prayers_marked_back(5, 5)?;
        app.data.celebrated_badges = celebrated;
        app.invalidate_kept_days();
        assert!(
            app.badges()
                .iter()
                .any(|badge| badge.kind.id == "record-3" && badge.earned())
        );
        assert_eq!(app.badge_moment(), None);
        Ok(())
    }

    /// A store whose signed in account can change while the app is open.
    #[derive(Default)]
    struct SwitchingStore {
        inner: MemoryStore,
        generation: Cell<u64>,
    }

    impl Store for SwitchingStore {
        fn owner_generation(&self) -> u64 {
            self.generation.get()
        }

        fn load(&self) -> Result<Option<OwnerData>, StoreError> {
            self.inner.load()
        }

        fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
            self.inner.save(data)
        }
    }

    #[test]
    fn another_account_mid_session_still_gets_its_new_badges() -> TestResult {
        let store = SwitchingStore::default();
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);

        // Another account signs in on this device. Its data never ran the
        // badges, and record-3 was earned days ago.
        store.inner.save(&prayers_marked_back(6, 6)?)?;
        store.generation.set(1);
        app.reload_from(&store);
        assert_eq!(
            store.inner.load()?.and_then(|data| data.celebrated_badges),
            Some(["record-3".to_owned()].into()),
            "the arrived history is settled and saved"
        );
        assert_eq!(app.badge_moment(), None, "the old badge stays quiet");

        // record-7, earned today later in the same session, gets its moment.
        mark_today_done(&mut app);
        app.invalidate_kept_days();
        assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-7"));
        app.celebrate_badge("record-7");
        assert_eq!(app.badge_moment(), None);
        Ok(())
    }

    #[test]
    fn history_that_arrives_with_sign_in_opens_calmly() -> TestResult {
        let store = SwitchingStore::default();
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);

        // A new device signs in. The account's history arrives after the
        // first settle, and record-3 was earned only yesterday.
        store.inner.save(&prayers_marked_back(3, 3)?)?;
        store.generation.set(1);
        app.reload_from(&store);
        let yesterday = today()?.previous()?;
        assert!(
            app.badges()
                .iter()
                .any(|badge| badge.kind.id == "record-3" && badge.earned_on == Some(yesterday))
        );
        assert_eq!(app.badge_moment(), None, "it was there before this device");

        // Saved at once: a tab that closes now still opens calmly.
        let reopened = started(&store)?;
        assert_eq!(reopened.badge_moment(), None);
        Ok(())
    }

    #[test]
    fn history_that_arrives_in_a_later_session_opens_calmly() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        first.settle_badges_on_open(&store);
        assert_eq!(first.data.celebrated_badges, Some(BTreeSet::new()));

        // The app closes. Next time it opens, sign in brings the history.
        let mut later = started(&store)?;
        later.settle_badges_on_open(&store);
        let mut pulled = prayers_marked_back(3, 3)?;
        pulled.celebrated_badges = None;
        store.save(&pulled)?;
        later.reload_from(&store);
        assert_eq!(later.badge_moment(), None);
        assert_eq!(
            store.load()?.and_then(|data| data.celebrated_badges),
            Some(["record-3".to_owned()].into())
        );
        Ok(())
    }

    #[test]
    fn only_a_settled_empty_device_waits_for_its_history() {
        let mut data = OwnerData {
            celebrated_badges: Some(BTreeSet::new()),
            ..OwnerData::default()
        };
        assert!(super::settled_before_history(&data));
        data.celebrated_badges = None;
        assert!(!super::settled_before_history(&data), "never settled");
    }

    #[test]
    fn history_that_a_sync_merges_in_opens_calmly() -> TestResult {
        let store = MemoryStore::default();
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);

        // The first pull for the signed in account lands in storage, and
        // the next save merges it in.
        let mut pulled = prayers_marked_back(3, 3)?;
        pulled.celebrated_badges = None;
        store.save(&pulled)?;
        app.save_to(&store);
        assert!(!app.data.marks.is_empty());
        assert!(
            app.badges()
                .iter()
                .any(|badge| badge.kind.id == "record-3" && badge.earned())
        );
        assert_eq!(app.badge_moment(), None);
        Ok(())
    }

    #[test]
    fn a_device_that_starts_its_own_history_keeps_its_moments() -> TestResult {
        let store = MemoryStore::default();
        store.save(&prayers_marked_back(2, 0)?)?;
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);
        assert!(app.data.marks.is_empty());

        // The owner marks days here first; the third earns record-3.
        let mut on = app.today;
        for _ in 0..2 {
            on = on.previous()?;
            let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
            for id in ids {
                app.data
                    .marks
                    .insert((id, on), werdy_core::MarkEntry::new(Mark::Done, on));
            }
        }
        app.save_to(&store);
        mark_today_done(&mut app);
        app.invalidate_kept_days();
        app.save_to(&store);
        assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));
        Ok(())
    }

    #[test]
    fn a_new_hijri_offset_drops_the_cached_badges() -> TestResult {
        let store = MemoryStore::default();
        let mut app = started(&store)?;
        let _ = app.badges();
        assert!(app.badges_cache.borrow().is_some());
        app.set_hijri_offset(werdy_core::HijriOffset::new(-1)?)?;
        assert!(
            app.badges_cache.borrow().is_none(),
            "the Ramadan badge is read again"
        );
        Ok(())
    }

    #[test]
    fn a_starter_key_from_another_tab_drops_the_cached_badges() -> TestResult {
        let store = MemoryStore::default();
        store.save(&prayers_marked_back(2, 2)?)?;
        let mut app = started(&store)?;
        let _ = app.badges();
        assert!(app.badges_cache.borrow().is_some());

        // Another tab tags a deed as a fard prayer and saves only that.
        let mut other = store.load()?.ok_or("saved data")?;
        let deed = other.deeds.first().ok_or("a deed")?.id;
        other.starter_keys.insert(deed, "fajr-other-tab".to_owned());
        store.save(&other)?;

        app.save_to(&store);
        assert_eq!(
            app.data.starter_keys.get(&deed).map(String::as_str),
            Some("fajr-other-tab")
        );
        assert!(
            app.badges_cache.borrow().is_none(),
            "the prayer badges are read again"
        );
        Ok(())
    }

    #[test]
    fn a_badge_earned_in_one_tab_shows_only_there() -> TestResult {
        let store = MemoryStore::default();
        store.save(&prayers_marked_back(2, 2)?)?;
        let mut first = started(&store)?;
        first.settle_badges_on_open(&store);
        let mut second = started(&store)?;

        mark_today_done(&mut first);
        first.save_to(&store);
        assert_eq!(first.badge_moment().map(|kind| kind.id), Some("record-3"));

        second.reload_from_another_tab(&store);
        assert!(
            second
                .badges()
                .iter()
                .any(|badge| badge.kind.id == "record-3" && badge.earned())
        );
        assert_eq!(second.badge_moment(), None, "the other tab shows it");
        Ok(())
    }

    #[test]
    fn a_badge_waiting_here_still_shows_after_another_tab_saves() -> TestResult {
        let store = MemoryStore::default();
        store.save(&prayers_marked_back(2, 2)?)?;
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);
        mark_today_done(&mut app);
        app.save_to(&store);
        assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));

        app.reload_from_another_tab(&store);
        assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));
        Ok(())
    }

    #[test]
    fn a_new_badge_shows_once_and_is_remembered() -> TestResult {
        let store = MemoryStore::default();
        store.save(&prayers_marked_back(2, 2)?)?;
        let mut app = started(&store)?;
        app.settle_badges_on_open(&store);
        assert_eq!(app.badge_moment(), None);

        mark_today_done(&mut app);
        let moment = app.badge_moment().map(|kind| kind.id);
        assert_eq!(moment, Some("record-3"));

        app.set_show_streak(false);
        assert_eq!(
            app.badge_moment(),
            None,
            "no moment while the streak is off"
        );
        app.set_show_streak(true);

        app.celebrate_badge("record-3");
        app.save_to(&store);
        assert_eq!(app.badge_moment(), None);
        let mut reopened = started(&store)?;
        reopened.settle_badges_on_open(&store);
        assert_eq!(reopened.badge_moment(), None);
        Ok(())
    }

    /// Days back from today, as a werdy day.
    fn days_back(n: i64) -> Result<WerdyDay, Error> {
        let mut on = today()?;
        for _ in 0..n {
            on = on.previous()?;
        }
        Ok(on)
    }

    /// Five prayers from `days` days ago, Done on every past day except the
    /// `gaps` (each counted back from today).
    fn prayers_with_gaps(days: i64, gaps: &[i64]) -> Result<OwnerData, Box<dyn std::error::Error>> {
        let mut data = prayers_marked_back(days, days)?;
        for gap in gaps {
            let on = days_back(*gap)?;
            data.marks.retain(|(_, day), _| *day != on);
        }
        Ok(data)
    }

    fn opened_with(
        data: &OwnerData,
        store: &MemoryStore,
    ) -> Result<AppState, Box<dyn std::error::Error>> {
        store.save(data)?;
        let mut app = started(store)?;
        app.settle_badges_on_open(store);
        Ok(app)
    }

    #[test]
    fn a_grace_day_shows_once_and_stays_dismissed() -> TestResult {
        let store = MemoryStore::default();
        let mut app = opened_with(&prayers_with_gaps(10, &[2])?, &store)?;
        let day = days_back(2)?;
        assert_eq!(
            app.streak_moment(),
            Some(super::StreakMoment::Grace { day, current: 9 })
        );

        app.dismiss_streak_moment(day);
        assert_eq!(app.streak_moment(), None);
        app.save_to(&store);
        let reopened = started(&store)?;
        assert_eq!(
            reopened.streak_moment(),
            None,
            "dismissed survives a reload"
        );
        Ok(())
    }

    #[test]
    fn a_fresh_start_shows_the_length_and_the_best() -> TestResult {
        let store = MemoryStore::default();
        let app = opened_with(&prayers_with_gaps(8, &[2, 1])?, &store)?;
        assert_eq!(
            app.streak_moment(),
            Some(super::StreakMoment::FreshStart {
                day: days_back(1)?,
                length: 6,
                best: 6,
            })
        );
        Ok(())
    }

    #[test]
    fn a_fresh_start_hides_once_a_new_streak_is_under_way() -> TestResult {
        let store = MemoryStore::default();
        let mut app = opened_with(&prayers_with_gaps(8, &[2, 1])?, &store)?;
        assert!(matches!(
            app.streak_moment(),
            Some(super::StreakMoment::FreshStart { .. })
        ));
        mark_today_done(&mut app);
        assert_eq!(
            app.streak_moment(),
            None,
            "today's fill started a new streak"
        );

        let later = MemoryStore::default();
        let app = opened_with(&prayers_with_gaps(9, &[3, 2])?, &later)?;
        assert!(matches!(
            app.finished_streak().last_event(),
            Some(werdy_core::StreakEvent::Ended { .. })
        ));
        assert_eq!(app.streak_moment(), None, "yesterday started a new streak");
        Ok(())
    }

    #[test]
    fn the_streak_line_waits_while_a_badge_moment_can_open() -> TestResult {
        let store = MemoryStore::default();
        let mut data = prayers_with_gaps(4, &[2])?;
        data.celebrated_badges = Some(BTreeSet::new());
        data.first_run_complete = true;
        store.save(&data)?;
        let mut app = started(&store)?;
        assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));
        assert_eq!(app.streak_moment(), None, "the badge goes first");

        app.celebrate_badge("record-3");
        assert_eq!(
            app.streak_moment(),
            Some(super::StreakMoment::Grace {
                day: days_back(2)?,
                current: 3,
            })
        );

        data.first_run_complete = false;
        let unfinished = MemoryStore::default();
        unfinished.save(&data)?;
        let app = started(&unfinished)?;
        assert!(
            app.streak_moment().is_some(),
            "a badge that cannot open yet holds nothing back"
        );
        Ok(())
    }

    #[test]
    fn the_grace_line_counts_today_like_the_streak_card() -> TestResult {
        let store = MemoryStore::default();
        let mut app = opened_with(&prayers_with_gaps(10, &[2])?, &store)?;
        mark_today_done(&mut app);
        let card = app.streak().current;
        assert_eq!(
            app.streak_moment(),
            Some(super::StreakMoment::Grace {
                day: days_back(2)?,
                current: card,
            })
        );
        assert_eq!(card, 10);
        Ok(())
    }

    #[test]
    fn a_streak_moment_shows_for_six_days_and_not_a_week() -> TestResult {
        let store = MemoryStore::default();
        let app = opened_with(&prayers_with_gaps(14, &[6])?, &store)?;
        assert!(app.streak_moment().is_some(), "six days old is still news");
        let older = MemoryStore::default();
        let app = opened_with(&prayers_with_gaps(14, &[7])?, &older)?;
        assert_eq!(app.streak_moment(), None, "a week old is history");
        Ok(())
    }

    #[test]
    fn the_newest_turn_wins_and_its_dismissal_covers_older_ones() -> TestResult {
        let store = MemoryStore::default();
        let mut app = opened_with(&prayers_with_gaps(12, &[6, 2, 1])?, &store)?;
        let moment = app.streak_moment();
        let Some(super::StreakMoment::FreshStart { day, .. }) = moment else {
            return Err(format!("expected a fresh start, got {moment:?}").into());
        };
        assert_eq!(day, days_back(2)?, "the end after the grace day wins");
        app.dismiss_streak_moment(day);
        assert_eq!(app.streak_moment(), None, "the older grace day stays away");
        Ok(())
    }

    #[test]
    fn no_streak_moment_while_the_streak_is_off_or_for_old_news() -> TestResult {
        let store = MemoryStore::default();
        let mut app = opened_with(&prayers_with_gaps(10, &[2])?, &store)?;
        app.set_show_streak(false);
        assert_eq!(app.streak_moment(), None);

        let old = MemoryStore::default();
        let app = opened_with(&prayers_with_gaps(20, &[10])?, &old)?;
        assert_eq!(
            app.streak_moment(),
            None,
            "a turn older than a week is history"
        );
        Ok(())
    }

    #[test]
    fn a_streak_switch_made_here_survives_the_next_pull() {
        let pending = super::PendingSettings {
            show_streak: Some(false),
            ..super::PendingSettings::default()
        };
        let mut pulled = werdy_store::Settings::default();
        pending.apply_to(&mut pulled);
        assert!(!pulled.show_streak);
    }

    #[test]
    fn turning_the_streak_off_brings_back_the_kept_day_milestone() -> TestResult {
        let store = MemoryStore::default();
        let mut data = five_prayers(today()?)?;
        let first = WerdyDay::new(2026, 10, 20)?;
        for deed in &mut data.deeds {
            if let Some(rule) = deed.rule_on(today()?).cloned() {
                *deed = werdy_core::Deed::new(deed.id, first, rule);
            }
        }
        for number in 20..=26 {
            let day = WerdyDay::new(2026, 10, number)?;
            for deed in &data.deeds {
                data.marks.insert(
                    (deed.id, day),
                    werdy_core::MarkEntry::new(Mark::Missed, day),
                );
            }
        }
        store.save(&data)?;
        let mut app = started(&store)?;
        assert!(app.streak_shown());
        assert_eq!(app.sheet_milestone(), None);
        app.show_screen(Screen::Reports);
        app.show_screen(Screen::Streak);
        assert_eq!(app.streak_parent, Screen::Reports);
        app.set_show_streak(false);
        assert_eq!(app.screen, Screen::Reports);
        app.show_screen(Screen::Streak);
        assert_eq!(app.screen, Screen::Reports);
        assert_eq!(app.sheet_milestone(), Some(7));
        app.save_to(&store);
        let again = started(&store)?;
        assert!(!again.streak_shown());
        assert_eq!(again.sheet_milestone(), Some(7));
        Ok(())
    }

    #[test]
    fn milestone_count_reuses_today_cache_and_rechecks_changed_history() -> TestResult {
        let store = MemoryStore::default();
        let mut data = five_prayers(today()?)?;
        let first = WerdyDay::new(2026, 10, 20)?;
        for deed in &mut data.deeds {
            if let Some(rule) = deed.rule_on(today()?).cloned() {
                *deed = werdy_core::Deed::new(deed.id, first, rule);
            }
        }
        for number in 20..=26 {
            let day = WerdyDay::new(2026, 10, number)?;
            for deed in &data.deeds {
                if number != 26 || deed.id != DeedId(1) {
                    data.marks.insert(
                        (deed.id, day),
                        werdy_core::MarkEntry::new(Mark::Missed, day),
                    );
                }
            }
        }
        store.save(&data)?;
        let mut app = started(&store)?;
        assert_eq!(app.milestone_notice(), None);
        assert_eq!(*app.kept_days_cache.borrow(), Some((today()?, 6)));
        app.tap(DeedId(1), Tap::Done);
        assert_eq!(*app.kept_days_cache.borrow(), Some((today()?, 6)));
        app.show_previous_day();
        app.tap(DeedId(1), Tap::Missed);
        assert_eq!(*app.kept_days_cache.borrow(), None);
        assert_eq!(app.milestone_notice(), Some(7));
        app.save_day_note(app.viewing, "Rested", ExcuseCredit::None)?;
        assert_eq!(*app.kept_days_cache.borrow(), None);
        assert_eq!(app.milestone_notice(), Some(7));
        app.delete_day_note(app.viewing);
        assert_eq!(*app.kept_days_cache.borrow(), None);
        assert_eq!(app.milestone_notice(), Some(7));
        app.update_today(app.today.next()?);
        assert_eq!(*app.kept_days_cache.borrow(), None);
        Ok(())
    }

    #[test]
    fn the_streak_hides_the_milestone_notice_on_the_sheet() -> TestResult {
        let store = MemoryStore::default();
        let app = started(&store)?;
        assert_eq!(app.sheet_milestone(), None);
        Ok(())
    }

    #[test]
    fn the_finished_streak_is_kept_until_a_day_or_deed_changes() -> TestResult {
        let store = MemoryStore::default();
        let mut app = started(&store)?;
        let first = app.streak();
        assert!(app.streak_cache.borrow().is_some());
        assert_eq!(app.streak(), first);
        app.save_day_note(app.today, "Rested", ExcuseCredit::None)?;
        assert!(app.streak_cache.borrow().is_some());
        app.save_day_note(app.today.previous()?, "Rested", ExcuseCredit::None)?;
        assert!(app.streak_cache.borrow().is_none());
        assert_eq!(app.streak(), first);
        app.update_today(app.today.next()?);
        assert!(app.streak_cache.borrow().is_none());
        Ok(())
    }

    #[test]
    fn dismissed_milestones_skip_kept_day_count() -> TestResult {
        let store = MemoryStore::default();
        let mut app = started(&store)?;
        app.data.dismissed_milestones.extend([7, 30, 100]);
        assert_eq!(app.milestone_notice(), None);
        assert_eq!(*app.kept_days_cache.borrow(), None);
        Ok(())
    }

    #[test]
    fn settings_save_restart_and_keep_past_hijri_offset() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let yesterday = state.today.previous()?;
        let original = state.data.settings.calendar.offset_on(yesterday);
        state.set_language("en");
        state.set_digits(Digits::ArabicIndic);
        state.set_theme(Theme::Dark);
        state.set_palette(werdy_store::Palette::from_code("cream").ok_or("no cream")?);
        state.set_show_streak(false);
        state.set_location(
            Location::new(
                Some("cairo".to_owned()),
                Some("EG".to_owned()),
                30.04,
                31.24,
            )
            .ok_or("bad place")?,
        )?;
        state.set_prayer_method(PrayerMethod::MuslimWorldLeague);
        state.set_hijri_offset(HijriOffset::new(-1)?)?;
        state.save_to(&store);
        let again = started(&store)?;
        assert_eq!(again.data.settings.language, "en");
        assert_eq!(again.data.settings.digits, Digits::ArabicIndic);
        assert_eq!(again.data.settings.theme, Theme::Dark);
        assert_eq!(again.data.settings.palette.code(), "cream");
        assert!(!again.data.settings.show_streak);
        assert_eq!(again.data.settings.location, state.data.settings.location);
        assert_eq!(
            again.data.settings.prayer_method,
            PrayerMethod::MuslimWorldLeague
        );
        assert_eq!(again.data.settings.calendar.offset_on(yesterday), original);
        assert_eq!(again.data.settings.calendar.offset_on(today()?).days(), -1);
        state.set_hijri_offset(HijriOffset::new(0)?)?;
        state.save_to(&store);
        let again = started(&store)?;
        assert_eq!(again.data.settings.calendar.offset_on(yesterday), original);
        assert_eq!(again.data.settings.calendar.offset_on(today()?).days(), 0);
        Ok(())
    }

    #[test]
    fn upgraded_mosque_prayer_set_restores_jumuah_when_selected_again() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let dhuhr = DeedId(1);
        let mut old = OwnerData {
            first_run_complete: true,
            chosen_sets: ["mosque_prayer".to_owned()].into(),
            last_deed_id: dhuhr.0,
            ..OwnerData::default()
        };
        old.deeds.push(Deed::new(
            dhuhr,
            friday.previous()?,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("prayer"),
                slot: SlotKey::new("dhuhr"),
            },
        ));
        old.names.insert(
            dhuhr,
            werdy_store::DeedName::Key("deed-dhuhr-congregation".into()),
        );
        old.starter_keys.insert(dhuhr, "dhuhr_congregation".into());
        let store = MemoryStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, friday.previous()?, slot_order());
        state.accept_successful_sync(old, &store, &BTreeSet::new());
        state.update_today(friday);
        let jumuah = starter_id(&state.data, "jumuah_prayer")?;
        state.tap(jumuah, Tap::Done);
        assert_eq!(state.mark(jumuah), Some(Mark::Done));

        state.toggle_set("mosque_prayer")?;
        assert!(
            state
                .sheet()
                .slots
                .iter()
                .all(|slot| slot.slot.0 != "dhuhr")
        );

        state.toggle_set("mosque_prayer")?;
        let sheet = state.sheet();
        let row_ids: Vec<_> = sheet
            .slots
            .iter()
            .filter(|slot| slot.slot.0 == "dhuhr")
            .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
            .collect();
        let takbir = starter_id(&state.data, "jumuah_opening_takbir")?;
        assert_eq!(row_ids, [jumuah, takbir]);
        assert_eq!(state.mark(jumuah), Some(Mark::Done));
        Ok(())
    }

    #[test]
    fn mosque_set_reselected_after_a_friday_upgrade_uses_jumuah_that_day() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let thursday = friday.previous()?;
        let wednesday = thursday.previous()?;
        let saturday = friday.next()?;
        let dhuhr = DeedId(1);
        let first_row = DeedId(2);
        let ghusl = DeedId(3);
        let mut old = old_dhuhr_sheet(wednesday.previous()?);
        old.chosen_sets = ["friday".into(), "mosque_prayer".into()].into();
        old.starter_keys.insert(dhuhr, "dhuhr_congregation".into());
        old.deeds[0].archive(wednesday)?;
        old.deeds[0].restore(thursday)?;
        let legacy_rule = old.deeds[0]
            .rule_on(thursday)
            .ok_or("missing rule")?
            .clone();
        old.deeds
            .push(Deed::new(first_row, thursday, legacy_rule.clone()));
        old.starter_keys.insert(first_row, "dhuhr_first_row".into());
        old.names.insert(
            first_row,
            werdy_store::DeedName::Key("deed-dhuhr-first-row".into()),
        );
        let previous_friday = WerdyDay::new(2026, 12, 4)?;
        let ghusl_rule = DeedRule {
            slot: SlotKey::new("any_time"),
            schedule: Schedule::Weekdays([werdy_core::Weekday::Friday].into()),
            ..legacy_rule
        };
        old.deeds
            .push(Deed::new(ghusl, previous_friday, ghusl_rule));
        old.starter_keys.insert(ghusl, "friday_ghusl".into());
        old.names.insert(
            ghusl,
            werdy_store::DeedName::Key("deed-friday-ghusl".into()),
        );
        old.last_deed_id = ghusl.0;
        let store = MemoryStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, friday, slot_order());
        state.accept_successful_sync(old, &store, &BTreeSet::new());
        let saturday_rule = state.data.deeds[0]
            .rule_on(saturday)
            .ok_or("missing Saturday rule")?
            .clone();

        for _ in 0..2 {
            state.toggle_set("mosque_prayer")?;
            state.toggle_set("friday")?;
            assert!(state.data.deeds[0].is_archived_on(saturday));
            state.toggle_set("friday")?;
            state.toggle_set("mosque_prayer")?;
        }
        state.save_to(&store);
        let mut state = AppState::start(&store, friday, slot_order());
        let restored = state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == dhuhr)
            .ok_or("missing restored congregation deed")?;
        for day in [thursday, saturday] {
            assert!(restored.is_due_on(day, &state.data.settings.calendar, &state.data.marks));
        }
        assert!(!restored.is_due_on(friday, &state.data.settings.calendar, &state.data.marks));
        assert_eq!(restored.rule_on(saturday), Some(&saturday_rule));
        assert_eq!(restored.past_archives(), [(wednesday, thursday)]);
        let sheet = state.sheet();
        assert!(
            !sheet
                .slots
                .iter()
                .flat_map(|slot| &slot.rows)
                .any(|row| row.deed_id == first_row)
        );
        let ghusl_slot = sheet
            .slots
            .iter()
            .find(|slot| slot.rows.iter().any(|row| row.deed_id == ghusl))
            .ok_or("missing restored ghusl")?;
        assert_eq!(ghusl_slot.slot.0, "jumuah");

        let jumuah = starter_id(&state.data, "jumuah_prayer")?;
        state.tap(jumuah, Tap::Done);
        state.update_today(saturday);
        let sources = crate::starter::fard_prayer_sources(&state.data);
        let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
        let row = grid
            .iter()
            .find(|row| row.prayer.0 == "dhuhr")
            .ok_or("missing Dhuhr report row")?;
        assert_eq!(row.days[0].deed_id, Some(jumuah));
        assert_eq!(row.tally().done, 1);
        Ok(())
    }

    fn starter_id(data: &OwnerData, key: &str) -> Result<DeedId, &'static str> {
        data.starter_keys
            .iter()
            .find_map(|(id, stored)| (stored == key).then_some(*id))
            .ok_or("missing starter deed")
    }

    #[test]
    fn mosque_set_reselected_on_friday_keeps_dhuhr_if_jumuah_starts_later() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let dhuhr = DeedId(1);
        let mut old = old_dhuhr_sheet(friday.previous()?);
        old.chosen_sets = ["five_prayers".into(), "mosque_prayer".into()].into();
        old.starter_keys.insert(dhuhr, "dhuhr_congregation".into());
        let store = MemoryStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, friday, slot_order());
        state.accept_successful_sync(old, &store, &BTreeSet::new());

        state.toggle_set("mosque_prayer")?;
        state.toggle_set("mosque_prayer")?;
        let row_ids: Vec<_> = state
            .sheet()
            .slots
            .iter()
            .filter(|slot| slot.slot.0 == "dhuhr")
            .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
            .collect();
        let jumuah = starter_id(&state.data, "jumuah_prayer")?;
        assert!(row_ids.contains(&dhuhr));
        assert!(!row_ids.contains(&jumuah));
        // The section still holds plain Dhuhr, so it keeps the Dhuhr name.
        assert!(!state.sheet_sections().1);
        Ok(())
    }

    #[test]
    fn pre_upgrade_mosque_set_uses_jumuah_when_restored_on_friday() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let thursday = friday.previous()?;
        let dhuhr = DeedId(1);
        let sunnah = DeedId(2);
        let mut old = old_dhuhr_sheet(thursday.previous()?);
        old.starter_keys.insert(dhuhr, "dhuhr_congregation".into());
        old.names.insert(
            dhuhr,
            werdy_store::DeedName::Key("deed-dhuhr-congregation".into()),
        );
        let sunnah_rule = old.deeds[0]
            .rule_on(thursday)
            .ok_or("missing legacy rule")?
            .clone();
        old.deeds[0].archive(thursday)?;
        old.deeds.push(Deed::new(sunnah, thursday, sunnah_rule));
        old.starter_keys
            .insert(sunnah, "sunnah_before_dhuhr".into());
        old.names.insert(
            sunnah,
            werdy_store::DeedName::Key("deed-sunnah-before-dhuhr".into()),
        );
        old.chosen_sets.insert("sunnah_prayers".into());
        old.last_deed_id = sunnah.0;
        let store = MemoryStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, friday, slot_order());
        state.accept_successful_sync(old, &store, &[sunnah].into());

        state.toggle_set("mosque_prayer")?;
        state.save_to(&store);
        let mut state = AppState::start(&store, friday, slot_order());
        let restored = state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == dhuhr)
            .ok_or("missing restored congregation deed")?;
        assert!(!restored.is_archived_on(friday));
        assert!(restored.is_archived_on(thursday));
        assert!(!restored.is_due_on(friday, &state.data.settings.calendar, &state.data.marks));
        let untouched = state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == sunnah)
            .ok_or("missing legacy sunnah deed")?;
        assert!(untouched.is_due_on(friday, &state.data.settings.calendar, &state.data.marks));

        let jumuah = starter_id(&state.data, "jumuah_prayer")?;
        state.tap(jumuah, Tap::Done);
        state.update_today(friday.next()?);
        let sources = crate::starter::fard_prayer_sources(&state.data);
        let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
        let row = grid
            .iter()
            .find(|row| row.prayer.0 == "dhuhr")
            .ok_or("missing Dhuhr report row")?;
        assert_eq!(row.days[0].deed_id, Some(jumuah));
        assert_eq!(row.tally().done, 1);
        Ok(())
    }

    #[test]
    fn dhuhr_habit_scores_use_the_due_deeds_on_thursday_and_friday() -> TestResult {
        let thursday = WerdyDay::new(2026, 12, 10)?;
        let friday = thursday.next()?;
        let store = MemoryStore::default();
        store.save(&five_prayers(thursday)?)?;
        let mut state = AppState::start(&store, thursday, slot_order());
        for set in ["mosque_prayer", "with_every_prayer", "sunnah_prayers"] {
            state.toggle_set(set)?;
        }
        // Keep the same marks on both days so only the due schedules can change the scores.
        for (key, mark) in [
            ("dhuhr_opening_takbir", Mark::Done),
            ("jumuah_opening_takbir", Mark::Missed),
            ("dhuhr_dua_before_iqama", Mark::Missed),
            ("jumuah_dua_between", Mark::Done),
            ("sunnah_before_dhuhr", Mark::Count(4)),
            ("sunnah_after_dhuhr", Mark::Done),
            ("sunnah_after_jumuah", Mark::Count(2)),
        ] {
            let id = starter_id(&state.data, key)?;
            for day in [thursday, friday] {
                state
                    .data
                    .marks
                    .insert((id, day), werdy_core::MarkEntry::new(mark, day));
            }
        }
        state.update_today(friday.next()?);
        let report = state.report()?;
        let habits = crate::starter::habit_sources(&state.data);
        for (day, expected) in [
            (
                thursday,
                [
                    ("opening_takbir", 1, 100),
                    ("rawatib", 2, 100),
                    ("dua_between", 1, 0),
                ],
            ),
            (
                friday,
                [
                    ("opening_takbir", 1, 0),
                    ("rawatib", 1, 50),
                    ("dua_between", 1, 100),
                ],
            ),
        ] {
            let scored = werdy_core::habit_scores(&report, &habits, &[day])?;
            let dhuhr: Vec<_> = scored
                .iter()
                .filter_map(|(key, habit)| {
                    let (_, score) = habit
                        .per_prayer
                        .iter()
                        .find(|(slot, _)| slot.0 == "dhuhr")?;
                    Some((key.as_str(), score.due, score.percent?))
                })
                .collect();
            assert_eq!(dhuhr, expected);
        }
        Ok(())
    }

    #[test]
    fn friday_sheet_uses_jumuah_for_both_prayer_sources() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let data = five_prayers(friday)?;
        let dhuhr = starter_id(&data, "dhuhr_on_time")?;
        let jumuah = starter_id(&data, "jumuah_prayer")?;
        let due: Vec<_> = data
            .deeds
            .iter()
            .filter(|d| d.is_due_on(friday, &data.settings.calendar, &data.marks))
            .map(|d| d.id)
            .collect();
        assert_eq!(due.len(), 5);
        assert!(!due.contains(&dhuhr));
        assert!(due.contains(&jumuah));
        assert!(
            crate::starter::fard_prayer_sources(&data)
                .iter()
                .any(|p| p.prayer.0 == "dhuhr" && p.congregation.contains(&jumuah))
        );

        let store = MemoryStore::default();
        store.save(&data)?;
        let mut state = AppState::start(&store, friday, slot_order());
        state.tap(jumuah, Tap::Partial);
        assert_eq!(state.mark(jumuah), None);
        state.tap(jumuah, Tap::Done);
        assert_eq!(state.mark(jumuah), Some(Mark::Done));
        state.tap(jumuah, Tap::Missed);
        assert_eq!(state.mark(jumuah), Some(Mark::Missed));
        state.toggle_set("sunnah_prayers")?;
        let sunnah = starter_id(&state.data, "sunnah_after_jumuah")?;
        assert!(
            crate::starter::sunnah_sources(&state.data)
                .iter()
                .any(|p| p.prayer.0 == "dhuhr" && p.deeds.contains(&sunnah))
        );
        state.toggle_set("friday")?;
        let sheet = state.sheet();
        let pair = sheet
            .slots
            .windows(2)
            .find(|pair| pair[0].slot.0 == "dhuhr" && pair[1].slot.0 == "jumuah")
            .ok_or("expected Jumuah group directly after Dhuhr")?;
        let takbir = starter_id(&state.data, "jumuah_opening_takbir")?;
        let dua = starter_id(&state.data, "jumuah_dua_between")?;
        assert_eq!(pair[0].rows[0].deed_id, jumuah);
        assert_eq!(
            pair[0]
                .rows
                .iter()
                .map(|row| row.deed_id)
                .collect::<BTreeSet<_>>(),
            [jumuah, sunnah, takbir, dua].into()
        );
        let ghusl = starter_id(&state.data, "friday_ghusl")?;
        assert!(pair[1].rows.iter().any(|row| row.deed_id == ghusl));
        // The screen shows both as one Jumuah section, prayer deeds first.
        let joined: Vec<_> = pair[0].rows.iter().chain(&pair[1].rows).cloned().collect();
        let shown = state.sheet_on_screen();
        assert!(shown.slots.iter().all(|slot| slot.slot.0 != "jumuah"));
        let section = shown
            .slots
            .iter()
            .find(|slot| slot.slot.0 == "dhuhr")
            .ok_or("missing Jumuah section")?;
        assert_eq!(section.rows, joined);
        assert!(state.sheet_sections().1);
        state.update_today(friday.next()?);
        let sources = crate::starter::fard_prayer_sources(&state.data);
        let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
        let row = grid
            .iter()
            .find(|row| row.prayer.0 == "dhuhr")
            .ok_or("missing Dhuhr report row")?;
        assert_eq!(row.days[0].deed_id, Some(jumuah));
        assert_eq!(row.tally().missed, 1);
        Ok(())
    }

    #[test]
    fn friday_upgrade_on_open_ends_like_the_full_upgrade() -> TestResult {
        let thursday = WerdyDay::new(2026, 12, 10)?;
        let friday = thursday.next()?;
        let saturday = friday.next()?;
        let mut cases = Vec::new();
        for (start, today) in [
            (thursday.previous()?, thursday),
            (thursday, friday),
            (friday, friday),
            (friday, saturday),
        ] {
            let sheet = old_dhuhr_sheet(start);
            // The same sheet once more, as a later open finds it.
            let store = MemoryStore::default();
            store.save(&sheet)?;
            AppState::start(&store, today, slot_order())
                .apply_friday_jumuah(&store, &BTreeSet::new());
            let upgraded = store.load()?.ok_or("missing upgraded sheet")?;
            cases.push((sheet, today));
            cases.push((upgraded, today));
        }
        for (sheet, today) in cases {
            let full_store = MemoryStore::default();
            full_store.save(&sheet)?;
            let mut full = AppState::start(&full_store, today, slot_order());
            full.apply_friday_jumuah(&full_store, &BTreeSet::new());
            let open_store = MemoryStore::default();
            open_store.save(&sheet)?;
            let mut open = AppState::start(&open_store, today, slot_order());
            open.apply_friday_jumuah_on_open(&open_store, &BTreeSet::new());

            assert_eq!(open.data, full.data, "on {today:?}");
            assert_eq!(open_store.load()?, full_store.load()?, "on {today:?}");
            assert_eq!(open.save_status, full.save_status);
            assert_eq!(open.screen, full.screen);
            assert!(!open.has_unsaved_changes());
        }
        Ok(())
    }

    fn old_dhuhr_sheet(start: WerdyDay) -> OwnerData {
        let id = DeedId(1);
        let mut old = OwnerData {
            first_run_complete: true,
            last_deed_id: id.0,
            ..OwnerData::default()
        };
        old.deeds.push(Deed::new(
            id,
            start,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("prayer"),
                slot: SlotKey::new("dhuhr"),
            },
        ));
        old.names
            .insert(id, werdy_store::DeedName::Key("deed-dhuhr-on-time".into()));
        old.starter_keys.insert(id, "dhuhr_on_time".into());
        old
    }

    #[test]
    fn toggling_unrelated_set_before_first_sync_keeps_the_open_friday_dhuhr_mark() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let saturday = friday.next()?;
        let next_friday = WerdyDay::new(2026, 12, 18)?;
        let mut old = old_dhuhr_sheet(friday.previous()?);
        old.chosen_sets.insert("five_prayers".into());
        let store = MemoryStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, friday, slot_order());
        let dhuhr = starter_id(&state.data, "dhuhr_on_time")?;
        state.tap(dhuhr, Tap::Done);
        state.toggle_set("quran")?;
        state.save_to(&store);
        state.toggle_set("quran")?;
        state.save_to(&store);

        let synced = store.load()?.ok_or("missing sheet before sync")?;
        state.accept_successful_sync(synced, &store, &BTreeSet::new());
        state.update_today(saturday);
        let sources = crate::starter::fard_prayer_sources(&state.data);
        let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
        let row = grid
            .iter()
            .find(|row| row.prayer.0 == "dhuhr")
            .ok_or("missing Dhuhr report row")?;
        assert_eq!(row.days[0].deed_id, Some(dhuhr));
        assert_eq!(row.days[0].dot, werdy_core::DayDot::Done);

        let jumuah = starter_id(&state.data, "jumuah_prayer")?;
        let deed = state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == jumuah)
            .ok_or("missing Jumuah deed")?;
        assert_eq!(deed.created_on(), saturday);
        let is_due = |day| deed.is_due_on(day, &state.data.settings.calendar, &state.data.marks);
        let mut day = friday;
        while day < next_friday {
            assert!(!is_due(day), "Jumuah was due on {day:?}");
            day = day.next()?;
        }
        assert!(is_due(next_friday));
        Ok(())
    }

    #[test]
    fn older_tab_can_mark_dhuhr_on_friday_after_the_upgrade() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let saturday = friday.next()?;
        let store = MemoryStore::default();
        store.save(&old_dhuhr_sheet(friday))?;
        let mut older_tab = AppState::start(&store, friday, slot_order());
        let dhuhr = starter_id(&older_tab.data, "dhuhr_on_time")?;
        let mut newer_tab = AppState::start(&store, friday, slot_order());
        newer_tab.apply_friday_jumuah(&store, &BTreeSet::new());
        assert_eq!(newer_tab.save_status, SaveStatus::Saved);

        older_tab.tap(dhuhr, Tap::Done);
        older_tab.save_to(&store);
        assert_eq!(older_tab.save_status, SaveStatus::Saved);

        let report = AppState::start(&store, saturday, slot_order()).report()?;
        assert_eq!(report.days.last(), Some(&friday));
        assert_eq!(report.overall.due, 1);
        assert_eq!(report.overall.percent, Some(100));
        assert_eq!(report.per_deed.get(&dhuhr), Some(&report.overall));
        Ok(())
    }

    #[test]
    fn friday_upgrade_allows_renaming_dhuhr_without_a_rule_change() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let saturday = friday.next()?;
        let store = MemoryStore::default();
        store.save(&old_dhuhr_sheet(friday.previous()?))?;
        let mut state = AppState::start(&store, friday, slot_order());
        state.apply_friday_jumuah(&store, &BTreeSet::new());
        let id = starter_id(&state.data, "dhuhr_on_time")?;
        let upgraded = state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .ok_or("missing Dhuhr deed")?
            .clone();
        assert_eq!(
            upgraded.rule_versions().last().map(|(day, _)| day),
            Some(saturday)
        );

        let mut draft = state.draft_for(id).ok_or("missing Dhuhr draft")?;
        draft.name = "Dhuhr at my mosque".to_owned();
        draft.reminder = Some(werdy_store::ClockTime::new(12, 30)?);
        assert_eq!(state.save_deed(Some(id), &draft), Ok(id));
        state.save_to(&store);

        let saved = store.load()?.ok_or("missing sheet")?;
        assert_eq!(
            saved.names[&id],
            werdy_store::DeedName::Text(draft.name.clone())
        );
        assert_eq!(
            saved.settings.reminders.deeds.get(&id).copied(),
            draft.reminder
        );
        assert_eq!(
            saved.deeds.iter().find(|deed| deed.id == id),
            Some(&upgraded)
        );

        draft.schedule = Schedule::OnceAWeek;
        assert_eq!(
            state.save_deed(Some(id), &draft),
            Err(EditorError::RuleChange)
        );
        Ok(())
    }

    #[test]
    fn stale_friday_upgrade_keeps_one_replacement_and_its_owner_edits() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let next_friday = WerdyDay::new(2026, 12, 18)?;
        let store = MemoryStore::default();
        store.save(&old_dhuhr_sheet(friday.previous()?))?;
        let mut first = AppState::start(&store, friday, slot_order());
        let mut second = AppState::start(&store, friday, slot_order());
        first.apply_friday_jumuah(&store, &BTreeSet::new());
        let id = starter_id(&first.data, "jumuah_prayer")?;
        first.update_today(next_friday);
        let mut draft = first.draft_for(id).ok_or("missing replacement")?;
        draft.name = "Friday at my mosque".into();
        first.save_deed(Some(id), &draft)?;
        first.tap(id, Tap::Done);
        first.save_to(&store);

        second.apply_friday_jumuah(&store, &BTreeSet::new());
        let saved = store.load()?.ok_or("missing sheet")?;
        let due: Vec<_> = saved
            .deeds
            .iter()
            .filter(|deed| deed.is_due_on(next_friday, &saved.settings.calendar, &saved.marks))
            .map(|deed| deed.id)
            .collect();
        assert_eq!(due, [id]);
        assert_eq!(saved.names[&id], werdy_store::DeedName::Text(draft.name));
        assert_eq!(saved.marks[&(id, next_friday)].mark, Mark::Done);
        assert_eq!(second.data, saved);
        Ok(())
    }

    #[test]
    fn failed_friday_upgrade_retries_after_reloading_the_sheet() -> TestResult {
        let day = WerdyDay::new(2026, 12, 11)?;
        let store = FailOnceStore::default();
        store.save(&old_dhuhr_sheet(day.previous()?))?;
        let mut state = AppState::start(&store, day, slot_order());
        store.fail_next.set(true);
        state.apply_friday_jumuah(&store, &BTreeSet::new());
        assert_eq!(state.save_status, SaveStatus::SaveFailed);

        state.reload_from(&store);
        assert_eq!(state.save_status, SaveStatus::Saved);
        let saved = store.load()?.ok_or("missing sheet")?;
        assert_eq!(saved.deeds.len(), 2);
        assert_eq!(starter_id(&saved, "jumuah_prayer")?, saved.deeds[1].id);
        Ok(())
    }

    #[test]
    fn failed_friday_upgrade_waits_for_new_hold_and_preserves_the_merged_edit() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let yesterday = friday.previous()?;
        let mut sheet = old_dhuhr_sheet(yesterday.previous()?.previous()?);
        let kept = starter_id(&sheet, "dhuhr_on_time")?;
        let store = FailOnceStore::default();
        store.save(&sheet)?;
        let mut state = AppState::start(&store, friday, slot_order());
        store.fail_next.set(true);
        state.apply_friday_jumuah(&store, &BTreeSet::new());
        assert_eq!(state.save_status, SaveStatus::SaveFailed);

        let copy = sheet.next_deed_id();
        let rule = sheet.deeds[0]
            .rule_on(yesterday)
            .cloned()
            .ok_or("missing Dhuhr rule")?;
        sheet.last_deed_id = copy.0;
        sheet
            .deeds
            .push(Deed::new(copy, yesterday.previous()?, rule.clone()));
        sheet.names.insert(copy, sheet.names[&kept].clone());
        sheet.starter_keys.insert(copy, "dhuhr_on_time".into());
        store.save(&sheet)?;
        store.held_deed_ids.replace([copy].into());
        state.reload_from(&store);
        assert_eq!(state.save_status, SaveStatus::Saved);
        let mut released = store.load()?.ok_or("missing held sheet")?;
        assert_eq!(released.deeds, sheet.deeds);

        let owner_edit = DeedRule {
            target: Some(Target::new(4, "rakah")?),
            ..rule
        };
        released.deeds[1].change_rule(yesterday, owner_edit.clone())?;
        store.held_deed_ids.borrow_mut().clear();
        assert!(released.merge_duplicate_starters(&BTreeSet::new(), &store.held_deed_ids()));
        store.save(&released)?;
        state.accept_successful_sync(released, &store, &store.held_deed_ids());
        let saved = store.load()?.ok_or("missing sheet")?;
        assert_eq!(saved.deeds.len(), 2);
        assert_eq!(saved.deeds[0].id, kept);
        assert_eq!(saved.deeds[0].rule_on(yesterday), Some(&owner_edit));
        assert_eq!(starter_id(&saved, "jumuah_prayer")?, saved.deeds[1].id);
        Ok(())
    }

    #[test]
    fn later_sync_applies_friday_rules_after_the_starter_hold_clears() -> TestResult {
        let friday = WerdyDay::new(2026, 12, 11)?;
        let saturday = friday.next()?;
        let next_friday = WerdyDay::new(2026, 12, 18)?;
        let old = old_dhuhr_sheet(friday.previous()?);
        let dhuhr = starter_id(&old, "dhuhr_on_time")?;
        let store = CountingStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, friday, slot_order());

        state.accept_successful_sync(old.clone(), &store, &[dhuhr].into());
        assert_eq!(state.data, old);
        assert_eq!(store.writes.get(), 1);

        state.accept_successful_sync(old.clone(), &store, &BTreeSet::new());
        let saved = store.load()?.ok_or("missing records")?;
        assert_eq!(saved.deeds.len(), 2);
        assert!(saved.deeds[0].is_due_on(friday, &saved.settings.calendar, &saved.marks));
        assert_eq!(
            saved.deeds[0].rule_versions().last().map(|(day, _)| day),
            Some(saturday)
        );
        let added = saved.deeds[1].id;
        assert_eq!(saved.starter_keys[&added], "jumuah_prayer");
        assert_eq!(saved.deeds[1].created_on(), saturday);
        assert_eq!(
            saved.deeds[1]
                .rule_on(saturday)
                .ok_or("missing Jumuah rule")?
                .slot
                .0,
            "dhuhr"
        );
        assert!(!saved.level_group_move_handled.contains(&added));
        assert_eq!(saved.friday_upgrade_handled, [dhuhr, added].into());
        let due_next_friday: Vec<_> = saved
            .deeds
            .iter()
            .filter(|deed| deed.is_due_on(next_friday, &saved.settings.calendar, &saved.marks))
            .map(|deed| deed.id)
            .collect();
        assert_eq!(due_next_friday, [added]);
        assert_eq!(state.data, saved);
        assert_eq!(store.writes.get(), 2);

        state.accept_successful_sync(old, &store, &BTreeSet::new());
        assert_eq!(state.data, saved);
        assert_eq!(store.writes.get(), 2);
        Ok(())
    }

    #[test]
    fn opening_moves_a_level_deed_into_its_group_and_saves_it_as_a_deed_edit() -> TestResult {
        let store = MemoryStore::default();
        let start = today()?.previous()?;
        let mut data = five_prayers(start)?;
        let id = data.next_deed_id();
        data.last_deed_id = id.0;
        data.deeds.push(werdy_core::Deed::new(
            id,
            start,
            werdy_core::DeedRule {
                schedule: werdy_core::Schedule::EveryDay,
                target: None,
                category: werdy_core::CategoryKey::new("family"),
                slot: werdy_core::SlotKey::new("any_time"),
            },
        ));
        data.names
            .insert(id, werdy_store::DeedName::Key("deed-lv-parents".to_owned()));
        data.starter_keys.insert(id, "lv_parents".to_owned());
        store.save(&data)?;

        let mut state = AppState::start(&store, today()?, slot_order());
        state.move_level_deeds_to_groups(&store, &BTreeSet::new());
        assert_eq!(state.save_status, SaveStatus::Saved);
        let place = |state: &AppState, day| {
            state
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .and_then(|deed| deed.rule_on(day))
                .map(|rule| rule.slot.0.clone())
        };
        let reloaded = AppState::start(&store, today()?, slot_order());
        assert_eq!(
            place(&reloaded, today()?).as_deref(),
            Some("heart_and_character")
        );
        assert_eq!(place(&reloaded, start).as_deref(), Some("any_time"));

        let mut edited = reloaded;
        let mut draft = edited.draft_for(id).ok_or("missing deed draft")?;
        draft.slot = SlotKey::new("any_time");
        edited.save_deed(Some(id), &draft)?;
        edited.save_to(&store);

        let mut reopened = AppState::start(&store, today()?, slot_order());
        reopened.move_level_deeds_to_groups(&store, &BTreeSet::new());
        assert_eq!(place(&reopened, today()?).as_deref(), Some("any_time"));
        Ok(())
    }

    #[test]
    fn a_new_level_deed_can_move_from_its_group_to_any_time() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        state.toggle_set("level_1")?;
        let id = state
            .data
            .starter_keys
            .iter()
            .find_map(|(id, key)| (key == "lv_parents").then_some(*id))
            .ok_or("missing parents deed")?;
        let mut draft = state.draft_for(id).ok_or("missing deed draft")?;
        assert_eq!(draft.slot.0, "heart_and_character");
        draft.slot = SlotKey::new("any_time");
        state.save_deed(Some(id), &draft)?;
        state.save_to(&store);

        let mut reopened = AppState::start(&store, today()?, slot_order());
        reopened.move_level_deeds_to_groups(&store, &BTreeSet::new());
        let draft = reopened.draft_for(id).ok_or("missing deed draft")?;
        assert_eq!(draft.slot.0, "any_time");
        Ok(())
    }

    #[test]
    fn when_it_comes_up_deed_saves_and_comes_back() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let draft = EditorDraft {
            name: "Istikhara".to_owned(),
            schedule: Schedule::WhenItComesUp,
            ..EditorDraft::default()
        };
        let id = state.save_deed(None, &draft)?;
        state.save_to(&store);

        let saved = started(&store)?;
        let deed = saved
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .ok_or("missing deed")?;
        assert_eq!(
            deed.rule_on(today()?).map(|rule| &rule.schedule),
            Some(&Schedule::WhenItComesUp)
        );
        Ok(())
    }

    #[test]
    fn a_custom_deed_in_a_group_sits_after_the_slots_and_before_any_time() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        for place in ["any_time", "dua", "night", "quran"] {
            let draft = EditorDraft {
                name: place.to_owned(),
                slot: werdy_core::SlotKey::new(place),
                ..EditorDraft::default()
            };
            state.save_deed(None, &draft)?;
        }
        state.save_to(&store);
        let order = |state: &AppState| -> Vec<String> {
            state
                .sheet()
                .slots
                .into_iter()
                .map(|slot| slot.slot.0)
                .collect()
        };
        let expected = [
            "fajr", "dhuhr", "asr", "maghrib", "isha", "night", "quran", "dua", "any_time",
        ];
        assert_eq!(order(&state), expected);
        let resumed = AppState::start(&store, today()?, slot_order());
        assert_eq!(order(&resumed), expected);
        Ok(())
    }

    #[test]
    fn once_a_week_deed_saves_and_comes_back() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let draft = EditorDraft {
            name: "Visiting graves".to_owned(),
            schedule: Schedule::OnceAWeek,
            ..EditorDraft::default()
        };
        let id = state.save_deed(None, &draft)?;
        state.save_to(&store);

        let saved = started(&store)?;
        let deed = saved
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .ok_or("missing deed")?;
        assert_eq!(
            deed.rule_on(today()?).map(|rule| &rule.schedule),
            Some(&Schedule::OnceAWeek)
        );
        Ok(())
    }

    #[test]
    fn add_and_edit_deed_save_rules_from_today_without_moving_past_due_days() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let mut draft = EditorDraft {
            name: "Reading".to_owned(),
            ..EditorDraft::default()
        };
        let id = state.save_deed(None, &draft)?;
        state.save_to(&store);
        let created = today()?;
        assert!(
            state
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .is_some_and(|deed| deed.is_due_on(
                    created,
                    &state.data.settings.calendar,
                    &state.data.marks
                ))
        );
        let later = today()?.next()?;
        state.update_today(later);
        draft.name = "Friday reading".to_owned();
        draft.weekdays();
        draft.toggle_weekday(werdy_core::Weekday::Friday);
        state.save_deed(Some(id), &draft)?;
        state.save_to(&store);
        let saved = started(&store)?;
        let deed = saved
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .ok_or("missing deed")?;
        assert!(deed.is_due_on(today()?, &saved.data.settings.calendar, &saved.data.marks));
        assert_eq!(
            deed.rule_on(later).map(|rule| &rule.schedule),
            Some(&draft.schedule)
        );
        assert_eq!(
            saved.data.names.get(&id),
            Some(&werdy_store::DeedName::Text("Friday reading".to_owned()))
        );
        Ok(())
    }

    #[test]
    fn support_lock_blocks_deed_changes_and_preserves_marks() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let id = DeedId(1);
        state.data.cohort_locked_deeds.insert(id);
        state.tap(id, Tap::Done);
        assert_eq!(state.mark(id), Some(Mark::Done));
        let mut draft = state.draft_for(id).ok_or("missing deed draft")?;
        draft.name = "Student edit".to_owned();
        let before = state.data.clone();

        assert_eq!(
            state.save_deed(Some(id), &draft),
            Err(EditorError::LockedDeed)
        );
        assert_eq!(state.archive_deed(id), Err(EditorError::LockedDeed));
        assert_eq!(
            state.delete_deed_confirmed(id, true),
            Err(EditorError::LockedDeed)
        );
        assert!(state.data == before);

        state.data.cohort_locked_deeds.remove(&id);
        state.update_today(today()?.next()?);
        state.archive_deed(id)?;
        state.data.cohort_locked_deeds.insert(id);
        let archived = state.data.clone();
        assert_eq!(state.restore_deed(id), Err(EditorError::LockedDeed));
        assert!(state.data == archived);
        Ok(())
    }

    #[test]
    fn restoring_an_unlocked_support_starter_keeps_the_local_score_single() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let personal = DeedId(1);
        let support = state.save_deed(
            None,
            &EditorDraft {
                name: "Support reading".into(),
                ..EditorDraft::default()
            },
        )?;
        for id in [personal, support] {
            state.data.starter_keys.insert(id, "quran_reading".into());
        }
        state.data.deed_keys.insert(
            support,
            werdy_store::DeedKey {
                install: "cohort_mentor".into(),
                sequence: 1,
            },
        );
        state.tap(personal, Tap::Done);
        state.archive_deed(support)?;
        let today = today()?;
        let tomorrow = today.next()?;
        let before = werdy_core::score(&state.data.records(), &[today], tomorrow)?;

        assert_eq!(
            state.restore_deed(support),
            Err(EditorError::StarterAlreadyTracked)
        );
        state.restore_selected_deeds(&BTreeSet::from(["quran_reading".into()]))?;
        assert_eq!(
            werdy_core::score(&state.data.records(), &[today], tomorrow)?,
            before
        );
        assert_eq!(state.mark(personal), Some(Mark::Done));

        state.update_today(tomorrow);
        state.archive_deed(personal)?;
        state.restore_deed(support)?;
        assert!(
            !state
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == support)
                .ok_or("missing Support deed")?
                .is_archived_on(tomorrow)
        );
        assert_eq!(state.data.marks[&(personal, today)].mark, Mark::Done);
        Ok(())
    }

    #[test]
    fn restoring_a_personal_starter_beside_an_active_support_copy_keeps_one_due() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let personal = DeedId(1);
        let support = state.save_deed(
            None,
            &EditorDraft {
                name: "Support reading".into(),
                ..EditorDraft::default()
            },
        )?;
        for id in [personal, support] {
            state.data.starter_keys.insert(id, "quran_reading".into());
        }
        state.data.deed_keys.insert(
            support,
            werdy_store::DeedKey {
                install: "cohort_mentor".into(),
                sequence: 1,
            },
        );
        state.archive_deed(personal)?;
        let tomorrow = today()?.next()?;
        state.update_today(tomorrow);
        let due_tomorrow = |state: &AppState| {
            state
                .data
                .deeds
                .iter()
                .filter(|deed| [personal, support].contains(&deed.id))
                .filter(|deed| {
                    deed.is_due_on(tomorrow, &state.data.settings.calendar, &state.data.marks)
                })
                .count()
        };

        assert_eq!(
            state.restore_deed(personal),
            Err(EditorError::StarterAlreadyTracked)
        );
        state.restore_selected_deeds(&BTreeSet::from(["quran_reading".into()]))?;
        assert_eq!(due_tomorrow(&state), 1);

        state.data.cohort_locked_deeds.insert(support);
        assert_eq!(
            state.restore_deed(personal),
            Err(EditorError::StarterAlreadyTracked)
        );
        assert_eq!(due_tomorrow(&state), 1);
        Ok(())
    }

    #[test]
    fn restoring_a_personal_starter_while_a_support_copy_is_briefly_archived_is_refused()
    -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let personal = DeedId(1);
        let today = today()?;
        let tomorrow = today.next()?;
        let rule = state.data.deeds[0]
            .rule_on(today)
            .ok_or("missing rule")?
            .clone();
        let support = state.data.next_deed_id();
        let mut support_deed = Deed::new(support, today, rule);
        // A restore synced from a phone already on tomorrow.
        support_deed.archive(today)?;
        support_deed.restore(tomorrow)?;
        state.data.deeds.push(support_deed);
        for id in [personal, support] {
            state.data.starter_keys.insert(id, "quran_reading".into());
        }
        state.data.deed_keys.insert(
            support,
            werdy_store::DeedKey {
                install: "cohort_mentor".into(),
                sequence: 1,
            },
        );
        state.archive_deed(personal)?;

        assert_eq!(
            state.restore_deed(personal),
            Err(EditorError::StarterAlreadyTracked)
        );
        state.update_today(tomorrow);
        let due = state
            .data
            .deeds
            .iter()
            .filter(|deed| [personal, support].contains(&deed.id))
            .filter(|deed| {
                deed.is_due_on(tomorrow, &state.data.settings.calendar, &state.data.marks)
            })
            .count();
        assert_eq!(due, 1);
        Ok(())
    }

    #[test]
    fn restoring_a_personal_starter_before_a_support_copy_starts_keeps_one_due() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let personal = DeedId(1);
        let today = today()?;
        let tomorrow = today.next()?;
        let rule = state.data.deeds[0]
            .rule_on(today)
            .ok_or("missing rule")?
            .clone();
        let support = state.data.next_deed_id();
        state.data.deeds.push(Deed::new(support, tomorrow, rule));
        for id in [personal, support] {
            state.data.starter_keys.insert(id, "quran_reading".into());
        }
        state.data.deed_keys.insert(
            support,
            werdy_store::DeedKey {
                install: "cohort_mentor".into(),
                sequence: 1,
            },
        );
        state.archive_deed(personal)?;

        assert_eq!(
            state.restore_deed(personal),
            Err(EditorError::StarterAlreadyTracked)
        );
        state.update_today(tomorrow);
        let due = state
            .data
            .deeds
            .iter()
            .filter(|deed| [personal, support].contains(&deed.id))
            .filter(|deed| {
                deed.is_due_on(tomorrow, &state.data.settings.calendar, &state.data.marks)
            })
            .count();
        assert_eq!(due, 1);
        Ok(())
    }

    #[test]
    fn archive_restore_and_confirmed_delete_change_due_days_and_remove_marks() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let id = DeedId(1);
        state.tap(id, Tap::Done);
        let archived = today()?.next()?;
        state.update_today(archived);
        state.archive_deed(id)?;
        state.save_to(&store);
        assert!(!state.data.deeds[0].is_due_on(
            archived,
            &state.data.settings.calendar,
            &state.data.marks
        ));
        let restored = archived.next()?;
        state.update_today(restored);
        state.restore_deed(id)?;
        state.save_to(&store);
        let loaded = started(&store)?;
        let deed = &loaded.data.deeds[0];
        assert!(deed.is_due_on(today()?, &loaded.data.settings.calendar, &loaded.data.marks));
        assert!(!deed.is_due_on(archived, &loaded.data.settings.calendar, &loaded.data.marks));
        assert!(deed.is_due_on(restored, &loaded.data.settings.calendar, &loaded.data.marks));
        assert_eq!(
            state.delete_deed_confirmed(id, false),
            Err(EditorError::DeleteNotConfirmed)
        );
        assert!(state.data.marks.contains_key(&(id, today()?)));
        state.delete_deed_confirmed(id, true)?;
        state.save_to(&store);
        let loaded = started(&store)?;
        assert!(!loaded.data.deeds.iter().any(|deed| deed.id == id));
        assert!(!loaded.data.marks.keys().any(|(deed_id, _)| *deed_id == id));
        assert!(!loaded.data.names.contains_key(&id));
        Ok(())
    }

    #[test]
    fn stale_tab_cannot_restore_marks_for_a_deleted_deed() -> TestResult {
        let store = MemoryStore::default();
        let mut deleting = started(&store)?;
        let mut stale = started(&store)?;
        let id = DeedId(1);
        deleting.delete_deed_confirmed(id, true)?;
        deleting.save_to(&store);
        stale.tap(id, Tap::Done);
        stale.save_to(&store);

        let saved = started(&store)?;
        assert!(!saved.data.deeds.iter().any(|deed| deed.id == id));
        assert!(!saved.data.marks.keys().any(|(deed_id, _)| *deed_id == id));
        Ok(())
    }

    #[derive(Default)]
    struct FailOnceStore {
        inner: MemoryStore,
        fail_next: Cell<bool>,
        held_deed_ids: std::cell::RefCell<BTreeSet<DeedId>>,
    }

    impl Store for FailOnceStore {
        fn held_deed_ids(&self) -> BTreeSet<DeedId> {
            self.held_deed_ids.borrow().clone()
        }

        fn load(&self) -> Result<Option<OwnerData>, StoreError> {
            self.inner.load()
        }

        fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
            if self.fail_next.replace(false) {
                Err(StoreError::Backend("test".to_owned()))
            } else {
                self.inner.save(data)
            }
        }
    }

    #[test]
    fn failed_deed_save_retry_keeps_another_tabs_deed_and_mark() -> TestResult {
        let store = FailOnceStore::default();
        let mut first = started(&store)?;
        let mut second = started(&store)?;
        let local = first.save_deed(
            None,
            &EditorDraft {
                name: "Local".to_owned(),
                ..EditorDraft::default()
            },
        )?;
        first.tap(local, Tap::Missed);
        store.fail_next.set(true);
        first.save_to(&store);
        assert_eq!(first.save_status, SaveStatus::SaveFailed);
        let other = second.save_deed(
            None,
            &EditorDraft {
                name: "Other".to_owned(),
                ..EditorDraft::default()
            },
        )?;
        second.tap(other, Tap::Done);
        second.save_to(&store);
        first.save_to(&store);
        let saved = started(&store)?;
        assert_eq!(
            saved.data.names.get(&other),
            Some(&werdy_store::DeedName::Text("Other".to_owned()))
        );
        assert_eq!(saved.mark(other), Some(Mark::Done));
        let local_id = saved
            .data
            .names
            .iter()
            .find_map(|(id, name)| {
                (name == &werdy_store::DeedName::Text("Local".to_owned())).then_some(*id)
            })
            .ok_or("missing local deed")?;
        assert_ne!(local_id, other);
        assert_eq!(saved.mark(local_id), Some(Mark::Missed));
        Ok(())
    }

    #[test]
    fn local_edit_does_not_undo_another_tabs_delete() -> TestResult {
        let store = MemoryStore::default();
        let mut deleting = started(&store)?;
        let mut editing = started(&store)?;
        deleting.delete_deed_confirmed(DeedId(5), true)?;
        deleting.save_to(&store);
        let mut draft = editing.draft_for(DeedId(1)).ok_or("missing draft")?;
        draft.name = "Changed".to_owned();
        editing.save_deed(Some(DeedId(1)), &draft)?;
        editing.save_to(&store);
        assert!(
            !started(&store)?
                .data
                .deeds
                .iter()
                .any(|deed| deed.id == DeedId(5))
        );
        Ok(())
    }

    #[test]
    fn deleting_unsaved_deed_does_not_delete_another_tabs_new_deed() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        let mut second = started(&store)?;
        let unused = first.save_deed(
            None,
            &EditorDraft {
                name: "Unused".to_owned(),
                ..EditorDraft::default()
            },
        )?;
        first.delete_deed_confirmed(unused, true)?;
        let other = second.save_deed(
            None,
            &EditorDraft {
                name: "Other".to_owned(),
                ..EditorDraft::default()
            },
        )?;
        second.save_to(&store);
        first.save_to(&store);
        assert_eq!(
            started(&store)?.data.names.get(&other),
            Some(&werdy_store::DeedName::Text("Other".to_owned()))
        );
        Ok(())
    }

    #[test]
    fn deleting_highest_id_does_not_attach_stale_mark_to_new_deed() -> TestResult {
        let store = MemoryStore::default();
        let mut deleting = started(&store)?;
        let mut stale = started(&store)?;
        deleting.delete_deed_confirmed(DeedId(5), true)?;
        deleting.save_to(&store);
        let new_id = deleting.save_deed(
            None,
            &EditorDraft {
                name: "New".to_owned(),
                ..EditorDraft::default()
            },
        )?;
        deleting.save_to(&store);
        stale.tap(DeedId(5), Tap::Done);
        stale.save_to(&store);
        let saved = started(&store)?;
        assert_ne!(new_id, DeedId(5));
        assert!(!saved.data.marks.keys().any(|(id, _)| *id == new_id));
        Ok(())
    }

    #[test]
    fn unchanged_starter_name_stays_a_key() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let mut draft = state.draft_for(DeedId(1)).ok_or("missing draft")?;
        draft.name = "Translated name".to_owned();
        draft.original_name = Some(draft.name.clone());
        state.save_deed(Some(DeedId(1)), &draft)?;
        state.save_to(&store);
        assert!(matches!(
            started(&store)?.deed_name(DeedId(1)),
            Some(werdy_store::DeedName::Key(_))
        ));
        Ok(())
    }

    #[test]
    fn target_edit_converts_todays_mark_and_keeps_past_mark() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let id = DeedId(1);
        state.tap(id, Tap::Done);
        state.save_to(&store);
        let past = today()?;
        state.update_today(past.next()?);
        state.tap(id, Tap::Done);
        let mut draft = state.draft_for(id).ok_or("missing draft")?;
        draft.target_enabled = true;
        draft.target_amount = 5;
        state.save_deed(Some(id), &draft)?;
        assert_eq!(state.mark(id), Some(Mark::Count(5)));
        assert_eq!(state.data.marks[&(id, past)].mark, Mark::Done);
        state.save_to(&store);
        assert_eq!(
            started(&store)?.data.marks[&(id, past.next()?)].mark,
            Mark::Count(5)
        );
        Ok(())
    }

    #[test]
    fn editor_validation_keeps_bad_changes_out_of_state() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let original = state.data.clone();
        assert_eq!(
            state.save_deed(None, &EditorDraft::default()),
            Err(EditorError::EmptyName)
        );
        let mut draft = EditorDraft {
            name: "Reading".to_owned(),
            ..EditorDraft::default()
        };
        draft.weekdays();
        assert_eq!(state.save_deed(None, &draft), Err(EditorError::NoWeekday));
        assert_eq!(state.data, original);
        Ok(())
    }

    #[test]
    fn a_tap_sets_the_mark_and_a_second_tap_clears_it() {
        assert_eq!(tapped(None, Tap::Done), Some(Mark::Done));
        assert_eq!(tapped(Some(Mark::Done), Tap::Done), None);
        assert_eq!(
            tapped(None, Tap::Partial),
            Some(Mark::partial_without_target())
        );
        assert_eq!(
            tapped(Some(Mark::partial_without_target()), Tap::Partial),
            None
        );
        assert_eq!(tapped(Some(Mark::Missed), Tap::Missed), None);
    }

    #[test]
    fn a_tap_on_another_button_switches_the_mark() {
        assert_eq!(tapped(Some(Mark::Done), Tap::Missed), Some(Mark::Missed));
        assert_eq!(
            tapped(Some(Mark::Count(3)), Tap::Missed),
            Some(Mark::Missed)
        );
        assert_eq!(tapped(Some(Mark::Count(0)), Tap::Missed), None);
    }

    #[test]
    fn done_on_a_counted_deed_stores_the_target_and_a_second_tap_clears_it() {
        // ADR 0040: done stores the target as the count.
        assert_eq!(tapped_counted(None, Tap::Done, 100), Some(Mark::Count(100)));
        assert_eq!(
            tapped_counted(Some(Mark::Count(40)), Tap::Done, 100),
            Some(Mark::Count(100))
        );
        assert_eq!(
            tapped_counted(Some(Mark::Missed), Tap::Done, 100),
            Some(Mark::Count(100))
        );
        // A count at or above the target already shows as done, so a tap clears it.
        assert_eq!(tapped_counted(Some(Mark::Count(100)), Tap::Done, 100), None);
        assert_eq!(tapped_counted(Some(Mark::Count(120)), Tap::Done, 100), None);
    }

    #[test]
    fn missed_on_a_counted_deed_stores_missed_and_a_second_tap_clears_it() {
        assert_eq!(tapped_counted(None, Tap::Missed, 100), Some(Mark::Missed));
        assert_eq!(
            tapped_counted(Some(Mark::Count(120)), Tap::Missed, 100),
            Some(Mark::Missed)
        );
        assert_eq!(tapped_counted(Some(Mark::Missed), Tap::Missed, 100), None);
        assert_eq!(tapped_counted(Some(Mark::Count(0)), Tap::Missed, 100), None);
    }

    #[test]
    fn done_or_missed_with_the_count_field_open_sets_the_mark_and_never_clears_it() {
        // #353: the typed draft gives way to the tapped button, even when that
        // button already showed as on when the field opened.
        for (current, done, missed) in [
            (None, Mark::Count(100), Mark::Missed),
            (Some(Mark::Count(0)), Mark::Count(100), Mark::Count(0)),
            (Some(Mark::Count(40)), Mark::Count(100), Mark::Missed),
            (Some(Mark::Count(100)), Mark::Count(100), Mark::Missed),
            (Some(Mark::Count(150)), Mark::Count(150), Mark::Missed),
            (Some(Mark::Missed), Mark::Count(100), Mark::Missed),
        ] {
            assert_eq!(
                set_counted(current, Tap::Done, 100),
                Some(done),
                "{current:?}"
            );
            assert_eq!(
                set_counted(current, Tap::Missed, 100),
                Some(missed),
                "{current:?}"
            );
        }
    }

    #[test]
    fn set_counted_leaves_partial_alone() {
        assert_eq!(
            set_counted(Some(Mark::Count(40)), Tap::Partial, 100),
            Some(Mark::Count(40))
        );
        assert_eq!(set_counted(None, Tap::Partial, 100), None);
    }

    #[test]
    fn counted_buttons_show_as_on_by_count_against_target() {
        for (mark, done, missed) in [
            (None, false, false),
            (Some(Mark::Count(0)), false, true),
            (Some(Mark::Missed), false, true),
            (Some(Mark::Count(99)), false, false),
            (Some(Mark::Count(100)), true, false),
            (Some(Mark::Count(120)), true, false),
        ] {
            assert_eq!(is_on_counted(mark, Tap::Done, 100), done, "{mark:?}");
            assert_eq!(is_on_counted(mark, Tap::Missed, 100), missed, "{mark:?}");
        }
    }

    #[test]
    fn typed_count_accepts_only_whole_numbers_in_range() {
        use super::parse_count;
        // Boundaries: empty, whitespace, zero, max, overflow, signs, decimals, Arabic digits.
        for (text, expected) in [
            ("", None),
            ("   ", None),
            (" 7 ", Some(7)),
            ("0", Some(0)),
            ("٠١٢٣٤٥٦٧٨٩", Some(123456789)),
            ("١0٢", Some(102)),
            ("4294967295", Some(u32::MAX)),
            ("4294967296", None),
            ("99999999999999999999999999", None),
            ("-1", None),
            ("+1", None),
            ("1.5", None),
            ("1e2", None),
            ("1 2", None),
        ] {
            assert_eq!(parse_count(text), expected, "{text:?}");
        }
    }

    #[test]
    fn typed_count_keeps_the_real_number_and_scores_capped_at_one() -> TestResult {
        use werdy_core::{Deed, DeedRule, Target};
        // ADR 0040: 120 of 100 stays 120 but is worth one; 0 is an explicit miss.
        for (count, value) in [(0, 0.0), (1, 0.01), (99, 0.99), (100, 1.0), (120, 1.0)] {
            let store = MemoryStore::default();
            let mut state = started(&store)?;
            let id = state.data.deeds[0].id;
            let rule = DeedRule {
                target: Some(Target::new(100, "times")?),
                ..state.data.deeds[0]
                    .rule_on(today()?)
                    .ok_or("missing rule")?
                    .clone()
            };
            state.data.deeds[0] = Deed::new(id, today()?, rule.clone());
            assert!(state.type_count(id, &count.to_string()));
            assert_eq!(state.mark(id), Some(Mark::Count(count)));
            assert_eq!(state.mark(id).map(|mark| mark.value(&rule)), Some(value));
            state.save_to(&store);
            let restored = AppState::start(&store, today()?, slot_order());
            assert_eq!(restored.mark(id), Some(Mark::Count(count)));
        }
        Ok(())
    }

    #[test]
    fn invalid_typed_count_keeps_old_mark() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let id = state.data.deeds[0].id;
        assert!(state.type_count(id, "1"));
        for text in ["", "-1", "1.5", "4294967296"] {
            assert!(!state.type_count(id, text));
            assert_eq!(state.mark(id), Some(Mark::Count(1)));
        }
        assert!(state.type_count(id, "4294967295"));
        assert_eq!(state.mark(id), Some(Mark::Count(u32::MAX)));
        Ok(())
    }

    #[test]
    fn only_the_matching_button_shows_as_on() {
        assert!(is_on(Some(Mark::Done), Tap::Done));
        assert!(!is_on(Some(Mark::Done), Tap::Partial));
        assert!(is_on(Some(Mark::partial_without_target()), Tap::Partial));
        assert!(is_on(Some(Mark::Count(0)), Tap::Missed));
        assert!(!is_on(None, Tap::Missed));
    }

    #[test]
    fn first_run_opens_setup_without_adding_deeds() -> TestResult {
        let store = MemoryStore::default();
        let state = AppState::start(&store, today()?, slot_order());
        assert_eq!(state.screen, Screen::FirstRunSets);
        assert!(state.data.deeds.is_empty());
        assert_eq!(state.save_status, SaveStatus::Saved);
        assert_eq!(store.load()?, None);
        Ok(())
    }

    #[test]
    fn first_run_next_keeps_a_typed_deed_that_was_not_added() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        state.finish_first_run_own_deeds("Morning walk", "any_time")?;
        assert_eq!(state.screen, Screen::FirstRunLocation);
        assert_eq!(state.data.first_run.own_deed_ids.len(), 1);
        let id = *state
            .data
            .first_run
            .own_deed_ids
            .iter()
            .next()
            .ok_or("no deed")?;
        assert_eq!(
            state.deed_name(id),
            Some(&werdy_store::DeedName::Text("Morning walk".to_owned()))
        );
        Ok(())
    }

    #[test]
    fn first_run_next_with_an_empty_box_adds_nothing() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        state.finish_first_run_own_deeds("   ", "any_time")?;
        assert_eq!(state.screen, Screen::FirstRunLocation);
        assert!(state.data.first_run.own_deed_ids.is_empty());
        Ok(())
    }

    #[test]
    fn first_run_next_stays_when_the_typed_deed_is_refused() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        assert!(
            state
                .finish_first_run_own_deeds("Walk", "no_such_slot")
                .is_err()
        );
        assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
        assert!(state.data.first_run.own_deed_ids.is_empty());
        Ok(())
    }

    #[test]
    fn first_run_watcher_routes_location_and_summary() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        state.continue_first_run_own_deeds();
        state.continue_first_run_location(true);
        assert_eq!(state.screen, Screen::FirstRunWatcher);
        state.back_first_run_watcher();
        assert_eq!(state.screen, Screen::FirstRunLocation);
        state.skip_first_run_location(true);
        assert_eq!(state.screen, Screen::FirstRunWatcher);
        state.continue_first_run_watcher();
        assert_eq!(state.screen, Screen::FirstRunSummary);
        state.back_first_run_summary(true);
        assert_eq!(state.screen, Screen::FirstRunWatcher);
        Ok(())
    }

    #[test]
    fn first_run_without_accounts_skips_watcher() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        state.continue_first_run_own_deeds();
        state.continue_first_run_location(false);
        assert_eq!(state.screen, Screen::FirstRunSummary);
        state.back_first_run_summary(false);
        assert_eq!(state.screen, Screen::FirstRunLocation);
        state.skip_first_run_location(false);
        assert_eq!(state.screen, Screen::FirstRunSummary);
        Ok(())
    }

    #[test]
    fn first_run_watcher_step_survives_restart() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        state.continue_first_run_sets();
        state.continue_first_run_own_deeds();
        state.continue_first_run_location(true);
        state.save_to(&store);
        let resumed = AppState::start(&store, today()?, slot_order());
        assert_eq!(resumed.screen, Screen::FirstRunWatcher);
        assert_eq!(resumed.data.first_run.step, "watcher");
        Ok(())
    }

    #[test]
    fn first_run_watch_only_removes_all_sets_and_own_deeds() -> TestResult {
        let mut empty = AppState::start(&MemoryStore::default(), today()?, slot_order());
        empty.watch_only_first_run()?;
        assert!(empty.data.deeds.is_empty());
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        pick_first_run_sets(&mut state, &["five_prayers", "fasting_seasons"])?;
        assert!(state.data.chosen_sets.contains("five_prayers"));
        assert!(state.data.chosen_sets.contains("fasting_seasons"));
        state.add_first_run_deed("Walk", "morning")?;
        state.save_to(&store);
        state.back_first_run_own_deeds();
        assert_eq!(state.screen, Screen::FirstRunSets);
        state.watch_only_first_run()?;
        assert!(state.data.first_run_complete);
        assert_eq!(state.screen, Screen::Settings);
        assert!(state.data.chosen_sets.is_empty());
        assert!(state.data.deeds.is_empty());
        state.save_to(&store);
        assert_eq!(state.save_status, SaveStatus::Saved);
        let loaded = AppState::start(&store, today()?, slot_order());
        assert!(loaded.data.first_run_complete);
        assert!(loaded.data.chosen_sets.is_empty());
        assert!(loaded.data.deeds.is_empty());
        Ok(())
    }

    #[test]
    fn first_run_watch_only_keeps_marked_own_deeds() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        state.continue_first_run_sets();
        let id = state
            .add_first_run_deed("Walk", "morning")?
            .ok_or("missing deed")?;
        state.tap(id, Tap::Done);
        state.back_first_run_own_deeds();
        state.watch_only_first_run()?;
        state.save_to(&store);
        let loaded = AppState::start(&store, today()?, slot_order());
        assert!(loaded.data.first_run_complete);
        assert!(loaded.data.deeds.iter().any(|deed| deed.id == id));
        assert_eq!(loaded.mark(id), Some(Mark::Done));
        Ok(())
    }

    #[test]
    fn first_run_watch_only_rolls_back_all_changes_on_error() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
        state.add_first_run_deed("Walk", "morning")?;
        state.back_first_run_own_deeds();
        state.data.chosen_sets.insert("unknown_set".into());
        let previous = state.clone();
        assert_eq!(state.watch_only_first_run(), Err(EditorError::RuleChange));
        assert_eq!(state.data, previous.data);
        assert_eq!(state.screen, previous.screen);
        assert_eq!(state.deed_changes, previous.deed_changes);
        assert_eq!(state.sets_dirty, previous.sets_dirty);
        assert_eq!(state.first_run_dirty, previous.first_run_dirty);
        Ok(())
    }

    #[test]
    fn finishing_old_setup_preserves_the_friday_prayer_schedule() -> TestResult {
        let thursday = WerdyDay::new(2026, 12, 10)?;
        let friday = thursday.next()?;
        let last_friday = WerdyDay::new(2026, 12, 4)?;
        let next_friday = WerdyDay::new(2026, 12, 18)?;
        for (upgrade_day, marked_history) in [(thursday, false), (thursday, true), (friday, false)]
        {
            let mut old = old_dhuhr_sheet(last_friday);
            old.first_run_complete = false;
            let dhuhr = starter_id(&old, "dhuhr_on_time")?;
            if marked_history {
                old.marks.insert(
                    (dhuhr, last_friday),
                    werdy_core::MarkEntry::new(Mark::Done, last_friday),
                );
            }
            old.chosen_sets.insert("five_prayers".into());
            old.first_run.setup_deed_ids.insert(dhuhr);
            let store = MemoryStore::default();
            store.save(&old)?;
            let mut state = AppState::start(&store, upgrade_day, slot_order());
            state.apply_friday_jumuah(&store, &BTreeSet::new());
            let jumuah = starter_id(&state.data, "jumuah_prayer")?;
            assert!(state.data.first_run.setup_deed_ids.contains(&jumuah));
            state.finish_first_run(Screen::Sheet);
            state.save_to(&store);

            let saved = store.load()?.ok_or("missing completed setup")?;
            for day in [last_friday, friday, next_friday] {
                let due: Vec<_> = saved
                    .deeds
                    .iter()
                    .filter(|deed| deed.is_due_on(day, &saved.settings.calendar, &saved.marks))
                    .map(|deed| deed.id)
                    .collect();
                let expected = if (day == last_friday && marked_history)
                    || (upgrade_day == friday && day <= friday)
                {
                    dhuhr
                } else {
                    jumuah
                };
                assert_eq!(due, [expected], "Friday {day:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn first_run_old_save_redates_only_unmarked_active_setup_deeds() -> TestResult {
        let store = MemoryStore::default();
        let start = today()?;
        let mut state = AppState::start(&store, start, slot_order());
        let outside = state.save_deed(
            None,
            &EditorDraft {
                name: "Outside setup".into(),
                ..EditorDraft::default()
            },
        )?;
        pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
        let own = state
            .add_first_run_deed("Walk", "morning")?
            .ok_or("missing own deed")?;
        let marked = state
            .add_first_run_deed("Read", "night")?
            .ok_or("missing marked deed")?;
        state.tap(marked, Tap::Done);
        let archived = state
            .add_first_run_deed("Rest", "night")?
            .ok_or("missing archived deed")?;
        state.archive_deed(archived)?;
        let setup_ids = state.data.first_run.setup_deed_ids.clone();
        state.data.first_run.setup_deed_ids.clear();
        state.save_to(&store);
        assert_eq!(state.save_status, SaveStatus::Saved);
        assert!(
            store
                .load()?
                .ok_or("missing old save")?
                .first_run
                .setup_deed_ids
                .is_empty()
        );
        let mut loaded = AppState::start(&store, start, slot_order());
        assert_eq!(loaded.data.first_run.setup_deed_ids, setup_ids);
        assert!(loaded.first_run_dirty);
        loaded.save_to(&store);
        assert_eq!(loaded.save_status, SaveStatus::Saved);
        assert_eq!(
            store
                .load()?
                .ok_or("missing recovered save")?
                .first_run
                .setup_deed_ids,
            setup_ids
        );
        let next = start.next()?;
        loaded.update_today(next);
        assert_eq!(
            loaded
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == own)
                .ok_or("missing own deed")?
                .created_on(),
            next
        );
        for deed in &loaded.data.deeds {
            let expected = if [outside, marked, archived].contains(&deed.id) {
                start
            } else {
                next
            };
            assert_eq!(deed.created_on(), expected, "deed {:?}", deed.id);
        }
        assert_eq!(loaded.data.first_run.setup_deed_ids, setup_ids);
        loaded.save_to(&store);
        assert_eq!(loaded.save_status, SaveStatus::Saved);
        let saved = store.load()?.ok_or("missing saved data")?;
        assert_eq!(saved.first_run.setup_deed_ids, setup_ids);
        assert_eq!(saved.deeds, loaded.data.deeds);
        Ok(())
    }

    #[test]
    fn first_run_old_save_added_deeds_do_not_block_redating() -> TestResult {
        for source in ["start", "reload", "sync"] {
            let store = MemoryStore::default();
            let start = today()?;
            let mut state = AppState::start(&store, start, slot_order());
            let outside = state.save_deed(
                None,
                &EditorDraft {
                    name: "Outside setup".into(),
                    ..EditorDraft::default()
                },
            )?;
            pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
            state.add_first_run_deed("Walk", "morning")?;
            let marked = state
                .add_first_run_deed("Read", "night")?
                .ok_or("missing marked deed")?;
            state.tap(marked, Tap::Done);
            let mut setup_ids = state.data.first_run.setup_deed_ids.clone();
            state.data.first_run.setup_deed_ids.clear();
            state.save_to(&store);
            assert_eq!(state.save_status, SaveStatus::Saved);

            let mut loaded = if source == "start" {
                AppState::start(&store, start, slot_order())
            } else {
                let mut loaded = AppState::start(&MemoryStore::default(), start, slot_order());
                if source == "reload" {
                    loaded.reload_from(&store);
                } else {
                    loaded.accept_sync(store.load()?.ok_or("missing old save")?, &BTreeSet::new());
                }
                loaded
            };
            assert!(!loaded.data.first_run_complete);
            let new = loaded
                .add_first_run_deed("Rest", "night")?
                .ok_or("missing new deed")?;
            setup_ids.insert(new);
            loaded.toggle_set("ramadan")?;
            setup_ids.extend(loaded.data.starter_keys.keys().copied());
            let next = start.next()?;
            loaded.update_today(next);
            loaded.finish_first_run(Screen::Sheet);
            loaded.save_to(&store);
            assert_eq!(loaded.save_status, SaveStatus::Saved);
            let saved = AppState::start(&store, next, slot_order());
            assert!(saved.data.first_run_complete);
            for id in setup_ids.iter().copied().chain([outside]) {
                let deed = saved
                    .data
                    .deeds
                    .iter()
                    .find(|deed| deed.id == id)
                    .ok_or("missing saved deed")?;
                let expected = if [outside, marked].contains(&id) {
                    start
                } else {
                    werdy_core::first_markable_day(next)
                };
                assert_eq!(deed.created_on(), expected, "{source}: deed {id:?}");
            }
            assert_eq!(saved.data.marks[&(marked, start)].mark, Mark::Done);
        }
        Ok(())
    }

    #[test]
    fn first_run_full_path_counts_live_deeds_and_finishes_on_current_day() -> TestResult {
        let start = today()?;
        let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
        assert_eq!(state.screen, Screen::FirstRunSets);
        pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
        assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
        state.back_first_run_own_deeds();
        assert_eq!(state.screen, Screen::FirstRunSets);
        state.continue_first_run_sets();
        let own = state
            .add_first_run_deed("Walk", "night")?
            .ok_or("missing deed")?;
        state.continue_first_run_own_deeds();
        assert_eq!(state.screen, Screen::FirstRunLocation);
        state.continue_first_run_location(false);
        assert_eq!(state.screen, Screen::FirstRunSummary);
        let rows = state.first_run_summary_rows()?;
        assert_eq!(
            rows,
            vec![
                ("five_prayers".to_owned(), 6),
                ("quran".to_owned(), 4),
                ("first-run-own-row".to_owned(), 1),
            ]
        );
        assert_eq!(
            rows.iter().map(|row| row.1).sum::<usize>(),
            state.data.deeds.len()
        );
        assert!(
            state
                .sheet()
                .slots
                .iter()
                .any(|slot| slot.rows.iter().any(|row| row.deed_id == own))
        );
        state.update_today(start.next()?);
        state.finish_first_run(Screen::Sheet);
        assert_eq!(state.screen, Screen::Sheet);
        assert!(
            state
                .data
                .deeds
                .iter()
                .all(|deed| deed.created_on() == werdy_core::first_markable_day(state.today))
        );
        Ok(())
    }

    #[test]
    fn first_run_sync_keeps_imported_deed_history_after_finish_and_restart() -> TestResult {
        let store = MemoryStore::default();
        let start = today()?;
        let finish = start.next()?;
        // Before the late sign up week, so only the imported deed is due.
        let created = WerdyDay::from_unix_days(start.days_since_unix_epoch() - 12)?;
        let changed = WerdyDay::from_unix_days(created.days_since_unix_epoch() + 3)?;
        let past_due = created.next()?;
        let mut state = AppState::start(&store, start, slot_order());
        pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
        let own_id = state
            .add_first_run_deed("Walk", "night")?
            .ok_or("missing own deed")?;
        state.continue_first_run_own_deeds();
        state.continue_first_run_location(true);
        assert_eq!(state.screen, Screen::FirstRunWatcher);
        let setup_ids: BTreeSet<_> = state.data.deeds.iter().map(|deed| deed.id).collect();
        assert!(setup_ids.contains(&own_id));
        state.save_to(&store);
        let mut state = AppState::start(&store, start, slot_order());
        assert_eq!(state.screen, Screen::FirstRunWatcher);
        assert_eq!(state.data.first_run.setup_deed_ids, setup_ids);
        state.update_today(finish);

        let imported_id = DeedId(state.data.next_deed_id().0);
        let first_rule = DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("health"),
            slot: SlotKey::new("morning"),
        };
        let mut imported = Deed::new(imported_id, created, first_rule.clone());
        let mut later_rule = first_rule.clone();
        later_rule.target = Some(Target::new(5, "page")?);
        imported.change_rule(changed, later_rule.clone())?;
        let mut synced = OwnerData::clone(&state.data);
        synced.deeds.push(imported);
        synced
            .names
            .insert(imported_id, werdy_store::DeedName::Text("Read".into()));
        synced.last_deed_id = imported_id.0;
        store.save(&synced)?;
        state.accept_sync(synced, &BTreeSet::new());
        assert_eq!(state.screen, Screen::FirstRunWatcher);
        state.finish_first_run(Screen::Sheet);
        state.save_to(&store);
        let mut resumed = AppState::start(&store, finish, slot_order());
        let imported = resumed
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == imported_id)
            .ok_or("missing imported deed")?;
        assert_eq!(imported.created_on(), created);
        assert_eq!(
            imported.rule_versions().collect::<Vec<_>>(),
            vec![(created, &first_rule), (changed, &later_rule)]
        );
        assert!(imported.is_due_on(
            past_due,
            &resumed.data.settings.calendar,
            &resumed.data.marks
        ));
        assert!(setup_ids.iter().all(|id| {
            resumed
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == *id)
                .is_some_and(|deed| deed.created_on() == werdy_core::first_markable_day(finish))
        }));
        resumed.viewing = past_due;
        assert_eq!(resumed.summary().missed, 1);
        Ok(())
    }

    #[test]
    fn first_run_summary_counts_weekday_deeds_when_not_due() -> TestResult {
        let day = WerdyDay::new(2026, 10, 27)?;
        let mut state = AppState::start(&MemoryStore::default(), day, slot_order());
        pick_first_run_sets(&mut state, &["fasting_seasons"])?;
        let fasting_id = *state
            .data
            .starter_keys
            .iter()
            .find_map(|(id, key)| (key == "fasting_monday_thursday").then_some(id))
            .ok_or("missing weekday deed")?;
        assert!(!sheet_ids(&state).contains(&fasting_id));
        let set = crate::editor_data::catalog()?
            .set("fasting_seasons")
            .ok_or("missing set")?
            .deeds
            .len();
        let rows = state.first_run_summary_rows()?;
        assert_eq!(rows, vec![("fasting_seasons".to_owned(), set)]);
        assert_eq!(
            rows.iter().map(|row| row.1).sum::<usize>(),
            state.data.deeds.len()
        );
        Ok(())
    }

    #[test]
    fn first_run_own_deeds_blank_remove_and_back_paths() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
        assert!(state.data.deeds.is_empty());
        assert_eq!(state.add_first_run_deed("   ", "any_time")?, None);
        let id = state
            .add_first_run_deed("Walk", "morning")?
            .ok_or("missing deed")?;
        let rule = state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .and_then(|deed| deed.rule_on(state.today))
            .ok_or("missing rule")?;
        assert_eq!(rule.schedule, werdy_core::Schedule::EveryDay);
        assert_eq!(rule.slot, werdy_core::SlotKey::new("morning"));
        assert!(rule.target.is_none());
        let store = MemoryStore::default();
        state.save_to(&store);
        state.remove_first_run_deed(id)?;
        assert!(!state.data.deeds.iter().any(|deed| deed.id == id));
        assert!(state.data.deleted_deeds.contains(&id));
        state.back_first_run_own_deeds();
        assert_eq!(state.screen, Screen::FirstRunSets);
        state.continue_first_run_sets();
        state.continue_first_run_own_deeds();
        state.back_first_run_location();
        assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
        state.continue_first_run_own_deeds();
        state.skip_first_run_location(false);
        state.back_first_run_summary(false);
        assert_eq!(state.screen, Screen::FirstRunLocation);
        Ok(())
    }

    #[test]
    fn first_run_restart_keeps_step_and_chosen_sets() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        pick_first_run_sets(&mut state, &["quran"])?;
        state.save_to(&store);
        let resumed = AppState::start(&store, today()?, slot_order());
        assert_eq!(resumed.screen, Screen::FirstRunOwnDeeds);
        assert_eq!(resumed.data.chosen_sets, BTreeSet::from(["quran".into()]));
        Ok(())
    }

    #[derive(Default)]
    struct CountingStore {
        inner: MemoryStore,
        writes: Cell<usize>,
    }

    impl Store for CountingStore {
        fn load(&self) -> Result<Option<OwnerData>, StoreError> {
            self.inner.load()
        }

        fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
            self.inner.save(data)?;
            self.writes.set(self.writes.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn first_run_tabs_adopt_saved_step_and_stop_writing() -> TestResult {
        let store = CountingStore::default();
        let mut initial = AppState::start(&store, today()?, slot_order());
        initial.toggle_first_run_set("quran")?;
        initial.save_to(&store);
        let mut first = AppState::start(&store, today()?, slot_order());
        let mut second = AppState::start(&store, today()?, slot_order());
        first.continue_first_run_sets();
        first.save_to(&store);
        second.set_language("en");
        let mut settled = false;
        for _ in 0..5 {
            let writes = store.writes.get();
            second.reload_from(&store);
            first.reload_from(&store);
            if store.writes.get() == writes {
                settled = true;
                break;
            }
        }
        assert!(settled, "tabs kept writing on reload");
        assert_eq!(first.screen, Screen::FirstRunOwnDeeds);
        assert_eq!(second.screen, first.screen);
        assert_eq!(second.data.chosen_sets, first.data.chosen_sets);
        assert_eq!(store.load()?.ok_or("missing data")?.settings.language, "en");
        let writes = store.writes.get();
        first.reload_from(&store);
        second.reload_from(&store);
        assert_eq!(store.writes.get(), writes);
        Ok(())
    }

    #[test]
    fn first_run_local_step_change_wins_on_reload() -> TestResult {
        let store = CountingStore::default();
        let mut initial = AppState::start(&store, today()?, slot_order());
        initial.toggle_first_run_set("quran")?;
        initial.save_to(&store);
        let mut local = AppState::start(&store, today()?, slot_order());
        let mut other = AppState::start(&store, today()?, slot_order());
        local.continue_first_run_sets();
        other.set_language("en");
        other.save_to(&store);
        local.reload_from(&store);
        assert_eq!(local.screen, Screen::FirstRunOwnDeeds);
        assert_eq!(local.data.first_run.step, "own_deeds");
        assert_eq!(
            store.load()?.ok_or("missing data")?.first_run.step,
            "own_deeds"
        );
        Ok(())
    }

    #[test]
    fn first_run_own_deed_survives_id_rebase_and_restart() -> TestResult {
        let store = MemoryStore::default();
        let mut first = AppState::start(&store, today()?, slot_order());
        let mut stale = AppState::start(&store, today()?, slot_order());
        first.continue_first_run_sets();
        stale.continue_first_run_sets();
        let first_id = first
            .add_first_run_deed("Walk", "morning")?
            .ok_or("missing first deed")?;
        first.save_to(&store);
        let old_id = stale
            .add_first_run_deed("Read", "night")?
            .ok_or("missing second deed")?;
        assert_eq!(old_id, first_id);
        stale.save_to(&store);
        let mut resumed = AppState::start(&store, today()?, slot_order());
        assert_eq!(resumed.screen, Screen::FirstRunOwnDeeds);
        let own_id = *resumed
            .data
            .first_run
            .own_deed_ids
            .iter()
            .next()
            .ok_or("missing saved own deed")?;
        assert_ne!(own_id, first_id);
        assert!(resumed.data.first_run.setup_deed_ids.contains(&own_id));
        assert!(!resumed.data.first_run.setup_deed_ids.contains(&old_id));
        resumed.remove_first_run_deed(own_id)?;
        resumed.save_to(&store);
        let after = AppState::start(&store, today()?, slot_order());
        assert!(!after.data.deeds.iter().any(|deed| deed.id == own_id));
        assert!(!after.data.first_run.setup_deed_ids.contains(&own_id));
        assert!(after.data.deeds.iter().any(|deed| deed.id == first_id));
        Ok(())
    }

    #[test]
    fn first_run_unknown_or_old_saved_step_opens_sets() -> TestResult {
        let store = MemoryStore::default();
        let mut data = OwnerData::default();
        // "level" and "extras" were steps before #422.
        for step in ["future_step", "level", "extras"] {
            data.first_run.step = step.to_owned();
            store.save(&data)?;
            assert_eq!(
                AppState::start(&store, today()?, slot_order()).screen,
                Screen::FirstRunSets
            );
        }
        Ok(())
    }

    #[test]
    fn first_run_saved_mid_level_resumes_with_its_sets() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        state.toggle_set("level_1")?;
        state.toggle_set("quran")?;
        state.data.first_run.pending_level = Some("level_1".to_owned());
        state.show_screen(Screen::FirstRunOwnDeeds);
        state.save_to(&store);
        let resumed = AppState::start(&store, today()?, slot_order());
        assert_eq!(resumed.screen, Screen::FirstRunOwnDeeds);
        assert_eq!(
            resumed.data.chosen_sets,
            BTreeSet::from(["level_1".into(), "quran".into()])
        );
        assert_quran_active_on_sheet(&resumed)
    }

    #[test]
    fn first_run_old_extras_save_shows_and_removes_its_level() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        state.toggle_set("level_1")?;
        state.toggle_set("five_prayers")?;
        state.data.first_run.step = "extras".to_owned();
        state.data.first_run.pending_level = Some("level_1".to_owned());
        state.save_to(&store);
        let mut resumed = AppState::start(&store, today()?, slot_order());
        assert_eq!(resumed.screen, Screen::FirstRunSets);
        resumed.toggle_first_run_set("level_1")?;
        assert_eq!(
            resumed.data.chosen_sets,
            BTreeSet::from(["five_prayers".into()])
        );
        assert_eq!(
            resumed.toggle_first_run_set("level_1"),
            Err(EditorError::RuleChange)
        );
        let catalog = werdy_data::builtin()?;
        assert_eq!(
            resumed
                .data
                .starter_keys
                .values()
                .cloned()
                .collect::<BTreeSet<_>>(),
            crate::starter::selected_deeds(&catalog, &resumed.data.chosen_sets)
        );
        Ok(())
    }

    #[test]
    fn first_run_set_removed_on_a_later_day_is_deleted_not_archived() -> TestResult {
        let store = MemoryStore::default();
        let first_day = today()?;
        let mut state = AppState::start(&store, first_day, slot_order());
        state.toggle_first_run_set("quran")?;
        state.save_to(&store);
        let quran_ids: Vec<_> = state.data.deeds.iter().map(|deed| deed.id).collect();
        assert_eq!(quran_ids.len(), 4);

        let mut next_day = AppState::start(&store, first_day.next()?, slot_order());
        assert_eq!(next_day.screen, Screen::FirstRunSets);
        next_day.toggle_first_run_set("quran")?;
        assert!(next_day.data.chosen_sets.is_empty());
        assert!(next_day.data.deeds.is_empty());
        assert!(next_day.data.first_run.setup_deed_ids.is_empty());
        for id in quran_ids {
            assert!(next_day.data.deleted_deeds.contains(&id));
        }
        Ok(())
    }

    #[test]
    fn first_run_set_removal_keeps_a_marked_setup_deed() -> TestResult {
        let store = MemoryStore::default();
        let first_day = today()?;
        let mut state = AppState::start(&store, first_day, slot_order());
        state.toggle_first_run_set("quran")?;
        let marked = *state
            .data
            .deeds
            .first()
            .map(|deed| &deed.id)
            .ok_or("no deed")?;
        state.tap(marked, Tap::Done);
        state.save_to(&store);

        let mut next_day = AppState::start(&store, first_day.next()?, slot_order());
        next_day.toggle_first_run_set("quran")?;
        let kept = next_day
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == marked)
            .ok_or("marked deed lost")?;
        assert!(kept.is_archived_on(next_day.today));
        assert_eq!(next_day.data.deeds.len(), 1);
        Ok(())
    }

    #[test]
    fn first_run_sets_step_adds_and_removes_ready_sets() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.toggle_first_run_set("quran")?;
        assert_eq!(state.screen, Screen::FirstRunSets);
        assert_eq!(state.data.chosen_sets, BTreeSet::from(["quran".into()]));
        assert_eq!(state.data.deeds.len(), 4);
        assert_eq!(
            state.data.first_run.setup_deed_ids.len(),
            state.data.deeds.len()
        );
        assert_quran_active_on_sheet(&state)?;
        let quran_ids: Vec<_> = state.data.deeds.iter().map(|deed| deed.id).collect();
        state.toggle_first_run_set("quran")?;
        assert!(state.data.chosen_sets.is_empty());
        assert!(state.data.deeds.is_empty());
        assert!(state.data.first_run.setup_deed_ids.is_empty());
        // Never saved, so they leave no tombstone to sync.
        for id in quran_ids {
            assert!(!state.data.deleted_deeds.contains(&id));
            assert!(!state.data.starter_keys.contains_key(&id));
        }
        Ok(())
    }

    #[test]
    fn first_run_sets_step_refuses_levels_unknown_sets_and_other_screens() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        for key in ["level_1", "levels_2_3", "level_advanced", "unknown_set"] {
            assert_eq!(
                state.toggle_first_run_set(key),
                Err(EditorError::RuleChange)
            );
        }
        state.continue_first_run_sets();
        assert_eq!(
            state.toggle_first_run_set("quran"),
            Err(EditorError::RuleChange)
        );
        assert!(state.data.chosen_sets.is_empty());
        assert!(state.data.deeds.is_empty());
        Ok(())
    }

    #[test]
    fn first_run_quran_only_path_has_four_quran_deeds() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        pick_first_run_sets(&mut state, &["quran"])?;
        state.continue_first_run_own_deeds();
        state.skip_first_run_location(true);
        state.continue_first_run_watcher();
        assert_eq!(state.screen, Screen::FirstRunSummary);
        assert_eq!(
            state.first_run_summary_rows()?,
            vec![("quran".to_owned(), 4)]
        );
        state.finish_first_run(Screen::Sheet);
        assert_eq!(state.screen, Screen::Sheet);
        assert_quran_active_on_sheet(&state)
    }

    /// Adds ready sets on the first run sets step, then opens own deeds.
    fn pick_first_run_sets(state: &mut AppState, keys: &[&str]) -> TestResult {
        for key in keys {
            state.toggle_first_run_set(key)?;
        }
        state.continue_first_run_sets();
        Ok(())
    }

    #[test]
    fn location_opened_from_the_sheet_returns_to_the_sheet() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.show_screen(Screen::Sheet);
        state.show_screen(Screen::FirstRunLocation);
        assert_eq!(state.location_return, Screen::Sheet);
        Ok(())
    }

    #[test]
    fn managed_location_still_returns_to_settings() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.finish_first_run(Screen::Settings);
        state.show_screen(Screen::FirstRunLocation);
        assert_eq!(state.location_return, Screen::Settings);
        state.show_screen(state.location_return);
        assert_eq!(state.screen, Screen::Settings);
        Ok(())
    }

    #[test]
    fn first_run_empty_sheet_opens_own_deeds_without_sets_or_deeds() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.continue_first_run_sets();
        assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
        assert!(state.data.deeds.is_empty());
        assert!(state.data.chosen_sets.is_empty());
        Ok(())
    }

    fn assert_quran_active_on_sheet(state: &AppState) -> TestResult {
        let catalog = werdy_data::builtin()?;
        let quran = catalog.set("quran").ok_or("missing Quran set")?;
        let sheet_ids: BTreeSet<_> = state
            .sheet()
            .slots
            .iter()
            .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
            .collect();
        for key in &quran.deeds {
            let id = *state
                .data
                .starter_keys
                .iter()
                .find(|(_, saved_key)| *saved_key == key)
                .map(|(id, _)| id)
                .ok_or("missing Quran deed")?;
            assert!(
                sheet_ids.contains(&id),
                "Quran deed {key} missing from sheet"
            );
            assert!(
                state
                    .data
                    .deeds
                    .iter()
                    .any(|deed| { deed.id == id && !deed.is_archived_on(state.today) })
            );
        }
        Ok(())
    }

    #[test]
    fn first_run_location_and_set_choice_survive_restart() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        assert_eq!(state.screen, Screen::FirstRunSets);
        state.continue_first_run_sets();
        let place = Location::new(
            Some("cairo".to_owned()),
            Some("EG".to_owned()),
            30.04,
            31.24,
        )
        .ok_or("bad test place")?;
        state.set_location(place)?;
        assert_eq!(
            state.data.settings.prayer_method,
            PrayerMethod::EgyptianGeneralAuthority
        );
        state.show_screen(Screen::SetPicker);
        state.toggle_set("five_prayers")?;
        state.save_to(&store);
        state.finish_first_run(Screen::Sheet);
        state.save_to(&store);

        let again = AppState::start(&store, today()?, slot_order());
        assert_eq!(again.screen, Screen::Sheet);
        assert_eq!(again.data.deeds.len(), 6);
        assert!(again.data.chosen_sets.contains("five_prayers"));
        assert_eq!(again.data.settings.location, state.data.settings.location);
        Ok(())
    }

    #[test]
    fn removing_set_keeps_unmarked_past_due_prayers_in_score() -> TestResult {
        let yesterday = today()?;
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, yesterday, slot_order());
        state.toggle_set("five_prayers")?;
        state.finish_first_run(Screen::Sheet);
        let id = *state.data.starter_keys.keys().next().ok_or("no prayer")?;
        state.tap(id, Tap::Done);
        state.save_to(&store);
        state.update_today(yesterday.next()?);
        state.show_previous_day();
        let before = state.summary();
        assert_eq!(before.done, 1);
        assert_eq!(before.missed, 4);
        state.toggle_set("five_prayers")?;
        state.save_to(&store);
        assert_eq!(state.summary(), before);
        assert_eq!(state.save_status, SaveStatus::Saved);
        assert_eq!(
            state
                .sheet_on_screen()
                .slots
                .iter()
                .map(|slot| slot.rows.len())
                .sum::<usize>(),
            5
        );
        let mut loaded = AppState::start(&store, state.today, slot_order());
        loaded.show_previous_day();
        assert_eq!(loaded.summary(), before);
        Ok(())
    }

    #[test]
    fn stale_set_add_rebases_after_custom_deed() -> TestResult {
        let store = MemoryStore::default();
        let mut custom = AppState::start(&store, today()?, slot_order());
        let mut stale = AppState::start(&store, today()?, slot_order());
        let custom_id = custom.save_deed(
            None,
            &EditorDraft {
                name: "Reading".to_owned(),
                ..EditorDraft::default()
            },
        )?;
        custom.tap(custom_id, Tap::Done);
        custom.save_to(&store);
        stale.toggle_set("five_prayers")?;
        let prayer_id = *stale.data.starter_keys.keys().next().ok_or("no prayer")?;
        stale.tap(prayer_id, Tap::Missed);
        stale.save_to(&store);
        let loaded = AppState::start(&store, today()?, slot_order());
        assert_eq!(loaded.data.deeds.len(), 7);
        assert_eq!(loaded.data.starter_keys.len(), 6);
        assert!(!loaded.data.starter_keys.contains_key(&custom_id));
        assert_eq!(loaded.data.marks[&(custom_id, today()?)].mark, Mark::Done);
        let rebased_prayer = loaded
            .data
            .starter_keys
            .iter()
            .find_map(|(id, key)| (key == "fajr_on_time").then_some(*id))
            .ok_or("missing Fajr")?;
        assert_ne!(rebased_prayer, custom_id);
        assert!(!loaded.data.first_run.setup_deed_ids.contains(&custom_id));
        assert_eq!(
            loaded.data.first_run.setup_deed_ids,
            loaded.data.starter_keys.keys().copied().collect()
        );
        assert_eq!(
            loaded.data.marks[&(rebased_prayer, today()?)].mark,
            Mark::Missed
        );
        Ok(())
    }

    #[test]
    fn stale_language_save_does_not_restore_deleted_starter_key() -> TestResult {
        let store = MemoryStore::default();
        let mut initial = AppState::start(&store, today()?, slot_order());
        initial.toggle_set("five_prayers")?;
        initial.save_to(&store);
        let id = *initial.data.starter_keys.keys().next().ok_or("no prayer")?;
        let mut deleting = AppState::start(&store, today()?, slot_order());
        let mut stale = AppState::start(&store, today()?, slot_order());
        deleting.delete_deed_confirmed(id, true)?;
        deleting.save_to(&store);
        stale.set_language("en");
        stale.save_to(&store);
        let saved = store.load()?.ok_or("no saved data")?;
        let loaded = werdy_store::from_json(&werdy_store::to_json(&saved)?)?;
        assert!(!loaded.starter_keys.contains_key(&id));
        assert!(!loaded.deeds.iter().any(|deed| deed.id == id));
        assert_eq!(loaded.settings.language, "en");
        Ok(())
    }

    #[test]
    fn stale_language_reload_does_not_restore_deleted_starter_key() -> TestResult {
        let store = MemoryStore::default();
        let mut initial = AppState::start(&store, today()?, slot_order());
        initial.toggle_set("five_prayers")?;
        initial.save_to(&store);
        let id = *initial.data.starter_keys.keys().next().ok_or("no prayer")?;
        let mut deleting = AppState::start(&store, today()?, slot_order());
        let mut stale = AppState::start(&store, today()?, slot_order());
        deleting.delete_deed_confirmed(id, true)?;
        deleting.save_to(&store);
        stale.set_language("en");
        stale.reload_from(&store);
        let saved = store.load()?.ok_or("no saved data")?;
        let loaded = werdy_store::from_json(&werdy_store::to_json(&saved)?)?;
        assert!(!loaded.starter_keys.contains_key(&id));
        assert!(!loaded.deeds.iter().any(|deed| deed.id == id));
        assert_eq!(loaded.settings.language, "en");
        Ok(())
    }

    #[test]
    fn finishing_setup_lets_the_week_before_the_finish_day_be_marked() -> TestResult {
        let start = today()?;
        let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
        state.toggle_set("five_prayers")?;
        let finish = start.next()?;
        state.update_today(finish);
        state.finish_first_run(Screen::Sheet);
        assert_eq!(state.summary().open, 5);
        let first = werdy_core::first_markable_day(finish);
        assert!(
            state
                .data
                .deeds
                .iter()
                .all(|deed| deed.created_on() == first)
        );
        let calendar = &state.data.settings.calendar;
        let due_on = |day| {
            state
                .data
                .deeds
                .iter()
                .filter(|deed| deed.is_due_on(day, calendar, &state.data.marks))
                .count()
        };
        assert_eq!(due_on(first), 5);
        assert_eq!(due_on(first.previous()?), 0);
        Ok(())
    }

    #[test]
    fn setup_day_moving_back_keeps_new_deeds_due() -> TestResult {
        let start = today()?;
        let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
        state.toggle_set("five_prayers")?;
        let earlier = start.previous()?;
        state.update_today(earlier);
        assert_eq!(state.summary().open, 5);
        assert!(
            state
                .data
                .deeds
                .iter()
                .all(|deed| deed.created_on() == earlier)
        );
        Ok(())
    }

    #[test]
    fn finishing_setup_does_not_restore_archived_deed() -> TestResult {
        let start = today()?;
        let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
        state.toggle_set("five_prayers")?;
        let id = *state.data.starter_keys.keys().next().ok_or("no prayer")?;
        state.archive_deed(id)?;
        state.finish_first_run(Screen::Sheet);
        assert_eq!(state.summary().open, 4);
        assert!(
            state
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .is_some_and(|deed| deed.is_archived_on(state.today))
        );
        Ok(())
    }

    #[test]
    fn older_prayer_sheet_migrates_without_duplicate_deeds() -> TestResult {
        let day = today()?;
        let mut old = five_prayers(day)?;
        old.deeds
            .retain(|d| old.starter_keys[&d.id] != "jumuah_prayer");
        old.names
            .retain(|id, _| old.starter_keys[id] != "jumuah_prayer");
        old.starter_keys.clear();
        old.chosen_sets.clear();
        for name in old.names.values_mut() {
            if let werdy_store::DeedName::Key(key) = name {
                *key = key.replacen("deed-", "starter-", 1);
            }
        }
        let id = old.deeds[0].id;
        old.set_mark(
            id,
            day,
            Some(werdy_core::MarkEntry::new(Mark::Done, day)),
            1,
        );
        let later = day.next()?;
        let mut changed_rule = old.deeds[0].rule_on(day).ok_or("no rule")?.clone();
        changed_rule.slot = werdy_core::SlotKey::new("morning");
        old.deeds[0].change_rule(later, changed_rule)?;
        let mut json: serde_json::Value = serde_json::from_str(&werdy_store::to_json(&old)?)?;
        json["schema_version"] = 6.into();
        json.as_object_mut()
            .ok_or("invalid file")?
            .remove("starter_keys");
        json.as_object_mut()
            .ok_or("invalid file")?
            .remove("chosen_sets");
        let store = MemoryStore::default();
        store.save(&werdy_store::from_json(&json.to_string())?)?;
        let mut state = AppState::start(&store, later, slot_order());
        assert!(state.data.chosen_sets.contains("five_prayers"));
        assert_eq!(state.data.starter_keys.len(), 5);
        state.toggle_set("five_prayers")?;
        state.save_to(&store);
        let mut state = AppState::start(&store, later, slot_order());
        assert!(!state.data.chosen_sets.contains("five_prayers"));
        state.toggle_set("five_prayers")?;
        assert_eq!(state.data.deeds.len(), 6);
        assert_eq!(state.data.marks[&(id, day)].mark, Mark::Done);
        assert_eq!(
            state.data.deeds[0].rule_on(later),
            old.deeds[0].rule_on(later)
        );
        Ok(())
    }

    #[test]
    fn skipping_location_clears_saved_place() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&store, today()?, slot_order());
        state.set_location(
            Location::new(None, Some("EG".to_owned()), 30.04, 31.24).ok_or("place")?,
        )?;
        state.clear_location();
        state.save_to(&store);
        assert!(store.load()?.ok_or("no data")?.settings.location.is_none());
        Ok(())
    }

    #[test]
    fn removing_one_overlapping_set_keeps_shared_deeds() -> TestResult {
        let catalog = werdy_data::builtin()?;
        let first = catalog
            .sets
            .iter()
            .find(|a| {
                catalog
                    .sets
                    .iter()
                    .any(|b| a.key != b.key && a.deeds.iter().any(|key| b.deeds.contains(key)))
            })
            .ok_or("no overlap")?;
        let second = catalog
            .sets
            .iter()
            .find(|b| first.key != b.key && first.deeds.iter().any(|key| b.deeds.contains(key)))
            .ok_or("no second set")?;
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.toggle_set(&first.key)?;
        state.toggle_set(&second.key)?;
        let shared = first
            .deeds
            .iter()
            .find(|key| second.deeds.contains(key))
            .ok_or("no shared deed")?;
        assert_eq!(
            state
                .data
                .starter_keys
                .values()
                .filter(|key| *key == shared)
                .count(),
            1
        );
        state.toggle_set(&first.key)?;
        assert_eq!(
            state
                .data
                .starter_keys
                .values()
                .filter(|key| *key == shared)
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn changing_an_unrelated_set_keeps_unlocked_support_starters() -> TestResult {
        let store = MemoryStore::default();
        let first_day = today()?;
        let mut state = AppState::start(&store, first_day, slot_order());
        let marked = state.save_deed(
            None,
            &EditorDraft {
                name: "Quran reading".into(),
                ..EditorDraft::default()
            },
        )?;
        state.tap(marked, Tap::Done);
        state.update_today(first_day.next()?);
        let unmarked = state.save_deed(
            None,
            &EditorDraft {
                name: "Duha".into(),
                ..EditorDraft::default()
            },
        )?;
        for (id, starter) in [(marked, "quran_reading"), (unmarked, "duha")] {
            state.data.starter_keys.insert(id, starter.into());
            state.data.deed_keys.insert(
                id,
                werdy_store::DeedKey {
                    install: "cohort_mentor".into(),
                    sequence: id.0,
                },
            );
        }
        state.save_to(&store);

        state.toggle_set("five_prayers")?;

        let active = [marked, unmarked].map(|id| {
            state
                .data
                .deeds
                .iter()
                .any(|deed| deed.id == id && !deed.is_archived_on(state.today))
        });
        assert_eq!(active, [true, true]);
        assert_eq!(state.data.marks[&(marked, first_day)].mark, Mark::Done);
        assert!(state.data.chosen_sets.contains("five_prayers"));
        Ok(())
    }

    #[test]
    fn removing_a_marked_set_preserves_history_and_readding_restores_deeds() -> TestResult {
        let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
        state.toggle_set("five_prayers")?;
        let id = *state
            .data
            .starter_keys
            .iter()
            .find(|(_, key)| *key == "fajr_on_time")
            .map(|(id, _)| id)
            .ok_or("missing Fajr")?;
        state.tap(id, Tap::Done);
        state.toggle_set("five_prayers")?;
        assert!(
            state
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .is_some_and(|deed| deed.is_archived_on(state.today))
        );
        state.toggle_set("five_prayers")?;
        assert_eq!(state.data.deeds.len(), 6);
        assert_eq!(state.mark(id), Some(Mark::Done));
        assert!(
            state
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .is_some_and(|deed| !deed.is_archived_on(state.today))
        );
        Ok(())
    }

    #[test]
    fn a_mark_is_saved_and_comes_back_on_the_next_start() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;

        state.tap(DeedId(1), Tap::Done);
        state.save_to(&store);
        let again = started(&store)?;

        assert_eq!(again.mark(DeedId(1)), Some(Mark::Done));
        assert_eq!(again.summary().done, 1);
        assert_eq!(again.summary().open, 4);
        Ok(())
    }

    #[test]
    fn unreadable_saved_data_is_never_written_over() -> TestResult {
        let store = MemoryStore::default();
        let mut state = AppState::start(&BrokenStore, today()?, slot_order());

        state.finish_first_run(Screen::Sheet);
        state.save_to(&store);

        assert_eq!(state.save_status, SaveStatus::LoadFailed);
        assert!(state.data.deeds.is_empty());
        assert_eq!(store.load()?, None);
        Ok(())
    }

    #[test]
    fn a_failed_save_is_reported() -> TestResult {
        let mut state = started(&MemoryStore::default())?;

        state.tap(DeedId(1), Tap::Done);
        state.save_to(&BrokenStore);

        assert_eq!(state.save_status, SaveStatus::SaveFailed);
        Ok(())
    }

    #[test]
    fn the_next_day_stops_at_today() -> TestResult {
        let mut state = started(&MemoryStore::default())?;

        state.show_next_day();
        assert_eq!(state.viewing, today()?);

        state.show_previous_day();
        state.show_previous_day();
        state.show_next_day();
        assert_eq!(state.viewing, today()?.previous()?);
        assert!(!state.is_today());

        state.show_today();
        assert!(state.is_today());
        Ok(())
    }

    #[test]
    fn a_mark_on_a_past_day_records_today_as_its_entry_day() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.show_previous_day();
        let yesterday = state.viewing;

        state.tap(DeedId(2), Tap::Missed);

        let entry = state.data.marks.get(&(DeedId(2), yesterday));
        assert_eq!(entry.map(|entry| entry.entered_on), Some(today()?));
        Ok(())
    }

    #[test]
    fn marking_yesterday_changes_its_score() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.update_today(today()?.next()?);
        state.show_previous_day();
        assert_eq!(
            state.viewing_score()?.and_then(|score| score.percent),
            Some(0)
        );
        state.tap(DeedId(1), Tap::Done);
        assert_eq!(
            state.viewing_score()?.and_then(|score| score.percent),
            Some(20)
        );
        Ok(())
    }

    #[test]
    fn picker_lists_only_partial_deeds_of_that_day() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.update_today(today()?.next()?);
        state.tap(DeedId(1), Tap::Partial);
        state.show_previous_day();
        state.tap(DeedId(2), Tap::Partial);
        state.tap(DeedId(3), Tap::Done);
        state.tap(DeedId(4), Tap::Missed);
        assert_eq!(state.note_candidates(state.viewing), vec![DeedId(2)]);
        Ok(())
    }

    #[test]
    fn picker_lists_a_missed_then_caught_up_deed() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.tap(DeedId(2), Tap::Missed);
        assert!(state.note_candidates(state.viewing).is_empty());
        state.tap(DeedId(2), Tap::Partial);
        assert_eq!(state.note_candidates(state.viewing), vec![DeedId(2)]);
        Ok(())
    }

    #[test]
    fn add_second_note_on_same_day_keeps_the_first() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let day = state.viewing;
        state.tap(DeedId(2), Tap::Partial);
        let first = state.save_deed_note(day, None, "Ill", ExcuseCredit::Half, vec![DeedId(2)])?;
        let second =
            state.save_deed_note(day, None, "Travel", ExcuseCredit::None, vec![DeedId(2)])?;
        state.save_to(&store);
        let restored = started(&store)?;
        assert_ne!(first, second);
        assert_eq!(restored.deed_notes_on(day).count(), 2);
        assert!(
            restored
                .deed_notes_on(day)
                .any(|note| note.id() == first && note.text() == "Ill")
        );
        Ok(())
    }

    #[test]
    fn edit_credit_of_one_note_leaves_the_other() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let dhuhr = starter_id(&state.data, "dhuhr_on_time")?;
        let asr = starter_id(&state.data, "asr_on_time")?;
        let day = state.viewing;
        state.tap(dhuhr, Tap::Partial);
        state.tap(asr, Tap::Partial);
        let first = state.save_deed_note(day, None, "Ill", ExcuseCredit::Half, vec![dhuhr, asr])?;
        let second = state.save_deed_note(day, None, "Travel", ExcuseCredit::None, vec![dhuhr])?;
        state.tap(asr, Tap::Missed);
        state.save_deed_note(day, Some(first), "Ill", ExcuseCredit::Full, vec![asr])?;
        let first_note = state
            .deed_notes_on(day)
            .find(|note| note.id() == first)
            .ok_or("first note missing")?;
        assert_eq!(first_note.credit(), ExcuseCredit::Full);
        assert_eq!(first_note.deeds(), &[asr]);
        let second_note = state
            .deed_notes_on(day)
            .find(|note| note.id() == second)
            .ok_or("second note missing")?;
        assert_eq!(second_note.credit(), ExcuseCredit::None);
        assert_eq!(second_note.deeds(), &[dhuhr]);
        Ok(())
    }

    #[test]
    fn legacy_note_stays_editable_and_keeps_its_score() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.update_today(today()?.next()?);
        state.show_previous_day();
        let day = state.viewing;
        state
            .data
            .set_day_note(day, Some(DayNote::new("Ill", ExcuseCredit::Half, day)?), 1);
        state.save_day_note(day, "Fever", ExcuseCredit::Half)?;
        assert_eq!(state.viewing_note().map(DayNote::text), Some("Fever"));
        assert_eq!(
            state.viewing_score()?.and_then(|score| score.percent),
            Some(50)
        );
        Ok(())
    }

    #[test]
    fn note_added_three_days_late_shows_added_later() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let day = state.viewing;
        state.tap(DeedId(2), Tap::Partial);
        state.update_today(day.next()?.next()?.next()?);
        state.save_deed_note(day, None, "Ill", ExcuseCredit::Half, vec![DeedId(2)])?;
        assert!(state.note_signs(day).late);
        assert!(state.recent_week()?.late_noted_days.contains(&day));
        Ok(())
    }

    fn with_prompt_note(
        state: &mut AppState,
    ) -> Result<werdy_core::NoteId, Box<dyn std::error::Error>> {
        state.tap(DeedId(1), Tap::Partial);
        Ok(state.save_deed_note(
            state.viewing,
            None,
            "Ill",
            ExcuseCredit::Full,
            vec![DeedId(1)],
        )?)
    }

    #[test]
    fn marking_yellow_on_a_day_with_a_note_prompts() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        with_prompt_note(&mut state)?;
        state.tap(DeedId(2), Tap::Partial);
        let prompt = state.note_prompt().ok_or("missing prompt")?;
        assert_eq!(prompt.deed, DeedId(2));
        assert_eq!(prompt.day, state.viewing);
        Ok(())
    }

    #[test]
    fn marking_green_or_red_does_not_prompt() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        with_prompt_note(&mut state)?;
        for tap in [Tap::Done, Tap::Missed] {
            state.tap(DeedId(2), tap);
            assert!(state.note_prompt().is_none());
        }
        Ok(())
    }

    #[test]
    fn no_prompt_when_day_has_only_a_legacy_note() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.save_day_note(state.viewing, "Ill", ExcuseCredit::Half)?;
        state.tap(DeedId(2), Tap::Partial);
        assert!(state.note_prompt().is_none());
        Ok(())
    }

    #[test]
    fn no_prompt_when_deed_already_in_a_note() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        with_prompt_note(&mut state)?;
        state.tap(DeedId(1), Tap::Missed);
        state.tap(DeedId(1), Tap::Partial);
        assert!(state.note_prompt().is_none());
        Ok(())
    }

    #[test]
    fn saying_no_leaves_the_deed_scored_by_its_mark() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.update_today(today()?.next()?);
        state.show_previous_day();
        with_prompt_note(&mut state)?;
        state.tap(DeedId(2), Tap::Partial);
        assert!(state.note_prompt().is_some());
        state.dismiss_note_prompt();
        assert!(state.note_prompt().is_none());
        assert_eq!(
            state.viewing_score()?.and_then(|score| score.percent),
            Some(30)
        );
        Ok(())
    }

    #[test]
    fn prompt_is_cleared_when_the_owner_changes_day_or_screen() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let dhuhr = starter_id(&state.data, "dhuhr_on_time")?;
        let asr = starter_id(&state.data, "asr_on_time")?;
        state.update_today(today()?.next()?);
        with_prompt_note(&mut state)?;
        state.tap(dhuhr, Tap::Partial);
        assert!(state.note_prompt().is_some());
        state.show_previous_day();
        state.show_today();
        assert!(state.note_prompt().is_none(), "day change kept the prompt");

        state.tap(asr, Tap::Partial);
        assert!(state.note_prompt().is_some());
        state.show_screen(Screen::Reports);
        assert!(
            state.note_prompt().is_none(),
            "screen change showed the prompt"
        );
        state.show_screen(Screen::Sheet);
        assert!(
            state.note_prompt().is_none(),
            "the prompt came back on return"
        );
        Ok(())
    }

    #[test]
    fn note_covering_and_yellow_without_note_follow_the_day_notes() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let day = state.viewing;
        let note = with_prompt_note(&mut state)?;
        state.tap(DeedId(2), Tap::Partial);
        state.dismiss_note_prompt();
        assert_eq!(state.note_covering(day, DeedId(1)), Some(note));
        assert_eq!(state.note_covering(day, DeedId(2)), None);
        assert_eq!(state.yellow_without_note(day), vec![DeedId(2)]);
        state.tap(DeedId(2), Tap::Done);
        assert!(state.yellow_without_note(day).is_empty());
        Ok(())
    }

    #[test]
    fn saying_yes_with_two_notes_adds_to_the_chosen_one() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let first = with_prompt_note(&mut state)?;
        let day = state.viewing;
        let second =
            state.save_deed_note(day, None, "Travel", ExcuseCredit::None, vec![DeedId(1)])?;
        state.tap(DeedId(2), Tap::Partial);
        let prompt = state.note_prompt().ok_or("missing prompt")?;
        state.add_prompted_deed(prompt, second)?;
        assert!(state.note_prompt().is_none());
        let notes: std::collections::BTreeMap<_, _> = state
            .deed_notes_on(day)
            .map(|note| (note.id(), note.deeds()))
            .collect();
        assert_eq!(notes[&first], &[DeedId(1)]);
        assert_eq!(notes[&second], &[DeedId(1), DeedId(2)]);
        Ok(())
    }

    #[test]
    fn half_credit_changes_yesterdays_score_and_keeps_entry_day() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.update_today(today()?.next()?);
        state.show_previous_day();
        let yesterday = state.viewing;
        state.save_day_note(yesterday, "Ill", ExcuseCredit::Half)?;
        assert_eq!(
            state.viewing_score()?.and_then(|score| score.percent),
            Some(50)
        );
        assert_eq!(
            state.viewing_note().map(|note| note.entered_on()),
            Some(state.today)
        );
        assert!(state.data.marks.is_empty());
        assert!(state.data.day_notes.contains_key(&yesterday));
        Ok(())
    }

    #[test]
    fn unchanged_note_keeps_original_entry_day_and_is_not_late() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let day = state.viewing;
        state.save_day_note(day, "Ill", ExcuseCredit::Half)?;
        state.update_today(today()?.next()?.next()?.next()?);
        state.save_day_note(day, "Ill", ExcuseCredit::Half)?;
        let note = state.data.day_notes.get(&day).ok_or("missing note")?;
        assert_eq!(note.entered_on(), day);
        assert!(!note.is_late_for(day));
        Ok(())
    }

    #[test]
    fn edited_note_records_edit_day() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let day = state.viewing;
        state.save_day_note(day, "Ill", ExcuseCredit::Half)?;
        state.update_today(today()?.next()?.next()?.next()?);
        state.save_day_note(day, "Ill", ExcuseCredit::Full)?;
        let note = state.data.day_notes.get(&day).ok_or("missing note")?;
        assert_eq!(note.entered_on(), state.today);
        assert!(note.is_late_for(day));
        Ok(())
    }

    #[test]
    fn empty_note_without_credit_leaves_day_unchanged() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        assert_eq!(
            state.save_day_note(state.viewing, "", ExcuseCredit::None),
            Err(super::NoteError::Invalid(Error::EmptyDayNote))
        );
        assert!(state.viewing_note().is_none());
        Ok(())
    }

    #[test]
    fn oversized_note_and_deed_name_leave_records_unchanged() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let before = state.data.clone();
        assert_eq!(
            state.save_day_note(state.today, &"ن".repeat(4097), ExcuseCredit::None),
            Err(super::NoteError::TooLong)
        );
        assert_eq!(state.data, before);
        let draft = EditorDraft {
            name: "ن".repeat(513),
            ..EditorDraft::default()
        };
        assert_eq!(state.save_deed(None, &draft), Err(EditorError::NameTooLong));
        assert_eq!(state.data, before);
        state.save_day_note(state.today, &"ن".repeat(4096), ExcuseCredit::None)?;
        state.save_deed(
            None,
            &EditorDraft {
                name: "ن".repeat(512),
                ..EditorDraft::default()
            },
        )?;
        Ok(())
    }

    #[test]
    fn applying_new_deed_restores_its_identity_and_duplicate_identity_refuses_save() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let id = state.save_deed(
            None,
            &EditorDraft {
                name: "New".into(),
                ..EditorDraft::default()
            },
        )?;
        let key = werdy_store::DeedKey {
            install: "phone".into(),
            sequence: 1,
        };
        state.data.deed_keys.insert(id, key.clone());
        state.save_to(&store);
        assert_eq!(state.save_status, SaveStatus::Saved);
        let saved = store.load()?.ok_or("missing records")?;
        assert_eq!(saved.deed_keys.get(&id), Some(&key));
        assert_eq!(
            werdy_store::from_json(&werdy_store::to_json(&saved)?)?,
            saved
        );
        let other = state.save_deed(
            None,
            &EditorDraft {
                name: "Other".into(),
                ..EditorDraft::default()
            },
        )?;
        state.data.deed_keys.insert(other, key);
        state.save_to(&store);
        assert_eq!(state.save_status, SaveStatus::SaveFailed);
        assert_eq!(store.load()?.ok_or("missing records")?, saved);
        Ok(())
    }

    #[test]
    fn note_dialog_day_survives_today_rolling_over() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let opened_day = state.viewing;
        let entry_day = opened_day.next()?;
        state.update_today(entry_day);
        state.save_day_note(opened_day, "Ill", ExcuseCredit::None)?;
        assert_eq!(
            state
                .data
                .day_notes
                .get(&opened_day)
                .map(|note| note.entered_on()),
            Some(entry_day)
        );
        assert!(!state.data.day_notes.contains_key(&entry_day));
        Ok(())
    }

    #[test]
    fn stale_tab_keeps_note_edit_and_deletion() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        let mut stale = started(&store)?;
        first.show_previous_day();
        let day = first.viewing;
        first.save_day_note(day, "Ill", ExcuseCredit::Half)?;
        first.save_to(&store);
        stale.tap(DeedId(1), Tap::Done);
        stale.save_to(&store);
        assert_eq!(
            stale.data.day_notes.get(&day).map(|note| note.credit()),
            Some(ExcuseCredit::Half)
        );
        first.delete_day_note(day);
        first.save_to(&store);
        stale.save_to(&store);
        assert!(!started(&store)?.data.day_notes.contains_key(&day));
        Ok(())
    }

    #[test]
    fn moving_today_follows_only_when_viewing_old_today() -> TestResult {
        let old = today()?;
        let new = old.next()?;
        assert_eq!(super::viewing_after_today_change(old, new, old), new);
        assert_eq!(
            super::viewing_after_today_change(old, new, old.previous()?),
            old.previous()?
        );
        assert_eq!(super::viewing_after_today_change(new, old, new), old);
        Ok(())
    }

    #[test]
    fn current_slot_uses_local_clock_boundaries() {
        assert_eq!(super::current_slot(3, 59), "night");
        assert_eq!(super::current_slot(4, 0), "fajr");
        assert_eq!(super::current_slot(6, 0), "morning");
        assert_eq!(super::current_slot(12, 0), "dhuhr");
        assert_eq!(super::current_slot(15, 30), "asr");
        assert_eq!(super::current_slot(18, 0), "maghrib");
        assert_eq!(super::current_slot(19, 30), "isha");
        assert_eq!(super::current_slot(22, 0), "night");
    }

    #[test]
    fn period_arrows_step_whole_windows_and_stop_at_latest() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.show_screen(Screen::Reports);
        assert_eq!(state.screen, Screen::Reports);
        let latest = state.report()?.days.clone();
        state.show_next_period();
        assert_eq!(state.report()?.days, latest);
        state.show_previous_period();
        assert_eq!(
            state.report()?.days.last(),
            latest.first().and_then(|day| day.previous().ok()).as_ref()
        );
        state.show_next_period();
        assert_eq!(state.report()?.days, latest);
        state.select_report_period(Period::Month);
        assert_eq!(state.report_steps_back, 0);
        assert_eq!(state.report()?.days.len(), 30);
        Ok(())
    }

    #[test]
    fn trend_uses_the_same_exact_score_as_the_preceding_report() -> TestResult {
        let sample = crate::demo::demo_records(today()?)?;
        let store = MemoryStore::default();
        store.save(&sample)?;
        let mut state = started(&store)?;
        for period in [
            Period::ThreeDays,
            Period::Week,
            Period::Month,
            Period::SixMonths,
            Period::Year,
        ] {
            state.select_report_period(period);
            for _ in 0..2 {
                let trend = state.previous_report_score()?;
                state.show_previous_period();
                assert_eq!(trend, state.report()?.overall);
            }
        }
        state.report_steps_back = usize::MAX;
        assert_eq!(state.previous_report_score()?.percent, None);
        Ok(())
    }

    #[test]
    fn screens_share_navigation_without_losing_report_period() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        assert_eq!(state.screen, Screen::Sheet);
        state.show_screen(Screen::Reports);
        state.select_report_period(Period::Month);
        state.show_screen(Screen::Deeds);
        assert_eq!(state.screen, Screen::Deeds);
        state.show_screen(Screen::Editor(None));
        assert_eq!(state.screen, Screen::Editor(None));
        state.show_screen(Screen::Reports);
        assert_eq!(state.report_period, Period::Month);
        state.show_screen(Screen::Settings);
        state.show_screen(Screen::FirstRunLocation);
        assert_eq!(state.location_return, Screen::Settings);
        state.show_screen(Screen::Deeds);
        state.show_screen(Screen::FirstRunLocation);
        assert_eq!(state.location_return, Screen::Deeds);
        Ok(())
    }

    #[test]
    fn city_picker_returns_to_the_settings_page_it_was_opened_from() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let page = Screen::SettingsPage(SettingsPage::Location);
        state.show_screen(page);
        state.show_screen(Screen::FirstRunLocation);
        assert_eq!(state.location_return, page);
        state.show_screen(state.location_return);
        assert_eq!(state.screen, page);
        Ok(())
    }

    #[test]
    fn daily_week_strip_stays_on_latest_week_when_report_period_changes() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let latest = state.recent_week()?.days.clone();
        assert_eq!(latest.len(), 7);
        state.select_report_period(Period::Month);
        state.show_previous_period();
        assert_eq!(state.recent_week()?.days, latest);
        Ok(())
    }

    #[test]
    fn empty_report_has_no_percent_or_missed_deeds() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.data.deeds.clear();
        let report = state.report()?;
        assert_eq!(report.overall.due, 0);
        assert_eq!(report.overall.percent, None);
        assert!(report.missed.is_empty());
        Ok(())
    }

    #[test]
    fn date_change_moves_sheet_and_refreshes_counts() -> TestResult {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        state.tap(DeedId(1), Tap::Done);
        assert_eq!(state.summary().done, 1);

        let new_today = today()?.next()?;
        state.update_today(new_today);
        assert_eq!(state.viewing, new_today);
        assert_eq!(state.summary().done, 0);
        assert_eq!(state.summary().open, 5);
        Ok(())
    }

    #[test]
    fn unmarked_due_deeds_on_a_past_day_show_as_missed() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        state.update_today(today()?.next()?);
        state.show_previous_day();

        assert_eq!(state.summary().open, 0);
        assert_eq!(state.summary().missed, 5);
        Ok(())
    }

    #[test]
    fn a_mark_refreshes_today_but_keeps_a_chosen_past_day() -> TestResult {
        let mut state = started(&MemoryStore::default())?;
        let old_today = state.today;
        let new_today = old_today.next()?;

        assert!(state.change_on_day(Ok(new_today), |state| state.tap(DeedId(1), Tap::Done)));
        assert_eq!(state.viewing, new_today);
        assert_eq!(
            state.data.marks[&(DeedId(1), new_today)].entered_on,
            new_today
        );
        assert!(!state.data.marks.contains_key(&(DeedId(1), old_today)));

        state.show_previous_day();
        assert!(state.change_on_day(Ok(new_today.next()?), |state| {
            state.tap(DeedId(2), Tap::Done)
        }));
        assert_eq!(state.viewing, old_today);
        assert_eq!(
            state.data.marks[&(DeedId(2), old_today)].entered_on,
            new_today.next()?
        );
        Ok(())
    }

    #[test]
    fn a_mark_is_skipped_when_today_cannot_be_read() -> TestResult {
        let mut state = started(&MemoryStore::default())?;

        assert!(!state.change_on_day(Err(Error::InvalidDate), |state| {
            state.tap(DeedId(1), Tap::Done);
        }));

        assert_eq!(state.save_status, SaveStatus::DateFailed);
        assert!(state.data.marks.is_empty());
        Ok(())
    }

    #[test]
    fn stale_tab_save_keeps_other_tabs_mark_and_clear() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        let mut stale = started(&store)?;
        first.tap(DeedId(1), Tap::Done);
        first.save_to(&store);
        stale.tap(DeedId(2), Tap::Missed);
        stale.save_to(&store);
        assert_eq!(stale.mark(DeedId(1)), Some(Mark::Done));
        assert_eq!(stale.mark(DeedId(2)), Some(Mark::Missed));

        first.reload_from(&store);
        assert_eq!(first.mark(DeedId(2)), Some(Mark::Missed));
        first.tap(DeedId(1), Tap::Done);
        first.save_to(&store);
        stale.save_to(&store);
        let saved = started(&store)?;
        assert_eq!(saved.mark(DeedId(1)), None);
        assert_eq!(saved.mark(DeedId(2)), Some(Mark::Missed));
        Ok(())
    }

    #[test]
    fn stale_mark_save_keeps_language_change_from_other_tab() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        let mut stale = started(&store)?;
        first.set_language("en");
        first.save_to(&store);

        stale.tap(DeedId(1), Tap::Done);
        stale.save_to(&store);
        assert_eq!(stale.data.settings.language, "en");

        stale.set_language("ar");
        stale.save_to(&store);
        assert_eq!(started(&store)?.data.settings.language, "ar");
        Ok(())
    }

    #[test]
    fn stale_theme_save_keeps_other_tabs_hijri_history() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        let mut stale = started(&store)?;
        let yesterday = today()?.previous()?;
        let original = first.data.settings.calendar.offset_on(yesterday);

        first.set_hijri_offset(HijriOffset::new(-1)?)?;
        first.save_to(&store);
        stale.set_theme(Theme::Dark);
        stale.save_to(&store);

        let saved = started(&store)?.data.settings.clone();
        assert_eq!(saved.theme, Theme::Dark);
        assert_eq!(saved.calendar.offset_on(yesterday), original);
        assert_eq!(saved.calendar.offset_on(today()?).days(), -1);
        Ok(())
    }

    #[test]
    fn stale_offset_change_keeps_other_tabs_earlier_history() -> TestResult {
        let store = MemoryStore::default();
        let mut first = started(&store)?;
        let mut stale = started(&store)?;
        let next_day = today()?.next()?;

        first.set_hijri_offset(HijriOffset::new(-1)?)?;
        first.save_to(&store);
        stale.update_today(next_day);
        stale.set_hijri_offset(HijriOffset::new(0)?)?;
        stale.save_to(&store);

        let saved = started(&store)?.data.settings.clone();
        assert_eq!(saved.calendar.offset_on(today()?).days(), -1);
        assert_eq!(saved.calendar.offset_on(next_day).days(), 0);
        Ok(())
    }
}

#[cfg(test)]
mod reminder_tests {
    use super::*;
    use werdy_store::{MemoryStore, PrayerDelay};
    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn start(store: &dyn Store) -> Result<AppState, Error> {
        Ok(AppState::start(
            store,
            WerdyDay::new(2026, 10, 28)?,
            crate::starter::slot_order(),
        ))
    }

    #[test]
    fn reminder_changes_survive_save_reload_and_deed_deletion() -> TestResult {
        let store = MemoryStore::default();
        let mut app = start(&store)?;
        let time = ClockTime::new(8, 30)?;
        let id = app.save_deed(
            None,
            &EditorDraft {
                name: "Read".into(),
                reminder: Some(time),
                ..Default::default()
            },
        )?;
        app.set_slot_reminder(
            SlotKey::new("asr"),
            Some(SlotReminder::Prayer {
                offset_minutes: PrayerDelay::try_from(10)?,
            }),
        );
        app.save_to(&store);
        let mut loaded = start(&store)?;
        assert_eq!(
            loaded.draft_for(id).ok_or("missing draft")?.reminder,
            Some(time)
        );
        assert_eq!(
            loaded.data.settings.reminders.slots,
            app.data.settings.reminders.slots
        );
        loaded.delete_deed_confirmed(id, true)?;
        loaded.set_slot_reminder(SlotKey::new("asr"), None);
        loaded.save_to(&store);
        let saved = start(&store)?;
        assert!(saved.data.settings.reminders.slots.is_empty());
        assert!(!saved.data.settings.reminders.deeds.contains_key(&id));
        Ok(())
    }

    #[test]
    fn the_streak_reminder_switch_survives_a_reload_and_a_stale_save() -> TestResult {
        let store = MemoryStore::default();
        let mut first = start(&store)?;
        let mut stale = start(&store)?;
        assert!(first.data.settings.reminders.streak);
        first.set_streak_reminder(false);
        first.save_to(&store);
        assert!(!start(&store)?.data.settings.reminders.streak);
        // Another tab that never touched the switch keeps it off.
        stale.set_slot_reminder(
            SlotKey::new("asr"),
            Some(SlotReminder::Prayer {
                offset_minutes: PrayerDelay::try_from(10)?,
            }),
        );
        stale.save_to(&store);
        let loaded = start(&store)?;
        assert!(!loaded.data.settings.reminders.streak);
        assert!(
            loaded
                .data
                .settings
                .reminders
                .slots
                .contains_key(&SlotKey::new("asr"))
        );
        Ok(())
    }

    #[test]
    fn the_streak_reminder_waits_for_a_location_and_the_isha_reminder() -> TestResult {
        use werdy_reminders::StreakReminderWait as Wait;
        let isha = || -> Result<SlotReminder, Box<dyn std::error::Error>> {
            Ok(SlotReminder::Prayer {
                offset_minutes: PrayerDelay::try_from(10)?,
            })
        };
        let store = MemoryStore::default();
        let mut app = start(&store)?;
        app.data.settings.show_streak = true;
        app.set_streak_reminder(true);
        app.data.settings.location = None;
        app.set_slot_reminder(SlotKey::new("isha"), None);
        assert_eq!(app.streak_reminder_wait(), Some(Wait::IshaReminder));
        assert!(
            !app.reminders_need_location(),
            "the default streak reminder alone does not ask for a location"
        );
        app.set_slot_reminder(SlotKey::new("isha"), Some(isha()?));
        assert_eq!(app.streak_reminder_wait(), Some(Wait::Location));
        assert!(
            app.reminders_need_location(),
            "the Isha reminder offers the location the streak line asks for"
        );
        app.data.settings.location = werdy_store::Location::new(
            Some("cairo".to_owned()),
            Some("EG".to_owned()),
            30.04,
            31.24,
        );
        assert!(app.data.settings.location.is_some());
        assert_eq!(app.streak_reminder_wait(), None);
        app.set_slot_reminder(SlotKey::new("isha"), None);
        assert_eq!(app.streak_reminder_wait(), Some(Wait::IshaReminder));
        Ok(())
    }

    #[test]
    fn stale_save_keeps_other_reminders_and_remaps_new_deed_reminder_on_id_collision() -> TestResult
    {
        let store = MemoryStore::default();
        let mut first = start(&store)?;
        let mut stale = start(&store)?;
        let slot = SlotKey::new("night");
        first.set_slot_reminder(
            slot.clone(),
            Some(SlotReminder::Clock(ClockTime::new(21, 0)?)),
        );
        let first_id = first.save_deed(
            None,
            &EditorDraft {
                name: "First".into(),
                ..Default::default()
            },
        )?;
        first.save_to(&store);
        let time = ClockTime::new(9, 0)?;
        stale.save_deed(
            None,
            &EditorDraft {
                name: "Second".into(),
                reminder: Some(time),
                ..Default::default()
            },
        )?;
        stale.save_to(&store);
        let loaded = start(&store)?;
        let second_id = loaded
            .data
            .names
            .iter()
            .find_map(|(id, name)| (*name == DeedName::Text("Second".into())).then_some(*id))
            .ok_or("missing second deed")?;
        assert_ne!(first_id, second_id);
        assert_eq!(
            loaded.data.settings.reminders.deeds.get(&second_id),
            Some(&time)
        );
        assert!(!loaded.data.settings.reminders.deeds.contains_key(&first_id));
        assert!(loaded.data.settings.reminders.slots.contains_key(&slot));
        Ok(())
    }

    #[test]
    fn select_day_clamps_to_today_and_dismisses_pending_note_prompt() -> TestResult {
        let store = MemoryStore::default();
        let today = WerdyDay::new(2026, 12, 9)?;
        let past = WerdyDay::new(2026, 12, 5)?;
        let future = WerdyDay::new(2026, 12, 12)?;
        let mut app = AppState::start(&store, today, Vec::new());
        app.pending_note_prompt = Some(NotePrompt {
            day: today,
            deed: DeedId(1),
        });

        // Selecting the day already on screen leaves the prompt alone.
        app.select_day(today);
        assert_eq!(app.viewing, today);
        assert!(app.pending_note_prompt.is_some());

        // Selecting a past day moves viewing and dismisses the pending prompt.
        app.select_day(past);
        assert_eq!(app.viewing, past);
        assert!(app.pending_note_prompt.is_none());

        // Selecting a future day clamps to today and dismisses any prompt.
        app.pending_note_prompt = Some(NotePrompt {
            day: past,
            deed: DeedId(1),
        });
        app.select_day(future);
        assert_eq!(app.viewing, today);
        assert!(app.pending_note_prompt.is_none());
        Ok(())
    }
}
