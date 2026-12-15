//! Importing past history into the late sign up window (#171, #499,
//! decision 0075). The owner pastes the reply of an AI chat of their own;
//! core reads it into a preview, and only a confirm writes anything.

use werdy_core::{
    DeedId, ImportDeed, ImportPreview, ImportRefused, LATE_SIGN_UP_DAYS, MarkEntry, WerdyDay,
    first_markable_day, read_import,
};
use werdy_store::DeedName;

use super::AppState;
use crate::i18n::{Language, Texts};

impl AppState {
    /// The days an import can fill, from the first window day up to the sign
    /// up day, while the sign up day is under 90 days ago. `None` hides the
    /// Settings entry.
    pub fn import_window(&self) -> Option<(WerdyDay, WerdyDay)> {
        let window = self.data.sign_up_window.as_ref()?;
        let since = self.today.days_since_unix_epoch() - window.end.days_since_unix_epoch();
        (since < i64::from(LATE_SIGN_UP_DAYS)).then(|| (first_markable_day(window.end), window.end))
    }

    /// Reads pasted text into a preview against this owner's deeds and
    /// marks. Nothing changes.
    pub fn import_preview(&self, text: &str) -> Option<Result<ImportPreview, ImportRefused>> {
        let range = self.import_window()?;
        let deeds = self.import_deeds();
        let calendar = &self.data.settings.calendar;
        let marks = &self.data.marks;
        let window = self.data.sign_up_window.as_ref()?;
        let due = |id: DeedId, day: WerdyDay| {
            self.data.deeds.iter().any(|deed| {
                deed.id == id
                    && if window.deeds.contains(&id) {
                        deed.with_window_open(window.end)
                            .is_due_on(day, calendar, marks)
                    } else {
                        deed.is_due_on(day, calendar, marks)
                    }
            })
        };
        Some(read_import(text, &deeds, marks, range, &due))
    }

    /// Writes the preview's marks. Each carries today as its entry day, so
    /// it shows the "added later" sign. On a day that had no marks before,
    /// every window deed the import leaves blank sits out that day, so a
    /// blank never counts as missed. Returns how many marks were written.
    pub fn apply_import(&mut self, preview: &ImportPreview) -> usize {
        let Some(mut window) = self.data.sign_up_window.clone() else {
            return 0;
        };
        let empty_before: Vec<WerdyDay> = preview
            .days
            .iter()
            .filter(|day| !self.data.marks.keys().any(|(_, marked)| marked == *day))
            .copied()
            .collect();
        let mut written = 0;
        for fill in &preview.fills {
            if self.data.marks.contains_key(&(fill.deed, fill.day)) {
                continue;
            }
            self.data.set_mark(
                fill.deed,
                fill.day,
                Some(MarkEntry::new(fill.mark, self.today)),
                crate::platform::change_time(),
            );
            written += 1;
        }
        for day in empty_before {
            for id in &window.deeds {
                if !self.data.marks.contains_key(&(*id, day)) {
                    window.sit_out.entry(*id).or_default().insert(day);
                }
            }
        }
        self.data.sign_up_window = Some(window);
        self.refresh_sign_up_window();
        self.invalidate_kept_days();
        written
    }

    /// Every live deed by each name it goes by: a starter deed in Arabic and
    /// English, a deed the owner wrote by its own text.
    pub(super) fn import_deeds(&self) -> Vec<ImportDeed> {
        let texts = Texts::load();
        self.data
            .deeds
            .iter()
            .filter(|deed| deed.archived_from().is_none())
            .filter_map(|deed| {
                let names = match self.data.names.get(&deed.id)? {
                    DeedName::Key(key) => [Language::Arabic, Language::English]
                        .map(|language| texts.get(language, key, &[]))
                        .into_iter()
                        .filter(|name| name != key)
                        .collect(),
                    DeedName::Text(text) => vec![text.clone()],
                };
                let goal = deed
                    .rule_on(self.today)
                    .and_then(|rule| rule.target.as_ref())
                    .map(|target| target.amount());
                Some(ImportDeed {
                    id: deed.id,
                    names,
                    goal,
                })
            })
            .collect()
    }
}
