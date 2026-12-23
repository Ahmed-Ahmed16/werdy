use std::collections::BTreeMap;

use werdy_core::{
    Amount, CalendarSettings, CategoryKey, DayNote, Deed, DeedId, DeedNote, DeedRule, Error,
    ExcuseCredit, Mark, MarkEntry, Marks, NoteId, OwnerRecords, Period, Schedule, Score,
    ScoreBands, ScoreValue, SlotKey, Target, Weekday, WerdyDay, build_report, pooled_score,
    slot_scores,
};

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, number)
}

fn rule(slot: &str, schedule: Schedule, target: Option<Target>) -> DeedRule {
    DeedRule {
        schedule,
        target,
        category: CategoryKey::new("other"),
        slot: SlotKey::new(slot),
    }
}

fn records<'a>(
    deeds: &'a [Deed],
    marks: &'a Marks,
    notes: &'a BTreeMap<WerdyDay, DayNote>,
) -> OwnerRecords<'a> {
    OwnerRecords {
        deeds,
        marks,
        day_notes: notes,
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    }
}

fn exact_score(
    numerator: u128,
    denominator: u128,
    due: usize,
    percent: u8,
) -> Result<Score, Error> {
    Ok(Score {
        earned: ScoreValue::from_ratio(numerator, denominator)?,
        due,
        percent: Some(percent),
    })
}

#[test]
fn slots_count_only_due_days_and_pool_to_the_exact_report_score() -> Result<(), Error> {
    let [sat, sun, mon, today] = [day(24)?, day(25)?, day(26)?, day(27)?];
    let days = [sat, sun, mon];
    let daily = |slot| rule(slot, Schedule::EveryDay, None);
    let mut any_time = Deed::new(DeedId(3), sun, daily("any_time"));
    any_time.archive(mon)?;
    let deeds = [
        Deed::new(DeedId(1), sat, daily("fajr")),
        Deed::new(
            DeedId(2),
            sat,
            rule("asr", Schedule::Weekdays([Weekday::Monday].into()), None),
        ),
        any_time,
        Deed::new(DeedId(4), sat, rule("isha", Schedule::WhenItComesUp, None)),
    ];
    let marks = BTreeMap::from([
        ((DeedId(1), sat), MarkEntry::new(Mark::Done, sat)),
        ((DeedId(2), mon), MarkEntry::new(Mark::Done, mon)),
        (
            (DeedId(3), sun),
            MarkEntry::new(Mark::partial_without_target(), sun),
        ),
    ]);
    let notes = BTreeMap::new();
    let owner = records(&deeds, &marks, &notes);
    let slots = slot_scores(&owner, &days)?;
    let report = build_report(&owner, Period::ThreeDays, 0, today, ScoreBands::default())?;

    assert_eq!(slots.len(), 3);
    for (slot, deed, expected) in [
        ("fajr", &deeds[0], exact_score(1, 1, 3, 33)?),
        ("asr", &deeds[1], exact_score(1, 1, 1, 100)?),
        ("any_time", &deeds[2], exact_score(1, 2, 1, 50)?),
    ] {
        let key = SlotKey::new(slot);
        let filtered = records(std::slice::from_ref(deed), &marks, &notes);
        let filtered_report = build_report(
            &filtered,
            Period::ThreeDays,
            0,
            today,
            ScoreBands::default(),
        )?;
        assert_eq!(slots[&key].score, expected, "{slot}");
        assert_eq!(slots[&key].score, filtered_report.overall, "{slot}");
        assert_eq!(report.by_slot[&key].score, expected, "{slot}");
    }
    let parts: Vec<_> = slots.values().map(|slot| slot.score).collect();
    assert_eq!(report.overall, exact_score(5, 2, 5, 50)?);
    assert_eq!(pooled_score(&parts)?, report.overall);
    Ok(())
}

#[test]
fn a_moved_deed_keeps_its_dated_slot_and_exact_credited_values() -> Result<(), Error> {
    let [fri, sat, sun, mon, today] = [day(23)?, day(24)?, day(25)?, day(26)?, day(27)?];
    let id = DeedId(1);
    let target_rule = |slot, amount| -> Result<DeedRule, Error> {
        Ok(rule(
            slot,
            Schedule::EveryDay,
            Some(Target::new(amount, "pages")?),
        ))
    };
    let mut deed = Deed::new(id, fri, target_rule("fajr", 3)?);
    deed.change_rule(sat, target_rule("asr", 7)?)?;
    let marks = BTreeMap::from([
        (
            (id, fri),
            MarkEntry::new(Mark::Count(Amount::whole(1)), fri),
        ),
        (
            (id, sat),
            MarkEntry::new(Mark::Count(Amount::whole(2)), sat),
        ),
    ]);
    let notes = BTreeMap::from([(sun, DayNote::new("Sick", ExcuseCredit::Half, sun)?)]);
    let deed_notes = [DeedNote::new(
        NoteId(1),
        mon,
        "Sick",
        ExcuseCredit::Full,
        vec![id],
        mon,
    )?];
    let owner = OwnerRecords {
        deed_notes: &deed_notes,
        ..records(std::slice::from_ref(&deed), &marks, &notes)
    };
    let report = build_report(&owner, Period::Week, 0, today, ScoreBands::default())?;

    let fajr = &report.by_slot[&SlotKey::new("fajr")];
    let asr = &report.by_slot[&SlotKey::new("asr")];
    assert_eq!(fajr.score, exact_score(1, 3, 1, 33)?);
    assert_eq!(asr.score, exact_score(25, 14, 3, 60)?);
    assert_eq!(fajr.deeds.len(), 1);
    assert_eq!(asr.deeds.len(), 1);
    let fajr_deed = &fajr.deeds[0];
    let asr_deed = &asr.deeds[0];
    assert_eq!(fajr_deed.deed_id, id);
    assert_eq!(asr_deed.deed_id, id);
    assert_eq!(fajr_deed.days_not_done, 1);
    assert_eq!(asr_deed.days_not_done, 2);
    assert_eq!(fajr_deed.lost, ScoreValue::from_ratio(2, 3)?);
    assert_eq!(asr_deed.lost, ScoreValue::from_ratio(17, 14)?);
    assert_eq!(report.missed[0].deed_id, id);
    assert_eq!(report.missed[0].days_not_done, 3);
    assert_eq!(report.missed[0].lost, ScoreValue::from_ratio(79, 42)?);
    assert_eq!(
        pooled_score(&[fajr_deed.score, asr_deed.score])?,
        report.per_deed[&id]
    );
    Ok(())
}

