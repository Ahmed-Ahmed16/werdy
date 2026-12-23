use std::collections::BTreeMap;

use werdy_core::{
    Amount, CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error, Fraction, Mark,
    MarkEntry, OwnerRecords, Schedule, Score, SlotKey, Target, TodaySummary, WerdyDay,
    score as score_records, today_summary,
};

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

#[allow(clippy::expect_used)]
fn score(deeds: &[Deed], marks: &Marks, days: &[WerdyDay], today: WerdyDay) -> Score {
    score_records(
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
    .expect("test score fits")
}

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, number)
}

fn daily(target: Option<Target>) -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        target,
        category: CategoryKey::new("other"),
        slot: SlotKey::new("any_time"),
    }
}

#[test]
fn three_of_five_pages_is_worth_point_six() -> Result<(), Error> {
    let target = Target::new(5, "pages")?;
    let marked_day = day(23)?;
    let deed = Deed::new(DeedId(1), marked_day, daily(Some(target.clone())));
    let mark = Mark::Count(Amount::whole(3));
    let marks = BTreeMap::from([((deed.id, marked_day), MarkEntry::new(mark, marked_day))]);

    assert_eq!(mark.value(&daily(Some(target))), 3.0 / 5.0);
    assert_eq!(
        score(&[deed], &marks, &[marked_day], day(24)?)
            .earned
            .as_f64(),
        3.0 / 5.0
    );
    Ok(())
}

#[test]
fn count_over_three_stays_exact() -> Result<(), Error> {
    let marked_day = day(23)?;
    let target = Some(Target::new(3, "pages")?);
    let deeds = [
        Deed::new(DeedId(1), marked_day, daily(target.clone())),
        Deed::new(DeedId(2), marked_day, daily(target)),
    ];
    let marks = BTreeMap::from([
        (
            (DeedId(1), marked_day),
            MarkEntry::new(Mark::Count(Amount::whole(1)), marked_day),
        ),
        (
            (DeedId(2), marked_day),
            MarkEntry::new(Mark::Count(Amount::whole(2)), marked_day),
        ),
    ]);

    let first = score(&deeds[..1], &marks, &[marked_day], day(24)?);
    let second = score(&deeds[1..], &marks, &[marked_day], day(24)?);
    let total = score(&deeds, &marks, &[marked_day], day(24)?);
    assert_eq!(
        (first.earned.numerator(), first.earned.denominator()),
        (1, 3)
    );
    assert_eq!(
        (second.earned.numerator(), second.earned.denominator()),
        (2, 3)
    );
    assert_eq!(
        (total.earned.numerator(), total.earned.denominator()),
        (1, 1)
    );
    Ok(())
}

#[test]
fn owner_counter_rule_scores_zero_short_target_and_above_target() -> Result<(), Error> {
    // Ticket #66: pin the owner's counter rule at both target boundaries.
    let marked_day = day(23)?;
    let rule = daily(Some(Target::new(100, "times")?));
    let deed = Deed::new(DeedId(1), marked_day, rule.clone());
    for (count, fraction, done, partial, missed) in [
        (0, 0.0, 0, 0, 1),
        (1, 0.01, 0, 1, 0),
        (99, 0.99, 0, 1, 0),
        (100, 1.0, 1, 0, 0),
        (101, 1.0, 1, 0, 0),
        (u32::MAX, 1.0, 1, 0, 0),
    ] {
        let mark = Mark::Count(Amount::whole(count));
        let marks = BTreeMap::from([((deed.id, marked_day), MarkEntry::new(mark, marked_day))]);
        assert_eq!(mark.value(&rule), fraction);
        assert_eq!(
            score(std::slice::from_ref(&deed), &marks, &[marked_day], day(24)?)
                .earned
                .as_f64(),
            fraction
        );
        assert_eq!(
            today_summary(
                std::slice::from_ref(&deed),
                &marks,
                marked_day,
                &CalendarSettings::default()
            ),
            TodaySummary {
                done,
                partial,
                missed,
                open: 0
            }
        );
    }
    Ok(())
}

#[test]
fn count_at_target_is_done() -> Result<(), Error> {
    let target = Target::new(5, "pages")?;

    assert_eq!(
        Mark::Count(Amount::whole(5)).value(&daily(Some(target))),
        1.0
    );
    Ok(())
}

#[test]
fn count_above_target_is_done_and_capped_at_one() -> Result<(), Error> {
    let target = Target::new(5, "pages")?;
    let mark = Mark::Count(Amount::whole(6));

    assert_eq!(mark.value(&daily(Some(target))), 1.0);
    Ok(())
}

