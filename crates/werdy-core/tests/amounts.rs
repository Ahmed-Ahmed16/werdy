//! Amounts that are not whole, such as 20.5 pages. Records are built from
//! their stored JSON, as another device would send them. Whole values keep
//! the exact bytes they had before decimals.

#![cfg(feature = "serde")]

use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, Deed, DeedId, DeedRule, Mark, MarkEntry, OwnerRecords, Score, ScoreValue,
    Target, WerdyDay, score, today_summary,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn whole_marks_keep_their_exact_bytes() -> TestResult {
    for stored in [
        r#"{"mark":{"count":20},"entered_on":20754}"#,
        r#"{"mark":{"count":0},"entered_on":20754}"#,
        r#"{"mark":{"count":4294967295},"entered_on":20754}"#,
        r#"{"mark":"done","entered_on":20754}"#,
        r#"{"mark":"missed","entered_on":20754}"#,
        r#"{"mark":{"partial":{"numerator":1,"denominator":2}},"entered_on":20754}"#,
    ] {
        let entry: MarkEntry = serde_json::from_str(stored)?;
        assert_eq!(serde_json::to_string(&entry)?, stored);
    }
    Ok(())
}

#[test]
fn whole_targets_keep_their_exact_bytes() -> TestResult {
    for stored in [
        r#"{"amount":20,"unit":"pages"}"#,
        r#"{"amount":1,"unit":"times"}"#,
        r#"{"amount":4294967295,"unit":"times"}"#,
    ] {
        let target: Target = serde_json::from_str(stored)?;
        assert_eq!(serde_json::to_string(&target)?, stored);
    }
    Ok(())
}

#[test]
fn a_decimal_mark_and_target_have_their_own_stored_form() -> TestResult {
    for stored in [
        r#"{"hundredths":2050}"#,
        r#"{"hundredths":1}"#,
        r#"{"hundredths":429496729499}"#,
    ] {
        let mark: Mark = serde_json::from_str(stored)?;
        assert_eq!(serde_json::to_string(&mark)?, stored);
    }
    let stored = r#"{"hundredths":2050,"unit":"pages"}"#;
    let target: Target = serde_json::from_str(stored)?;
    assert_eq!(serde_json::to_string(&target)?, stored);
    Ok(())
}

#[test]
fn each_amount_has_only_one_accepted_form() {
    // A whole value in the decimal form, zero, out of range, not an integer,
    // or not a number.
    for value in [
        "0",
        "200",
        "429496729500",
        "429496729501",
        "18446744073709551616",
        "-50",
        "2050.5",
        "2050.0",
        r#""2050""#,
        "null",
    ] {
        let mark = format!(r#"{{"hundredths":{value}}}"#);
        assert!(serde_json::from_str::<Mark>(&mark).is_err(), "{mark}");
        let target = format!(r#"{{"hundredths":{value},"unit":"pages"}}"#);
        assert!(serde_json::from_str::<Target>(&target).is_err(), "{target}");
    }
    for mark in [
        r#"{"count":20.5}"#,
        r#"{"count":"20"}"#,
        r#"{"count":-1}"#,
        r#"{"count":1,"hundredths":50}"#,
    ] {
        assert!(serde_json::from_str::<Mark>(mark).is_err(), "{mark}");
    }
    for target in [
        r#"{"unit":"pages"}"#,
        r#"{"amount":20,"hundredths":2050,"unit":"pages"}"#,
        r#"{"amount":null,"hundredths":2050,"unit":"pages"}"#,
        r#"{"amount":20,"hundredths":null,"unit":"pages"}"#,
        r#"{"amount":20.5,"unit":"pages"}"#,
    ] {
        assert!(serde_json::from_str::<Target>(target).is_err(), "{target}");
    }
}

/// 2026-10-19 is a Monday.
fn day(number: u8) -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 10, number)
}

fn rule(schedule: &str, target: &str) -> Result<DeedRule, serde_json::Error> {
    serde_json::from_str(&format!(
        r#"{{"schedule":{schedule},"target":{target},"category":"quran","slot":"any_time"}}"#
    ))
}

