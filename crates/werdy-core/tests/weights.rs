use std::collections::BTreeMap;

#[path = "weights/prayers.rs"]
mod prayers;
#[path = "weights/report.rs"]
mod report;

use werdy_core::{
    CalendarSettings, CategoryKey, DayNote, Deed, DeedId, DeedRule, Error, ExcuseCredit, Fraction,
    Mark, MarkEntry, Marks, OwnerRecords, Schedule, Score, ScoreValue, SlotKey, Target, Weight,
    WerdyDay, score,
};

fn rule(weight: u8) -> Result<DeedRule, Error> {
    Ok(DeedRule {
        weight: Weight::new(weight)?,
        catch_up: true,
        category: CategoryKey::new("other"),
        slot: SlotKey::new("any_time"),
        schedule: Schedule::EveryDay,
        target: None,
    })
}

fn scored(
    deeds: &[Deed],
    marks: &Marks,
    notes: &BTreeMap<WerdyDay, DayNote>,
    days: &[WerdyDay],
    today: WerdyDay,
) -> Result<Score, Error> {
    score(
        &OwnerRecords {
            deeds,
            marks,
            day_notes: notes,
            deed_notes: &[],
            calendar: CalendarSettings::default(),
        },
        days,
        today,
    )
}

#[test]
fn weight_range_and_default() -> Result<(), Error> {
    for raw in [0, 6, u8::MAX] {
        assert_eq!(Weight::new(raw), Err(Error::InvalidWeight));
    }
    for raw in 1..=5 {
        assert_eq!(Weight::new(raw)?.get(), raw);
    }
    assert_eq!(Weight::default(), Weight::DEFAULT);
    assert_eq!(Weight::DEFAULT.get(), 1);
    Ok(())
}

#[test]
fn pooling_reduces_large_exact_values_before_reporting_overflow() -> Result<(), Error> {
    let denominator = u128::MAX - 1;
    let part = Score {
        earned: ScoreValue::from_ratio(denominator - 1, denominator)?,
        due: 1,
        possible: 2,
        percent: Some(50),
    };
    let pooled = werdy_core::pooled_score(&[part, part])?;
    assert_eq!(
        pooled.earned,
        ScoreValue::from_ratio(denominator - 1, denominator / 2)?
    );
    assert_eq!((pooled.possible, pooled.percent), (4, Some(50)));
    Ok(())
}

#[test]
fn weight_can_cancel_a_large_denominator() -> Result<(), Error> {
    let day = WerdyDay::new(2026, 10, 1)?;
    let deeds = [Deed::new(DeedId(1), day, rule(3)?)];
    let value = Fraction::from_ratio(u128::MAX - 1, u128::MAX)?;
    let marks = Marks::from([((DeedId(1), day), MarkEntry::new(Mark::Partial(value), day))]);
    let result = scored(&deeds, &marks, &BTreeMap::new(), &[day], day.next()?)?;
    assert_eq!(
        result.earned,
        ScoreValue::from_ratio(u128::MAX - 1, u128::MAX / 3)?
    );
    Ok(())
}

#[cfg(feature = "serde")]
#[test]
fn stored_weights_are_numbers_and_old_rules_default_to_one()
-> Result<(), Box<dyn std::error::Error>> {
    for invalid in ["0", "6", "255", r#""3""#, "2.5", "null"] {
        assert!(serde_json::from_str::<Weight>(invalid).is_err());
    }
    assert_eq!(serde_json::to_string(&Weight::new(4)?)?, "4");
    assert_eq!(serde_json::from_str::<Weight>("5")?, Weight::new(5)?);
    let wire_rule = serde_json::to_value(rule(4)?)?;
    assert_eq!(wire_rule["weight"], 4);
    assert_eq!(serde_json::from_value::<DeedRule>(wire_rule)?, rule(4)?);
    let old = r#"{"schedule":"every_day","target":null,"category":"other","slot":"any_time"}"#;
    assert_eq!(serde_json::to_string(&rule(1)?)?, old);
    assert_eq!(
        serde_json::from_str::<DeedRule>(old)?.weight,
        Weight::DEFAULT
    );
    Ok(())
}

#[test]
fn count_uses_weight_from_marked_day_even_when_entered_late() -> Result<(), Error> {
    let first = WerdyDay::new(2026, 10, 1)?;
    let next = first.next()?;
    let today = next.next()?.next()?;
    let original = DeedRule {
        target: Some(Target::new(5, "pages")?),
        ..rule(2)?
    };
    let mut deed = Deed::new(DeedId(1), first, original.clone());
    deed.change_rule(
        next,
        DeedRule {
            weight: Weight::new(5)?,
            ..original
        },
    )?;
    let marks = Marks::from([((deed.id, first), MarkEntry::new(Mark::Count(3), today))]);
    let deeds = [deed, Deed::new(DeedId(2), today, rule(5)?)];
    let result = scored(&deeds, &marks, &BTreeMap::new(), &[first], today)?;
    assert_eq!(result.earned, ScoreValue::from_ratio(6, 5)?);
    assert_eq!(
        (result.possible, result.due, result.percent),
        (2, 1, Some(60))
    );
    let both = scored(&deeds, &marks, &BTreeMap::new(), &[first, next], today)?;
    assert_eq!(
        (both.earned, both.possible, both.due, both.percent),
        (result.earned, 7, 2, Some(17))
    );
    let empty = scored(&deeds, &marks, &BTreeMap::new(), &[today], today)?;
    assert_eq!((empty.possible, empty.due, empty.percent), (0, 0, None));
    Ok(())
}

