use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use werdy_core::{DeedId, Prayer, SlotKey};

/// Minutes since midnight, from 0 through 1439. JSON holds this number.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct ClockTime(u16);

impl ClockTime {
    pub fn new(hour: u8, minute: u8) -> Result<Self, &'static str> {
        if hour > 23 || minute > 59 {
            return Err("invalid reminder clock time");
        }
        Self::try_from(u16::from(hour) * 60 + u16::from(minute))
    }

    pub fn minutes(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for ClockTime {
    type Error = &'static str;

    fn try_from(minutes: u16) -> Result<Self, Self::Error> {
        if minutes >= 1440 {
            return Err("invalid reminder clock time");
        }
        Ok(Self(minutes))
    }
}

impl From<ClockTime> for u16 {
    fn from(time: ClockTime) -> Self {
        time.0
    }
}

/// Minutes after a prayer, from 0 through 120. JSON holds this number.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct PrayerDelay(u8);

impl PrayerDelay {
    /// The delay a new reminder after this prayer starts with.
    pub fn default_after(prayer: Prayer) -> Self {
        match prayer {
            Prayer::Fajr => Self(45),
            Prayer::Dhuhr | Prayer::Asr | Prayer::Isha => Self(30),
            Prayer::Maghrib => Self(20),
        }
    }

    /// The default delay for a prayer slot, and zero for any other slot.
    pub fn default_for(slot: &SlotKey) -> Self {
        Prayer::from_slot(slot)
            .map(Self::default_after)
            .unwrap_or_default()
    }
}

impl TryFrom<u8> for PrayerDelay {
    type Error = &'static str;

    fn try_from(minutes: u8) -> Result<Self, Self::Error> {
        if minutes > 120 {
            return Err("prayer reminder delay exceeds 120 minutes");
        }
        Ok(Self(minutes))
    }
}

impl From<PrayerDelay> for u8 {
    fn from(delay: PrayerDelay) -> Self {
        delay.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotReminder {
    Prayer {
        #[serde(default)]
        offset_minutes: PrayerDelay,
    },
    Clock(ClockTime),
}

/// Empty maps disable reminders. Unknown deed ids are ignored by the scheduler.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ReminderSettings {
    #[serde(default)]
    pub slots: BTreeMap<SlotKey, SlotReminder>,
    #[serde(default)]
    pub deeds: BTreeMap<DeedId, ClockTime>,
    /// The "keep your streak" reminder after the Isha reminder (0068). On
    /// by default; a record saved before the switch existed reads as on.
    #[serde(default = "streak_reminder_default")]
    pub streak: bool,
}

impl Default for ReminderSettings {
    fn default() -> Self {
        Self {
            slots: BTreeMap::new(),
            deeds: BTreeMap::new(),
            streak: streak_reminder_default(),
        }
    }
}

fn streak_reminder_default() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::ReminderSettings;

    #[test]
    fn a_record_from_before_the_streak_switch_reads_as_on() -> Result<(), serde_json::Error> {
        let old: ReminderSettings = serde_json::from_str(r#"{"slots":{},"deeds":{}}"#)?;
        assert!(old.streak);
        assert!(ReminderSettings::default().streak);
        Ok(())
    }

    #[test]
    fn the_streak_switch_keeps_its_off_position() -> Result<(), serde_json::Error> {
        let off = ReminderSettings {
            streak: false,
            ..ReminderSettings::default()
        };
        let read: ReminderSettings = serde_json::from_str(&serde_json::to_string(&off)?)?;
        assert_eq!(read, off);
        Ok(())
    }
}
