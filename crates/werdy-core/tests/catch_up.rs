use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CatchUp, CategoryKey, Consistency, DayNote, Deed, DeedId, DeedRule, Error,
    ExcuseCredit, Fraction, LoggedOnTime, Mark, MarkEntry, Marks, OwnerRecords, Period, Schedule,
    ScoreBands, ScoreValue, SlotKey, Target, Weight, WerdyDay, build_report, can_catch_up,
    catch_up, consistency, daily_sheet, finished_day_summary, logged_on_time, score,
    yellow_deeds_on,
};

fn rule() -> DeedRule {
    DeedRule {
        weight: Weight::DEFAULT,
        catch_up: true,
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("other"),
        slot: SlotKey::new("any_time"),
    }
}

fn yesterday() -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 12, 9)
}

fn record(
    deed: &Deed,
    marks: &Marks,
    part: Fraction,
    factor: Fraction,
) -> Result<MarkEntry, Error> {
    let day = yesterday()?;
    catch_up(
        deed,
        marks,
        day,
        day.next()?,
        &CalendarSettings::default(),
        part,
        factor,
    )
}

#[test]
fn count_uses_yesterdays_target_and_weight_before_note_credit() -> Result<(), Error> {
    let day = yesterday()?;
    let today = day.next()?;
    let rule = DeedRule {
        target: Some(Target::new(4, "pages")?),
        weight: Weight::new(4)?,
        ..rule()
    };
    let id = DeedId(1);
    let mut deed = Deed::new(id, day, rule.clone());
    deed.change_rule(
        today,
        DeedRule {
            target: Some(Target::new(10, "pages")?),
            weight: Weight::new(5)?,
            ..rule
        },
    )?;
    let mut marks = Marks::from([((id, day), MarkEntry::new(Mark::Count(2), day))]);
    let entry = record(&deed, &marks, Fraction::HALF, Fraction::HALF)?;
    marks.insert((id, day), entry);
    let deeds = [deed];

    assert_eq!(entry.mark, Mark::Count(2));
    for (credit, earned, percent) in [(ExcuseCredit::Half, 3, 75), (ExcuseCredit::Full, 4, 100)] {
        let day_notes = BTreeMap::from([(day, DayNote::new("", credit, day)?)]);
        let records = OwnerRecords {
            deeds: &deeds,
            marks: &marks,
            day_notes: &day_notes,
            deed_notes: &[],
            calendar: CalendarSettings::default(),
        };
        let scored = score(&records, &[day], today)?;
        assert_eq!(scored.earned, ScoreValue::from_ratio(earned, 1)?);
        assert_eq!(
            (scored.due, scored.possible, scored.percent),
            (1, 4, Some(percent))
        );
    }
    Ok(())
}

#[test]
fn missing_base_becomes_yellow_and_counts_as_one_next_day_entry() -> Result<(), Error> {
    let day = yesterday()?;
    let today = day.next()?;
    let id = DeedId(1);
    let deeds = [Deed::new(id, day, rule())];
    let entry = record(&deeds[0], &Marks::new(), Fraction::ONE, Fraction::HALF)?;
    let marks = Marks::from([((id, day), entry)]);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };
    assert_eq!(entry.mark, Mark::Missed);
    assert_eq!(entry.entered_on, today);
    assert!(!entry.is_late_for(day));
    assert!(entry.shows_added_later_sign(day));
    assert!(!MarkEntry::new(Mark::Done, today).shows_added_later_sign(day));
    let sheet = daily_sheet(&deeds, &marks, day, &[], records.calendar.clone());
    assert!(sheet.slots[0].rows[0].added_later);
    assert!(!sheet.slots[0].complete);
    let summary = finished_day_summary(&deeds, &marks, day, &records.calendar);
    assert_eq!((summary.partial, summary.missed, summary.open), (1, 0, 0));
    assert_eq!(yellow_deeds_on(&records, day), [id]);
    assert_eq!(
        logged_on_time(&records, &[day, today]),
        LoggedOnTime {
            next_day: 1,
            ..LoggedOnTime::default()
        }
    );
    let report = build_report(&records, Period::ThreeDays, 0, today, ScoreBands::default())?;
    let history = &report.per_deed_days[&id][0];
    assert_eq!(
        (history.value, history.marked, history.added_later),
        (Fraction::HALF, true, true)
    );
    assert_eq!(report.per_deed[&id].percent, Some(50));
    Ok(())
}

