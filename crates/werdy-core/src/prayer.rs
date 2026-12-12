//! The five daily prayers. Each one is also the key of its time slot, so a
//! prayer is stored and sent as that key: `fajr`, `dhuhr`, `asr`, `maghrib`
//! or `isha`. Other slots, such as `morning` or `jumuah`, are not prayers.

use crate::SlotKey;

/// One of the five daily prayers.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Prayer {
    /// Dawn prayer.
    Fajr,
    /// Noon prayer. On a Friday its slot can hold Jumuah.
    Dhuhr,
    /// Afternoon prayer.
    Asr,
    /// Sunset prayer.
    Maghrib,
    /// Night prayer.
    Isha,
}

impl Prayer {
    /// The five prayers in the order of the day.
    pub const ALL: [Self; 5] = [
        Self::Fajr,
        Self::Dhuhr,
        Self::Asr,
        Self::Maghrib,
        Self::Isha,
    ];

    /// The slot key text, the same text that serde writes.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Fajr => "fajr",
            Self::Dhuhr => "dhuhr",
            Self::Asr => "asr",
            Self::Maghrib => "maghrib",
            Self::Isha => "isha",
        }
    }

    /// The prayer with this slot key text, or None for any other slot.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|prayer| prayer.key() == key)
    }

    /// The prayer whose slot this is, or None for any other slot.
    pub fn from_slot(slot: &SlotKey) -> Option<Self> {
        Self::from_key(&slot.0)
    }

    /// The time slot of this prayer.
    pub fn slot(self) -> SlotKey {
        SlotKey::new(self.key())
    }

    /// True when `slot` is this prayer's slot.
    pub fn is_slot(self, slot: &SlotKey) -> bool {
        slot.0 == self.key()
    }
}

impl std::fmt::Display for Prayer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.key())
    }
}
