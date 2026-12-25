//! The late sign up window (#170): setup deeds start up to 90 days before the
//! sign up day, but a day in that window counts only once it has a mark, so
//! days the owner never fills stay out of every report (owner, 2026-12-15).

use std::collections::BTreeSet;

use werdy_core::{Deed, LATE_SIGN_UP_DAYS, WerdyDay, first_markable_day};

use super::AppState;

impl AppState {
    /// Says whether this day sits in the late sign up window.
    pub fn is_in_sign_up_window(&self, day: WerdyDay) -> bool {
        self.data
            .setup
            .sign_up_window
            .as_ref()
            .is_some_and(|window| first_markable_day(window.end) <= day && day < window.end)
    }

    /// Starts the window at the end of setup. Only setup deeds with no marks
    /// moved back, so deeds with history of their own keep it whole.
    pub(super) fn open_sign_up_window(&mut self) {
        let deeds = self
            .data
            .deeds
            .iter()
            .filter(|deed| self.data.setup.first_run.setup_deed_ids.contains(&deed.id))
            .filter(|deed| deed.archived_from().is_none() && deed.created_on() < self.today)
            .filter(|deed| !self.data.marks.keys().any(|(id, _)| *id == deed.id))
            .map(|deed| deed.id)
            .collect();
        self.data.setup.sign_up_window = Some(werdy_store::SignUpWindow {
            end: self.today,
            deeds,
            sit_out: Default::default(),
        });
        self.refresh_sign_up_window();
    }

    /// The sign up day of an account that finished setup before the window
    /// existed (#494, 2026-12-15), so its Settings offer import too. It is
    /// the earliest day any deed starts or any mark sits on, so no mark
    /// falls in the window and every score stays the same. Only while that
    /// day is under 90 days ago: an earlier first day can come from deeds
    /// that already moved back, on this device or another one, and such an
    /// account imports the 90 days before today instead, with no window
    /// (2026-12-16).
    pub(super) fn older_account_sign_up_day(&self) -> Option<WerdyDay> {
        if !self.data.setup.first_run_complete
            || self.data.setup.sign_up_window.is_some()
            || self.data.setup.demo_generation.is_some()
        {
            return None;
        }
        let first_deed = self.data.deeds.iter().map(Deed::created_on).min();
        let first_mark = self.data.marks.keys().map(|(_, day)| *day).min();
        let end = first_deed.into_iter().chain(first_mark).min()?;
        let since = self.today.days_since_unix_epoch() - end.days_since_unix_epoch();
        (0..i64::from(LATE_SIGN_UP_DAYS))
            .contains(&since)
            .then_some(end)
    }

    /// Opens the window on that day, with every deed joining it like a set
    /// added later. Import calls this when it writes, so nothing changes
    /// for an older account until it imports. Says whether it opened one.
    pub(super) fn open_window_for_older_account(&mut self) -> bool {
        let Some(end) = self.older_account_sign_up_day() else {
            return false;
        };
        self.data.setup.sign_up_window = Some(werdy_store::SignUpWindow {
            end,
            deeds: Default::default(),
            sit_out: Default::default(),
        });
        // A deed a mentor locked stays as the mentor set it.
        let ids: Vec<_> = self
            .data
            .deeds
            .iter()
            .map(|deed| deed.id)
            .filter(|id| !self.data.sync.cohort_locked_deeds.contains(id))
            .collect();
        self.join_sign_up_window(&ids);
        let joined: Vec<_> = self
            .data
            .setup
            .sign_up_window
            .as_ref()
            .map(|window| window.deeds.iter().copied().collect())
            .unwrap_or_default();
        for id in joined {
            self.record_upsert(id);
        }
        self.invalidate_kept_days();
        true
    }

