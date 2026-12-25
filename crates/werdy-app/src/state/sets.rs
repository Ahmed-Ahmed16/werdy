//! Starter sets: choosing a set adds its deeds, clearing it removes them.

use std::collections::BTreeSet;

use werdy_core::DeedId;

use super::{AppState, DeedChange, EditorError};

impl AppState {
    pub fn toggle_set(&mut self, key: &str) -> Result<(), EditorError> {
        let previous = self.clone();
        let result = self.toggle_set_inner(key);
        if result.is_err() {
            *self = previous;
        }
        result
    }

    pub(super) fn toggle_set_inner(&mut self, key: &str) -> Result<(), EditorError> {
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        if catalog.set(key).is_none() {
            return Err(EditorError::RuleChange);
        }
        let mut selected = self.data.setup.chosen_sets.clone();
        if !selected.insert(key.to_owned()) {
            selected.remove(key);
        }
        let wanted = crate::starter::selected_deeds(catalog, &selected);
        // Deselecting a deed can delete the starter key that identifies a held copy.
        let held_keys = self
            .held_deed_ids
            .iter()
            .filter_map(|id| self.data.setup.starter_keys.get(id).cloned())
            .collect();
        // The Quran plan adds its deeds without a set, so a change of sets
        // leaves one that no chosen set held.
        let mut kept = wanted.clone();
        let planned = self.data.settings.quran_plan.direction.is_some();
        if let Some(data) = crate::quran::data().filter(|_| planned) {
            let held = crate::starter::selected_deeds(catalog, &self.data.setup.chosen_sets);
            let plan = [&data.page.deeds.memorise, &data.page.deeds.revise];
            kept.extend(plan.into_iter().filter(|key| !held.contains(*key)).cloned());
        }
        self.remove_unselected_deeds(&kept)?;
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
        let new_deeds: Vec<DeedId> = added.into_iter().chain(changes.created).collect();
        if self.data.setup.first_run_complete {
            // A set added after sign up can be filled on the window days too.
            self.join_sign_up_window(&new_deeds);
        }
        for id in new_deeds {
            self.record_new_starter(id)?;
        }
        self.data.setup.chosen_sets = selected;
        self.sets_dirty = true;
        Ok(())
    }

    pub(super) fn record_new_starter(&mut self, id: DeedId) -> Result<(), EditorError> {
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
            edits: None,
        };
        if !self.data.setup.first_run_complete {
            self.data.setup.first_run.setup_deed_ids.insert(id);
            self.first_run_dirty = true;
        }
        self.deed_changes.insert(id, change);
        Ok(())
    }

    pub(super) fn restore_selected_deeds(
        &mut self,
        wanted: &BTreeSet<String>,
    ) -> Result<Vec<DeedId>, EditorError> {
        let restore: Vec<_> = self
            .data
            .setup
            .starter_keys
            .iter()
            .filter(|(_, key)| wanted.contains(*key))
            .filter(|(id, _)| !self.data.sync.cohort_locked_deeds.contains(id))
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

    pub(super) fn remove_unselected_deeds(
        &mut self,
        wanted: &BTreeSet<String>,
    ) -> Result<(), EditorError> {
        let remove: Vec<_> = self
            .data
            .setup
            .starter_keys
            .iter()
            .filter(|(_, key)| !wanted.contains(*key))
            .filter(|(id, _)| !self.data.sync.cohort_locked_deeds.contains(id))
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
            let setup_only = !self.data.setup.first_run_complete
                && self.data.setup.first_run.setup_deed_ids.contains(&id);
            if (has_past_due && !setup_only)
                || self.data.marks.keys().any(|(deed_id, _)| *deed_id == id)
            {
                self.archive_deed(id)?;
            } else {
                self.delete_deed_confirmed(id, true)?;
                self.data.setup.starter_keys.remove(&id);
                self.data.setup.first_run.setup_deed_ids.remove(&id);
            }
        }
        Ok(())
    }
}
