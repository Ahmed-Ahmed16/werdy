//! Local store for the owner's records (spec module 3, seam 5).
//!
//! The records are turned into JSON here. Where the JSON lives is behind the
//! [`Store`] trait, so the browser's localStorage, a file or SQLite can hold it
//! without any change to the rest of the app.

#![forbid(unsafe_code)]

#[cfg(not(target_arch = "wasm32"))]
mod file_store;
#[cfg(not(target_arch = "wasm32"))]
pub use file_store::{FileStore, TextFile};

mod version;
pub use version::{AppVersion, greater_app_version};

#[cfg(test)]
mod json_reference_tests;

mod adhkar;
pub use adhkar::{AdhkarPhone, AdhkarPrefs, AdhkarRecord, MemoryText, TextStore};

mod reminders;
pub use reminders::{ClockTime, PrayerDelay, ReminderSettings, SlotReminder};

pub mod palette;
pub use palette::{Palette, PaletteSpec};

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use werdy_core::{
    CalendarSettings, DayNote, Deed, DeedId, DeedNote, DeedRule, HijriOffset, MarkEntry, NoteId,
    OwnerRecords, QuranLogEntry, QuranLogId, Schedule, Weekday, WerdyDay,
};

/// Version of the JSON layout written by this code.
pub const SCHEMA_VERSION: u32 = 16;

/// Reserved namespace for deed identities created by Support.
pub const WATCHER_INSTALL_PREFIX: &str = "cohort_";

/// Stable identity for a deed across installs and account sessions. It contains
/// no account identity, credential, cursor or server revision.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct DeedKey {
    pub install: String,
    pub sequence: u64,
}

/// Device only coordinates, stored as hundredths of a degree.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Location {
    /// Bundled city key, or none for a browser location.
    pub city_key: Option<String>,
    /// Two letter country code, when known.
    pub country: Option<String>,
    pub latitude_hundredths: i32,
    pub longitude_hundredths: i32,
}

impl Location {
    pub fn new(
        city_key: Option<String>,
        country: Option<String>,
        latitude: f64,
        longitude: f64,
    ) -> Option<Self> {
        if !latitude.is_finite()
            || !longitude.is_finite()
            || !(-90.0..=90.0).contains(&latitude)
            || !(-180.0..=180.0).contains(&longitude)
        {
            return None;
        }
        Some(Self {
            city_key,
            country,
            latitude_hundredths: (latitude * 100.0).round() as i32,
            longitude_hundredths: (longitude * 100.0).round() as i32,
        })
    }

    pub fn coordinates(&self) -> (f64, f64) {
        (
            f64::from(self.latitude_hundredths) / 100.0,
            f64::from(self.longitude_hundredths) / 100.0,
        )
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrayerMethod {
    EgyptianGeneralAuthority,
    #[default]
    MuslimWorldLeague,
    UmmAlQura,
}

/// The one mapping from the saved method to the calculation method.
impl From<PrayerMethod> for werdy_calendar::Method {
    fn from(method: PrayerMethod) -> Self {
        match method {
            PrayerMethod::EgyptianGeneralAuthority => Self::EgyptianGeneralAuthority,
            PrayerMethod::MuslimWorldLeague => Self::MuslimWorldLeague,
            PrayerMethod::UmmAlQura => Self::UmmAlQura,
        }
    }
}

/// Error from loading or saving records. Bad data never panics.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// The text is not valid JSON or holds an invalid value.
    Corrupt(Corruption),
    /// The data was written by a newer werdy with a layout we do not know.
    UnsupportedVersion(u32),
    /// Two deeds with one id, two marks for one day, or two notes for one day.
    DuplicateEntry,
    /// The place that holds the JSON failed, such as a full or blocked browser storage.
    Backend(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Corrupt(reason) => write!(formatter, "stored data is corrupt: {reason}"),
            Self::UnsupportedVersion(version) => {
                write!(formatter, "stored data uses unknown version {version}")
            }
            Self::DuplicateEntry => formatter.write_str("stored data has a duplicate entry"),
            Self::Backend(reason) => write!(formatter, "storage failed: {reason}"),
        }
    }
}

impl std::error::Error for StoreError {}

/// What is wrong with stored data. The text of each one is the text
/// `StoreError::Corrupt` held before this type existed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Corruption {
    /// serde could not read or write the JSON. Holds serde's own message,
    /// since its error type cannot be cloned or compared.
    Json(String),
    /// The saved location is outside the coordinate range.
    LocationOutOfRange,
    /// A deed note id is zero.
    InvalidDeedNoteId,
    /// A deed note id is zero, cleared, or used twice.
    InvalidOrDuplicateDeedNoteId,
    /// A Quran log id is zero, or not the id of the log given with it.
    InvalidQuranLogId,
    /// A Quran log id is zero, cleared, or used twice.
    InvalidOrDuplicateQuranLogId,
    /// A deed has no valid lasting identity.
    InvalidDeedIdentity,
    /// Two deeds share one lasting identity.
    DuplicateDeedIdentity,
    /// Two copies give one deed different lasting identities.
    ConflictingDeedIdentity,
    /// A Friday selection edit does not fit the deed's rules.
    FridayDeedRules,
}

impl std::fmt::Display for Corruption {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Json(reason) => reason,
            Self::LocationOutOfRange => "location is outside coordinate range",
            Self::InvalidDeedNoteId => "invalid deed note id",
            Self::InvalidOrDuplicateDeedNoteId => "invalid or duplicate deed note id",
            Self::InvalidQuranLogId => "invalid Quran log id",
            Self::InvalidOrDuplicateQuranLogId => "invalid or duplicate Quran log id",
            Self::InvalidDeedIdentity => "invalid deed identity",
            Self::DuplicateDeedIdentity => "duplicate deed identity",
            Self::ConflictingDeedIdentity => "conflicting deed identity",
            Self::FridayDeedRules => "Friday deed rules",
        })
    }
}

/// The name shown for a deed: a translation key for starter deeds, or the
/// owner's own text.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeedName {
    /// Key of a Fluent message, such as `starter-fajr-on-time`.
    Key(String),
    /// Text the owner typed.
    Text(String),
}

/// Colour theme setting (ADR 0023).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the system setting.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl Theme {
    /// Every theme, in Settings order.
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    /// The saved code, also the `data-theme` value the styles read.
    pub fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

/// Digits used for all numbers shown in the interface.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Digits {
    #[default]
    Western,
    ArabicIndic,
}

/// The owner's settings that live with the records.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    /// Interface language code, such as `ar` or `en`.
    pub language: String,
    /// Colour theme.
    pub theme: Theme,
    #[serde(default)]
    pub palette: Palette,
    /// Display digits, independent of language.
    #[serde(default)]
    pub digits: Digits,
    /// Dated local moon sighting corrections for Hijri dates and schedules.
    pub calendar: CalendarSettings,
    #[serde(default)]
    pub location: Option<Location>,
    #[serde(default)]
    pub prayer_method: PrayerMethod,
    #[serde(default)]
    pub reminders: ReminderSettings,
    /// Whether the streak and badges show, for the owner and their watchers
    /// (decision 0068). On unless the owner turns it off.
    #[serde(default = "streak_shown_by_default")]
    pub show_streak: bool,
    /// The Quran page's plan (#530). The default is not written.
    #[serde(default, skip_serializing_if = "is_default")]
    pub quran_plan: QuranPlan,
}

const fn streak_shown_by_default() -> bool {
    true
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn default_calendar() -> CalendarSettings {
    CalendarSettings::new(HijriOffset::PLUS_ONE)
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "ar".to_owned(),
            theme: Theme::System,
            palette: Palette::default(),
            digits: Digits::Western,
            calendar: default_calendar(),
            location: None,
            prayer_method: PrayerMethod::default(),
            reminders: ReminderSettings::default(),
            show_streak: true,
            quran_plan: QuranPlan::default(),
        }
    }
}

/// The Quran page's plan (#530). The daily amounts are the deed targets.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuranPlan {
    /// The key of the order surahs are memorised in. `None` takes the default
    /// of `data/quran-page.toml`.
    pub direction: Option<String>,
    /// New memorisation is paused.
    pub new_paused: bool,
}

