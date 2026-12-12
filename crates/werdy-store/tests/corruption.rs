//! Corrupt stored data names what is wrong with a typed reason, and the
//! error text stays the text it had when the reason was a string.

use werdy_store::{Corruption, Location, OwnerData, StoreError, from_json, to_json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn bad_json_keeps_serdes_message() -> TestResult {
    let Err(StoreError::Corrupt(Corruption::Json(reason))) = from_json("{") else {
        return Err("broken JSON should be corrupt JSON".into());
    };
    assert!(!reason.is_empty());
    assert_eq!(
        StoreError::Corrupt(Corruption::Json(reason.clone())).to_string(),
        format!("stored data is corrupt: {reason}")
    );
    Ok(())
}

#[test]
fn a_location_outside_the_earth_names_the_reason() -> TestResult {
    let mut owner = OwnerData::default();
    owner.settings.location = Location::new(None, None, 30.04, 31.24);
    let json = to_json(&owner)?.replace(
        "\"latitude_hundredths\":3004",
        "\"latitude_hundredths\":9001",
    );
    assert_eq!(
        from_json(&json),
        Err(StoreError::Corrupt(Corruption::LocationOutOfRange))
    );
    Ok(())
}

#[test]
fn each_reason_keeps_its_old_text() {
    for (reason, text) in [
        (
            Corruption::LocationOutOfRange,
            "location is outside coordinate range",
        ),
        (Corruption::InvalidDeedNoteId, "invalid deed note id"),
        (
            Corruption::InvalidOrDuplicateDeedNoteId,
            "invalid or duplicate deed note id",
        ),
        (Corruption::InvalidDeedIdentity, "invalid deed identity"),
        (Corruption::DuplicateDeedIdentity, "duplicate deed identity"),
        (
            Corruption::ConflictingDeedIdentity,
            "conflicting deed identity",
        ),
        (Corruption::FridayDeedRules, "Friday deed rules"),
    ] {
        assert_eq!(
            StoreError::Corrupt(reason).to_string(),
            format!("stored data is corrupt: {text}")
        );
    }
}
