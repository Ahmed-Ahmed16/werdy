//! What a saved Quran log may hold, and how it is written (#530).

// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use werdy_core::{
    DeedId, Error, HalfAyahs, QURAN_HALF_AYAHS, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind,
    WerdyDay, check_log,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const LOG: QuranLogId = QuranLogId(7);

fn day() -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 12, 20)
}

fn memorised(ranges: HalfAyahs) -> Result<QuranLog, Error> {
    Ok(QuranLog {
        kind: QuranLogKind::Memorised,
        day: Some(day()?),
        ranges,
    })
}

fn before(ranges: HalfAyahs) -> QuranLog {
    QuranLog {
        kind: QuranLogKind::Before,
        day: None,
        ranges,
    }
}

/// `count` ranges of one half ayah, each with a gap after it.
fn apart(count: u32) -> Vec<(u32, u32)> {
    (0..count).map(|at| (at * 2, at * 2 + 1)).collect()
}

#[test]
fn a_saved_list_must_be_in_order_and_inside_the_quran() {
    for (label, pairs) in [
        ("reversed", vec![(10, 5)]),
        ("empty range", vec![(5, 5)]),
        ("past the end", vec![(0, QURAN_HALF_AYAHS + 1)]),
        ("out of order", vec![(10, 12), (0, 2)]),
        ("overlapping", vec![(0, 5), (4, 8)]),
        ("touching", vec![(0, 5), (5, 8)]),
        ("201 ranges", apart(201)),
    ] {
        assert_eq!(
            HalfAyahs::from_saved(&pairs),
            Err(Error::InvalidQuranLog),
            "{label}"
        );
    }
}

#[test]
fn a_saved_list_may_reach_both_limits() -> TestResult {
    let all = HalfAyahs::from_saved(&[(0, QURAN_HALF_AYAHS)])?;
    assert_eq!(all.pairs(), [(0, QURAN_HALF_AYAHS)]);
    assert_eq!(HalfAyahs::from_saved(&apart(200))?.pairs(), apart(200));
    assert!(HalfAyahs::from_saved(&[])?.is_empty());
    Ok(())
}

#[test]
fn each_kind_has_its_own_day_and_id_rules() -> TestResult {
    let some = HalfAyahs::new([0..10]);
    let none = HalfAyahs::default();
    let cases = [
        ("a memorised log", LOG, memorised(some.clone())?, true),
        ("before", QuranLogId::BEFORE, before(some.clone()), true),
        (
            "before with nothing",
            QuranLogId::BEFORE,
            before(none.clone()),
            true,
        ),
        ("memorised nothing", LOG, memorised(none)?, false),
        ("no id", QuranLogId(0), memorised(some.clone())?, false),
        ("before under another id", LOG, before(some.clone()), false),
        (
            "a day on the before id",
            QuranLogId::BEFORE,
            memorised(some.clone())?,
            false,
        ),
        (
            "before with a day",
            QuranLogId::BEFORE,
            QuranLog {
                day: Some(day()?),
                ..before(some.clone())
            },
            false,
        ),
        (
            "revised with no day",
            LOG,
            QuranLog {
                kind: QuranLogKind::Revised,
                day: None,
                ranges: some,
            },
            false,
        ),
    ];
    for (label, id, log, allowed) in cases {
        assert_eq!(check_log(id, &log).is_ok(), allowed, "{label}");
    }
    Ok(())
}

#[test]
fn a_log_built_by_hand_is_checked_too() -> TestResult {
    let too_far = memorised(HalfAyahs::new([0..QURAN_HALF_AYAHS + 1]))?;
    assert_eq!(check_log(LOG, &too_far), Err(Error::InvalidQuranLog));
    let too_many = memorised(HalfAyahs::new((0..201).map(|at| at * 2..at * 2 + 1)))?;
    assert_eq!(check_log(LOG, &too_many), Err(Error::InvalidQuranLog));
    Ok(())
}

#[test]
fn a_log_fills_at_most_eight_deeds() -> TestResult {
    let entry = |count| {
        let filled = (1..=count).map(DeedId).collect();
        QuranLogEntry::new(LOG, memorised(HalfAyahs::new([0..2]))?, filled, day()?)
    };
    assert_eq!(entry(8)?.filled().len(), 8);
    assert_eq!(entry(9), Err(Error::InvalidQuranLog));
    Ok(())
}

#[cfg(feature = "serde")]
mod saved {
    use super::*;

    const WIRE: &str = concat!(
        r#"{"id":"00000000000000000000000000000007","kind":"memorised","day":20807,"#,
        r#""ranges":[[0,10],[20,30]],"filled":[1,2],"entered_on":20807}"#
    );

    #[test]
    fn an_entry_is_written_and_read_back() -> TestResult {
        let entry = QuranLogEntry::new(
            LOG,
            memorised(HalfAyahs::new([0..10, 20..30]))?,
            vec![DeedId(2), DeedId(1), DeedId(2)],
            day()?,
        )?;

        assert_eq!(serde_json::to_string(&entry)?, WIRE);
        assert_eq!(serde_json::from_str::<QuranLogEntry>(WIRE)?, entry);
        Ok(())
    }

    #[test]
    fn bad_stored_text_is_an_error() {
        for (label, from, to) in [
            ("unknown kind", "\"memorised\"", "\"listened\""),
            ("short id", "00000000000000000000000000000007", "7"),
            ("number id", "\"00000000000000000000000000000007\"", "7"),
            (
                "id with capitals",
                "00000000000000000000000000000007",
                "0000000000000000000000000000000A",
            ),
            (
                "id with a sign",
                "00000000000000000000000000000007",
                "+0000000000000000000000000000007",
            ),
            (
                "zero id",
                "00000000000000000000000000000007",
                "00000000000000000000000000000000",
            ),
            ("reversed range", "[0,10]", "[10,0]"),
            ("a range of three", "[0,10]", "[0,10,12]"),
            ("no day", "\"day\":20807", "\"day\":null"),
        ] {
            let text = WIRE.replacen(from, to, 1);
            assert_ne!(text, WIRE, "{label}");
            assert!(
                serde_json::from_str::<QuranLogEntry>(&text).is_err(),
                "{label}"
            );
        }
    }
}