#[test]
fn weight_applies_after_note_credit() -> Result<(), Error> {
    let day = WerdyDay::new(2026, 10, 1)?;
    let deeds = [Deed::new(DeedId(1), day, rule(4)?)];
    let marks = Marks::from([(
        (DeedId(1), day),
        MarkEntry::new(Mark::partial_without_target(), day),
    )]);
    for (credit, expected) in [(ExcuseCredit::Full, 4), (ExcuseCredit::Half, 2)] {
        let notes = BTreeMap::from([(day, DayNote::new("", credit, day)?)]);
        let result = scored(&deeds, &marks, &notes, &[day], day.next()?)?;
        assert_eq!(
            (result.earned, result.possible),
            (ScoreValue::from_ratio(expected, 1)?, 4)
        );
    }
    Ok(())
}

#[test]
fn rounds_once_after_summing_three_finished_days() -> Result<(), Error> {
    let first = WerdyDay::new(2026, 10, 1)?;
    let days = [first, first.next()?, first.next()?.next()?];
    let deeds = [Deed::new(DeedId(1), first, rule(3)?)];
    for (last, percent) in [(625000, 63), (624997, 62)] {
        let mut marks = Marks::new();
        for (day, numerator) in days.into_iter().zip([615000, 635000, last]) {
            marks.insert(
                (DeedId(1), day),
                MarkEntry::new(
                    Mark::Partial(Fraction::from_ratio(numerator, 1000000)?),
                    day,
                ),
            );
        }
        let result = scored(&deeds, &marks, &BTreeMap::new(), &days, days[2].next()?)?;
        assert_eq!(
            result.earned,
            ScoreValue::from_ratio(3 * (1250000 + last), 1000000)?
        );
        assert_eq!((result.possible, result.percent), (9, Some(percent)));
    }
    Ok(())
}

#[test]
fn the_score_does_not_depend_on_deed_order_near_the_exact_limit() -> Result<(), Error> {
    let day = WerdyDay::new(2026, 10, 1)?;
    let today = day.next()?;
    let denominator = u128::MAX;
    let light = Deed::new(DeedId(1), day, rule(1)?);
    let heavy = Deed::new(DeedId(2), day, rule(2)?);
    let mut marks = Marks::new();
    for (id, numerator) in [(1, denominator - 2), (2, 4)] {
        marks.insert(
            (DeedId(id), day),
            MarkEntry::new(
                Mark::Partial(Fraction::from_ratio(numerator, denominator)?),
                day,
            ),
        );
    }
    let notes = BTreeMap::new();
    let forward = scored(
        &[light.clone(), heavy.clone()],
        &marks,
        &notes,
        &[day],
        today,
    )?;
    let backward = scored(&[heavy, light], &marks, &notes, &[day], today)?;
    assert_eq!(forward, backward);
    assert_eq!(forward.possible, 3);
    assert_eq!(forward.percent, Some(33));
    Ok(())
}

#[test]
fn large_weighted_sum_returns_overflow() -> Result<(), Error> {
    let first = WerdyDay::new(2026, 10, 1)?;
    let days = (1..=31)
        .map(|d| WerdyDay::new(2026, 10, d))
        .collect::<Result<Vec<_>, _>>()?;
    let deeds = [Deed::new(DeedId(1), first, rule(5)?)];
    let mut marks = Marks::new();
    for (day, denominator) in days
        .iter()
        .rev()
        .zip([1000000007, 1000000009, 1000000021, 1000000033, 1000000087])
    {
        marks.insert(
            (DeedId(1), *day),
            MarkEntry::new(Mark::Partial(Fraction::from_ratio(1, denominator)?), *day),
        );
    }
    assert_eq!(
        scored(&deeds, &marks, &BTreeMap::new(), &days, days[30].next()?),
        Err(Error::ScoreOverflow)
    );
    Ok(())
}

#[test]
fn deed_rate_and_consistency_count_each_due_day_once() -> Result<(), Error> {
    let first = WerdyDay::new(2026, 10, 1)?;
    let second = first.next()?;
    let today = second.next()?;
    let id = DeedId(1);
    let deeds = [
        Deed::new(id, first, rule(5)?),
        Deed::new(DeedId(2), second, rule(1)?),
    ];
    let marks = Marks::from([((id, first), MarkEntry::new(Mark::Done, first))]);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };
    let report = werdy_core::build_report(
        &records,
        werdy_core::Period::ThreeDays,
        0,
        today,
        werdy_core::ScoreBands::default(),
    )?;
    assert_eq!(report.per_deed[&id].percent, Some(50));
    assert_eq!(report.overall.percent, Some(45));
    assert_eq!(
        werdy_core::consistency(&records, id, today, 7),
        werdy_core::Consistency { done: 1, of: 2 }
    );
    Ok(())
}
