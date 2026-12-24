//! What the Quran page saves (issue #530).

use std::rc::Rc;

use werdy_core::{HalfAyahs, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind, memorised};
use werdy_store::{QuranPlan, Store};

use super::{AppState, SaveStatus};

/// What became of an answer to "what had you already memorised".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Answered {
    /// Nothing was written: the saved data or today's date could not be read.
    #[default]
    NotSaved,
    /// It is in the records.
    Saved,
    /// Another tab or phone answered while the question was open, so nothing
    /// was written.
    Changed,
}

/// The logs and what they add up to.
#[derive(Debug, Default)]
pub struct QuranRecords {
    pub logs: Vec<QuranLog>,
    pub held: HalfAyahs,
}

impl AppState {
    /// Everything logged on the page, built once for each change of the data,
    /// so that a redraw of Today does not add the logs up again.
    pub fn quran_records(&self) -> Rc<QuranRecords> {
        self.derived.quran.get(self.data.revision(), || {
            let entries = self.data.quran_logs.iter();
            let logs: Vec<QuranLog> = entries.map(|entry| entry.log().clone()).collect();
            let held = memorised(&logs);
            Rc::new(QuranRecords { logs, held })
        })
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
    /// deed. `opened_with` is the answer the question showed when it opened:
    /// another one saved since is kept. The caller saves the records.
    pub fn save_memorised_before(
        &mut self,
        store: &dyn Store,
        opened_with: Option<&HalfAyahs>,
        held: HalfAyahs,
    ) -> Answered {
        if !self.read_newest(store) {
            Answered::NotSaved
        } else if self.memorised_before() != opened_with {
            Answered::Changed
        } else if self.write_memorised_before(held) {
            Answered::Saved
        } else {
            Answered::NotSaved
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
    /// newer than it. False when nothing should be written over the store,
    /// also when the read found that another account had signed in.
    pub(super) fn read_newest(&mut self, store: &dyn Store) -> bool {
        let generation = self.records_generation;
        self.reload_from(store);
        self.records_generation == generation && self.save_status != SaveStatus::LoadFailed
    }

    /// Whether the answer is now in the records.
    fn write_memorised_before(&mut self, ranges: HalfAyahs) -> bool {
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
        saved.is_some()
    }
}
