//! Importing past history into the late sign up window (#171, #499,
//! decision 0075). The owner pastes the reply of an AI chat of their own;
//! core reads it into a preview, and only a confirm writes anything.

use werdy_core::{
    DayStatus, DeedId, ImportDeed, ImportPreview, ImportRefused, LATE_SIGN_UP_DAYS, MarkEntry,
    Schedule, WerdyDay, first_markable_day, read_import_daily,
};
use werdy_store::DeedName;

use std::cell::RefCell;
use std::collections::BTreeSet;

use super::AppState;
use crate::i18n::{Language, Texts};

/// What a confirmed import wrote.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ImportWritten {
    /// Marks written.
    pub marks: usize,
    /// The days those marks fall on.
    pub days: usize,
}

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
        // A deed in the sign up window reads as open from the window's first
        // day. Each day takes the goal the deed had on that day, so a goal
        // changed since then never rescales an old day.
        let weeks_taken = RefCell::new(BTreeSet::new());
        let rule = |id: DeedId, day: WerdyDay| {
            let deed = self.data.deeds.iter().find(|deed| deed.id == id)?;
            let deed = if window.deeds.contains(&id) {
                deed.with_window_open(window.end)
            } else {
                deed.clone()
            };
            // A once a week deed is open on every day of a week with no
            // mark yet, and a when it comes up deed on any day, so only a
            // day that is not on the sheet at all refuses a line.
            if deed.status_on(day, calendar, marks) == DayStatus::NotDue {
                return None;
            }
            let rule = deed.rule_on(day);
            // A once a week deed takes one mark a week: the first line wins.
            if rule.is_some_and(|rule| rule.schedule == Schedule::OnceAWeek) {
                let week = (day.days_since_unix_epoch() + 5).div_euclid(7);
                if !weeks_taken.borrow_mut().insert((id, week)) {
                    return None;
                }
            }
            Some(
                rule.and_then(|rule| rule.target.as_ref())
                    .map(|target| target.amount()),
            )
        };
        Some(read_import_daily(text, &deeds, marks, range, &rule))
    }

    /// Writes the preview's marks. Each carries today as its entry day, so
    /// it shows the "added later" sign when the day is more than two days
    /// back. On a day that had no marks before, every window deed the import
    /// leaves blank sits out that day, so a blank never counts as missed.
    /// A mark already there is kept, and a deed no longer live is skipped.
    /// `None` when import has closed since the preview was read, and then
    /// nothing changes.
    pub fn apply_import(&mut self, preview: &ImportPreview) -> Option<ImportWritten> {
        self.import_window()?;
        let mut window = self.data.sign_up_window.clone()?;
        let live: BTreeSet<DeedId> = self
            .data
            .deeds
            .iter()
            .filter(|deed| deed.archived_from().is_none())
            .map(|deed| deed.id)
            .collect();
        let marked_days: BTreeSet<WerdyDay> = self.data.marks.keys().map(|(_, day)| *day).collect();
        let mut marks = 0;
        let mut days = BTreeSet::new();
        for fill in &preview.fills {
            if !live.contains(&fill.deed) || self.data.marks.contains_key(&(fill.deed, fill.day)) {
                continue;
            }
            self.data.set_mark(
                fill.deed,
                fill.day,
                Some(MarkEntry::new(fill.mark, self.today)),
                crate::platform::change_time(),
            );
            marks += 1;
            days.insert(fill.day);
        }
        if marks == 0 {
            return Some(ImportWritten::default());
        }
        for day in days.iter().filter(|day| !marked_days.contains(day)) {
            for id in &window.deeds {
                if !self.data.marks.contains_key(&(*id, *day)) {
                    window.sit_out.entry(*id).or_default().insert(*day);
                }
            }
        }
        self.data.sign_up_window = Some(window);
        self.refresh_sign_up_window();
        self.invalidate_kept_days();
        Some(ImportWritten {
            marks,
            days: days.len(),
        })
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
