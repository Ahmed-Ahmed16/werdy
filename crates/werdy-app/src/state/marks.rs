//! Mark taps: what a tap on a mark button does, and the marks on the day
//! on screen.

use werdy_core::{Amount, DeedId, Mark, MarkEntry, WerdyDay};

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
pub fn tapped_counted(current: Option<Mark>, tap: Tap, target: Amount) -> Option<Mark> {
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
pub fn set_counted(current: Option<Mark>, tap: Tap, target: Amount) -> Option<Mark> {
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
pub fn is_on_counted(current: Option<Mark>, tap: Tap, target: Amount) -> bool {
    match (current, tap) {
        (Some(Mark::Count(count)), Tap::Done) => count >= target && count > Amount::ZERO,
        _ => is_on(current, tap),
    }
}

/// Says whether a mark button shows as on for this mark.
pub fn is_on(current: Option<Mark>, tap: Tap) -> bool {
    matches!(
        (current, tap),
        (Some(Mark::Done), Tap::Done)
            | (Some(Mark::Partial(_)), Tap::Partial)
            | (Some(Mark::Missed | Mark::Count(Amount::ZERO)), Tap::Missed)
    )
}

/// Returns the count a counted deed shows for this mark.
pub fn shown_count(current: Option<Mark>) -> Amount {
    match current {
        Some(Mark::Count(count)) => count,
        _ => Amount::ZERO,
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

/// Reads a count typed for a unit with `places` decimal places. A whole unit
/// takes what `parse_count` takes. Nothing is ever rounded.
pub fn parse_typed_count(text: &str, places: u8) -> Option<Amount> {
    if places == 0 {
        parse_count(text).map(Amount::whole)
    } else {
        Amount::parse(text).filter(|amount| amount.fits(places))
    }
}

impl AppState {
    /// The decimal places a count of this deed may be typed with on the day
    /// on screen.
    pub fn count_places(&self, deed_id: DeedId) -> u8 {
        self.data
            .deeds
            .iter()
            .find(|deed| deed.id == deed_id)
            .and_then(|deed| deed.rule_on(self.viewing))
            .and_then(|rule| rule.target.as_ref())
            .map_or(0, |target| self.places(target.unit()))
    }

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
    pub fn tap_counted(&mut self, deed_id: DeedId, tap: Tap, target: Amount) {
        let mark = tapped_counted(self.mark(deed_id), tap, target);
        self.set_mark(deed_id, mark);
    }

    /// Applies a done or missed tap made while the deed's count field is open.
    /// A mark that stays the same is not written again, so a past day's on
    /// time entry keeps its entry day (ADR 0021).
    pub fn set_counted(&mut self, deed_id: DeedId, tap: Tap, target: Amount) {
        let current = self.mark(deed_id);
        let mark = set_counted(current, tap, target);
        if mark != current {
            self.set_mark(deed_id, mark);
        }
    }

    /// Invalid text leaves the old mark intact. Zero records an explicit miss.
    pub fn type_count(&mut self, deed_id: DeedId, text: &str) -> bool {
        let places = self.count_places(deed_id);
        let Some(count) = parse_typed_count(text, places) else {
            // A count with a fraction, from another device, opens in the field
            // as it is. Left unchanged it is kept, even where a new one can
            // not be typed.
            let kept = shown_count(self.mark(deed_id));
            return kept.as_whole().is_none() && text.trim() == kept.to_string();
        };
        // With decimals, the same amount typed again is not written, so a past
        // day's on time entry keeps its entry day (ADR 0021).
        if places == 0 || self.mark(deed_id) != Some(Mark::Count(count)) {
            self.set_count(deed_id, count);
        }
        true
    }

    /// Records a count on the day on screen.
    pub fn set_count(&mut self, deed_id: DeedId, count: Amount) {
        self.set_mark(deed_id, Some(Mark::Count(count)));
    }

    pub(super) fn set_mark(&mut self, deed_id: DeedId, mark: Option<Mark>) {
        let day = self.viewing;
        let before = werdy_core::should_prompt_for_note(&self.data.records(), deed_id, day);
        // The entry day is today, so core can flag a late mark (ADR 0021).
        let entry = mark.map(|mark| MarkEntry::new(mark, self.today));
        self.write_mark(deed_id, day, entry);
        self.pending_note_prompt = (!before
            && werdy_core::should_prompt_for_note(&self.data.records(), deed_id, day))
        .then_some(NotePrompt { day, deed: deed_id });
    }

    /// Writes or clears the mark of a deed on any day.
    pub(super) fn write_mark(&mut self, deed_id: DeedId, day: WerdyDay, entry: Option<MarkEntry>) {
        let now = crate::platform::change_time();
        self.data.set_mark(deed_id, day, entry, now);
        // A mark can open a window day, so the window is rebuilt at once.
        if self.is_in_sign_up_window(day) {
            self.refresh_sign_up_window();
        }
        if day < self.today {
            self.invalidate_kept_days();
        }
    }
}