#[test]
fn replacement_uses_base_caps_and_survives_later_switch_change() -> Result<(), Error> {
    let day = yesterday()?;
    let today = day.next()?;
    let id = DeedId(1);
    let rule = rule();
    let mut deed = Deed::new(id, day, rule.clone());
    let base = Mark::Partial(Fraction::HALF);
    let mut marks = Marks::from([((id, day), MarkEntry::new(base, day))]);
    let calendar = CalendarSettings::default();
    assert!(can_catch_up(&deed, &marks, day, today, &calendar));
    let capped = record(&deed, &marks, Fraction::ONE, Fraction::ONE)?;
    marks.insert((id, day), capped);

    assert_eq!(capped.value(&rule), Fraction::ONE);
    assert!(!can_catch_up(&deed, &marks, day, today, &calendar));
    assert!(
        daily_sheet(
            &[deed.clone()],
            &marks,
            day,
            &[],
            CalendarSettings::default()
        )
        .slots[0]
            .complete
    );
    assert_eq!(
        consistency(
            &OwnerRecords {
                deeds: &[deed.clone()],
                marks: &marks,
                day_notes: &BTreeMap::new(),
                deed_notes: &[],
                calendar: CalendarSettings::default(),
            },
            id,
            today,
            7,
        ),
        Consistency { done: 1, of: 1 }
    );

    let replacement = record(&deed, &marks, Fraction::HALF, Fraction::HALF)?;
    assert_eq!(replacement.mark, base);
    assert_eq!(
        replacement.catch_up,
        Some(CatchUp {
            part: Fraction::HALF,
            factor: Fraction::HALF,
            made_on: today
        })
    );
    let disabled = DeedRule {
        catch_up: false,
        ..rule
    };
    deed.change_rule(today, disabled.clone())?;
    assert_eq!(
        replacement.value(deed.rule_on(day).ok_or(Error::InvalidDate)?),
        Fraction::from_ratio(3, 4)?
    );
    assert_eq!(replacement.value(&disabled), Fraction::from_ratio(3, 4)?);
    assert_eq!(
        record(&deed, &marks, Fraction::HALF, Fraction::HALF),
        Err(Error::CatchUpDisabled)
    );
    Ok(())
}

#[test]
fn four_fifths_caught_up_at_half_caps_the_day_at_done() -> Result<(), Error> {
    let day = yesterday()?;
    let four_fifths = Fraction::from_ratio(4, 5)?;
    let deed = Deed::new(DeedId(1), day, rule());
    let key = (deed.id, day);
    let mut marks = Marks::from([(key, MarkEntry::new(Mark::Partial(four_fifths), day))]);
    let entry = record(&deed, &marks, four_fifths, Fraction::HALF)?;
    assert_eq!(entry.value(&rule()), Fraction::ONE);
    marks.insert(key, entry);
    let summary = finished_day_summary(&[deed], &marks, day, &CalendarSettings::default());
    assert_eq!((summary.done, summary.partial, summary.missed), (1, 0, 0));
    Ok(())
}