/// Setup deeds that start in a late sign up window before the sign up day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignUpWindow {
    /// The sign up day. The window ends the day before it.
    pub end: WerdyDay,
    /// Setup deeds moved back into the window when setup finished, and
    /// deeds from sets added later that joined it.
    pub deeds: BTreeSet<DeedId>,
    /// Window days each deed sits out unless it gets a mark of its own: the
    /// days already filled when a set added later joined the window, so
    /// joining never turns a filled day's score into Missed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sit_out: BTreeMap<DeedId, BTreeSet<WerdyDay>>,
}

/// Everything the app keeps for one owner, in the shapes core works with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnerData {
    /// Original mentor identity supplied by the server.
    pub added_by: BTreeMap<DeedId, String>,
    /// Deeds the owner can mark but cannot edit while the cohort lock is active.
    pub cohort_locked_deeds: BTreeSet<DeedId>,
    /// Lasting deed identities. Kept with records when account state is removed.
    pub deed_keys: BTreeMap<DeedId, DeedKey>,
    /// Duplicate starter deeds point to the copy kept by sync.
    pub starter_deed_aliases: BTreeMap<DeedId, DeedId>,
    /// Demo seed identity. Normal records leave this empty.
    pub demo_generation: Option<String>,
    /// Setup is complete. Older saved records count as complete.
    pub first_run_complete: bool,
    /// Local progress through setup.
    pub first_run: FirstRunProgress,
    /// The late sign up window, when setup deeds start before the sign up
    /// day (#170). Days in it count only once marked.
    pub sign_up_window: Option<SignUpWindow>,
    /// The owner imported past history once, so import stays closed
    /// (2026-12-16). Kept on this device, like the sign up window.
    pub history_imported: bool,
    /// Set keys currently chosen by the owner.
    pub chosen_sets: BTreeSet<String>,
    /// Catalog key of each deed added from a set.
    pub starter_keys: BTreeMap<DeedId, String>,
    /// Local deed ids that started in a level group or already moved there.
    pub level_group_move_handled: BTreeSet<DeedId>,
    /// Local ids of deeds hidden on Friday and replacements created by the upgrade.
    pub friday_upgrade_handled: BTreeSet<DeedId>,
    /// Deeds with their dated rules.
    pub deeds: Vec<Deed>,
    /// Highest id issued, including deeds removed later.
    pub last_deed_id: u64,
    /// Deleted deed ids. A stale tab cannot restore these deeds or their marks.
    pub deleted_deeds: BTreeSet<DeedId>,
    /// Display name of each deed.
    pub names: BTreeMap<DeedId, DeedName>,
    /// Marks keyed by deed and werdy day.
    pub marks: BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    /// Change time in Unix milliseconds for each live mark. Old marks use zero.
    pub mark_revisions: BTreeMap<(DeedId, WerdyDay), u64>,
    /// Cleared marks and their change times. These prevent an old tab restoring a mark.
    pub cleared_marks: BTreeMap<(DeedId, WerdyDay), u64>,
    /// Day notes keyed by werdy day.
    pub day_notes: BTreeMap<WerdyDay, DayNote>,
    /// Change time for each live note.
    pub note_revisions: BTreeMap<WerdyDay, u64>,
    /// Deleted notes and their change times.
    pub cleared_notes: BTreeMap<WerdyDay, u64>,
    /// Notes covering chosen deeds, ordered by id.
    pub deed_notes: Vec<DeedNote>,
    /// Change time for each live deed note.
    pub deed_note_revisions: BTreeMap<NoteId, u64>,
    /// Deleted deed notes and their change times.
    pub cleared_deed_notes: BTreeMap<NoteId, u64>,
    /// Quran logs (#530), in id order.
    pub quran_logs: Vec<QuranLogEntry>,
    /// Change time for each live Quran log.
    pub quran_log_revisions: BTreeMap<QuranLogId, u64>,
    /// Deleted Quran logs and their change times.
    pub cleared_quran_logs: BTreeMap<QuranLogId, u64>,
    /// Private milestone notices the owner has dismissed.
    pub dismissed_milestones: BTreeSet<usize>,
    /// Badges whose earn moment this device has shown (decision 0068). None
    /// until the badges first run here; then every badge already earned is
    /// added without a moment.
    pub celebrated_badges: Option<BTreeSet<String>>,
    /// The newest finished day whose grace day or fresh start moment this
    /// device has dismissed (decision 0068). Moments on or before
    /// it never show again.
    pub streak_moment_seen: Option<WerdyDay>,
    /// Last werdy day when a welcome was shown.
    pub last_welcome_day: Option<WerdyDay>,
    /// Latest app version whose release notes have been seen.
    pub last_seen_version: Option<String>,
    /// Whether the owner has seen how the streak works (0068). It syncs, so
    /// the sheet shows once per account, not once per phone.
    pub streak_intro_seen: bool,
    /// Settings.
    pub settings: Settings,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocationChoice {
    #[default]
    Undecided,
    Automatic,
    Manual,
    Fallback,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FirstRunProgress {
    pub location_choice: LocationChoice,
    pub step: String,
    pub pending_level: Option<String>,
    pub extra_level: Option<String>,
    pub extra_ticks: BTreeSet<String>,
    pub own_deed_ids: BTreeSet<DeedId>,
    /// Only setup deeds move to the finish day; imported history stays dated.
    pub setup_deed_ids: BTreeSet<DeedId>,
}

impl OwnerData {
    /// Borrows the records in the form core's scoring functions take.
    pub fn records(&self) -> OwnerRecords<'_> {
        OwnerRecords {
            deeds: &self.deeds,
            marks: &self.marks,
            day_notes: &self.day_notes,
            deed_notes: &self.deed_notes,
            calendar: self.settings.calendar.clone(),
        }
    }

    /// Returns the next id candidate. Callers reject it when ids are exhausted.
    pub fn next_deed_id(&self) -> DeedId {
        let highest = self
            .deeds
            .iter()
            .map(|deed| deed.id.0)
            .chain(self.deleted_deeds.iter().map(|id| id.0))
            .chain(self.deed_keys.keys().map(|id| id.0))
            .max()
            .unwrap_or(0)
            .max(self.last_deed_id);
        DeedId(highest.saturating_add(1))
    }

    /// Records a mark or a clear. The change time grows within this copy of the data.
    pub fn set_mark(&mut self, deed_id: DeedId, day: WerdyDay, entry: Option<MarkEntry>, now: u64) {
        let key = (deed_id, day);
        let previous = self
            .mark_revisions
            .get(&key)
            .copied()
            .unwrap_or(0)
            .max(self.cleared_marks.get(&key).copied().unwrap_or(0));
        let changed_at = now.max(previous.saturating_add(1));
        match entry {
            Some(entry) => {
                self.marks.insert(key, entry);
                self.mark_revisions.insert(key, changed_at);
                self.cleared_marks.remove(&key);
            }
            None => {
                self.marks.remove(&key);
                self.mark_revisions.remove(&key);
                self.cleared_marks.insert(key, changed_at);
            }
        }
    }

    /// Records a note edit or deletion with a time that grows in this copy.
    pub fn set_day_note(&mut self, day: WerdyDay, note: Option<DayNote>, now: u64) {
        let previous = self
            .note_revisions
            .get(&day)
            .copied()
            .unwrap_or(0)
            .max(self.cleared_notes.get(&day).copied().unwrap_or(0));
        let changed_at = now.max(previous.saturating_add(1));
        match note {
            Some(note) => {
                self.day_notes.insert(day, note);
                self.note_revisions.insert(day, changed_at);
                self.cleared_notes.remove(&day);
            }
            None => {
                self.day_notes.remove(&day);
                self.note_revisions.remove(&day);
                self.cleared_notes.insert(day, changed_at);
            }
        }
    }

    /// Records a note edit or deletion with a time that grows in this copy.
    pub fn set_deed_note(
        &mut self,
        id: NoteId,
        note: Option<DeedNote>,
        now: u64,
    ) -> Result<(), StoreError> {
        let changed_at = now.max(self.deed_note_time(id).unwrap_or(0).saturating_add(1));
        self.replace_deed_note(id, note, changed_at)
    }

    /// Records a log a person saved or deleted, with a time that grows in this
    /// copy.
    pub fn set_quran_log(
        &mut self,
        id: QuranLogId,
        log: Option<QuranLogEntry>,
        now: u64,
    ) -> Result<(), StoreError> {
        let changed_at = now.max(self.quran_log_time(id).unwrap_or(0).saturating_add(1));
        self.replace_quran_log(id, log, changed_at)
    }

    /// Installs a Quran log state with its original revision. `None` deletes.
    pub fn replace_quran_log(
        &mut self,
        id: QuranLogId,
        log: Option<QuranLogEntry>,
        changed_at: u64,
    ) -> Result<(), StoreError> {
        if id.0 == 0 || log.as_ref().is_some_and(|log| log.id() != id) {
            return Err(StoreError::Corrupt(Corruption::InvalidQuranLogId));
        }
        self.quran_logs.retain(|existing| existing.id() != id);
        self.quran_log_revisions.remove(&id);
        self.cleared_quran_logs.remove(&id);
        if let Some(mut log) = log {
            log.resolve_filled(|deed| resolve_deed_alias(&self.starter_deed_aliases, deed));
            self.quran_logs.push(log);
            self.quran_logs.sort_unstable_by_key(QuranLogEntry::id);
            self.quran_log_revisions.insert(id, changed_at);
        } else {
            self.cleared_quran_logs.insert(id, changed_at);
        }
        Ok(())
    }

    fn quran_log_time(&self, id: QuranLogId) -> Option<u64> {
        self.quran_log_revisions
            .get(&id)
            .or_else(|| self.cleared_quran_logs.get(&id))
            .copied()
    }

    /// Installs a deed note state with its original revision.
    pub fn replace_deed_note(
        &mut self,
        id: NoteId,
        note: Option<DeedNote>,
        changed_at: u64,
    ) -> Result<(), StoreError> {
        if id.0 == 0 || note.as_ref().is_some_and(|note| note.id() != id) {
            return Err(StoreError::Corrupt(Corruption::InvalidDeedNoteId));
        }
        self.deed_notes.retain(|existing| existing.id() != id);
        self.deed_note_revisions.remove(&id);
        self.cleared_deed_notes.remove(&id);
        if let Some(mut note) = note {
            note.resolve_deeds(|deed| resolve_deed_alias(&self.starter_deed_aliases, deed));
            self.deed_notes.push(note);
            self.deed_notes.sort_unstable_by_key(DeedNote::id);
            self.deed_note_revisions.insert(id, changed_at);
        } else {
            self.cleared_deed_notes.insert(id, changed_at);
        }
        Ok(())
    }

    fn deed_note_time(&self, id: NoteId) -> Option<u64> {
        self.deed_note_revisions
            .get(&id)
            .or_else(|| self.cleared_deed_notes.get(&id))
            .copied()
    }

    /// A lasting identity is useful while the deed, a note or a log refers to it.
    pub fn retained_deed_ids(&self) -> BTreeSet<DeedId> {
        self.deeds
            .iter()
            .map(|deed| deed.id)
            .chain(self.deleted_deeds.iter().copied())
            .chain(
                self.deed_notes
                    .iter()
                    .flat_map(|note| note.source_deeds().iter().copied()),
            )
            .chain(
                self.quran_logs
                    .iter()
                    .flat_map(|log| log.source_filled().iter().copied()),
            )
            .chain(
                self.starter_deed_aliases
                    .iter()
                    .flat_map(|(&from, &into)| [from, into]),
            )
            .collect()
    }

    /// The deed that now stands for `id`: the kept copy when duplicate repair
    /// folded `id` into another deed, otherwise `id` itself.
    pub fn resolved_deed_id(&self, id: DeedId) -> DeedId {
        resolve_deed_alias(&self.starter_deed_aliases, id)
    }

    /// Records a starter merge. A cyclic replacement is ignored.
    pub fn keep_starter_deed_alias(&mut self, from: DeedId, into: DeedId) {
        if from != resolve_deed_alias(&self.starter_deed_aliases, into) {
            self.starter_deed_aliases.insert(from, into);
        }
    }

    /// Points the deeds that notes and logs name at the kept starter copy.
    pub fn resolve_referenced_deeds(&mut self) {
        for note in &mut self.deed_notes {
            note.resolve_deeds(|deed| resolve_deed_alias(&self.starter_deed_aliases, deed));
        }
        for log in &mut self.quran_logs {
            log.resolve_filled(|deed| resolve_deed_alias(&self.starter_deed_aliases, deed));
        }
    }

    /// Transfers Friday upgrade markers when the surviving rule keeps the exclusion.
    pub fn resolve_friday_upgrade_markers(&mut self) {
        self.friday_upgrade_handled = std::mem::take(&mut self.friday_upgrade_handled)
            .into_iter()
            .filter_map(|id| {
                let retained = resolve_deed_alias(&self.starter_deed_aliases, id);
                if self.deleted_deeds.contains(&retained) {
                    return None;
                }
                if id == retained {
                    return Some(retained);
                }
                self.deeds
                    .iter()
                    .find(|deed| deed.id == retained)
                    .and_then(|deed| deed.rule_versions().last())
                    .and_then(|(_, rule)| excludes_friday(&rule.schedule).then_some(retained))
            })
            .collect();
    }

    /// Keeps one deed per starter key. A sheet set up on one device and an
    /// account set up on another each have their own copy of a starter deed,
    /// so the first sync brings both. Every device picks the same deed to
    /// keep: the oldest, then the lowest lasting key, so every moved mark
    /// falls inside its lifetime. The other copies are deleted and their marks
    /// move to the kept deed. On a day both have, a mark not yet sent (in
    /// `unsent`) wins, otherwise the later change. Returns whether anything changed.
    /// Groups with a deed in `held` wait so unreadable edits are not lost.
    /// Support copies keep their own history even after a student leaves.
    pub fn merge_duplicate_starters(
        &mut self,
        unsent: &BTreeSet<(DeedId, WerdyDay)>,
        held: &BTreeSet<DeedId>,
    ) -> bool {
        let mut groups: BTreeMap<&str, Vec<DeedId>> = BTreeMap::new();
        for deed in &self.deeds {
            if self
                .deed_keys
                .get(&deed.id)
                .is_some_and(|key| key.install.starts_with(WATCHER_INSTALL_PREFIX))
            {
                continue;
            }
            if let Some(key) = self.starter_keys.get(&deed.id) {
                groups.entry(key).or_default().push(deed.id);
            }
        }
        let merges: Vec<Vec<DeedId>> = groups
            .into_values()
            .filter(|ids| {
                ids.len() > 1
                    && ids
                        .iter()
                        .all(|id| !held.contains(id) && !self.cohort_locked_deeds.contains(id))
            })
            .map(|mut ids| {
                ids.sort_by_key(|id| self.keep_order(*id));
                ids
            })
            .collect();
        for ids in &merges {
            if let Some((kept, copies)) = ids.split_first() {
                for copy in copies {
                    self.fold_deed_into(*copy, *kept, unsent);
                }
            }
        }
        if !merges.is_empty() {
            self.resolve_referenced_deeds();
            self.resolve_friday_upgrade_markers();
        }
        !merges.is_empty()
    }

    /// Sort key for choosing the deed to keep. Lower is kept.
    fn keep_order(&self, id: DeedId) -> (Option<WerdyDay>, bool, Option<DeedKey>) {
        let created_on = self
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .map(Deed::created_on);
        let key = self.deed_keys.get(&id).cloned();
        (created_on, key.is_none(), key)
    }

    fn fold_deed_into(
        &mut self,
        copy: DeedId,
        kept: DeedId,
        unsent: &BTreeSet<(DeedId, WerdyDay)>,
    ) {
        self.fold_marks(copy, kept, unsent);
        self.fold_rule_edits(copy, kept);
        self.fold_active_days(copy, kept);
        self.fold_live_state(copy, kept);
        self.keep_starter_deed_alias(copy, kept);
        // A name the owner typed on the copy beats a starter name.
        if let Some(DeedName::Text(text)) = self.names.remove(&copy)
            && !matches!(self.names.get(&kept), Some(DeedName::Text(_)))
        {
            self.names.insert(kept, DeedName::Text(text));
        }
        if let Some(time) = self.settings.reminders.deeds.remove(&copy) {
            self.settings.reminders.deeds.entry(kept).or_insert(time);
        }
        self.deeds.retain(|deed| deed.id != copy);
        self.marks.retain(|(deed_id, _), _| *deed_id != copy);
        self.mark_revisions
            .retain(|(deed_id, _), _| *deed_id != copy);
        self.cleared_marks
            .retain(|(deed_id, _), _| *deed_id != copy);
        self.starter_keys.remove(&copy);
        self.added_by.remove(&copy);
        if self.level_group_move_handled.remove(&copy) {
            self.level_group_move_handled.insert(kept);
        }
        self.deleted_deeds.insert(copy);
    }

    /// Moves the copy's marks and clears. On each day an unsent change wins,
    /// then the later one. Unsent rows carry no server time yet, so their
    /// saved time cannot be compared with a synced one.
    fn fold_marks(&mut self, copy: DeedId, kept: DeedId, unsent: &BTreeSet<(DeedId, WerdyDay)>) {
        let copy_days: BTreeSet<WerdyDay> = self
            .marks
            .keys()
            .chain(self.cleared_marks.keys())
            .filter(|(deed_id, _)| *deed_id == copy)
            .map(|(_, day)| *day)
            .collect();
        for day in copy_days {
            let changed_at = |id: DeedId| {
                self.mark_revisions
                    .get(&(id, day))
                    .or(self.cleared_marks.get(&(id, day)))
                    .copied()
            };
            let copy_time = changed_at(copy).unwrap_or(0);
            let copy_wins = match (unsent.contains(&(copy, day)), unsent.contains(&(kept, day))) {
                (true, false) => true,
                (false, true) => false,
                _ => changed_at(kept).is_none_or(|kept_time| copy_time > kept_time),
            };
            if !copy_wins {
                continue;
            }
            let entry = self.marks.get(&(copy, day)).cloned();
            self.set_mark(kept, day, entry, copy_time);
        }
    }

    /// A live copy means the owner still uses this deed, so an archived kept
    /// deed comes back from the day the copy started.
    fn fold_live_state(&mut self, copy: DeedId, kept: DeedId) {
        let Some(copy_start) = self
            .deeds
            .iter()
            .find(|deed| deed.id == copy && deed.archived_from().is_none())
            .map(Deed::created_on)
        else {
            return;
        };
        if let Some(kept_deed) = self.deeds.iter_mut().find(|deed| deed.id == kept)
            && let Some(archived_from) = kept_deed.archived_from()
        {
            // Cannot fail: the day is not before the archive start.
            kept_deed.restore(archived_from.max(copy_start)).ok();
        }
    }

    /// The kept deed counts every day the copy counted, so a sign up window
    /// gap on one copy never hides the other copy's marks.
    fn fold_active_days(&mut self, copy: DeedId, kept: DeedId) {
        let Some(copy_deed) = self.deeds.iter().find(|deed| deed.id == copy).cloned() else {
            return;
        };
        if let Some(kept_deed) = self.deeds.iter_mut().find(|deed| deed.id == kept) {
            kept_deed.reopen_days_active_in(&copy_deed);
        }
    }

    /// Replays rule edits made on the copy, taking only the fields each one
    /// changed. An edit on the copy's creation day replaced its first rule in
    /// place, so it cannot be told apart from the starter rule and stays out.
    fn fold_rule_edits(&mut self, copy: DeedId, kept: DeedId) {
        let Some(copy_deed) = self.deeds.iter().find(|deed| deed.id == copy).cloned() else {
            return;
        };
        let upgrade_day = if self.friday_upgrade_handled.contains(&copy) {
            copy_deed
                .rule_versions()
                .find_map(|(day, rule)| excludes_friday(&rule.schedule).then_some(day))
        } else {
            None
        };
        if let Some(kept_deed) = self.deeds.iter_mut().find(|deed| deed.id == kept) {
            let mut previous = None;
            for (day, rule) in copy_deed.rule_versions() {
                let before = previous.replace(rule);
                // On creation day the upgrade replaces the first rule in place.
                if Some(day) == upgrade_day
                    && before.is_none_or(|old| {
                        old.schedule.without_weekday(Weekday::Friday).as_ref()
                            == Some(&rule.schedule)
                    })
                {
                    if !self.friday_upgrade_handled.contains(&kept)
                        && let Some(revised) = fold_friday_edit(kept_deed, day)
                    {
                        *kept_deed = revised;
                    }
                    // The upgrade never changes a target or category, so a
                    // change to either that day is the owner's own edit.
                    if let Some(old) = before {
                        let owner_edit = DeedRule {
                            schedule: old.schedule.clone(),
                            slot: old.slot.clone(),
                            ..rule.clone()
                        };
                        if let Some(revised) = fold_edit(kept_deed, day, old, &owner_edit) {
                            *kept_deed = revised;
                        }
                    }
                } else if let Some(old) = before
                    && let Some(revised) = fold_edit(kept_deed, day, old, rule)
                {
                    *kept_deed = revised;
                }
            }
            if let Some(friday) = upgrade_day.and_then(friday_on_or_after) {
                self.friday_upgrade_handled.remove(&copy);
                if kept_deed
                    .rule_on(friday)
                    .is_some_and(|rule| excludes_friday(&rule.schedule))
                {
                    self.friday_upgrade_handled.insert(kept);
                }
            }
        }
    }
}

