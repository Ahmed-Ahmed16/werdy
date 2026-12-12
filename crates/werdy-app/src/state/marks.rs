//! Mark taps: what a tap on a mark button does, and the marks on the day
//! on screen.

use werdy_core::{DeedId, Mark, MarkEntry, WerdyDay};

use super::{AppState, NotePrompt};

/// One of the three mark buttons on a deed row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tap {
    /// The check button.
    Done,
    /// The half circle button.
    Partial,
    /// The cross button.
    Missed,
}

/// Returns the mark after a tap. Tapping the button that is already on clears it.
pub fn tapped(current: Option<Mark>, tap: Tap) -> Option<Mark> {
    if is_on(current, tap) {
        return None;
    }
    Some(match tap {
        Tap::Done => Mark::Done,
        Tap::Partial => Mark::partial_without_target(),
        Tap::Missed => Mark::Missed,
    })
}

/// Returns the mark after a done or missed tap on a deed with a target (ADR 0040).
/// Done stores the target as the count. Tapping the button that is on clears it.
pub fn tapped_counted(current: Option<Mark>, tap: Tap, target: u32) -> Option<Mark> {
    if is_on_counted(current, tap, target) {
        return None;
    }
    match tap {
        Tap::Done => Some(Mark::Count(target)),
        // A counted deed has no partial button; a typed count is its partial.
        Tap::Partial => current,
        Tap::Missed => Some(Mark::Missed),
    }
}

/// Returns the mark after a done or missed tap made while the count field is
/// open. The tap sets its mark and never clears the deed (#353). A tap drops
/// the typed draft; with the keyboard the draft is saved when focus reaches
/// the button, and the press then works on that saved count. A mark that already shows the tapped button as on stays,
/// so a count over the target or a typed zero is kept.
pub fn set_counted(current: Option<Mark>, tap: Tap, target: u32) -> Option<Mark> {
    if is_on_counted(current, tap, target) {
        return current;
    }
    match tap {
        Tap::Done => Some(Mark::Count(target)),
        Tap::Partial => current,
        Tap::Missed => Some(Mark::Missed),
    }
}

/// Says whether done or missed shows as on for a deed with a target.
/// A count at or above the target shows as done.
pub fn is_on_counted(current: Option<Mark>, tap: Tap, target: u32) -> bool {
    match (current, tap) {
        (Some(Mark::Count(count)), Tap::Done) => count >= target && count > 0,
        _ => is_on(current, tap),
    }
}

/// Says whether a mark button shows as on for this mark.
pub fn is_on(current: Option<Mark>, tap: Tap) -> bool {
    matches!(
        (current, tap),
        (Some(Mark::Done), Tap::Done)
            | (Some(Mark::Partial(_)), Tap::Partial)
            | (Some(Mark::Missed | Mark::Count(0)), Tap::Missed)
    )
}

/// Returns the count a counted deed shows for this mark.
pub fn shown_count(current: Option<Mark>) -> u32 {
    match current {
        Some(Mark::Count(count)) => count,
        _ => 0,
    }
}

/// Accepts ASCII and Arabic Indic digits with optional outer whitespace.
/// The plus button saturates at the same u32 limit.
pub fn parse_count(text: &str) -> Option<u32> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0_u32, |count, digit| {
        let digit = match digit {
            '0'..='9' => u32::from(digit) - u32::from('0'),
            '٠'..='٩' => u32::from(digit) - u32::from('٠'),
            _ => return None,
        };
        count.checked_mul(10)?.checked_add(digit)
    })
}

impl AppState {
    /// Returns the mark for a deed on the day on screen.
    pub fn mark(&self, deed_id: DeedId) -> Option<Mark> {
        self.data
            .marks
            .get(&(deed_id, self.viewing))
            .map(|entry| entry.mark)
    }

