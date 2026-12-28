//! Duplicate starter repair: keeps one deed per starter key and folds the
//! other copies, with their marks, rules and Friday upgrade, into it.
//! Moved out of `lib.rs` (#450); the behaviour is unchanged.

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{Deed, DeedId, DeedRule, Schedule, Weekday, WerdyDay};

use crate::{DeedKey, DeedName, OwnerData, WATCHER_INSTALL_PREFIX};

/// The group the Friday upgrade moves a deed into (decision 0059).
const JUMUAH_GROUP: &str = "jumuah";

impl OwnerData {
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
                .sync
                .deed_keys
                .get(&deed.id)
                .is_some_and(|key| key.install.starts_with(WATCHER_INSTALL_PREFIX))
            {
                continue;
            }
            if let Some(key) = self.setup.starter_keys.get(&deed.id) {
                groups.entry(key).or_default().push(deed.id);
            }
        }
        let merges: Vec<Vec<DeedId>> = groups
            .into_values()
            .filter(|ids| {
                ids.len() > 1
                    && ids
                        .iter()
                        .all(|id| !held.contains(id) && !self.sync.cohort_locked_deeds.contains(id))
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
        let key = self.sync.deed_keys.get(&id).cloned();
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
        self.setup.starter_keys.remove(&copy);
        self.sync.added_by.remove(&copy);
        if self.setup.level_group_move_handled.remove(&copy) {
            self.setup.level_group_move_handled.insert(kept);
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
        let upgrade_day = if self.setup.friday_upgrade_handled.contains(&copy) {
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
                    if !self.setup.friday_upgrade_handled.contains(&kept)
                        && let Some(revised) = fold_friday_edit(kept_deed, day)
                    {
                        *kept_deed = revised;
                    }
                    // The upgrade never changes a target or category, and
                    // only ever moves a slot to the Jumuah group. Any other
                    // change that day is the owner's own edit (#567).
                    if let Some(old) = before {
                        let slot = if rule.slot.0 == JUMUAH_GROUP {
                            &old.slot
                        } else {
                            &rule.slot
                        };
                        let owner_edit = DeedRule {
                            schedule: old.schedule.clone(),
                            slot: slot.clone(),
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
                self.setup.friday_upgrade_handled.remove(&copy);
                if kept_deed
                    .rule_on(friday)
                    .is_some_and(|rule| excludes_friday(&rule.schedule))
                {
                    self.setup.friday_upgrade_handled.insert(kept);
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

pub(crate) fn excludes_friday(schedule: &Schedule) -> bool {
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