#[test]
fn only_nonzero_catch_up_for_due_yesterday_with_an_incomplete_base() -> Result<(), Error> {
    let day = yesterday()?;
    let today = day.next()?;
    let tomorrow = today.next()?;
    let id = DeedId(1);
    let deed = Deed::new(id, day, rule());
    let calendar = CalendarSettings::default();
    let empty = Marks::new();
    for (marked_day, current_day) in [(day, tomorrow), (today, today), (tomorrow, today)] {
        assert_eq!(
            catch_up(
                &deed,
                &empty,
                marked_day,
                current_day,
                &calendar,
                Fraction::ONE,
                Fraction::HALF
            ),
            Err(Error::CatchUpNotYesterday)
        );
    }
    let targeted = Deed::new(
        id,
        day,
        DeedRule {
            target: Some(Target::new(3, "pages")?),
            ..rule()
        },
    );
    for mark in [Mark::Done, Mark::Partial(Fraction::ONE), Mark::Count(3)] {
        let marks = Marks::from([((id, day), MarkEntry::new(mark, day))]);
        assert_eq!(
            record(&targeted, &marks, Fraction::ONE, Fraction::HALF),
            Err(Error::CatchUpAlreadyDone)
        );
    }
    assert_eq!(
        record(&deed, &empty, Fraction::ZERO, Fraction::HALF),
        Err(Error::CatchUpEmpty)
    );
    let not_due = Deed::new(
        id,
        day,
        DeedRule {
            schedule: Schedule::WhenItComesUp,
            ..rule()
        },
    );
    assert_eq!(
        record(&not_due, &empty, Fraction::HALF, Fraction::HALF),
        Err(Error::CatchUpNotDue)
    );
    let not_created = Deed::new(id, today, rule());
    assert_eq!(
        record(&not_created, &empty, Fraction::HALF, Fraction::HALF),
        Err(Error::CatchUpNotDue)
    );
    Ok(())
}

#[test]
fn catch_up_overflow_rejects_new_entries_and_keeps_the_stored_base_fraction() -> Result<(), Error> {
    let day = yesterday()?;
    let id = DeedId(1);
    let rule = rule();
    let deed = Deed::new(id, day, rule.clone());
    let base = MarkEntry::new(Mark::Partial(Fraction::HALF), day);
    let marks = Marks::from([((id, day), base)]);
    let tiny = Fraction::from_ratio(1, u128::MAX)?;
    for factor in [Fraction::HALF, Fraction::ONE] {
        assert_eq!(
            record(&deed, &marks, tiny, factor),
            Err(Error::ScoreOverflow)
        );
        let entry = MarkEntry {
            catch_up: Some(CatchUp {
                part: tiny,
                factor,
                made_on: day.next()?,
            }),
            entered_on: day.next()?,
            ..base
        };
        assert_eq!(entry.value(&rule), Fraction::HALF);
    }
    Ok(())
}

#[cfg(feature = "serde")]
#[test]
fn old_entries_keep_their_wire_form_and_new_fields_round_trip()
-> Result<(), Box<dyn std::error::Error>> {
    let old_rule = r#"{"schedule":"every_day","target":null,"category":"other","slot":"any_time"}"#;
    assert_eq!(serde_json::from_str::<DeedRule>(old_rule)?, rule());
    let original = serde_json::to_value(rule())?;
    assert_eq!(
        original,
        serde_json::from_str::<serde_json::Value>(old_rule)?
    );
    let disabled = DeedRule {
        catch_up: false,
        ..rule()
    };
    let stored = serde_json::to_value(&disabled)?;
    assert_eq!(stored["catch_up"], false);
    assert_eq!(serde_json::from_value::<DeedRule>(stored)?, disabled);

    let old_mark = r#"{"mark":"missed","entered_on":20000}"#;
    let base = MarkEntry::new(Mark::Missed, WerdyDay::from_unix_days(20000)?);
    assert_eq!(serde_json::from_str::<MarkEntry>(old_mark)?, base);
    assert_eq!(serde_json::to_string(&base)?, old_mark);
    let day = yesterday()?;
    let deed = Deed::new(DeedId(1), day, rule());
    let factor = Fraction::from_ratio(2, 3)?;
    let entry = record(&deed, &Marks::new(), Fraction::HALF, factor)?;
    let stored = serde_json::to_value(entry)?;
    assert_eq!(
        stored["catch_up"]["factor"],
        serde_json::json!({"numerator": 2, "denominator": 3})
    );
    assert_eq!(
        serde_json::from_value::<MarkEntry>(stored)?.value(&rule()),
        Fraction::from_ratio(1, 3)?
    );
    Ok(())
}