/// Puts one edit of the removed copy onto the kept deed from `day`. A field
/// the kept deed changed on a later day keeps the kept history.
fn fold_edit(kept: &Deed, day: WerdyDay, before: &DeedRule, after: &DeedRule) -> Option<Deed> {
    let current = kept.rule_on(day)?;
    let edited = kept
        .rule_versions()
        .filter(|(from, _)| *from > day)
        .fold(current.with_changes(before, after), |edited, (_, later)| {
            edited.with_changes(later, current)
        });
    kept.with_field_edit(day, current, &edited)
}

fn excludes_friday(schedule: &Schedule) -> bool {
    matches!(schedule, Schedule::Weekdays(days) if !days.contains(&Weekday::Friday))
}

fn friday_on_or_after(mut day: WerdyDay) -> Option<WerdyDay> {
    while day.weekday() != Weekday::Friday {
        day = day.next().ok()?;
    }
    Some(day)
}

fn fold_friday_edit(kept: &Deed, day: WerdyDay) -> Option<Deed> {
    // An owner who put Friday back on the retained copy keeps that choice.
    if kept
        .rule_versions()
        .any(|(from, rule)| from <= day && excludes_friday(&rule.schedule))
    {
        return None;
    }
    let current = kept.rule_on(day)?;
    let schedule = current.schedule.without_weekday(Weekday::Friday)?;
    // A target or slot edit retains the exclusion until the schedule itself changes.
    let later = kept.rule_versions().filter(|(from, _)| *from > day);
    let edits = std::iter::once((day, current))
        .chain(later.take_while(|(_, rule)| rule.schedule == current.schedule))
        .map(|(from, rule)| {
            (
                from,
                DeedRule {
                    schedule: schedule.clone(),
                    ..rule.clone()
                },
            )
        });
    kept.with_rule_edits(edits)
}

