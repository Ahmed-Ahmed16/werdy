//! Settings changes, held as pending edits until the next save.

use std::collections::BTreeMap;

use werdy_core::{DeedId, Error, HijriOffset, SlotKey, WerdyDay};
use werdy_store::{
    ClockTime, Digits, Location, Palette, PrayerMethod, QuranPlan, Settings, SlotReminder, Theme,
};

use super::{AppState, Screen};

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct PendingSettings {
    pub(super) language: Option<String>,
    pub(super) digits: Option<Digits>,
    pub(super) theme: Option<Theme>,
    pub(super) palette: Option<Palette>,
    pub(super) show_streak: Option<bool>,
    pub(super) location: Option<Option<Location>>,
    pub(super) prayer_method: Option<PrayerMethod>,
    pub(super) offsets: BTreeMap<WerdyDay, HijriOffset>,
    pub(super) slot_reminders: BTreeMap<SlotKey, Option<SlotReminder>>,
    pub(super) deed_reminders: BTreeMap<DeedId, ReminderChange>,
    pub(super) streak_reminder: Option<bool>,
    pub(super) quran_plan: Option<QuranPlan>,
}

/// A deed reminder this screen changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ReminderChange {
    /// The reminder before this screen's first unsaved change. `None` also
    /// when the screen showed another copy of this starter, so that a kept
    /// copy's reminder is left alone (#567).
    pub(super) seen: Option<ClockTime>,
    /// The reminder to save.
    pub(super) now: Option<ClockTime>,
}

impl PendingSettings {
    pub(super) fn apply_to(&self, settings: &mut Settings) {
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
        if let Some(plan) = &self.quran_plan {
            settings.quran_plan.clone_from(plan);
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
        for (id, change) in &self.deed_reminders {
            match change.now {
                Some(time) => {
                    settings.reminders.deeds.insert(*id, time);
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

impl AppState {
    /// Turns the streak and badges on or off. The switch syncs, so it also
    /// reaches the owner's other phones and their watchers.
    pub fn set_show_streak(&mut self, shown: bool) {
        self.data.settings.show_streak = shown;
        self.pending_settings.show_streak = Some(shown);
        if !shown && self.screen == Screen::Streak {
            self.screen = self.streak_parent;
        }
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

    pub(super) fn set_deed_reminder(&mut self, id: DeedId, reminder: Option<ClockTime>) {
        let duplicate = self.starter_restore_conflicts(id);
        let seen = self.data.settings.reminders.deeds.get(&id).copied();
        self.pending_settings
            .deed_reminders
            .entry(id)
            .or_insert(ReminderChange {
                seen: seen.filter(|_| !duplicate),
                now: reminder,
            })
            .now = reminder;
        match reminder {
            Some(time) => {
                self.data.settings.reminders.deeds.insert(id, time);
            }
            None => {
                self.data.settings.reminders.deeds.remove(&id);
            }
        }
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
}