#[test]
fn slot_deeds_rank_by_weakest_score_then_lost_value_then_id() -> Result<(), Error> {
    let [sat, sun, mon, today] = [day(24)?, day(25)?, day(26)?, day(27)?];
    let make_deed =
        |id, created| Deed::new(DeedId(id), created, rule("fajr", Schedule::EveryDay, None));
    let deeds = [
        make_deed(4, sat),
        make_deed(2, sat),
        make_deed(1, sun),
        make_deed(5, mon),
        make_deed(3, mon),
    ];
    let mut marks = BTreeMap::new();
    for (id, days) in [
        (4, &[sat, sun, mon][..]),
        (2, &[sat, sun, mon]),
        (1, &[sun, mon]),
    ] {
        for &day in days {
            marks.insert(
                (DeedId(id), day),
                MarkEntry::new(Mark::partial_without_target(), day),
            );
        }
    }
    marks.insert((DeedId(5), mon), MarkEntry::new(Mark::Done, mon));
    let notes = BTreeMap::new();
    let owner = records(&deeds, &marks, &notes);
    let report = build_report(&owner, Period::ThreeDays, 0, today, ScoreBands::default())?;
    let slot = &report.by_slot[&SlotKey::new("fajr")];
    let rows: Vec<_> = slot
        .deeds
        .iter()
        .map(|row| (row.deed_id.0, row.score.percent))
        .collect();

    assert_eq!(slot.score, exact_score(5, 1, 10, 50)?);
    assert_eq!(
        rows,
        [
            (3, Some(0)),
            (2, Some(50)),
            (4, Some(50)),
            (1, Some(50)),
            (5, Some(100))
        ]
    );
    for row in &slot.deeds[..4] {
        let missed = report
            .missed
            .iter()
            .find(|missed| missed.deed_id == row.deed_id);
        assert_eq!(
            missed.map(|missed| (missed.days_not_done, missed.lost)),
            Some((row.days_not_done, row.lost))
        );
    }
    assert_eq!(slot.deeds[4].days_not_done, 0);
    assert_eq!(slot.deeds[4].lost, ScoreValue::ZERO);
    Ok(())
}

#[test]
fn a_slot_scores_only_what_is_due_on_a_friday() -> Result<(), Error> {
    // 23 October 2026 is a Friday.
    let [thu, fri, sat] = [day(22)?, day(23)?, day(24)?];
    let days = [thu, fri, sat];
    let not_friday: std::collections::BTreeSet<_> = [
        Weekday::Saturday,
        Weekday::Sunday,
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
    ]
    .into();
    let deeds = [
        Deed::new(
            DeedId(1),
            thu,
            rule("dhuhr", Schedule::Weekdays(not_friday), None),
        ),
        Deed::new(
            DeedId(2),
            thu,
            rule("dhuhr", Schedule::Weekdays([Weekday::Friday].into()), None),
        ),
    ];
    let marks = BTreeMap::from([
        ((DeedId(1), thu), MarkEntry::new(Mark::Done, thu)),
        ((DeedId(2), fri), MarkEntry::new(Mark::Done, fri)),
    ]);
    let notes = BTreeMap::new();
    let owner = records(&deeds, &marks, &notes);

    let friday = slot_scores(&owner, &[fri])?;
    let dhuhr = &friday[&SlotKey::new("dhuhr")];
    assert_eq!(dhuhr.score, exact_score(1, 1, 1, 100)?);
    assert_eq!(dhuhr.deeds.len(), 1);
    assert_eq!(dhuhr.deeds[0].deed_id, DeedId(2));

    let week = slot_scores(&owner, &days)?;
    let dhuhr = &week[&SlotKey::new("dhuhr")];
    assert_eq!(dhuhr.score, exact_score(2, 1, 3, 67)?);
    assert_eq!(dhuhr.deeds.len(), 2);
    Ok(())
}