    /// Moves deeds from a set added after sign up into the window, so the
    /// owner can fill them on the window days too. Days already filled when
    /// they join keep their score: the new deeds sit out those days until
    /// the owner marks them there.
    pub(super) fn join_sign_up_window(&mut self, ids: &[werdy_core::DeedId]) {
        let Some(mut window) = self.data.setup.sign_up_window.clone() else {
            return;
        };
        let start = first_markable_day(window.end);
        let filled = filled_window_days(&self.data.marks, start, window.end);
        for deed in self
            .data
            .deeds
            .iter_mut()
            .filter(|deed| ids.contains(&deed.id))
        {
            if let Some(joined) = deed.joined_to_window(start, window.end) {
                *deed = joined;
                window.deeds.insert(deed.id);
                if !filled.is_empty() {
                    window.sit_out.insert(deed.id, filled.clone());
                }
            }
        }
        self.data.setup.sign_up_window = Some(window);
        self.refresh_sign_up_window();
    }

    /// Deeds as the sheet shows them: on a day in the window, the window is
    /// open so the owner can fill it. Scores always use the stored deeds.
    pub(super) fn sheet_deeds(&self) -> std::borrow::Cow<'_, [Deed]> {
        self.sheet_deeds_on(self.viewing)
    }

    /// The deeds as the sheet of `day` reads them.
    pub(super) fn sheet_deeds_on(&self, day: WerdyDay) -> std::borrow::Cow<'_, [Deed]> {
        match &self.data.setup.sign_up_window {
            Some(window) if self.is_in_sign_up_window(day) => self
                .data
                .deeds
                .iter()
                .map(|deed| {
                    if window.deeds.contains(&deed.id) {
                        deed.with_window_open(window.end)
                    } else {
                        deed.clone()
                    }
                })
                .collect::<Vec<_>>()
                .into(),
            _ => self.data.deeds.as_slice().into(),
        }
    }

    /// Rebuilds which window days count from the marks, and queues every deed
    /// whose periods changed for sync. Safe to call at any time. Says whether
    /// any deed changed.
    pub(super) fn refresh_sign_up_window(&mut self) -> bool {
        let changed = rebuild_window_archives(&mut self.data);
        let any = !changed.is_empty();
        for id in changed {
            self.record_upsert(id);
        }
        any
    }
}

/// Rebuilds the window deeds' periods from the marks in `data`, and returns
/// the deeds whose periods changed. A save calls this on the merged copy too,
/// so a tab that saves with an older set of marks cannot undo another tab's
/// filled day.
pub(super) fn rebuild_window_archives(
    data: &mut werdy_store::OwnerData,
) -> Vec<werdy_core::DeedId> {
    let Some(window) = data.setup.sign_up_window.clone() else {
        return Vec::new();
    };
    let end = window.end;
    let start = first_markable_day(end);
    let filled = filled_window_days(&data.marks, start, end);
    let mut changed = Vec::new();
    for deed in &mut data.deeds {
        if !window.deeds.contains(&deed.id) {
            continue;
        }
        // A tab that loaded before the deed joined the window saves the deed
        // as it was then. Join it again, so the days the owner filled in the
        // window keep counting.
        let rejoined = match deed.joined_to_window(start, end) {
            Some(joined) => {
                *deed = joined;
                true
            }
            None if deed.created_on() >= end => continue,
            None => false,
        };
        let before = deed.past_archives().to_vec();
        match window.sit_out.get(&deed.id) {
            Some(out) => {
                let counted = filled
                    .iter()
                    .filter(|day| !out.contains(day) || data.marks.contains_key(&(deed.id, **day)))
                    .copied()
                    .collect();
                deed.leave_out_unfilled_days(end, &counted);
            }
            None => deed.leave_out_unfilled_days(end, &filled),
        }
        if rejoined || deed.past_archives() != before.as_slice() {
            changed.push(deed.id);
        }
    }
    changed
}

/// Window days with at least one mark.
fn filled_window_days<V>(
    marks: &std::collections::BTreeMap<(werdy_core::DeedId, WerdyDay), V>,
    start: WerdyDay,
    end: WerdyDay,
) -> BTreeSet<WerdyDay> {
    marks
        .keys()
        .map(|(_, day)| *day)
        .filter(|day| start <= *day && *day < end)
        .collect()
}
