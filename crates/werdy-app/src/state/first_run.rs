//! The first run wizard, and the welcome and release notes shown on open.

use std::collections::BTreeSet;

use werdy_core::{DeedId, SlotKey, welcome_after_gap};
use werdy_store::{OwnerData, Store};

use super::{AppState, EditorDraft, EditorError, Screen};

impl AppState {
    /// The first run screen to resume. A step saved before #422, like
    /// "level" or "extras", opens the sets step again.
    pub(super) fn first_run_view(data: &OwnerData) -> Screen {
        if data.setup.first_run_complete {
            return Screen::Sheet;
        }
        match data.setup.first_run.step.as_str() {
            "own_deeds" => Screen::FirstRunOwnDeeds,
            "location" => Screen::FirstRunLocation,
            "watcher" => Screen::FirstRunWatcher,
            "summary" => Screen::FirstRunSummary,
            _ => Screen::FirstRunSets,
        }
    }

    pub(super) fn adopt_first_run_view(&mut self) {
        if self.data.setup.first_run_complete {
            return;
        }
        self.backfill_setup_deed_ids();
        self.screen = Self::first_run_view(&self.data);
    }

    /// Selects update notes. First run records the build without showing a card.
    pub fn show_whats_new_on_open(&mut self, store: &dyn Store) {
        self.whats_new.clear();
        if !self.data.setup.first_run_complete {
            self.dismiss_whats_new(store);
            return;
        }
        let Ok(releases) = crate::whats_new::load() else {
            return;
        };
        self.whats_new = crate::whats_new::notes_to_show(
            &releases,
            self.data.seen.last_seen_version.as_deref(),
            crate::whats_new::CURRENT_VERSION,
            crate::whats_new::MAX_VERSIONS,
        );
        if self.whats_new.is_empty() {
            self.dismiss_whats_new(store);
        }
    }

    /// Records this build without lowering a version saved by a newer build.
    /// Saves only when the seen version moves, so a normal open writes nothing.
    pub fn dismiss_whats_new(&mut self, store: &dyn Store) {
        let before = self.data.seen.last_seen_version.clone();
        self.acknowledge_whats_new();
        if self.data.seen.last_seen_version != before {
            self.save_to(store);
        }
    }

    pub fn acknowledge_whats_new(&mut self) {
        self.whats_new.clear();
        self.data.seen.last_seen_version = werdy_store::greater_app_version(
            self.data.seen.last_seen_version.as_deref(),
            Some(crate::whats_new::CURRENT_VERSION),
        );
    }

    /// Records a welcome before the first sheet renders on this opening.
    pub fn show_welcome_on_open(&mut self, store: &dyn Store) {
        if !self.data.setup.first_run_complete {
            return;
        }
        let Some(gap) = crate::consistency_data::notices()
            .ok()
            .map(|data| data.welcome_gap_days)
        else {
            return;
        };
        if self.data.seen.last_welcome_day == Some(self.today)
            || !welcome_after_gap(&self.data.records(), self.today, gap)
        {
            return;
        }
        self.data.seen.last_welcome_day = Some(self.today);
        self.save_to(store);
        self.welcome_visible = true;
    }

    pub fn choose_first_run_location(&mut self, choice: werdy_store::LocationChoice) {
        self.clear_location();
        self.data.setup.first_run.location_choice = choice;
        self.first_run_dirty = true;
    }

    pub fn finish_first_run(&mut self, screen: Screen) {
        if !self.data.setup.first_run_complete {
            // A late sign up may still fill the days before today (#170).
            self.redate_setup_deeds(werdy_core::first_markable_day(self.today), self.today);
            self.open_sign_up_window();
        }
        self.data.setup.first_run_complete = true;
        self.data.setup.first_run = Default::default();
        self.first_run_dirty = true;
        self.screen = screen;
    }

    /// Ends setup from its summary. While the sign up window can still be
    /// filled, the import step opens before the sheet (#504). Setup is saved
    /// as complete first, so the window is open and the prompt lists the
    /// right days and deeds, and a reload on this step opens the sheet.
    pub fn finish_first_run_with_import(&mut self) {
        self.finish_first_run(Screen::Sheet);
        if self.import_window().is_some() {
            self.screen = Screen::FirstRunImport;
        }
    }

    /// Whether ending setup now would open the import step, so the summary
    /// can say Next instead of Open today's sheet.
    pub fn first_run_import_follows(&self) -> bool {
        let mut trial = self.clone();
        trial.finish_first_run_with_import();
        trial.screen == Screen::FirstRunImport
    }

    /// Leaves the import step for the sheet, whether or not anything was
    /// imported. Skip changes nothing else.
    pub fn leave_first_run_import(&mut self) {
        self.show_screen(Screen::Sheet);
    }

    /// Adds or removes one ready set or Academy level on the first run sets
    /// step. The levels sit apart from the sets there (#496).
    pub fn toggle_first_run_set(&mut self, key: &str) -> Result<(), EditorError> {
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        if catalog.set(key).is_none() || self.screen != Screen::FirstRunSets {
            return Err(EditorError::RuleChange);
        }
        self.toggle_set(key)
    }

    /// Leaves the sets step for own deeds.
    pub fn continue_first_run_sets(&mut self) {
        self.show_screen(Screen::FirstRunOwnDeeds);
    }

