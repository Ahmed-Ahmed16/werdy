//! What the Quran page saves (issue #530).

use werdy_core::{HalfAyahs, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind};
use werdy_store::{QuranPlan, Store};

use super::{AppState, SaveStatus};

impl AppState {
    /// Everything logged on the page.
    pub fn quran_logs(&self) -> Vec<QuranLog> {
        let logs = self.data.quran_logs.iter();
        logs.map(|entry| entry.log().clone()).collect()
    }

    /// What the person said they had memorised before werdy. `None` while
    /// they have not been asked, and empty for "nothing" or a skip.
    pub fn memorised_before(&self) -> Option<&HalfAyahs> {
        let mut logs = self.data.quran_logs.iter();
        logs.find(|entry| entry.id() == QuranLogId::BEFORE)
            .map(|entry| &entry.log().ranges)
    }

    /// Whether the person has used the Quran page: answered its first
    /// question, saved a plan or logged something.
    pub fn quran_started(&self) -> bool {
        !self.data.quran_logs.is_empty() || self.data.settings.quran_plan != QuranPlan::default()
    }

    /// Saves what was memorised before werdy. It has no day and changes no
    /// deed. The caller saves the records.
    pub fn save_memorised_before(&mut self, store: &dyn Store, held: HalfAyahs) {
        if self.read_newest(store) {
            self.write_memorised_before(held);
        }
    }

    /// Saves that nothing was memorised before, so the page asks only once.
    /// An answer already saved stays.
    pub fn skip_memorised_before(&mut self, store: &dyn Store) {
        if self.read_newest(store) && self.memorised_before().is_none() {
            self.write_memorised_before(HalfAyahs::default());
        }
    }

    /// Reads what another tab or a sync saved, so that an edit made now is
    /// newer than it. False when nothing should be written over the store.
    fn read_newest(&mut self, store: &dyn Store) -> bool {
        let owner_changed = self.owner_changed(store);
        self.reload_from(store);
        !owner_changed && self.save_status != SaveStatus::LoadFailed
    }

    fn write_memorised_before(&mut self, ranges: HalfAyahs) {
        let log = QuranLog {
            kind: QuranLogKind::Before,
            day: None,
            ranges,
        };
        let saved = QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), self.today)
            .ok()
            .and_then(|entry| {
                let now = crate::platform::change_time();
                self.data
                    .set_quran_log(QuranLogId::BEFORE, Some(entry), now)
                    .ok()
            });
        if saved.is_none() {
            self.save_status = SaveStatus::SaveFailed;
        }
    }
}
