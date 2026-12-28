//! Starter rule upgrades: level deeds into their groups (decision 0045) and
//! the Friday Jumuah deeds (decision 0059).

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{Deed, DeedId, Weekday, WerdyDay};
use werdy_store::{OwnerData, Store};

use super::{AppState, DeedChange, SaveStatus, has_history};

pub(super) fn apply_friday_selection_edit(
    stored: &Deed,
    before: &Deed,
    after: &Deed,
) -> Option<Deed> {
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
            // A folded copy can start after the kept deed, which then has no
            // earlier date in this walk (#567).
            let in_force = previous_rule
                .as_ref()
                .or_else(|| stored.rule_on(day.previous().ok()?));
            if !saved_date && in_force == Some(&rule) {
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

impl AppState {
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
    pub(super) fn friday_rules_change_records(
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

    pub(super) fn backfill_setup_deed_ids(&mut self) {
        if self.data.setup.first_run_complete
            || !self.data.setup.first_run.setup_deed_ids.is_empty()
            || self.data.setup.first_run.own_deed_ids.is_empty()
        {
            return;
        }
        // Older saves tracked own deeds but had no separate setup ids.
        let data = &mut *self.data;
        data.setup.first_run.setup_deed_ids = data.setup.first_run.own_deed_ids.clone();
        if let Ok(catalog) = crate::editor_data::catalog() {
            let selected = crate::starter::selected_deeds(catalog, &data.setup.chosen_sets);
            data.setup.first_run.setup_deed_ids.extend(
                data.setup
                    .starter_keys
                    .iter()
                    .filter(|(_, key)| selected.contains(*key))
                    .map(|(id, _)| *id),
            );
        }
        self.first_run_dirty = true;
    }

    /// Restarts unmarked setup deeds on `first_day`, keeping rules queued after `rule_day`.
    pub(super) fn redate_setup_deeds(&mut self, first_day: WerdyDay, rule_day: WerdyDay) {
        self.backfill_setup_deed_ids();
        let ids: BTreeSet<_> = self
            .data
            .deeds
            .iter()
            .filter(|deed| self.data.setup.first_run.setup_deed_ids.contains(&deed.id))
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
                    .setup
                    .starter_keys
                    .iter()
                    .any(|(source, key)| !ids.contains(source) && entry.for_deeds.contains(key))
            })
            .map(|entry| &entry.deed)
            .collect();
        for &id in &ids {
            let keep_start = self
                .data
                .setup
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

    pub(super) fn record_friday_selection_edit(&mut self, id: DeedId) {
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

    pub(super) fn keep_saved_friday_replacements(&mut self, stored: &OwnerData) {
        let Ok(catalog) = crate::editor_data::catalog() else {
            return;
        };
        for replacement in &catalog.friday.adds {
            let Some(&created_id) = self.deed_changes.iter().find_map(|(id, change)| {
                (matches!(change, DeedChange::Upsert { created: true, .. })
                    && self.data.setup.starter_keys.get(id) == Some(&replacement.deed))
                .then_some(id)
            }) else {
                continue;
            };
            let Some(kept) = stored.deeds.iter().find(|deed| {
                stored.setup.starter_keys.get(&deed.id) == Some(&replacement.deed)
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

    pub(super) fn keep_saved_friday_source_rules(
        &mut self,
        stored: &OwnerData,
        source_keys: &[String],
    ) {
        // A saved cutover already chose a start day for this pair.
        let data = &mut *self.data;
        for deed in &mut data.deeds {
            if matches!(
                self.deed_changes.get(&deed.id),
                Some(DeedChange::FridaySelectionEdit { .. })
            ) && data
                .setup
                .starter_keys
                .get(&deed.id)
                .is_some_and(|key| source_keys.contains(key))
                && let Some(saved) = stored.deeds.iter().find(|saved| saved.id == deed.id)
                && stored.setup.friday_upgrade_handled.contains(&deed.id)
                && !self
                    .last_saved_data
                    .setup
                    .friday_upgrade_handled
                    .contains(&deed.id)
            {
                *deed = saved.clone();
                self.deed_changes.remove(&deed.id);
            }
        }
    }

    pub(super) fn reuse_saved_friday_deed(
        &mut self,
        created_id: DeedId,
        kept: &Deed,
        stored: &OwnerData,
    ) {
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
        self.data.sync.deed_keys.remove(&kept.id);
        if let Some(key) = stored.sync.deed_keys.get(&kept.id) {
            self.data.sync.deed_keys.insert(kept.id, key.clone());
        }
        self.set_deed_reminder(
            kept.id,
            stored.settings.reminders.deeds.get(&kept.id).copied(),
        );
        self.pending_settings.deed_reminders.remove(&kept.id);
    }
}
