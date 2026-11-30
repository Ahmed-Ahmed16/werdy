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
pub struct NoteId(pub u128);

#[cfg(feature = "serde")]
impl serde::Serialize for NoteId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if let Ok(legacy) = u64::try_from(self.0) {
            serializer.serialize_u64(legacy)
        } else {
            serializer.serialize_str(&format!("{:032x}", self.0))
        }
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for NoteId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NoteIdVisitor;

        impl serde::de::Visitor<'_> for NoteIdVisitor {
            type Value = NoteId;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a note id")
            }

            fn visit_u64<E: serde::de::Error>(self, id: u64) -> Result<Self::Value, E> {
                Ok(NoteId(id.into()))
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<Self::Value, E> {
                if text.len() == 32
                    && text
                        .bytes()
                        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
                {
                    let id = u128::from_str_radix(text, 16).map_err(E::custom)?;
                    if id > u128::from(u64::MAX) {
                        return Ok(NoteId(id));
                    }
                }
                // JSON note tombstones written before wide ids used numeric object keys.
                if text.len() <= 20 && text.bytes().all(|byte| byte.is_ascii_digit()) {
                    return text
                        .parse::<u64>()
                        .map(|id| NoteId(id.into()))
                        .map_err(E::custom);
                }
                Err(E::custom("invalid note id"))
            }
        }

        deserializer.deserialize_any(NoteIdVisitor)
    }
}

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
    #[cfg_attr(feature = "serde", serde(rename = "deeds"))]
    source_deeds: Vec<DeedId>,
    #[cfg_attr(feature = "serde", serde(skip_serializing))]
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
        let deeds: Vec<DeedId> = deeds
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        Ok(Self {
            id,
            day,
            text: text.to_owned(),
            credit,
            source_deeds: deeds.clone(),
            deeds,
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

    /// Returns the stored ids, before any starter deed merge.
    pub fn source_deeds(&self) -> &[DeedId] {
        &self.source_deeds
    }

    /// Says whether this note covers the deed.
    pub fn covers(&self, deed: DeedId) -> bool {
        self.deeds.binary_search(&deed).is_ok()
    }

    /// Recomputes the covered deeds after loading starter aliases.
    pub fn resolve_deeds(&mut self, canonical: impl FnMut(DeedId) -> DeedId) {
        self.deeds = self.source_deeds.iter().copied().map(canonical).collect();
        self.deeds.sort_unstable();
        self.deeds.dedup();
    }

    /// Updates a local deed id after another tab claims its old id.
    pub fn move_deed_id(&mut self, old: DeedId, new: DeedId) {
        if let Ok(index) = self.source_deeds.binary_search(&old) {
            self.source_deeds[index] = new;
            self.source_deeds.sort_unstable();
            self.source_deeds.dedup();
            self.resolve_deeds(|id| id);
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