    pub fn watch_only_first_run(&mut self) -> Result<(), EditorError> {
        let previous = self.clone();
        let result = (|| {
            for key in self.data.setup.chosen_sets.clone() {
                self.toggle_set(&key)?;
            }
            for id in self.data.setup.first_run.own_deed_ids.clone() {
                if self.data.sync.cohort_locked_deeds.contains(&id)
                    || self.data.marks.keys().any(|(deed_id, _)| *deed_id == id)
                {
                    continue;
                }
                self.delete_deed_confirmed(id, true)?;
                self.data.setup.first_run.own_deed_ids.remove(&id);
                self.data.setup.first_run.setup_deed_ids.remove(&id);
            }
            self.finish_first_run(Screen::Settings);
            Ok(())
        })();
        if result.is_err() {
            *self = previous;
        }
        result
    }

    pub fn add_first_run_deed(
        &mut self,
        name: &str,
        slot: &str,
    ) -> Result<Option<DeedId>, EditorError> {
        if self.screen != Screen::FirstRunOwnDeeds || self.data.setup.first_run_complete {
            return Err(EditorError::RuleChange);
        }
        if name.trim().is_empty() {
            return Ok(None);
        }
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        if !catalog.slots.iter().any(|key| key == slot) {
            return Err(EditorError::RuleChange);
        }
        let id = self.save_deed(
            None,
            &EditorDraft {
                name: name.to_owned(),
                slot: SlotKey::new(slot),
                ..EditorDraft::default()
            },
        )?;
        self.data.setup.first_run.own_deed_ids.insert(id);
        self.data.setup.first_run.setup_deed_ids.insert(id);
        self.first_run_dirty = true;
        Ok(Some(id))
    }

    pub fn remove_first_run_deed(&mut self, id: DeedId) -> Result<(), EditorError> {
        if self.screen != Screen::FirstRunOwnDeeds
            || !self.data.setup.first_run.own_deed_ids.contains(&id)
            || self.data.marks.keys().any(|(deed_id, _)| *deed_id == id)
        {
            return Err(EditorError::RuleChange);
        }
        self.delete_deed_confirmed(id, true)?;
        self.data.setup.first_run.own_deed_ids.remove(&id);
        self.data.setup.first_run.setup_deed_ids.remove(&id);
        self.first_run_dirty = true;
        Ok(())
    }

    pub fn back_first_run_own_deeds(&mut self) {
        self.show_screen(Screen::FirstRunSets);
    }

    pub fn continue_first_run_own_deeds(&mut self) {
        self.show_screen(Screen::FirstRunLocation);
    }

    /// Next on the own deeds step. A name still in the box when Next is
    /// pressed is added first, so a deed typed without pressing Add is not
    /// lost. If it cannot be added, the step stays open with the error.
    pub fn finish_first_run_own_deeds(
        &mut self,
        typed_name: &str,
        slot: &str,
    ) -> Result<(), EditorError> {
        self.add_first_run_deed(typed_name, slot)?;
        self.continue_first_run_own_deeds();
        Ok(())
    }

    pub fn back_first_run_location(&mut self) {
        self.show_screen(Screen::FirstRunOwnDeeds);
    }

    pub fn continue_first_run_location(&mut self, watcher_step: bool) {
        self.show_screen(if watcher_step {
            Screen::FirstRunWatcher
        } else {
            Screen::FirstRunSummary
        });
    }

    pub fn skip_first_run_location(&mut self, watcher_step: bool) {
        self.choose_first_run_location(werdy_store::LocationChoice::Undecided);
        self.continue_first_run_location(watcher_step);
    }

    pub fn back_first_run_watcher(&mut self) {
        self.show_screen(Screen::FirstRunLocation);
    }

    pub fn continue_first_run_watcher(&mut self) {
        self.show_screen(Screen::FirstRunSummary);
    }

    pub fn back_first_run_summary(&mut self, watcher_step: bool) {
        self.show_screen(if watcher_step {
            Screen::FirstRunWatcher
        } else {
            Screen::FirstRunLocation
        });
    }

    pub fn first_run_summary_rows(&self) -> Result<Vec<(String, usize)>, EditorError> {
        let catalog = crate::editor_data::catalog().map_err(|_| EditorError::RuleChange)?;
        let live_ids: BTreeSet<_> = self
            .data
            .deeds
            .iter()
            .filter(|deed| !deed.is_archived_on(self.today))
            .filter(|deed| !self.data.deleted_deeds.contains(&deed.id))
            .map(|deed| deed.id)
            .collect();
        let mut counted = BTreeSet::new();
        let mut rows = Vec::new();
        for set in &catalog.sets {
            if self.data.setup.chosen_sets.contains(&set.key) {
                let count = self.count_first_run_set(set, &live_ids, &mut counted);
                rows.push((set.key.clone(), count));
            }
        }
        let own = live_ids.difference(&counted).count();
        if own > 0 {
            rows.push(("first-run-own-row".to_owned(), own));
        }
        Ok(rows)
    }

    pub(super) fn count_first_run_set(
        &self,
        set: &werdy_data::StarterSet,
        live_ids: &BTreeSet<DeedId>,
        counted: &mut BTreeSet<DeedId>,
    ) -> usize {
        self.data
            .setup
            .starter_keys
            .iter()
            .filter(|(id, key)| {
                live_ids.contains(id) && set.deeds.contains(key) && counted.insert(**id)
            })
            .count()
    }
}
