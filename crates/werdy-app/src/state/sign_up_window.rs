//! The late sign up window (#170): setup deeds start up to 90 days before the
//! sign up day, but a day in that window counts only once it has a mark, so
//! days the owner never fills stay out of every report (owner, 2026-12-15).

use std::collections::BTreeSet;

use werdy_core::{Deed, WerdyDay, first_markable_day};

use super::AppState;

impl AppState {
    /// Says whether this day sits in the late sign up window.
    pub fn is_in_sign_up_window(&self, day: WerdyDay) -> bool {
        self.data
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
            .filter(|deed| self.data.first_run.setup_deed_ids.contains(&deed.id))
            .filter(|deed| deed.archived_from().is_none() && deed.created_on() < self.today)
            .filter(|deed| !self.data.marks.keys().any(|(id, _)| *id == deed.id))
            .map(|deed| deed.id)
            .collect();
        self.data.sign_up_window = Some(werdy_store::SignUpWindow {
            end: self.today,
            deeds,
        });
        self.refresh_sign_up_window();
    }

    /// Deeds as the sheet shows them: on a day in the window, the window is
    /// open so the owner can fill it. Scores always use the stored deeds.
    pub(super) fn sheet_deeds(&self) -> std::borrow::Cow<'_, [Deed]> {
        match &self.data.sign_up_window {
            Some(window) if self.is_in_sign_up_window(self.viewing) => self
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
    let Some(window) = data.sign_up_window.clone() else {
        return Vec::new();
    };
    let end = window.end;
    let start = first_markable_day(end);
    let filled: BTreeSet<WerdyDay> = data
        .marks
        .keys()
        .map(|(_, day)| *day)
        .filter(|day| start <= *day && *day < end)
        .collect();
    let mut changed = Vec::new();
    for deed in &mut data.deeds {
        if !window.deeds.contains(&deed.id) || deed.created_on() >= end {
            continue;
        }
        let before = deed.past_archives().to_vec();
        deed.leave_out_unfilled_days(end, &filled);
        if deed.past_archives() != before.as_slice() {
            changed.push(deed.id);
        }
    }
    changed
}
