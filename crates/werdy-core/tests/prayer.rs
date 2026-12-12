//! One `Prayer` type for the five prayers. Its text is the slot key, the same
//! text older saves and the server already hold.

use werdy_core::{HijriDate, Prayer, RAMADAN, SlotKey};

/// The exact text each prayer had before the type existed.
const OLD_KEYS: [(Prayer, &str); 5] = [
    (Prayer::Fajr, "fajr"),
    (Prayer::Dhuhr, "dhuhr"),
    (Prayer::Asr, "asr"),
    (Prayer::Maghrib, "maghrib"),
    (Prayer::Isha, "isha"),
];

#[test]
fn each_prayer_keeps_its_old_slot_key() {
    for (prayer, key) in OLD_KEYS {
        assert_eq!(prayer.key(), key);
        assert_eq!(prayer.to_string(), key);
        assert_eq!(prayer.slot(), SlotKey::new(key));
        assert_eq!(Prayer::from_key(key), Some(prayer));
        assert_eq!(Prayer::from_slot(&SlotKey::new(key)), Some(prayer));
        assert!(prayer.is_slot(&SlotKey::new(key)));
    }
}

#[test]
fn all_lists_the_prayers_in_the_order_of_the_day() {
    let keys: Vec<_> = Prayer::ALL.iter().map(|prayer| prayer.key()).collect();
    assert_eq!(keys, ["fajr", "dhuhr", "asr", "maghrib", "isha"]);
}

#[test]
fn other_slots_are_not_prayers() {
    for key in [
        "morning", "jumuah", "night", "any", "", "Fajr", "FAJR", " fajr",
    ] {
        assert_eq!(Prayer::from_key(key), None, "{key}");
        assert!(!Prayer::Fajr.is_slot(&SlotKey::new(key)), "{key}");
    }
}

#[test]
fn ramadan_is_the_ninth_month() {
    assert_eq!(RAMADAN, 9);
    let date = |month| HijriDate {
        year: 1447,
        month,
        day: 1,
    };
    assert!(date(9).is_ramadan());
    assert!(!date(8).is_ramadan());
    assert!(!date(10).is_ramadan());
}

#[cfg(feature = "serde")]
mod serde_form {
    use super::{OLD_KEYS, Prayer};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_prayer_is_written_as_its_old_key() -> TestResult {
        for (prayer, key) in OLD_KEYS {
            assert_eq!(serde_json::to_string(&prayer)?, format!("\"{key}\""));
        }
        Ok(())
    }

    #[test]
    fn old_saved_text_reads_back_and_writes_the_same() -> TestResult {
        let old = r#"["fajr","dhuhr","asr","maghrib","isha"]"#;
        let prayers: Vec<Prayer> = serde_json::from_str(old)?;
        assert_eq!(prayers, Prayer::ALL);
        assert_eq!(serde_json::to_string(&prayers)?, old);
        Ok(())
    }

    #[test]
    fn other_text_is_refused() {
        for text in [r#""Fajr""#, r#""morning""#, r#""jumuah""#, "0", "null"] {
            assert!(serde_json::from_str::<Prayer>(text).is_err(), "{text}");
        }
    }
}
