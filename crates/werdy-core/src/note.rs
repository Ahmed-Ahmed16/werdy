use std::collections::BTreeSet;

use crate::{DeedId, Error, Fraction, WerdyDay, mark};

/// Credit applied to each due deed on a werdy day.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum ExcuseCredit {
    /// No credit. Marks keep their own values.
    None,
    /// Each due deed is worth at least one half.
    Half,
    /// Each due deed is worth one.
    Full,
}

impl ExcuseCredit {
    /// Returns the fraction this credit gives each due deed.
    pub fn value(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Half => 0.5,
            Self::Full => 1.0,
        }
    }

    pub(crate) fn exact_value(self) -> Fraction {
        match self {
            Self::None => Fraction::ZERO,
            Self::Half => Fraction::HALF,
            Self::Full => Fraction::ONE,
        }
    }
}

/// Owner's note and optional credit for one werdy day.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "crate::stored::DayNoteData"))]
pub struct DayNote {
    text: String,
    credit: ExcuseCredit,
    entered_on: WerdyDay,
}

impl DayNote {
    /// Creates a note. Empty text needs half or full credit.
    pub fn new(text: &str, credit: ExcuseCredit, entered_on: WerdyDay) -> Result<Self, Error> {
        if text.is_empty() && credit == ExcuseCredit::None {
            return Err(Error::EmptyDayNote);
        }
        Ok(Self {
            text: text.to_owned(),
            credit,
            entered_on,
        })
    }

    /// Returns the owner's text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the credit chosen for this day.
    pub fn credit(&self) -> ExcuseCredit {
        self.credit
    }

    /// Returns the werdy day when the note was entered.
    pub fn entered_on(&self) -> WerdyDay {
        self.entered_on
    }

    /// Says whether the note was entered more than two days after its day.
    pub fn is_late_for(&self, day: WerdyDay) -> bool {
        mark::is_late_for(self.entered_on, day)
    }
}

/// Stable id of a note that covers chosen deeds.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NoteId(pub u64);

/// Maximum UTF8 bytes in a note sent by sync.
pub const MAX_NOTE_BYTES: usize = 8192;

/// A note on one werdy day that covers the deeds the owner chose (decision 0054).
///
/// A day can hold several. Each has its own text and credit.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "crate::stored::DeedNoteData"))]
pub struct DeedNote {
    id: NoteId,
    day: WerdyDay,
    text: String,
    credit: ExcuseCredit,
    deeds: Vec<DeedId>,
    entered_on: WerdyDay,
}

impl DeedNote {
    /// Creates a note. It needs at least one deed. Empty text needs half or
    /// full credit. Repeated deed ids are kept once, sorted.
    pub fn new(
        id: NoteId,
        day: WerdyDay,
        text: &str,
        credit: ExcuseCredit,
        deeds: Vec<DeedId>,
        entered_on: WerdyDay,
    ) -> Result<Self, Error> {
        if text.len() > MAX_NOTE_BYTES {
            return Err(Error::NoteTooLong);
        }
        if deeds.is_empty() {
            return Err(Error::NoteCoversNoDeeds);
        }
        if text.is_empty() && credit == ExcuseCredit::None {
            return Err(Error::EmptyDayNote);
        }
        let deeds: BTreeSet<DeedId> = deeds.into_iter().collect();
        Ok(Self {
            id,
            day,
            text: text.to_owned(),
            credit,
            deeds: deeds.into_iter().collect(),
            entered_on,
        })
    }

    /// Returns the note id.
    pub fn id(&self) -> NoteId {
        self.id
    }

    /// Returns the werdy day this note is on.
    pub fn day(&self) -> WerdyDay {
        self.day
    }

    /// Returns the owner's text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the credit chosen for this note.
    pub fn credit(&self) -> ExcuseCredit {
        self.credit
    }

    /// Returns the covered deed ids, sorted, each once.
    pub fn deeds(&self) -> &[DeedId] {
        &self.deeds
    }

    /// Says whether this note covers the deed.
    pub fn covers(&self, deed: DeedId) -> bool {
        self.deeds.binary_search(&deed).is_ok()
    }

    /// Updates a local deed id after another tab claims its old id.
    pub fn move_deed_id(&mut self, old: DeedId, new: DeedId) {
        if let Ok(index) = self.deeds.binary_search(&old) {
            self.deeds[index] = new;
            self.deeds.sort_unstable();
            self.deeds.dedup();
        }
    }

    /// Returns the werdy day when the note was entered.
    pub fn entered_on(&self) -> WerdyDay {
        self.entered_on
    }

    /// Says whether the note was entered more than two days after its day.
    pub fn is_late_for(&self, day: WerdyDay) -> bool {
        mark::is_late_for(self.entered_on, day)
    }
}