#[test]
fn count_of_zero_is_missed() -> Result<(), Error> {
    let target = Target::new(5, "pages")?;
    let mark = Mark::Count(Amount::whole(0));

    assert_eq!(mark.value(&daily(Some(target))), 0.0);
    Ok(())
}

#[test]
fn partial_without_target_is_worth_a_half() -> Result<(), Error> {
    let marked_day = day(23)?;
    let deed = Deed::new(DeedId(1), marked_day, daily(None));
    let mark = Mark::partial_without_target();
    let marks = BTreeMap::from([((deed.id, marked_day), MarkEntry::new(mark, marked_day))]);

    assert_eq!(mark.value(&daily(None)), 0.5);
    assert_eq!(
        score(&[deed], &marks, &[marked_day], day(24)?)
            .earned
            .as_f64(),
        0.5
    );
    Ok(())
}

#[test]
fn target_change_does_not_move_past_scores() -> Result<(), Error> {
    let first = day(23)?;
    let second = day(24)?;
    let old_target = Target::new(5, "pages")?;
    let new_target = Target::new(10, "pages")?;
    let mut deed = Deed::new(DeedId(1), first, daily(Some(old_target.clone())));
    let marks = BTreeMap::from([(
        (deed.id, first),
        MarkEntry::new(Mark::Count(Amount::whole(3)), day(25)?),
    )]);
    let before = score(&[deed.clone()], &marks, &[first], day(25)?);
    assert_eq!(before.earned.as_f64(), 3.0 / 5.0);

    deed.change_rule(second, daily(Some(new_target.clone())))?;

    assert_eq!(deed.rule_on(first), Some(&daily(Some(old_target))));
    assert_eq!(deed.rule_on(second), Some(&daily(Some(new_target))));
    assert_eq!(score(&[deed.clone()], &marks, &[first], day(25)?), before);
    let later_marks = BTreeMap::from([(
        (deed.id, second),
        MarkEntry::new(Mark::Count(Amount::whole(3)), second),
    )]);
    assert_eq!(
        score(&[deed], &later_marks, &[second], day(25)?)
            .earned
            .as_f64(),
        3.0 / 10.0
    );
    Ok(())
}

#[test]
fn count_is_kept_for_display() -> Result<(), Error> {
    let marked_day = day(23)?;
    let deed = Deed::new(DeedId(1), marked_day, daily(Some(Target::new(5, "pages")?)));
    let marks = BTreeMap::from([(
        (deed.id, marked_day),
        MarkEntry::new(Mark::Count(Amount::whole(3)), marked_day),
    )]);

    assert_eq!(
        marks[&(deed.id, marked_day)].mark,
        Mark::Count(Amount::whole(3))
    );
    assert_eq!(
        deed.rule_on(marked_day)
            .and_then(|rule| rule.target.as_ref())
            .map(Target::amount),
        Some(Amount::whole(5))
    );
    Ok(())
}

#[test]
fn today_counts_zero_partial_and_full_counts() -> Result<(), Error> {
    let today = day(24)?;
    let target = Target::new(5, "pages")?;
    let deeds: Vec<_> = (1..=5)
        .map(|id| Deed::new(DeedId(id), today, daily(Some(target.clone()))))
        .collect();
    let marks = BTreeMap::from([
        (
            (DeedId(1), today),
            MarkEntry::new(Mark::Count(Amount::whole(0)), today),
        ),
        (
            (DeedId(2), today),
            MarkEntry::new(Mark::Count(Amount::whole(3)), today),
        ),
        (
            (DeedId(3), today),
            MarkEntry::new(Mark::Count(Amount::whole(5)), today),
        ),
        (
            (DeedId(4), today),
            MarkEntry::new(Mark::Count(Amount::whole(6)), today),
        ),
    ]);

    assert_eq!(
        today_summary(&deeds, &marks, today, &CalendarSettings::default()),
        TodaySummary {
            done: 2,
            partial: 1,
            open: 1,
            missed: 1
        }
    );
    Ok(())
}

