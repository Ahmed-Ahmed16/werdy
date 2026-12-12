#![allow(clippy::unwrap_used)]
use werdy_core::{DeedId, SlotKey};
use werdy_store::{ClockTime, OwnerData, PrayerDelay, SlotReminder, from_json, to_json};

#[test]
fn reminders_round_trip_and_old_settings_default_to_empty() {
    let mut owner = OwnerData::default();
    owner.settings.reminders.slots.insert(
        SlotKey::new("asr"),
        SlotReminder::Prayer {
            offset_minutes: PrayerDelay::try_from(10).unwrap(),
        },
    );
    owner.settings.reminders.slots.insert(
        SlotKey::new("night"),
        SlotReminder::Clock(ClockTime::new(1, 30).unwrap()),
    );
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(42), ClockTime::new(12, 0).unwrap());
    let json = to_json(&owner).unwrap();
    assert_eq!(from_json(&json).unwrap().settings, owner.settings);
    let mut old: serde_json::Value = serde_json::from_str(&json).unwrap();
    old["settings"].as_object_mut().unwrap().remove("reminders");
    let loaded = from_json(&old.to_string()).unwrap();
    assert!(loaded.settings.reminders.slots.is_empty());
    assert!(loaded.settings.reminders.deeds.is_empty());
}

#[test]
fn new_prayer_reminders_use_slot_delays() {
    for (slot, minutes) in [
        ("fajr", 45),
        ("dhuhr", 30),
        ("asr", 30),
        ("maghrib", 20),
        ("isha", 30),
        ("unknown", 0),
    ] {
        assert_eq!(
            u8::from(PrayerDelay::default_for(&SlotKey::new(slot))),
            minutes,
            "slot {slot}"
        );
    }
}

#[test]
fn invalid_reminder_values_rejected_and_prayer_delay_defaults_to_zero() {
    for json in [r#"{"clock":1440}"#, r#"{"prayer":{"offset_minutes":121}}"#] {
        assert!(serde_json::from_str::<SlotReminder>(json).is_err());
    }
    assert_eq!(
        serde_json::from_str::<SlotReminder>(r#"{"prayer":{}}"#).unwrap(),
        SlotReminder::Prayer {
            offset_minutes: PrayerDelay::default()
        }
    );
    assert!(ClockTime::new(24, 0).is_err());
    assert!(ClockTime::new(0, 60).is_err());
}

#[test]
fn each_prayer_has_its_default_delay() {
    use werdy_core::Prayer;
    for (prayer, minutes) in [
        (Prayer::Fajr, 45),
        (Prayer::Dhuhr, 30),
        (Prayer::Asr, 30),
        (Prayer::Maghrib, 20),
        (Prayer::Isha, 30),
    ] {
        assert_eq!(u8::from(PrayerDelay::default_after(prayer)), minutes);
        assert_eq!(
            PrayerDelay::default_for(&prayer.slot()),
            PrayerDelay::default_after(prayer)
        );
    }
}

/// Reminder settings saved before the `Prayer` type keep their exact text.
#[test]
fn old_saved_prayer_reminders_read_back_and_write_the_same() {
    let old = r#"{"slots":{"asr":{"prayer":{"offset_minutes":30}},"dhuhr":{"prayer":{"offset_minutes":0}},"fajr":{"prayer":{"offset_minutes":45}},"isha":{"prayer":{"offset_minutes":30}},"maghrib":{"prayer":{"offset_minutes":20}},"night":{"clock":90}},"deeds":{},"streak":true}"#;
    let settings: werdy_store::ReminderSettings = serde_json::from_str(old).unwrap();
    for prayer in werdy_core::Prayer::ALL {
        assert!(matches!(
            settings.slots.get(&prayer.slot()),
            Some(SlotReminder::Prayer { .. })
        ));
    }
    assert_eq!(serde_json::to_string(&settings).unwrap(), old);
}

#[test]
fn each_saved_method_maps_to_its_calculation_method() {
    use werdy_calendar::Method;
    use werdy_store::PrayerMethod;
    for (saved, method) in [
        (
            PrayerMethod::EgyptianGeneralAuthority,
            Method::EgyptianGeneralAuthority,
        ),
        (PrayerMethod::MuslimWorldLeague, Method::MuslimWorldLeague),
        (PrayerMethod::UmmAlQura, Method::UmmAlQura),
    ] {
        assert_eq!(Method::from(saved), method);
    }
}