/// Combines marks, notes, deleted deeds and issued ids from tab copies.
/// Live deeds, names and settings use the stored copy.
/// For each deed and day, the greater change time wins.
/// A mark or note clear has a saved tombstone. Equal times keep the stored copy.
/// Version one marks have time zero, so any new change wins over them.
/// Conflicting deed identities return an error without changing either copy.
pub fn merge_records(stored: &OwnerData, local: &OwnerData) -> Result<OwnerData, StoreError> {
    merge_records_into(stored.clone(), local)
}

/// [`merge_records`] for a caller that no longer needs the stored copy, so it
/// is not copied first. On an error the stored copy is gone.
pub fn merge_records_into(stored: OwnerData, local: &OwnerData) -> Result<OwnerData, StoreError> {
    let mut merged = stored;
    merged
        .level_group_move_handled
        .extend(&local.level_group_move_handled);
    merged
        .friday_upgrade_handled
        .extend(&local.friday_upgrade_handled);
    merged
        .dismissed_milestones
        .extend(&local.dismissed_milestones);
    if let Some(local_badges) = &local.celebrated_badges {
        merged
            .celebrated_badges
            .get_or_insert_with(BTreeSet::new)
            .extend(local_badges.iter().cloned());
    }
    merged.last_welcome_day = merged.last_welcome_day.max(local.last_welcome_day);
    merged.streak_moment_seen = merged.streak_moment_seen.max(local.streak_moment_seen);
    merged.streak_intro_seen |= local.streak_intro_seen;
    merged.history_imported |= local.history_imported;
    merged.last_seen_version = greater_app_version(
        merged.last_seen_version.as_deref(),
        local.last_seen_version.as_deref(),
    );
    merged.last_deed_id = merged.last_deed_id.max(local.last_deed_id);
    // The window is set once, at the end of setup; a later copy keeps its
    // end. Deeds that joined it later, on this tab or another, all stay in.
    match (&mut merged.sign_up_window, &local.sign_up_window) {
        (None, local_window) => merged.sign_up_window.clone_from(local_window),
        (Some(stored), Some(local_window)) if stored.end == local_window.end => {
            stored.deeds.extend(&local_window.deeds);
            for (deed, days) in &local_window.sit_out {
                stored.sit_out.entry(*deed).or_default().extend(days);
            }
        }
        _ => {}
    }
    merged.deleted_deeds.extend(&local.deleted_deeds);
    merge_live_marks(&mut merged, local);
    merge_clears(&mut merged, local);
    merge_live_notes(&mut merged, local);
    merge_cleared_notes(&mut merged, local);
    for note in &local.deed_notes {
        let id = note.id();
        let time = local.deed_note_time(id).unwrap_or(0);
        if merged.deed_note_time(id).is_none_or(|stored| time > stored) {
            merged.replace_deed_note(id, Some(note.clone()), time)?;
        }
    }
    for (&id, &time) in &local.cleared_deed_notes {
        if merged.deed_note_time(id).is_none_or(|stored| time > stored) {
            merged.replace_deed_note(id, None, time)?;
        }
    }
    for log in &local.quran_logs {
        let id = log.id();
        let time = local.quran_log_time(id).unwrap_or(0);
        if merged.quran_log_time(id).is_none_or(|stored| time > stored) {
            merged.replace_quran_log(id, Some(log.clone()), time)?;
        }
    }
    for (&id, &time) in &local.cleared_quran_logs {
        if merged.quran_log_time(id).is_none_or(|stored| time > stored) {
            merged.replace_quran_log(id, None, time)?;
        }
    }
    for (&from, &into) in &local.starter_deed_aliases {
        if !merged.starter_deed_aliases.contains_key(&from) {
            merged.keep_starter_deed_alias(from, into);
        }
    }
    merged.resolve_referenced_deeds();
    merged.resolve_friday_upgrade_markers();
    merged
        .deeds
        .retain(|deed| !merged.deleted_deeds.contains(&deed.id));
    merged
        .names
        .retain(|id, _| !merged.deleted_deeds.contains(id));
    merged
        .starter_keys
        .retain(|id, _| !merged.deleted_deeds.contains(id));
    merged
        .marks
        .retain(|(id, _), _| !merged.deleted_deeds.contains(id));
    merged
        .mark_revisions
        .retain(|(id, _), _| !merged.deleted_deeds.contains(id));
    merged
        .cleared_marks
        .retain(|(id, _), _| !merged.deleted_deeds.contains(id));
    merged
        .added_by
        .retain(|id, _| !merged.deleted_deeds.contains(id));
    merged
        .cohort_locked_deeds
        .retain(|id| !merged.deleted_deeds.contains(id));
    merged.merge_deed_keys(local)?;
    Ok(merged)
}