    /// Applies a mark button tap on the day on screen.
    pub fn tap(&mut self, deed_id: DeedId, tap: Tap) {
        if tap == Tap::Partial && self.is_binary_congregation(deed_id) {
            return;
        }
        let mark = tapped(self.mark(deed_id), tap);
        self.set_mark(deed_id, mark);
    }

    /// Whether the catalog limits this deed to done and missed congregation marks.
    pub fn is_binary_congregation(&self, id: DeedId) -> bool {
        self.data.starter_keys.get(&id).is_some_and(|key| {
            crate::editor_data::catalog()
                .is_ok_and(|catalog| crate::starter::is_binary_congregation(catalog, key))
        })
    }

    /// Applies a done or missed tap on a deed with a target, on the day on screen.
    pub fn tap_counted(&mut self, deed_id: DeedId, tap: Tap, target: u32) {
        let mark = tapped_counted(self.mark(deed_id), tap, target);
        self.set_mark(deed_id, mark);
    }

    /// Applies a done or missed tap made while the deed's count field is open.
    /// A mark that stays the same is not written again, so a past day's on
    /// time entry keeps its entry day (ADR 0021).
    pub fn set_counted(&mut self, deed_id: DeedId, tap: Tap, target: u32) {
        let current = self.mark(deed_id);
        let mark = set_counted(current, tap, target);
        if mark != current {
            self.set_mark(deed_id, mark);
        }
    }

    /// Invalid text leaves the old mark intact. Zero records an explicit miss.
    pub fn type_count(&mut self, deed_id: DeedId, text: &str) -> bool {
        let Some(count) = parse_count(text) else {
            return false;
        };
        self.set_mark(deed_id, Some(Mark::Count(count)));
        true
    }

    pub(super) fn set_mark(&mut self, deed_id: DeedId, mark: Option<Mark>) {
        let day = self.viewing;
        let before = werdy_core::should_prompt_for_note(&self.data.records(), deed_id, day);
        // The entry day is today, so core can flag a late mark (ADR 0021).
        self.data.set_mark(
            deed_id,
            self.viewing,
            mark.map(|mark| MarkEntry::new(mark, self.today)),
            crate::platform::change_time(),
        );
        self.pending_note_prompt = (!before
            && werdy_core::should_prompt_for_note(&self.data.records(), deed_id, day))
        .then_some(NotePrompt { day, deed: deed_id });
        if self.viewing < self.today {
            self.invalidate_kept_days();
        }
    }
}

impl AppState {
    /// Writes marks from an import plan (issue 171). Each is entered today, so
    /// a past day shows the added later sign (decision 0021). The plan is
    /// checked again, since the records may have changed since the preview:
    /// a square marked since keeps its mark, and a mark for a deed that is
    /// gone or off the sheet that day is dropped. A mark is fitted to the
    /// deed's rule on that day, which may have changed too.
    pub fn import_marks(&mut self, marks: &[(DeedId, WerdyDay, Mark)]) -> usize {
        let mut added = 0;
        for &(deed_id, day, mark) in marks {
            if day > self.today || self.data.marks.contains_key(&(deed_id, day)) {
                continue;
            }
            let Some(deed) = self.data.deeds.iter().find(|deed| deed.id == deed_id) else {
                continue;
            };
            if !deed
                .status_on(day, &self.data.settings.calendar, &self.data.marks)
                .is_on_sheet()
            {
                continue;
            }
            // The rule may have changed since the preview: fit the mark to it.
            let target = deed
                .rule_on(day)
                .and_then(|rule| rule.target.as_ref())
                .map(werdy_core::Target::amount);
            let binary = self.is_binary_congregation(deed_id);
            let Some(mark) = crate::import::fit_mark(mark, binary, target) else {
                continue;
            };
            self.data.set_mark(
                deed_id,
                day,
                Some(MarkEntry::new(mark, self.today)),
                crate::platform::change_time(),
            );
            added += 1;
        }
        if added > 0 {
            self.invalidate_kept_days();
        }
        added
    }
}
