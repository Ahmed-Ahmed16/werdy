use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedNote, DeedRule, Error, ExcuseCredit, Fraction,
    Mark, MarkEntry, NoteId, OwnerRecords, Period, PrayerSource, Schedule, Score, ScoreBands,
    ScoreValue, SeriesEntry, SlotKey, Weight, WerdyDay, build_report, prayer_grid,
};

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, number)
}

fn rule(slot: &str, category: &str, weight: Weight) -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        category: CategoryKey::new(category),
        slot: SlotKey::new(slot),
        target: None,
        weight,
        catch_up: true,
    }
}

#[test]
fn report_pools_dated_weights_and_keeps_per_deed_rates_plain() -> Result<(), Error> {
    let [first, second, today] = [day(24)?, day(25)?, day(26)?];
    let changing_id = DeedId(1);
    let light_id = DeedId(2);
    let mut changing = Deed::new(changing_id, first, rule("fajr", "study", Weight::new(2)?));
    changing.change_rule(second, rule("asr", "prayer", Weight::new(4)?))?;
    let deeds = [
        changing,
        Deed::new(light_id, second, rule("asr", "study", Weight::DEFAULT)),
    ];
    let marks = BTreeMap::from([(
        (changing_id, first),
        MarkEntry::new(Mark::Partial(Fraction::from_ratio(3, 5)?), today),
    )]);
    let deed_notes = [DeedNote::new(
        NoteId(1),
        second,
        "Ill",
        ExcuseCredit::Half,
        vec![changing_id],
        second,
    )?];
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &deed_notes,
        calendar: CalendarSettings::default(),
    };
    let bands = ScoreBands::default();
    let report = build_report(&records, Period::ThreeDays, 0, today, bands)?;
    let exact = |num, den, due, possible, percent| -> Result<Score, Error> {
        Ok(Score {
            earned: ScoreValue::from_ratio(num, den)?,
            due,
            possible,
            percent: Some(percent),
        })
    };
    assert_eq!(report.overall, exact(16, 5, 3, 7, 46)?);
    assert_eq!(
        report.by_category[&CategoryKey::new("study")],
        exact(6, 5, 2, 3, 40)?
    );
    assert_eq!(
        report.by_category[&CategoryKey::new("prayer")],
        exact(2, 1, 1, 4, 50)?
    );
    assert_eq!(
        report.by_slot[&SlotKey::new("fajr")].score,
        exact(6, 5, 1, 2, 60)?
    );
    let asr = &report.by_slot[&SlotKey::new("asr")];
    assert_eq!(asr.score, exact(2, 1, 2, 5, 40)?);
    let changing_in_asr = asr.deeds.iter().find(|deed| deed.deed_id == changing_id);
    assert_eq!(
        changing_in_asr.map(|deed| deed.score),
        Some(exact(1, 2, 1, 1, 50)?)
    );
    assert_eq!(
        changing_in_asr.map(|deed| deed.lost),
        Some(ScoreValue::from_ratio(2, 1)?)
    );
    assert_eq!(report.per_deed[&changing_id], exact(11, 10, 2, 2, 55)?);
    assert_eq!(
        report.per_deed_days[&changing_id]
            .iter()
            .map(|entry| (entry.weight.get(), entry.value))
            .collect::<Vec<_>>(),
        vec![(2, Fraction::from_ratio(3, 5)?), (4, Fraction::HALF)]
    );
    assert_eq!(report.missed[0].deed_id, changing_id);
    assert_eq!(report.missed[0].lost, ScoreValue::from_ratio(14, 5)?);
    assert_eq!(report.missed[0].days_not_done, 2);
    assert!(matches!(
        report.series.last(),
        Some(SeriesEntry::Day { day, score, .. }) if *day == second && *score == asr.score
    ));
    let long = build_report(&records, Period::SixMonths, 0, today, bands)?;
    assert!(matches!(
        long.series.last(),
        Some(SeriesEntry::Month { year: 2026, month: 10, score, .. }) if *score == report.overall
    ));
    let sources = [PrayerSource {
        binary_congregation: None,
        prayer: SlotKey::new("fajr"),
        congregation: vec![changing_id],
        on_time: None,
    }];
    let rows = prayer_grid(&report, &sources, &[first, second])?;
    assert_eq!(rows[0].score, exact(16, 5, 2, 6, 53)?);
    Ok(())
}

#[test]
fn equal_lost_weight_uses_the_slot_on_the_latest_due_day_then_deed_id() -> Result<(), Error> {
    let [first, second, today] = [day(24)?, day(25)?, day(26)?];
    let mut moved = Deed::new(DeedId(4), first, rule("fajr", "prayer", Weight::DEFAULT));
    moved.change_rule(second, rule("asr", "prayer", Weight::DEFAULT))?;
    let fajr = Deed::new(DeedId(2), first, rule("fajr", "prayer", Weight::DEFAULT));
    let mut not_due = Deed::new(DeedId(3), first, rule("fajr", "prayer", Weight::DEFAULT));
    not_due.change_rule(
        second,
        DeedRule {
            schedule: Schedule::WhenItComesUp,
            ..rule("asr", "prayer", Weight::DEFAULT)
        },
    )?;
    let mut custom = Deed::new(DeedId(1), first, rule("custom", "prayer", Weight::new(2)?));
    custom.archive(second)?;
    let deeds = [not_due, moved, custom, fajr];
    let marks = BTreeMap::from([
        ((DeedId(4), second), MarkEntry::new(Mark::Done, second)),
        ((DeedId(2), second), MarkEntry::new(Mark::Done, second)),
        (
            (DeedId(1), first),
            MarkEntry::new(Mark::partial_without_target(), first),
        ),
    ]);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };
    let report = build_report(&records, Period::ThreeDays, 0, today, ScoreBands::default())?;
    assert_eq!(
        report
            .missed
            .iter()
            .map(|row| row.deed_id)
            .collect::<Vec<_>>(),
        vec![DeedId(2), DeedId(3), DeedId(4), DeedId(1)]
    );
    Ok(())
}