impl OwnerData {
    /// Copies identities only after the caller has chosen the surviving deeds.
    /// Conflicting identities need caller intervention, never silent reassignment.
    pub fn merge_deed_keys(&mut self, local: &Self) -> Result<(), StoreError> {
        let ids = self.retained_deed_ids();
        let mut keys = self.deed_keys.clone();
        keys.retain(|id, _| ids.contains(id));
        for (id, key) in &local.deed_keys {
            if ids.contains(id) {
                if keys.get(id).is_some_and(|stored| stored != key) {
                    return Err(StoreError::Corrupt(Corruption::ConflictingDeedIdentity));
                }
                keys.insert(*id, key.clone());
            }
        }
        let unique: BTreeSet<_> = keys.values().collect();
        if unique.len() != keys.len() {
            return Err(StoreError::Corrupt(Corruption::DuplicateDeedIdentity));
        }
        self.deed_keys = keys;
        Ok(())
    }
}

fn resolve_deed_alias(aliases: &BTreeMap<DeedId, DeedId>, original: DeedId) -> DeedId {
    let mut deed = original;
    for _ in 0..=aliases.len() {
        let Some(&next) = aliases.get(&deed) else {
            return deed;
        };
        deed = next;
    }
    original
}

fn note_change_time(data: &OwnerData, day: WerdyDay) -> u64 {
    data.note_revisions
        .get(&day)
        .or_else(|| data.cleared_notes.get(&day))
        .copied()
        .unwrap_or(0)
}

fn merge_live_notes(merged: &mut OwnerData, local: &OwnerData) {
    for (day, note) in &local.day_notes {
        let time = local.note_revisions.get(day).copied().unwrap_or(0);
        if time > note_change_time(merged, *day)
            || (!merged.day_notes.contains_key(day) && !merged.cleared_notes.contains_key(day))
        {
            merged.day_notes.insert(*day, note.clone());
            merged.cleared_notes.remove(day);
            if time > 0 {
                merged.note_revisions.insert(*day, time);
            } else {
                merged.note_revisions.remove(day);
            }
        }
    }
}

fn merge_cleared_notes(merged: &mut OwnerData, local: &OwnerData) {
    for (day, time) in &local.cleared_notes {
        if *time > note_change_time(merged, *day)
            || (!merged.day_notes.contains_key(day) && !merged.cleared_notes.contains_key(day))
        {
            merged.day_notes.remove(day);
            merged.note_revisions.remove(day);
            merged.cleared_notes.insert(*day, *time);
        }
    }
}

fn merge_live_marks(merged: &mut OwnerData, local: &OwnerData) {
    for (key, entry) in &local.marks {
        let local_time = local.mark_revisions.get(key).copied().unwrap_or(0);
        if local_time > change_time(merged, key) || !has_change(merged, key) {
            merged.marks.insert(*key, *entry);
            merged.cleared_marks.remove(key);
            if local_time > 0 {
                merged.mark_revisions.insert(*key, local_time);
            } else {
                merged.mark_revisions.remove(key);
            }
        }
    }
}

fn merge_clears(merged: &mut OwnerData, local: &OwnerData) {
    for (key, local_time) in &local.cleared_marks {
        if *local_time > change_time(merged, key) || !has_change(merged, key) {
            merged.marks.remove(key);
            merged.mark_revisions.remove(key);
            merged.cleared_marks.insert(*key, *local_time);
        }
    }
}

fn has_change(data: &OwnerData, key: &(DeedId, WerdyDay)) -> bool {
    data.marks.contains_key(key) || data.cleared_marks.contains_key(key)
}

fn change_time(data: &OwnerData, key: &(DeedId, WerdyDay)) -> u64 {
    data.mark_revisions
        .get(key)
        .or_else(|| data.cleared_marks.get(key))
        .copied()
        .unwrap_or(0)
}

/// JSON layout. Maps become lists because JSON object keys must be text.
#[derive(Serialize, Deserialize)]
struct DataFile<S = Settings> {
    schema_version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    added_by: BTreeMap<DeedId, String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    cohort_locked_deeds: BTreeSet<DeedId>,
    #[serde(default)]
    deed_keys: Vec<DeedKeyEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    starter_deed_aliases: BTreeMap<DeedId, DeedId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    demo_generation: Option<String>,
    #[serde(default = "legacy_complete")]
    first_run_complete: bool,
    #[serde(default)]
    first_run: FirstRunProgress,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sign_up_window: Option<SignUpWindow>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    history_imported: bool,
    #[serde(default)]
    chosen_sets: Vec<String>,
    #[serde(default)]
    starter_keys: Vec<StarterKeyEntry>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    level_group_move_handled: BTreeSet<DeedId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    friday_upgrade_handled: BTreeSet<DeedId>,
    deeds: Vec<Deed>,
    #[serde(default)]
    last_deed_id: u64,
    #[serde(default)]
    deleted_deeds: Vec<DeedId>,
    names: Vec<NameEntry>,
    marks: Vec<MarkRecord>,
    #[serde(default)]
    cleared_marks: Vec<ClearRecord>,
    #[serde(default)]
    day_notes: Vec<NoteRecord>,
    #[serde(default)]
    cleared_notes: Vec<NoteClearRecord>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    deed_notes: Vec<DeedNoteRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cleared_deed_notes: BTreeMap<NoteId, u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    quran_logs: Vec<QuranLogRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    cleared_quran_logs: BTreeMap<QuranLogId, u64>,
    #[serde(default)]
    dismissed_milestones: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    celebrated_badges: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    streak_moment_seen: Option<WerdyDay>,
    #[serde(default)]
    last_welcome_day: Option<WerdyDay>,
    #[serde(default)]
    last_seen_version: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    streak_intro_seen: bool,
    settings: S,
}