#[test]
fn count_without_target_uses_binary_value() -> Result<(), Error> {
    let first = day(23)?;
    let second = day(24)?;
    let deed = Deed::new(DeedId(1), first, daily(None));
    let marks = BTreeMap::from([
        (
            (deed.id, first),
            MarkEntry::new(Mark::Count(Amount::whole(0)), first),
        ),
        (
            (deed.id, second),
            MarkEntry::new(Mark::Count(Amount::whole(3)), second),
        ),
    ]);

    assert_eq!(Mark::Count(Amount::whole(0)).value(&daily(None)), 0.0);
    assert_eq!(Mark::Count(Amount::whole(3)).value(&daily(None)), 1.0);
    assert_eq!(
        score(
            std::slice::from_ref(&deed),
            &marks,
            &[first, second],
            day(25)?
        )
        .earned
        .as_f64(),
        1.0
    );
    assert_eq!(
        today_summary(
            std::slice::from_ref(&deed),
            &marks,
            first,
            &CalendarSettings::default()
        )
        .missed,
        1
    );
    assert_eq!(
        today_summary(&[deed], &marks, second, &CalendarSettings::default()).done,
        1
    );
    Ok(())
}

#[test]
fn target_of_zero_is_an_error() {
    assert_eq!(Target::new(0, "pages"), Err(Error::InvalidTargetAmount));
}

#[test]
fn empty_target_unit_is_an_error() {
    assert_eq!(Target::new(5, ""), Err(Error::EmptyTargetUnit));
}
#[test]
fn target_stepper_stays_positive_and_does_not_overflow() {
    assert_eq!(
        werdy_core::decrease_target_amount(Amount::whole(1)),
        Amount::whole(1)
    );
    assert_eq!(
        werdy_core::decrease_target_amount(Amount::whole(5)),
        Amount::whole(4)
    );
    assert_eq!(
        werdy_core::increase_target_amount(Amount::whole(5)),
        Amount::whole(6)
    );
    assert_eq!(
        werdy_core::increase_target_amount(Amount::whole(u32::MAX)),
        Amount::whole(u32::MAX)
    );
}

/// Hours (#175) are whole numbers like every other unit, and the unit key
/// never changes a score: a saved pages deed and a new hours deed with the
/// same counts score the same, and the pages deed keeps its unit.
#[test]
fn hours_score_like_any_other_unit_and_saved_units_stay() -> Result<(), Error> {
    let marked_day = day(23)?;
    let pages = Deed::new(DeedId(1), marked_day, daily(Some(Target::new(3, "pages")?)));
    let hours = Deed::new(DeedId(2), marked_day, daily(Some(Target::new(3, "hours")?)));
    let entry = MarkEntry::new(Mark::Count(Amount::whole(2)), marked_day);
    let pages_marks = BTreeMap::from([((pages.id, marked_day), entry)]);
    let hours_marks = BTreeMap::from([((hours.id, marked_day), entry)]);

    let pages_score = score(
        std::slice::from_ref(&pages),
        &pages_marks,
        &[marked_day],
        day(24)?,
    );
    let hours_score = score(&[hours], &hours_marks, &[marked_day], day(24)?);

    assert_eq!(pages_score, hours_score);
    assert_eq!(pages_score.earned.as_f64(), 2.0 / 3.0);
    assert_eq!(
        pages
            .rule_on(marked_day)
            .and_then(|rule| rule.target.as_ref())
            .map(Target::unit),
        Some("pages")
    );
    Ok(())
}

/// A mark is complete exactly when the score counts it as the whole deed
/// (#446), so reminders and the sheet agree.
#[test]
fn a_mark_is_complete_exactly_when_it_scores_as_full() -> Result<(), Error> {
    let pages = daily(Some(Target::new(5, "pages")?));
    let plain = daily(None);
    let cases = [
        (Mark::Done, &plain, true),
        (Mark::Done, &pages, true),
        (Mark::Missed, &plain, false),
        (Mark::Partial(Fraction::ONE), &plain, true),
        (Mark::partial_without_target(), &plain, false),
        (Mark::Partial(Fraction::from_ratio(9, 10)?), &pages, false),
        (Mark::Count(Amount::whole(0)), &plain, false),
        (Mark::Count(Amount::whole(3)), &plain, true),
        (Mark::Count(Amount::whole(0)), &pages, false),
        (Mark::Count(Amount::whole(4)), &pages, false),
        (Mark::Count(Amount::whole(5)), &pages, true),
        (Mark::Count(Amount::whole(9)), &pages, true),
    ];
    for (mark, rule, complete) in cases {
        assert_eq!(mark.is_complete(rule), complete, "{mark:?}");
        assert_eq!(mark.is_complete(rule), mark.value(rule) == 1.0, "{mark:?}");
    }
    Ok(())
}
