//! Loading and saving, and merging with a save from another tab or a sync.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{DeedId, Period, SlotKey, WerdyDay, delete_deed};
use werdy_store::{OwnerData, Store, merge_records, merge_records_into};

use super::derived::Versioned;
use super::{
    AppState, DeedChange, Derived, LocationRequest, PendingSettings, Screen,
    apply_friday_selection_edit, has_history, settled_before_history,
};
use crate::starter::excludes_friday;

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

/// Adds each key whose value differs between the two maps, or that only one
/// of them holds. Both maps are walked once, in key order.
pub(super) fn changed_keys<K: Ord + Copy, V: PartialEq>(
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
pub(super) fn entries<K: Ord + Copy, V: Clone>(
    map: &BTreeMap<K, V>,
    keys: &BTreeSet<K>,
) -> BTreeMap<K, V> {
    keys.iter()
        .filter_map(|key| map.get(key).map(|value| (*key, value.clone())))
        .collect()
}

impl AppState {
    /// The account coordinator already preserved edits made during the request.
    /// Do not merge server revisions against phone times here.
    pub fn accept_sync(&mut self, records: OwnerData, held_deed_ids: &BTreeSet<DeedId>) {
        *self.data = records;
        self.held_deed_ids.clone_from(held_deed_ids);
        self.last_saved_data.clone_from(&self.data);
        self.saved_token = None;
        self.clear_pending_edits();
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
        // Marks from another device can fill a window day. Save the rebuilt
        // periods now, so a reload before the next save keeps them.
        if self.refresh_sign_up_window() {
            self.save_to(store);
        }
        self.settle_arrived_and_save(had_history, store);
    }

    /// Loads saved data. Empty storage opens setup. Unreadable data is never overwritten.
    pub fn start(store: &dyn Store, today: WerdyDay, slot_order: Vec<SlotKey>) -> Self {
        let loaded = store.load();
        let mut state = Self::from_loaded(loaded, store.owner_generation(), today, slot_order);
        state.held_deed_ids = store.held_deed_ids();
        state
    }

    pub(super) fn from_loaded(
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

    /// Puts in records that came from elsewhere, such as a watched sheet, and
    /// drops every count worked out from the old ones.
    pub fn replace_data(&mut self, data: OwnerData) {
        *self.data = data;
        self.invalidate_kept_days();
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

    pub(super) fn rebase_new_deeds(&mut self, stored: &OwnerData) -> bool {
        let collisions: Vec<_> = self
            .deed_changes
            .iter()
            .filter_map(|(id, change)| {
                (matches!(change, DeedChange::Upsert { created: true, .. })
                    && (stored.deeds.iter().any(|deed| deed.id == *id)
                        || stored.deleted_deeds.contains(id)
                        || stored.sync.deed_keys.contains_key(id)))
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

    pub(super) fn move_deed_id(&mut self, old_id: DeedId, new_id: DeedId) {
        let own_moved = self.data.setup.first_run.own_deed_ids.remove(&old_id);
        let setup_moved = self.data.setup.first_run.setup_deed_ids.remove(&old_id);
        if own_moved {
            self.data.setup.first_run.own_deed_ids.insert(new_id);
        }
        if setup_moved {
            self.data.setup.first_run.setup_deed_ids.insert(new_id);
        }
        if own_moved || setup_moved {
            self.first_run_dirty = true;
        }
        if let Some(window) = &mut self.data.setup.sign_up_window {
            if window.deeds.remove(&old_id) {
                window.deeds.insert(new_id);
            }
            if let Some(days) = window.sit_out.remove(&old_id) {
                window.sit_out.insert(new_id, days);
            }
        }
        if let Some(key) = self.data.sync.deed_keys.remove(&old_id) {
            self.data.sync.deed_keys.insert(new_id, key);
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
        if let Some(key) = self.data.setup.starter_keys.remove(&old_id) {
            self.data.setup.starter_keys.insert(new_id, key);
        }
        if self.data.setup.level_group_move_handled.remove(&old_id) {
            self.data.setup.level_group_move_handled.insert(new_id);
        }
        if self.data.setup.friday_upgrade_handled.remove(&old_id) {
            self.data.setup.friday_upgrade_handled.insert(new_id);
        }
        self.move_mark_ids(old_id, new_id);
        for note in &mut self.data.deed_notes {
            note.move_deed_id(old_id, new_id);
        }
        for log in &mut self.data.quran_logs {
            log.move_deed_id(old_id, new_id);
        }
        self.data.resolve_referenced_deeds();
        if let Some(DeedChange::Upsert { mut deed, name, .. }) = self.deed_changes.remove(&old_id) {
            deed.id = new_id;
            self.deed_changes.insert(
                new_id,
                DeedChange::Upsert {
                    deed,
                    name,
                    created: true,
                    edits: None,
                },
            );
        }
    }

    pub(super) fn move_mark_ids(&mut self, old_id: DeedId, new_id: DeedId) {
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

    pub(super) fn apply_deed_changes(
        &self,
        merged: &mut OwnerData,
    ) -> Result<(), werdy_store::StoreError> {
        for (id, change) in &self.deed_changes {
            match change {
                DeedChange::Upsert {
                    deed, name, edits, ..
                } if !merged.deleted_deeds.contains(id) => {
                    if let Some(existing) =
                        merged.deeds.iter_mut().find(|existing| existing.id == *id)
                    {
                        *existing = match edits {
                            Some(edits) => edits
                                .iter()
                                .fold(existing.clone(), |stored, edit| edit.apply_to(&stored)),
                            None => *deed.clone(),
                        };
                    } else {
                        merged.deeds.push(*deed.clone());
                        merged.names.insert(*id, name.clone());
                    }
                    if let Some(key) = self.data.setup.starter_keys.get(id) {
                        merged.setup.starter_keys.insert(*id, key.clone());
                    }
                }
                // A stale tab edited a starter copy that duplicate repair has
                // since folded into another deed: the edit goes onto the kept
                // deed (#526, #567).
                DeedChange::Upsert {
                    edits: Some(edits), ..
                } => {
                    let kept = merged.resolved_deed_id(*id);
                    if kept != *id
                        && let Some(existing) =
                            merged.deeds.iter_mut().find(|existing| existing.id == kept)
                    {
                        *existing = edits
                            .iter()
                            .filter(|edit| edit.follows_a_fold())
                            .fold(existing.clone(), |stored, edit| edit.apply_to(&stored));
                    }
                }
                DeedChange::FridaySelectionEdit { before, after } => {
                    // A folded copy's Friday rules go onto the kept deed (#567).
                    let kept = merged.resolved_deed_id(*id);
                    // As in the fold, a kept deed that skipped Friday once was
                    // upgraded already, so Friday put back on it stays.
                    if let Some(existing) =
                        merged.deeds.iter_mut().find(|existing| existing.id == kept)
                        && (kept == *id
                            || !existing
                                .rule_versions()
                                .any(|(_, rule)| excludes_friday(&rule.schedule)))
                    {
                        *existing = apply_friday_selection_edit(existing, before, after).ok_or(
                            werdy_store::StoreError::Corrupt(
                                werdy_store::Corruption::FridayDeedRules,
                            ),
                        )?;
                    }
                    // The records merge dropped the copy's upgrade marker, since
                    // the kept deed did not skip Friday yet.
                    if kept != *id && self.data.setup.friday_upgrade_handled.contains(id) {
                        merged.setup.friday_upgrade_handled.insert(*id);
                        merged.resolve_friday_upgrade_markers();
                    }
                }
                DeedChange::Delete => {
                    merged.deleted_deeds.insert(*id);
                    delete_deed(&mut merged.deeds, &mut merged.marks, *id);
                    merged.names.remove(id);
                    merged.setup.starter_keys.remove(id);
                    merged
                        .mark_revisions
                        .retain(|(deed_id, _), _| deed_id != id);
                    merged.cleared_marks.retain(|(deed_id, _), _| deed_id != id);
                }
                _ => {}
            }
        }
        for (id, key) in &self.data.setup.starter_keys {
            merged
                .setup
                .starter_keys
                .entry(*id)
                .or_insert_with(|| key.clone());
        }
        merged.last_deed_id = merged.last_deed_id.max(self.data.last_deed_id);
        let live_ids: BTreeSet<_> = merged.deeds.iter().map(|deed| deed.id).collect();
        for (id, name) in &self.renamed_deeds {
            let kept = merged.resolved_deed_id(*id);
            // A name typed for a folded copy does not beat a name typed on the
            // kept deed, as in the fold itself (#526).
            let kept_has_own_name = kept != *id
                && (self.renamed_deeds.contains_key(&kept)
                    || matches!(
                        merged.names.get(&kept),
                        Some(werdy_store::DeedName::Text(_))
                    ));
            if live_ids.contains(&kept) && !kept_has_own_name {
                merged.names.insert(kept, name.clone());
            }
        }
        merged
            .setup
            .starter_keys
            .retain(|id, _| live_ids.contains(id));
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
    pub(super) fn local_records_for_merge(&mut self) -> OwnerData {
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
            std::mem::take(&mut data.quran_logs),
            std::mem::take(&mut data.quran_log_revisions),
            std::mem::take(&mut data.cleared_quran_logs),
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
            data.quran_logs,
            data.quran_log_revisions,
            data.cleared_quran_logs,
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
        let mut logs = BTreeSet::new();
        changed_keys(
            &data.quran_log_revisions,
            &saved.quran_log_revisions,
            &mut logs,
        );
        changed_keys(
            &data.cleared_quran_logs,
            &saved.cleared_quran_logs,
            &mut logs,
        );
        local.quran_logs = data
            .quran_logs
            .iter()
            .filter(|log| logs.contains(&log.id()))
            .cloned()
            .collect();
        local.quran_log_revisions = entries(&data.quran_log_revisions, &logs);
        local.cleared_quran_logs = entries(&data.cleared_quran_logs, &logs);
        local
    }

    pub(crate) fn owner_changed(&self, store: &dyn Store) -> bool {
        self.records_generation != store.owner_generation()
    }

    pub(super) fn replace_owner(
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
        if self.data.setup.first_run_complete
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
    pub(super) fn load_unless_saved(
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

    pub(super) fn save_to_with_friday_holds(
        &mut self,
        store: &dyn Store,
        held_deed_ids: &BTreeSet<DeedId>,
    ) {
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
                let Ok(merged) = merged else {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                };
                let Ok(mut merged) = self.merged_with(merged) else {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                };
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
                    || merged.setup.starter_keys != self.data.setup.starter_keys;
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
                        self.clear_pending_edits();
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
                if !self.data.setup.first_run_complete
                    && (stored.setup.first_run_complete
                        || stored.setup.first_run.step != self.data.setup.first_run.step
                        || stored.setup.first_run.location_choice
                            != self.data.setup.first_run.location_choice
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
                let Ok(merged) = merge_records(&stored, &local) else {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                };
                let Ok(merged) = self.merged_with(merged) else {
                    self.save_status = SaveStatus::SaveFailed;
                    return;
                };
                self.saved_token = None;
                if merged == stored && !self.pending_friday_upgrade {
                    *self.data = stored;
                    self.last_saved_data.clone_from(&self.data);
                    self.invalidate_kept_days();
                    let settled = self.settle_history_that_arrived(had_history);
                    self.save_status = SaveStatus::Saved;
                    self.clear_pending_edits();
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

    pub(super) fn adopt_demo_reset(&mut self, stored: &OwnerData) -> bool {
        if stored.setup.demo_generation.is_none()
            || stored.setup.demo_generation == self.data.setup.demo_generation
        {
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
        self.clear_pending_edits();
        self.invalidate_kept_days();
        self.save_status = SaveStatus::Saved;
        true
    }

    /// `merged` with the edits this screen has not saved yet laid on top:
    /// pending settings, the first run, the chosen sets and deed changes.
    pub(super) fn merged_with(
        &self,
        mut merged: OwnerData,
    ) -> Result<OwnerData, werdy_store::StoreError> {
        self.pending_settings.apply_to(&mut merged.settings);
        merged.setup.first_run_complete |= self.data.setup.first_run_complete;
        if self.first_run_dirty {
            merged.setup.first_run = self.data.setup.first_run.clone();
        }
        if self.sets_dirty {
            merged.setup.chosen_sets = self.data.setup.chosen_sets.clone();
        }
        self.apply_deed_changes(&mut merged)?;
        self.move_folded_reminders(&mut merged);
        // A deed change carries this tab's periods; rebuild them from the
        // merged marks so another tab's filled window day still counts.
        super::sign_up_window::rebuild_window_archives(&mut merged);
        Ok(merged)
    }

    /// Duplicate repair may have folded a deed this screen set a reminder on
    /// into another one. The change moves to the kept deed, unless that one
    /// has a reminder of its own that the screen did not see (#567).
    fn move_folded_reminders(&self, merged: &mut OwnerData) {
        for (id, change) in &self.pending_settings.deed_reminders {
            let kept = merged.resolved_deed_id(*id);
            // A delete of a folded copy is not carried over, so neither is
            // the reminder it cleared.
            if kept == *id || matches!(self.deed_changes.get(id), Some(DeedChange::Delete)) {
                continue;
            }
            let live = merged.deeds.iter().any(|deed| deed.id == kept);
            let reminders = &mut merged.settings.reminders.deeds;
            reminders.remove(id);
            let own = reminders.get(&kept).copied();
            if !live || (own.is_some() && own != change.seen) {
                continue;
            }
            match change.now {
                Some(time) => reminders.insert(kept, time),
                None => reminders.remove(&kept),
            };
        }
    }

    /// Forgets the edits waiting for a save, once they are saved or replaced.
    pub(super) fn clear_pending_edits(&mut self) {
        self.pending_settings = PendingSettings::default();
        self.sets_dirty = false;
        self.first_run_dirty = false;
        self.deed_changes.clear();
        self.renamed_deeds.clear();
    }
}