/// Settings written through schema version three.
#[derive(Deserialize)]
struct LegacySettings {
    language: String,
    theme: Theme,
    #[serde(default = "default_hijri_offset")]
    hijri_offset: HijriOffset,
}

fn legacy_complete() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct StarterKeyEntry {
    deed_id: DeedId,
    key: String,
}

#[derive(Serialize, Deserialize)]
struct DeedKeyEntry {
    deed_id: DeedId,
    key: DeedKey,
}

fn default_hijri_offset() -> HijriOffset {
    HijriOffset::PLUS_ONE
}

impl From<LegacySettings> for Settings {
    fn from(old: LegacySettings) -> Self {
        Self {
            language: old.language,
            theme: old.theme,
            palette: Palette::default(),
            digits: Digits::Western,
            calendar: CalendarSettings::new(old.hijri_offset),
            location: None,
            prayer_method: PrayerMethod::default(),
            reminders: ReminderSettings::default(),
            show_streak: true,
            quran_plan: QuranPlan::default(),
        }
    }
}

impl<S> DataFile<S> {
    fn map_settings<T>(self, convert: impl FnOnce(S) -> T) -> DataFile<T> {
        DataFile {
            schema_version: self.schema_version,
            added_by: self.added_by,
            cohort_locked_deeds: self.cohort_locked_deeds,
            deed_keys: self.deed_keys,
            starter_deed_aliases: self.starter_deed_aliases,
            demo_generation: self.demo_generation,
            first_run_complete: self.first_run_complete,
            first_run: self.first_run,
            sign_up_window: self.sign_up_window,
            history_imported: self.history_imported,
            chosen_sets: self.chosen_sets,
            starter_keys: self.starter_keys,
            level_group_move_handled: self.level_group_move_handled,
            friday_upgrade_handled: self.friday_upgrade_handled,
            deeds: self.deeds,
            last_deed_id: self.last_deed_id,
            deleted_deeds: self.deleted_deeds,
            names: self.names,
            marks: self.marks,
            cleared_marks: self.cleared_marks,
            day_notes: self.day_notes,
            cleared_notes: self.cleared_notes,
            deed_notes: self.deed_notes,
            cleared_deed_notes: self.cleared_deed_notes,
            quran_logs: self.quran_logs,
            cleared_quran_logs: self.cleared_quran_logs,
            dismissed_milestones: self.dismissed_milestones,
            celebrated_badges: self.celebrated_badges,
            streak_moment_seen: self.streak_moment_seen,
            last_welcome_day: self.last_welcome_day,
            last_seen_version: self.last_seen_version,
            streak_intro_seen: self.streak_intro_seen,
            settings: convert(self.settings),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct NameEntry {
    deed_id: DeedId,
    name: DeedName,
}

#[derive(Serialize, Deserialize)]
struct MarkRecord {
    deed_id: DeedId,
    day: WerdyDay,
    entry: MarkEntry,
    #[serde(default)]
    changed_at: u64,
}

#[derive(Serialize, Deserialize)]
struct ClearRecord {
    deed_id: DeedId,
    day: WerdyDay,
    changed_at: u64,
}

#[derive(Serialize, Deserialize)]
struct NoteRecord {
    day: WerdyDay,
    note: DayNote,
    #[serde(default)]
    changed_at: u64,
}

#[derive(Serialize, Deserialize)]
struct DeedNoteRecord {
    note: DeedNote,
    changed_at: u64,
}

#[derive(Serialize, Deserialize)]
struct QuranLogRecord {
    log: QuranLogEntry,
    changed_at: u64,
}

#[derive(Serialize, Deserialize)]
struct NoteClearRecord {
    day: WerdyDay,
    changed_at: u64,
}

/// Version only, read first so a newer layout is reported clearly.
#[derive(Deserialize)]
struct VersionProbe {
    schema_version: u32,
}

/// Turns the records into JSON text. The layout borrows from `data`, so no
/// collection is copied just to be written (#447).
pub fn to_json(data: &OwnerData) -> Result<String, StoreError> {
    serde_json::to_string(&DataFileOut::new(data))
        .map_err(|error| StoreError::Corrupt(Corruption::Json(error.to_string())))
}

/// The same JSON layout as [`DataFile`], written from borrowed records.
/// Lists that `DataFile` builds from maps are written straight from the maps.
#[derive(Serialize)]
struct DataFileOut<'a> {
    schema_version: u32,
    #[serde(skip_serializing_if = "is_empty_map")]
    added_by: &'a BTreeMap<DeedId, String>,
    #[serde(skip_serializing_if = "is_empty_set")]
    cohort_locked_deeds: &'a BTreeSet<DeedId>,
    deed_keys: Rows<'a, DeedKeyEntryOut<'a>>,
    #[serde(skip_serializing_if = "is_empty_map")]
    starter_deed_aliases: &'a BTreeMap<DeedId, DeedId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    demo_generation: Option<&'a String>,
    first_run_complete: bool,
    first_run: &'a FirstRunProgress,
    #[serde(skip_serializing_if = "Option::is_none")]
    sign_up_window: Option<&'a SignUpWindow>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    history_imported: bool,
    chosen_sets: &'a BTreeSet<String>,
    starter_keys: Rows<'a, StarterKeyEntryOut<'a>>,
    #[serde(skip_serializing_if = "is_empty_set")]
    level_group_move_handled: &'a BTreeSet<DeedId>,
    #[serde(skip_serializing_if = "is_empty_set")]
    friday_upgrade_handled: &'a BTreeSet<DeedId>,
    deeds: &'a [Deed],
    last_deed_id: u64,
    deleted_deeds: &'a BTreeSet<DeedId>,
    names: Rows<'a, NameEntryOut<'a>>,
    marks: Rows<'a, MarkRecord>,
    cleared_marks: Rows<'a, ClearRecord>,
    day_notes: Rows<'a, NoteRecordOut<'a>>,
    cleared_notes: Rows<'a, NoteClearRecord>,
    #[serde(skip_serializing_if = "Rows::is_empty")]
    deed_notes: Rows<'a, DeedNoteRecordOut<'a>>,
    #[serde(skip_serializing_if = "is_empty_map")]
    cleared_deed_notes: &'a BTreeMap<NoteId, u64>,
    #[serde(skip_serializing_if = "Rows::is_empty")]
    quran_logs: Rows<'a, QuranLogRecordOut<'a>>,
    #[serde(skip_serializing_if = "is_empty_map")]
    cleared_quran_logs: &'a BTreeMap<QuranLogId, u64>,
    dismissed_milestones: &'a BTreeSet<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    celebrated_badges: Option<&'a BTreeSet<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    streak_moment_seen: Option<WerdyDay>,
    last_welcome_day: Option<WerdyDay>,
    last_seen_version: &'a Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    streak_intro_seen: bool,
    settings: &'a Settings,
}

impl<'a> DataFileOut<'a> {
    fn new(data: &'a OwnerData) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            added_by: &data.added_by,
            cohort_locked_deeds: &data.cohort_locked_deeds,
            deed_keys: Rows::new(
                data.deed_keys.len(),
                data.deed_keys.iter().map(|(deed_id, key)| DeedKeyEntryOut {
                    deed_id: *deed_id,
                    key,
                }),
            ),
            starter_deed_aliases: &data.starter_deed_aliases,
            demo_generation: data.demo_generation.as_ref(),
            first_run_complete: data.first_run_complete,
            first_run: &data.first_run,
            sign_up_window: data.sign_up_window.as_ref(),
            history_imported: data.history_imported,
            chosen_sets: &data.chosen_sets,
            starter_keys: Rows::new(
                data.starter_keys.len(),
                data.starter_keys
                    .iter()
                    .map(|(deed_id, key)| StarterKeyEntryOut {
                        deed_id: *deed_id,
                        key,
                    }),
            ),
            level_group_move_handled: &data.level_group_move_handled,
            friday_upgrade_handled: &data.friday_upgrade_handled,
            deeds: &data.deeds,
            last_deed_id: data
                .last_deed_id
                .max(data.deeds.iter().map(|deed| deed.id.0).max().unwrap_or(0)),
            deleted_deeds: &data.deleted_deeds,
            names: Rows::new(
                data.names.len(),
                data.names.iter().map(|(deed_id, name)| NameEntryOut {
                    deed_id: *deed_id,
                    name,
                }),
            ),
            marks: Rows::new(
                data.marks.len(),
                data.marks
                    .iter()
                    .map(|(&(deed_id, day), entry)| MarkRecord {
                        deed_id,
                        day,
                        entry: *entry,
                        changed_at: data
                            .mark_revisions
                            .get(&(deed_id, day))
                            .copied()
                            .unwrap_or(0),
                    }),
            ),
            cleared_marks: Rows::new(
                data.cleared_marks.len(),
                data.cleared_marks
                    .iter()
                    .map(|(&(deed_id, day), changed_at)| ClearRecord {
                        deed_id,
                        day,
                        changed_at: *changed_at,
                    }),
            ),
            day_notes: Rows::new(
                data.day_notes.len(),
                data.day_notes.iter().map(|(day, note)| NoteRecordOut {
                    day: *day,
                    note,
                    changed_at: data.note_revisions.get(day).copied().unwrap_or(0),
                }),
            ),
            cleared_notes: Rows::new(
                data.cleared_notes.len(),
                data.cleared_notes
                    .iter()
                    .map(|(day, changed_at)| NoteClearRecord {
                        day: *day,
                        changed_at: *changed_at,
                    }),
            ),
            deed_notes: Rows::new(
                data.deed_notes.len(),
                data.deed_notes.iter().map(|note| DeedNoteRecordOut {
                    note,
                    changed_at: data.deed_note_time(note.id()).unwrap_or(0),
                }),
            ),
            cleared_deed_notes: &data.cleared_deed_notes,
            quran_logs: Rows::new(
                data.quran_logs.len(),
                data.quran_logs.iter().map(|log| QuranLogRecordOut {
                    log,
                    changed_at: data.quran_log_time(log.id()).unwrap_or(0),
                }),
            ),
            cleared_quran_logs: &data.cleared_quran_logs,
            dismissed_milestones: &data.dismissed_milestones,
            celebrated_badges: data.celebrated_badges.as_ref(),
            streak_moment_seen: data.streak_moment_seen,
            last_welcome_day: data.last_welcome_day,
            last_seen_version: &data.last_seen_version,
            streak_intro_seen: data.streak_intro_seen,
            settings: &data.settings,
        }
    }
}

/// A JSON list written from an iterator, so no list is built first. Serde
/// writes a value through a shared reference, so the iterator sits in a
/// cell and is taken on the one write.
struct Rows<'a, T> {
    len: usize,
    rows: RefCell<Option<Box<dyn Iterator<Item = T> + 'a>>>,
}

