//! The streak, milestones and badges, and their moments on Today.

use std::collections::BTreeSet;
use std::rc::Rc;

use werdy_core::{WerdyDay, kept_days, milestone_to_show};
use werdy_store::{OwnerData, Store};

use super::AppState;

/// How many days a grace day or fresh start stays news (0068).
pub(super) const STREAK_MOMENT_DAYS: i64 = 7;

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

/// Whether the data holds any history: a mark or a note, which a note with
/// credit makes a record of its own.
pub(super) fn has_history(data: &OwnerData) -> bool {
    !(data.marks.is_empty() && data.day_notes.is_empty() && data.deed_notes.is_empty())
}

/// The badges settled on this device before it had any history, so the
/// first history to arrive opens calmly (0068).
pub(super) fn settled_before_history(data: &OwnerData) -> bool {
    data.seen
        .celebrated_badges
        .as_ref()
        .is_some_and(BTreeSet::is_empty)
        && !has_history(data)
}

impl AppState {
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
        self.streak_shown() && !self.data.seen.streak_intro_seen
    }

    /// Remembers that the owner has seen how the streak works.
    pub fn mark_streak_intro_seen(&mut self) {
        self.data.seen.streak_intro_seen = true;
    }

    pub fn milestone_notice(&self) -> Option<usize> {
        let data = crate::consistency_data::notices().ok()?;
        if data
            .milestones
            .iter()
            .all(|level| self.data.seen.dismissed_milestones.contains(level))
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
        milestone_to_show(kept, &data.milestones, &self.data.seen.dismissed_milestones)
    }

    pub(super) fn count_kept_days(&self) -> usize {
        let kept = kept_days(&self.data.records(), self.today);
        self.kept_days_cache.replace(Some((self.today, kept)));
        kept
    }

    pub(super) fn invalidate_kept_days(&self) {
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
    pub(super) fn finished_streak(&self) -> werdy_core::FinishedStreak {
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

    pub(super) fn build_badges(&self) -> Vec<werdy_core::Badge> {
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
    pub(super) fn waiting_badges(&self) -> Vec<&'static werdy_core::BadgeKind> {
        let celebrated = self.data.seen.celebrated_badges.as_ref();
        let yesterday = self.today.previous().unwrap_or(self.today);
        self.badges()
            .iter()
            .filter(|badge| badge.earned_on.is_some_and(|day| day >= yesterday))
            .filter(|badge| celebrated.is_none_or(|shown| !shown.contains(badge.kind.id)))
            .filter(|badge| !self.quiet_badges.contains(badge.kind.id))
            .map(|badge| badge.kind)
            .collect()
    }

    /// The grace day or fresh start line on Today (0068). Like the milestone
    /// notice, it stays until dismissed, and once dismissed on this device
    /// it never comes back. The newest turn of the finished days wins. It
    /// waits while a badge moment is about to open, and a turn a week old
    /// or older arrived with history and is not news.
    pub fn streak_moment(&self) -> Option<StreakMoment> {
        let badge_waiting = self.data.setup.first_run_complete && self.badge_moment().is_some();
        if !self.streak_shown() || badge_waiting {
            return None;
        }
        let finished = self.finished_streak();
        let event = finished.last_event()?;
        let day = event.day();
        if self
            .data
            .seen
            .streak_moment_seen
            .is_some_and(|seen| day <= seen)
        {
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
        self.data.seen.streak_moment_seen = self.data.seen.streak_moment_seen.max(Some(day));
    }

    /// Remembers on this device that a badge's moment was shown.
    pub fn celebrate_badge(&mut self, id: &str) {
        self.data
            .seen
            .celebrated_badges
            .get_or_insert_with(BTreeSet::new)
            .insert(id.to_owned());
    }

    /// The first time the badges run on this device, marks every badge
    /// already earned as shown, so a long record opens calmly (0068).
    pub fn settle_badges_on_open(&mut self, store: &dyn Store) {
        if self.data.seen.celebrated_badges.is_some() {
            return;
        }
        self.data.seen.celebrated_badges = Some(self.earned_badge_ids());
        self.baseline_before_history = !has_history(&self.data);
        self.save_to(store);
    }

    pub(super) fn earned_badge_ids(&self) -> BTreeSet<String> {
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
    pub(super) fn settle_history_that_arrived(&mut self, had_history: bool) -> bool {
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
            .seen
            .celebrated_badges
            .get_or_insert_with(BTreeSet::new);
        let before = celebrated.len();
        celebrated.extend(earned);
        celebrated.len() != before
    }

    /// Settles history that arrived from elsewhere and saves the result at
    /// once, so a tab closed before its next save cannot bring those
    /// moments back.
    pub(super) fn settle_arrived_and_save(&mut self, had_history: bool, store: &dyn Store) {
        if self.settle_history_that_arrived(had_history) {
            self.save_to(store);
        }
    }

    pub fn dismiss_milestone(&mut self, level: usize) {
        self.data.seen.dismissed_milestones.insert(level);
    }
}