fn pages(id: u64, created_on: WerdyDay, target: &str) -> Result<Deed, serde_json::Error> {
    Ok(Deed::new(
        DeedId(id),
        created_on,
        rule(r#""every_day""#, target)?,
    ))
}

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

fn mark(marks: &mut Marks, id: u64, on: WerdyDay, stored: &str) -> TestResult {
    marks.insert(
        (DeedId(id), on),
        MarkEntry::new(serde_json::from_str(stored)?, on),
    );
    Ok(())
}

fn scored(
    deeds: &[Deed],
    marks: &Marks,
    days: &[WerdyDay],
    today: WerdyDay,
) -> Result<Score, werdy_core::Error> {
    score(
        &OwnerRecords {
            deeds,
            marks,
            day_notes: &BTreeMap::new(),
            deed_notes: &[],
            calendar: CalendarSettings::default(),
        },
        days,
        today,
    )
}

const HALF_PAGE: &str = r#"{"hundredths":50,"unit":"pages"}"#;

#[test]
fn a_half_page_deed_counts_only_on_its_due_days() -> TestResult {
    let monday = day(19)?;
    let deed = Deed::new(
        DeedId(1),
        monday,
        rule(r#"{"weekdays":["monday"]}"#, HALF_PAGE)?,
    );
    let mut marks = Marks::new();
    mark(&mut marks, 1, monday, r#"{"hundredths":50}"#)?;
    let week = [day(19)?, day(20)?, day(21)?, day(22)?];

    let score = scored(&[deed], &marks, &week, day(23)?)?;

    assert_eq!((score.due, score.percent), (1, Some(100)));
    Ok(())
}

#[test]
fn todays_decimal_below_the_target_stays_in_progress() -> TestResult {
    let today = day(19)?;
    let deed = pages(1, today, r#"{"hundredths":2050,"unit":"pages"}"#)?;
    let mut marks = Marks::new();
    mark(&mut marks, 1, today, r#"{"hundredths":550}"#)?;

    let score = scored(std::slice::from_ref(&deed), &marks, &[today], today)?;
    let summary = today_summary(&[deed], &marks, today, &CalendarSettings::default());

    assert_eq!((score.due, score.percent), (0, None));
    assert_eq!((summary.partial, summary.open, summary.missed), (1, 0, 0));
    Ok(())
}

#[test]
fn half_of_one_and_twenty_and_a_half_of_twenty_sum_to_exactly_one_and_a_half() -> TestResult {
    let on = day(19)?;
    let deeds = [
        pages(1, on, r#"{"amount":1,"unit":"pages"}"#)?,
        pages(2, on, r#"{"amount":20,"unit":"pages"}"#)?,
    ];
    let mut marks = Marks::new();
    mark(&mut marks, 1, on, r#"{"hundredths":50}"#)?;
    mark(&mut marks, 2, on, r#"{"hundredths":2050}"#)?;

    let score = scored(&deeds, &marks, &[on], day(20)?)?;

    assert_eq!(score.earned, ScoreValue::from_ratio(3, 2)?);
    Ok(())
}

#[test]
fn a_deed_with_a_decimal_target_added_mid_week_counts_from_its_day() -> TestResult {
    let added = day(21)?;
    let deed = pages(1, added, HALF_PAGE)?;
    let mut marks = Marks::new();
    mark(&mut marks, 1, added, r#"{"hundredths":50}"#)?;
    let week = [day(19)?, day(20)?, day(21)?, day(22)?];

    let score = scored(&[deed], &marks, &week, day(23)?)?;

    assert_eq!((score.due, score.percent), (2, Some(50)));
    Ok(())
}

#[test]
fn one_of_one_and_a_half_rounds_to_67_percent() -> TestResult {
    let on = day(19)?;
    let deed = pages(1, on, r#"{"hundredths":150,"unit":"pages"}"#)?;
    let mut marks = Marks::new();
    mark(&mut marks, 1, on, r#"{"count":1}"#)?;

    let score = scored(&[deed], &marks, &[on], day(20)?)?;

    assert_eq!(score.percent, Some(67));
    Ok(())
}

#[test]
fn a_count_against_a_target_is_capped_at_one_and_exact_at_the_limits() -> TestResult {
    let over = |count: &str, target: &str| -> Result<(f64, bool), serde_json::Error> {
        let rule = rule(r#""every_day""#, target)?;
        let mark: Mark = serde_json::from_str(count)?;
        Ok((mark.value(&rule), mark.is_complete(&rule)))
    };
    let one = r#"{"amount":1,"unit":"pages"}"#;

    assert_eq!(over(r#"{"hundredths":50}"#, one)?, (0.5, false));
    assert_eq!(over(r#"{"hundredths":150}"#, one)?, (1.0, true));
    assert_eq!(over(r#"{"count":0}"#, HALF_PAGE)?, (0.0, false));
    assert_eq!(
        over(
            r#"{"count":4294967295}"#,
            r#"{"hundredths":1,"unit":"pages"}"#
        )?,
        (1.0, true)
    );
    assert_eq!(
        over(
            r#"{"hundredths":1}"#,
            r#"{"amount":4294967295,"unit":"pages"}"#
        )?,
        (1.0 / 429_496_729_500.0, false)
    );
    Ok(())
}