impl<'a, T> Rows<'a, T> {
    fn new(len: usize, rows: impl Iterator<Item = T> + 'a) -> Self {
        Self {
            len,
            rows: RefCell::new(Some(Box::new(rows))),
        }
    }

    fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<T: Serialize> Serialize for Rows<'_, T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let rows = self
            .rows
            .borrow_mut()
            .take()
            .ok_or_else(|| serde::ser::Error::custom("rows were already written"))?;
        serializer.collect_seq(rows)
    }
}

fn is_empty_map<K, V>(map: &&BTreeMap<K, V>) -> bool {
    map.is_empty()
}

fn is_empty_set<T>(set: &&BTreeSet<T>) -> bool {
    set.is_empty()
}

#[derive(Serialize)]
struct DeedKeyEntryOut<'a> {
    deed_id: DeedId,
    key: &'a DeedKey,
}

#[derive(Serialize)]
struct StarterKeyEntryOut<'a> {
    deed_id: DeedId,
    key: &'a String,
}

#[derive(Serialize)]
struct NameEntryOut<'a> {
    deed_id: DeedId,
    name: &'a DeedName,
}

#[derive(Serialize)]
struct NoteRecordOut<'a> {
    day: WerdyDay,
    note: &'a DayNote,
    changed_at: u64,
}

#[derive(Serialize)]
struct QuranLogRecordOut<'a> {
    log: &'a QuranLogEntry,
    changed_at: u64,
}

#[derive(Serialize)]
struct DeedNoteRecordOut<'a> {
    note: &'a DeedNote,
    changed_at: u64,
}

