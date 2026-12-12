//! Day notes and deed notes, and the prompt to write one.

use werdy_core::{DayNote, DeedId, DeedNote, Error, ExcuseCredit, NoteId, WerdyDay};
use werdy_store::OwnerData;

use super::{AppState, Screen};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoteError {
    Invalid(Error),
    TooLong,
    MissingNote,
    Unavailable,
    NotEligible,
}

impl From<Error> for NoteError {
    fn from(error: Error) -> Self {
        match error {
            Error::NoteTooLong => Self::TooLong,
            error => Self::Invalid(error),
        }
    }
}

impl std::fmt::Display for NoteError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(error) => error.fmt(formatter),
            Self::TooLong => formatter.write_str("note text exceeds 8192 bytes"),
            Self::MissingNote => formatter.write_str("note no longer exists on this day"),
            Self::Unavailable => formatter.write_str("could not save the note"),
            Self::NotEligible => formatter.write_str("note can only add deeds marked Partial"),
        }
    }
}

impl std::error::Error for NoteError {}

pub(crate) fn new_note_id(records: &OwnerData) -> Result<NoteId, NoteError> {
    let mut bytes = [0; 16];
    getrandom::getrandom(&mut bytes).map_err(|_| NoteError::Unavailable)?;
    let id = NoteId(u128::from_le_bytes(bytes));
    if id.0 <= u128::from(u64::MAX)
        || records.deed_notes.iter().any(|note| note.id() == id)
        || records.cleared_deed_notes.contains_key(&id)
    {
        return Err(NoteError::Unavailable);
    }
    Ok(id)
}

pub struct NoteSigns {
    pub present: bool,
    pub late: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NotePrompt {
    pub day: WerdyDay,
    pub deed: DeedId,
}

impl AppState {
    /// Note attached to the viewed day.
    pub fn viewing_note(&self) -> Option<&DayNote> {
        self.data.day_notes.get(&self.viewing)
    }

    pub fn deed_notes_on(&self, day: WerdyDay) -> impl Iterator<Item = &DeedNote> {
        self.data
            .deed_notes
            .iter()
            .filter(move |note| note.day() == day)
    }

    pub fn note_prompt(&self) -> Option<NotePrompt> {
        self.pending_note_prompt.filter(|prompt| {
            prompt.day == self.viewing
                && self.screen == Screen::Sheet
                && werdy_core::should_prompt_for_note(&self.data.records(), prompt.deed, prompt.day)
        })
    }

    /// The note on the day that already covers the deed, if any.
    pub fn note_covering(&self, day: WerdyDay, deed: DeedId) -> Option<NoteId> {
        self.deed_notes_on(day)
            .find(|note| note.covers(deed))
            .map(DeedNote::id)
    }

    /// Yellow deeds on the day that no note covers yet, for the hint in the
    /// day notes list.
    pub fn yellow_without_note(&self, day: WerdyDay) -> Vec<DeedId> {
        self.note_candidates(day)
            .into_iter()
            .filter(|deed| self.note_covering(day, *deed).is_none())
            .collect()
    }

    pub fn dismiss_note_prompt(&mut self) {
        self.pending_note_prompt = None;
    }

    pub fn add_prompted_deed(&mut self, prompt: NotePrompt, id: NoteId) -> Result<(), NoteError> {
        if self.note_prompt() != Some(prompt) {
            return Err(NoteError::NotEligible);
        }
        let note = self.deed_note_on(prompt.day, id)?;
        let credit = note.credit();
        let text = note.text().to_owned();
        let mut deeds = note.deeds().to_vec();
        deeds.push(prompt.deed);
        self.save_deed_note(prompt.day, Some(id), &text, credit, deeds)?;
        self.dismiss_note_prompt();
        Ok(())
    }

    pub fn note_candidates(&self, day: WerdyDay) -> Vec<DeedId> {
        werdy_core::yellow_deeds_on(&self.data.records(), day)
    }

    pub fn note_signs(&self, day: WerdyDay) -> NoteSigns {
        let records = self.data.records();
        NoteSigns {
            present: werdy_core::day_has_any_note(&records, day),
            late: werdy_core::day_has_late_note(&records, day),
        }
    }

    pub fn save_deed_note(
        &mut self,
        day: WerdyDay,
        id: Option<NoteId>,
        text: &str,
        credit: ExcuseCredit,
        mut deeds: Vec<DeedId>,
    ) -> Result<NoteId, NoteError> {
        if day > self.today {
            return Err(Error::InvalidDate.into());
        }
        let existing = id.map(|id| self.deed_note_on(day, id)).transpose()?;
        let eligible = self.note_candidates(day);
        deeds.sort_unstable();
        deeds.dedup();
        if deeds
            .iter()
            .any(|id| !eligible.contains(id) && !existing.is_some_and(|note| note.covers(*id)))
        {
            return Err(NoteError::NotEligible);
        }
        if let Some(note) = existing
            && note.text() == text
            && note.credit() == credit
            && note.deeds() == deeds
        {
            return Ok(note.id());
        }
        let id = id.map_or_else(|| new_note_id(&self.data), Ok)?;
        let note = DeedNote::new(id, day, text, credit, deeds, self.today)?;
        self.write_deed_note(day, id, Some(note))?;
        Ok(id)
    }

    pub fn delete_deed_note(&mut self, day: WerdyDay, id: NoteId) -> Result<(), NoteError> {
        self.deed_note_on(day, id)?;
        self.write_deed_note(day, id, None)
    }

    pub(super) fn deed_note_on(&self, day: WerdyDay, id: NoteId) -> Result<&DeedNote, NoteError> {
        self.deed_notes_on(day)
            .find(|note| note.id() == id)
            .ok_or(NoteError::MissingNote)
    }

    pub(super) fn write_deed_note(
        &mut self,
        day: WerdyDay,
        id: NoteId,
        note: Option<DeedNote>,
    ) -> Result<(), NoteError> {
        self.data
            .set_deed_note(id, note, crate::platform::change_time())
            .map_err(|_| NoteError::Unavailable)?;
        if day < self.today {
            self.invalidate_kept_days();
        }
        Ok(())
    }

    /// Saves a changed note with the current day as its entry day.
    pub fn save_day_note(
        &mut self,
        day: WerdyDay,
        text: &str,
        credit: ExcuseCredit,
    ) -> Result<(), NoteError> {
        if text.len() > werdy_sync::MAX_NOTE_BYTES {
            return Err(NoteError::TooLong);
        }
        if self
            .data
            .day_notes
            .get(&day)
            .is_some_and(|note| note.text() == text && note.credit() == credit)
        {
            return Ok(());
        }
        let note = DayNote::new(text, credit, self.today)?;
        self.data
            .set_day_note(day, Some(note), crate::platform::change_time());
        if day < self.today {
            self.invalidate_kept_days();
        }
        Ok(())
    }

    /// Deletes a note on its chosen day.
    pub fn delete_day_note(&mut self, day: WerdyDay) {
        self.data
            .set_day_note(day, None, crate::platform::change_time());
        if day < self.today {
            self.invalidate_kept_days();
        }
    }
}
