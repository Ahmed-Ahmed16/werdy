//! One saved Quran log (#530): what a person logged, the deeds it filled and
//! when it was entered. The store and sync keep these rows.

use std::collections::BTreeSet;

use crate::{DeedId, Error, QURAN_HALF_AYAHS, QuranLog, QuranLogKind, WerdyDay};

/// The most ranges one log holds, the server's limit.
pub const MAX_LOG_RANGES: usize = 200;
/// The most deeds one log fills, the server's limit.
pub const MAX_FILLED_DEEDS: usize = 8;

/// Stable id of a Quran log, written as 32 hex digits. Never zero.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct QuranLogId(pub u128);

impl QuranLogId {
    /// The one "memorised before" log. A fixed id, so two devices share it.
    pub const BEFORE: Self = Self(1);
}

#[cfg(feature = "serde")]
impl serde::Serialize for QuranLogId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("{:032x}", self.0))
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for QuranLogId {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let hex = text.len() == 32
            && text
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
        hex.then(|| u128::from_str_radix(&text, 16).ok())
            .flatten()
            .map(Self)
            .ok_or_else(|| serde::de::Error::custom("invalid Quran log id"))
    }
}

/// Checks that `log` can be saved under `id`. "Memorised before" has its own
/// id and no day, and may hold nothing. Every other log has a day and holds
/// something.
pub fn check_log(id: QuranLogId, log: &QuranLog) -> Result<(), Error> {
    let before = log.kind == QuranLogKind::Before;
    let ranges = log.ranges.ranges();
    let valid = id.0 != 0
        && before == (id == QuranLogId::BEFORE)
        && before == log.day.is_none()
        && (before || !ranges.is_empty())
        && ranges.len() <= MAX_LOG_RANGES
        && ranges
            .last()
            .is_none_or(|last| last.end <= QURAN_HALF_AYAHS);
    if valid {
        Ok(())
    } else {
        Err(Error::InvalidQuranLog)
    }
}

/// A saved log.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "crate::stored::QuranLogData"))]
#[cfg_attr(feature = "serde", serde(into = "crate::stored::QuranLogData"))]
pub struct QuranLogEntry {
    id: QuranLogId,
    log: QuranLog,
    source_filled: Vec<DeedId>,
    filled: Vec<DeedId>,
    entered_on: WerdyDay,
}

impl QuranLogEntry {
    /// Creates a saved log. Repeated deed ids are kept once, sorted.
    pub fn new(
        id: QuranLogId,
        log: QuranLog,
        filled: Vec<DeedId>,
        entered_on: WerdyDay,
    ) -> Result<Self, Error> {
        check_log(id, &log)?;
        let filled: Vec<DeedId> = filled
            .into_iter()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if filled.len() > MAX_FILLED_DEEDS {
            return Err(Error::InvalidQuranLog);
        }
        Ok(Self {
            id,
            log,
            source_filled: filled.clone(),
            filled,
            entered_on,
        })
    }

    pub fn id(&self) -> QuranLogId {
        self.id
    }

    /// What was logged.
    pub fn log(&self) -> &QuranLog {
        &self.log
    }

    /// The deeds this log filled, sorted, each once.
    pub fn filled(&self) -> &[DeedId] {
        &self.filled
    }

    /// The stored ids, before any starter deed merge.
    pub fn source_filled(&self) -> &[DeedId] {
        &self.source_filled
    }

    /// Recomputes the filled deeds after loading starter aliases.
    pub fn resolve_filled(&mut self, canonical: impl FnMut(DeedId) -> DeedId) {
        self.filled = self.source_filled.iter().copied().map(canonical).collect();
        self.filled.sort_unstable();
        self.filled.dedup();
    }

    /// Updates a local deed id after another tab claims its old id.
    pub fn move_deed_id(&mut self, old: DeedId, new: DeedId) {
        if let Ok(index) = self.source_filled.binary_search(&old) {
            self.source_filled[index] = new;
            self.source_filled.sort_unstable();
            self.source_filled.dedup();
            self.resolve_filled(|id| id);
        }
    }

    /// The werdy day when the log was entered.
    pub fn entered_on(&self) -> WerdyDay {
        self.entered_on
    }
}