/// Reads records from JSON text. Bad JSON or invalid values return an error.
pub fn from_json(text: &str) -> Result<OwnerData, StoreError> {
    let corrupt =
        |error: serde_json::Error| StoreError::Corrupt(Corruption::Json(error.to_string()));
    let probe: VersionProbe = serde_json::from_str(text).map_err(corrupt)?;
    if !(1..=SCHEMA_VERSION).contains(&probe.schema_version) {
        return Err(StoreError::UnsupportedVersion(probe.schema_version));
    }
    let file: DataFile = if probe.schema_version < 4 {
        let legacy: DataFile<LegacySettings> = serde_json::from_str(text).map_err(corrupt)?;
        legacy.map_settings(Settings::from)
    } else {
        serde_json::from_str(text).map_err(corrupt)?
    };
    if let Some(location) = &file.settings.location
        && (!(-9_000..=9_000).contains(&location.latitude_hundredths)
            || !(-18_000..=18_000).contains(&location.longitude_hundredths))
    {
        return Err(StoreError::Corrupt(Corruption::LocationOutOfRange));
    }

    let mut deed_ids = BTreeSet::new();
    for deed in &file.deeds {
        if !deed_ids.insert(deed.id) {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let mut deleted_deeds = BTreeSet::new();
    for id in file.deleted_deeds {
        if deed_ids.contains(&id) || !deleted_deeds.insert(id) {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let last_deed_id = file.last_deed_id.max(
        deed_ids
            .iter()
            .chain(&deleted_deeds)
            .map(|id| id.0)
            .max()
            .unwrap_or(0),
    );

    let mut marks = BTreeMap::new();
    let mut mark_revisions = BTreeMap::new();
    for record in file.marks {
        if marks
            .insert((record.deed_id, record.day), record.entry)
            .is_some()
        {
            return Err(StoreError::DuplicateEntry);
        }
        if record.changed_at > 0 {
            mark_revisions.insert((record.deed_id, record.day), record.changed_at);
        }
    }
    let mut cleared_marks = BTreeMap::new();
    for record in file.cleared_marks {
        let key = (record.deed_id, record.day);
        if marks.contains_key(&key) || cleared_marks.insert(key, record.changed_at).is_some() {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let mut day_notes = BTreeMap::new();
    let mut note_revisions = BTreeMap::new();
    for record in file.day_notes {
        if day_notes.insert(record.day, record.note).is_some() {
            return Err(StoreError::DuplicateEntry);
        }
        if record.changed_at > 0 {
            note_revisions.insert(record.day, record.changed_at);
        }
    }
    let mut cleared_notes = BTreeMap::new();
    for record in file.cleared_notes {
        if day_notes.contains_key(&record.day)
            || cleared_notes
                .insert(record.day, record.changed_at)
                .is_some()
        {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let mut names = BTreeMap::new();
    for entry in file.names {
        if names.insert(entry.deed_id, entry.name).is_some() {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let chosen_sets: BTreeSet<_> = file.chosen_sets.iter().cloned().collect();
    if chosen_sets.len() != file.chosen_sets.len() {
        return Err(StoreError::DuplicateEntry);
    }
    let mut starter_keys = BTreeMap::new();
    for entry in file.starter_keys {
        if !deed_ids.contains(&entry.deed_id)
            || starter_keys.insert(entry.deed_id, entry.key).is_some()
        {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let dismissed_milestones: BTreeSet<_> = file.dismissed_milestones.iter().copied().collect();
    if dismissed_milestones.len() != file.dismissed_milestones.len() {
        return Err(StoreError::DuplicateEntry);
    }
    let mut deed_keys = BTreeMap::new();
    let mut wire_ids = BTreeSet::new();
    let mut deed_note_revisions = BTreeMap::new();
    let mut deed_notes = Vec::new();
    for record in file.deed_notes {
        let id = record.note.id();
        if id.0 == 0
            || file.cleared_deed_notes.contains_key(&id)
            || deed_note_revisions.insert(id, record.changed_at).is_some()
        {
            return Err(StoreError::Corrupt(
                Corruption::InvalidOrDuplicateDeedNoteId,
            ));
        }
        deed_notes.push(record.note);
    }
    if file.cleared_deed_notes.contains_key(&NoteId(0)) {
        return Err(StoreError::Corrupt(Corruption::InvalidDeedNoteId));
    }
    deed_notes.sort_unstable_by_key(DeedNote::id);
    let mut quran_log_revisions = BTreeMap::new();
    let mut quran_logs = Vec::new();
    for record in file.quran_logs {
        let id = record.log.id();
        if file.cleared_quran_logs.contains_key(&id)
            || quran_log_revisions.insert(id, record.changed_at).is_some()
        {
            return Err(StoreError::Corrupt(
                Corruption::InvalidOrDuplicateQuranLogId,
            ));
        }
        quran_logs.push(record.log);
    }
    if file.cleared_quran_logs.contains_key(&QuranLogId(0)) {
        return Err(StoreError::Corrupt(Corruption::InvalidQuranLogId));
    }
    quran_logs.sort_unstable_by_key(QuranLogEntry::id);
    let retained_alias_ids: BTreeSet<_> = file
        .starter_deed_aliases
        .iter()
        .flat_map(|(&from, &into)| [from, into])
        .collect();
    for entry in file.deed_keys {
        if (!deed_ids.contains(&entry.deed_id)
            && !deleted_deeds.contains(&entry.deed_id)
            && !deed_notes
                .iter()
                .any(|note| note.source_deeds().contains(&entry.deed_id))
            && !quran_logs
                .iter()
                .any(|log| log.source_filled().contains(&entry.deed_id))
            && !retained_alias_ids.contains(&entry.deed_id))
            || entry.key.sequence == 0
            || entry.key.install.is_empty()
            || entry.key.install.len() > 128
            || !entry
                .key
                .install
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err(StoreError::Corrupt(Corruption::InvalidDeedIdentity));
        }
        if !wire_ids.insert(entry.key.clone())
            || deed_keys.insert(entry.deed_id, entry.key).is_some()
        {
            return Err(StoreError::DuplicateEntry);
        }
    }
    let mut records = OwnerData {
        added_by: file.added_by,
        cohort_locked_deeds: file.cohort_locked_deeds,
        deed_keys,
        starter_deed_aliases: BTreeMap::new(),
        demo_generation: file.demo_generation,
        first_run_complete: file.first_run_complete,
        first_run: file.first_run,
        sign_up_window: file.sign_up_window,
        history_imported: file.history_imported,
        chosen_sets,
        starter_keys,
        level_group_move_handled: file.level_group_move_handled,
        friday_upgrade_handled: file.friday_upgrade_handled,
        deeds: file.deeds,
        last_deed_id,
        deleted_deeds,
        names,
        marks,
        mark_revisions,
        cleared_marks,
        day_notes,
        note_revisions,
        cleared_notes,
        deed_notes,
        deed_note_revisions,
        cleared_deed_notes: file.cleared_deed_notes,
        quran_logs,
        quran_log_revisions,
        cleared_quran_logs: file.cleared_quran_logs,
        dismissed_milestones,
        celebrated_badges: file.celebrated_badges.map(|ids| ids.into_iter().collect()),
        streak_moment_seen: file.streak_moment_seen,
        last_welcome_day: file.last_welcome_day,
        last_seen_version: file.last_seen_version,
        streak_intro_seen: file.streak_intro_seen,
        settings: file.settings,
    };
    for (from, into) in file.starter_deed_aliases {
        records.keep_starter_deed_alias(from, into);
    }
    records.resolve_referenced_deeds();
    records.resolve_friday_upgrade_markers();
    Ok(records)
}

/// A place that holds the owner's records.
pub trait Store {
    /// Identifies the account seen by the most recent load on this store.
    /// Stores with a single owner keep the default.
    fn owner_generation(&self) -> u64 {
        0
    }
    /// Deeds held for sync in the checkpoint corresponding to the most recent load.
    fn held_deed_ids(&self) -> BTreeSet<DeedId> {
        BTreeSet::new()
    }
    /// Loads the records, or `None` when nothing was saved yet.
    fn load(&self) -> Result<Option<OwnerData>, StoreError>;
    /// Saves the records, replacing what was there.
    fn save(&self, data: &OwnerData) -> Result<(), StoreError>;
    /// Saves records from a screen bound to the given account generation.
    fn save_for_owner(&self, data: &OwnerData, _generation: u64) -> Result<(), StoreError> {
        self.save(data)
    }
    /// Saves records whose JSON text the caller already made with
    /// [`to_json`], so a store that keeps the text does not make it again.
    fn save_json(&self, data: &OwnerData, _json: &str) -> Result<(), StoreError> {
        self.save(data)
    }
    /// Names what the store holds now. It changes whenever the saved records
    /// change, here or in another copy of the app. A caller that knows what it
    /// saved under this token can skip a load (#447). `None` means the store
    /// cannot tell, so the caller loads.
    fn records_token(&self) -> Option<u64> {
        None
    }
    /// The token of the most recent successful save on this store, when the
    /// store holds exactly the records that save was given. Reads nothing.
    fn saved_token(&self) -> Option<u64> {
        None
    }
}

/// Follows the JSON text one store handle last read or wrote, so the handle
/// can tell when another copy of the app changed it (#447). It keeps a hash
/// and a length, not the text.
#[derive(Debug, Default)]
pub struct TextWatch {
    seen: Cell<Option<(u64, usize)>>,
    token: Cell<u64>,
    saved: Cell<Option<u64>>,
}

impl TextWatch {
    /// Notes the text read now and returns its token. The token moves only
    /// when the text differs from the text read or written before.
    pub fn read(&self, text: Option<&str>) -> u64 {
        let seen = text.map(fingerprint);
        if self.seen.get() != seen {
            self.seen.set(seen);
            self.token.set(self.token.get().wrapping_add(1));
        }
        self.token.get()
    }

    /// Notes text this handle just wrote, made from the records it was given.
    pub fn wrote(&self, text: &str) {
        self.seen.set(Some(fingerprint(text)));
        self.token.set(self.token.get().wrapping_add(1));
        self.saved.set(Some(self.token.get()));
    }

    /// The token of the most recent write, while no other text was read since.
    pub fn saved(&self) -> Option<u64> {
        self.saved.get().filter(|saved| *saved == self.token.get())
    }
}

/// A hash and the length of `text`, to tell two texts apart without keeping
/// either of them.
pub fn fingerprint(text: &str) -> (u64, usize) {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    (
        BuildHasherDefault::<DefaultHasher>::default().hash_one(text),
        text.len(),
    )
}

/// Store that keeps the JSON in memory. Used in tests and as a fallback when
/// no lasting storage is available.
#[derive(Debug, Default)]
pub struct MemoryStore {
    text: RefCell<Option<String>>,
    watch: TextWatch,
}

impl Store for MemoryStore {
    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        self.text.borrow().as_deref().map(from_json).transpose()
    }

    fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
        self.save_json(data, &to_json(data)?)
    }

    fn save_json(&self, _data: &OwnerData, json: &str) -> Result<(), StoreError> {
        self.watch.wrote(json);
        *self.text.borrow_mut() = Some(json.to_owned());
        Ok(())
    }

    fn records_token(&self) -> Option<u64> {
        Some(self.watch.read(self.text.borrow().as_deref()))
    }

    fn saved_token(&self) -> Option<u64> {
        self.watch.saved()
    }
}
