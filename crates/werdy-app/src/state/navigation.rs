//! Screens, the day on screen, and moving between days.

use werdy_core::{DailySheet, DeedId, WerdyDay, daily_sheet};

use super::{AppState, SaveStatus};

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

/// One page under Settings, opened from a row of the Settings home.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum SettingsPage {
    Notifications,
    Appearance,
    Location,
    Install,
    /// Import past history into the sign up window (#171).
    Import,
    Account,
    /// Version, updates and project links.
    About,
    /// The Quran page, for a person with no Quran deed to open it from (#530).
    Quran,
}

/// Screen selected in the navigation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    FirstRunSets,
    FirstRunOwnDeeds,
    FirstRunLocation,
    FirstRunWatcher,
    FirstRunSummary,
    /// Import past history, shown once right after setup (#504).
    FirstRunImport,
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
    /// The morning or evening adhkar, opened from the card on Today (#528).
    Adhkar,
    /// The Quran page under Today, opened from a Quran deed (#530).
    Quran,
}

impl AppState {
    /// Returns the sheet for the day on screen.
    pub fn sheet(&self) -> DailySheet {
        let mut sheet = daily_sheet(
            &self.sheet_deeds(),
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
        if !self.data.setup.first_run_complete {
            let step = match screen {
                Screen::FirstRunSets => "sets",
                Screen::FirstRunOwnDeeds => "own_deeds",
                Screen::FirstRunLocation => "location",
                Screen::FirstRunWatcher => "watcher",
                Screen::FirstRunSummary => "summary",
                _ => return,
            };
            if self.data.setup.first_run.step != step {
                self.data.setup.first_run.step = step.to_owned();
                self.first_run_dirty = true;
            }
        }
    }

    /// Says whether the day on screen is today.
    pub fn is_today(&self) -> bool {
        self.viewing == self.today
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
        if moved && !self.data.setup.first_run_complete {
            self.redate_setup_deeds(today, rule_day);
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
}
