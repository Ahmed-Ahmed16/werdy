use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error, Mark, MarkEntry, OwnerRecords,
    Schedule, Score, SlotKey, Weekday, WerdyDay, delete_deed, score as score_records,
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

fn daily() -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("other"),
        slot: SlotKey::new("any_time"),
    }
}

#[test]
fn score_before_schedule_edit_is_unchanged_after_it() -> Result<(), Error> {
    let friday = day(23)?;
    let saturday = day(24)?;
    let mut deed = Deed::new(DeedId(1), friday, daily());
    let marks = BTreeMap::from([((deed.id, friday), MarkEntry::new(Mark::Done, friday))]);
    let before = score(&[deed.clone()], &marks, &[friday], saturday.next()?);

    deed.change_rule(
        saturday,
        DeedRule {
            schedule: Schedule::Weekdays(BTreeSet::from([Weekday::Saturday])),
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
        },
    )?;

    assert_eq!(
        score(&[deed.clone()], &marks, &[friday], saturday.next()?),
        before
    );
    assert_eq!(
        score(&[deed], &marks, &[friday, saturday], saturday.next()?).due,
        2
    );
    Ok(())
}

#[test]
fn deed_added_mid_week_is_due_from_that_day_only() -> Result<(), Error> {
    let deed = Deed::new(DeedId(1), day(24)?, daily());
    let days = (21..=27).map(day).collect::<Result<Vec<_>, _>>()?;

    assert_eq!(score(&[deed], &BTreeMap::new(), &days, day(28)?).due, 4);
    Ok(())
}

#[test]
fn archived_deed_counts_for_days_before_archiving() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    let marks = BTreeMap::from([
        ((deed.id, day(22)?), MarkEntry::new(Mark::Done, day(22)?)),
        ((deed.id, day(24)?), MarkEntry::new(Mark::Done, day(24)?)),
    ]);
    deed.archive(day(24)?)?;

    let result = score(
        &[deed],
        &marks,
        &[day(21)?, day(22)?, day(23)?, day(24)?, day(25)?],
        day(26)?,
    );
    assert_eq!(result.due, 3);
    assert_eq!(result.earned.as_f64(), 1.0);
    Ok(())
}

#[test]
fn archived_deed_is_not_due_from_archive_day() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    deed.archive(day(24)?)?;

    assert!(deed.is_due_on(
        day(23)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    assert!(!deed.is_due_on(
        day(24)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    assert!(!deed.is_due_on(
        day(25)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    Ok(())
}

#[test]
fn rule_change_before_creation_is_an_error() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(24)?, daily());

    assert_eq!(
        deed.change_rule(day(23)?, daily()),
        Err(Error::RuleBeforeCreation)
    );
    assert_eq!(deed.rule_on(day(23)?), None);
    assert!(!deed.is_due_on(
        day(23)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    Ok(())
}

#[test]
fn rule_change_before_latest_version_is_an_error() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    deed.change_rule(
        day(24)?,
        DeedRule {
            schedule: Schedule::Weekdays(BTreeSet::new()),
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
        },
    )?;

    assert_eq!(
        deed.change_rule(day(23)?, daily()),
        Err(Error::RuleBeforeLatest)
    );
    assert!(!deed.is_due_on(
        day(24)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    Ok(())
}

#[test]
fn same_day_rule_change_replaces_latest_rule() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    deed.change_rule(
        day(24)?,
        DeedRule {
            schedule: Schedule::Weekdays(BTreeSet::new()),
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
        },
    )?;
    deed.change_rule(day(24)?, daily())?;

    assert_eq!(deed.rule_on(day(24)?), Some(&daily()));
    assert!(deed.is_due_on(
        day(24)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    Ok(())
}

#[test]
fn archive_before_creation_is_an_error() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(24)?, daily());

    assert_eq!(deed.archive(day(23)?), Err(Error::ArchiveBeforeCreation));
    assert_eq!(deed.archived_from(), None);
    Ok(())
}

#[test]
fn archiving_twice_is_an_error() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(24)?, daily());
    deed.archive(day(25)?)?;
    assert_eq!(deed.archive(day(26)?), Err(Error::AlreadyArchived));
    assert_eq!(deed.archived_from(), Some(day(25)?));
    Ok(())
}

#[test]
fn restoring_keeps_the_archive_gap_and_allows_another_archive() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    deed.archive(day(23)?)?;
    deed.restore(day(25)?)?;
    deed.archive(day(27)?)?;

    let calendar = CalendarSettings::default();
    for (date, due) in [
        (22, true),
        (23, false),
        (24, false),
        (25, true),
        (26, true),
        (27, false),
    ] {
        assert_eq!(
            deed.is_due_on(day(date)?, &calendar, &werdy_core::Marks::new()),
            due,
            "day {date}"
        );
    }
    assert_eq!(werdy_core::active_deed_count(&[deed.clone()], day(25)?), 1);
    assert_eq!(
        werdy_core::archived_deed_count(&[deed.clone()], day(25)?),
        0
    );
    assert_eq!(werdy_core::archived_deed_count(&[deed], day(24)?), 1);
    Ok(())
}

#[test]
fn same_day_restore_makes_deed_due_without_creating_a_gap() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    deed.archive(day(24)?)?;
    deed.restore(day(24)?)?;
    assert!(deed.is_due_on(
        day(24)?,
        &CalendarSettings::default(),
        &werdy_core::Marks::new()
    ));
    assert_eq!(werdy_core::active_deed_count(&[deed], day(24)?), 1);
    Ok(())
}

#[test]
fn deleting_a_deed_removes_its_marks() -> Result<(), Error> {
    let first = Deed::new(DeedId(1), day(21)?, daily());
    let second = Deed::new(DeedId(2), day(21)?, daily());
    let mut deeds = vec![first, second.clone()];
    let mut marks = BTreeMap::from([
        ((DeedId(1), day(21)?), MarkEntry::new(Mark::Done, day(21)?)),
        (
            (DeedId(1), day(22)?),
            MarkEntry::new(Mark::Missed, day(22)?),
        ),
        ((DeedId(2), day(21)?), MarkEntry::new(Mark::Done, day(21)?)),
    ]);

    delete_deed(&mut deeds, &mut marks, DeedId(1));

    assert_eq!(deeds, vec![second]);
    assert_eq!(
        marks,
        BTreeMap::from([((DeedId(2), day(21)?), MarkEntry::new(Mark::Done, day(21)?))])
    );
    Ok(())
}

#[test]
fn a_deed_is_active_later_when_no_archive_covers_every_later_day() -> Result<(), Error> {
    let open = Deed::new(DeedId(1), day(21)?, daily());
    assert!(open.is_active_on_or_after(day(10)?));
    assert!(open.is_active_on_or_after(day(30)?));

    let mut archived = Deed::new(DeedId(2), day(21)?, daily());
    archived.archive(day(21)?)?;
    assert!(!archived.is_active_on_or_after(day(21)?));
    assert!(!archived.is_active_on_or_after(day(10)?));

    let mut archived_later = Deed::new(DeedId(3), day(21)?, daily());
    archived_later.archive(day(25)?)?;
    assert!(archived_later.is_active_on_or_after(day(24)?));
    assert!(!archived_later.is_active_on_or_after(day(25)?));
    Ok(())
}

#[test]
fn a_past_archive_that_ends_later_leaves_the_deed_active_later() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(21)?, daily());
    deed.archive(day(22)?)?;
    deed.restore(day(25)?)?;
    assert!(deed.is_archived_on(day(23)?));
    assert!(deed.is_active_on_or_after(day(23)?));

    deed.archive(day(25)?)?;
    assert!(!deed.is_active_on_or_after(day(23)?));
    assert!(deed.is_active_on_or_after(day(21)?));
    Ok(())
}

#[test]
fn a_field_edit_carries_forward_until_a_later_rule_has_its_own_value() -> Result<(), Error> {
    let mut deed = Deed::new(DeedId(1), day(20)?, daily());
    let slot = |key: &str| SlotKey::new(key);
    let weekdays = DeedRule {
        schedule: Schedule::Weekdays(BTreeSet::from([Weekday::Saturday])),
        ..daily()
    };
    let asr = DeedRule {
        slot: slot("asr"),
        ..weekdays.clone()
    };
    deed.change_rule(day(22)?, weekdays.clone())?;
    deed.change_rule(day(23)?, asr.clone())?;
    // Back to the old slot on purpose, so the edit does not return here.
    deed.change_rule(day(24)?, weekdays.clone())?;
    let moved = DeedRule {
        slot: slot("fajr"),
        ..daily()
    };

    let edited = deed
        .with_field_edit(day(21)?, &daily(), &moved)
        .ok_or(Error::RuleBeforeCreation)?;

    assert_eq!(edited.rule_on(day(20)?), Some(&daily()));
    assert_eq!(edited.rule_on(day(21)?), Some(&moved));
    assert_eq!(
        edited.rule_on(day(22)?),
        Some(&DeedRule {
            slot: slot("fajr"),
            ..weekdays.clone()
        })
    );
    assert_eq!(edited.rule_on(day(23)?), Some(&asr));
    assert_eq!(edited.rule_on(day(24)?), Some(&weekdays));
    // An edit that changes nothing adds no rule version.
    assert_eq!(
        deed.with_field_edit(day(25)?, &daily(), &daily()),
        Some(deed.clone())
    );
    assert_eq!(deed.with_field_edit(day(19)?, &daily(), &moved), None);
    Ok(())
}

fn on_days(days: &[Weekday]) -> DeedRule {
    DeedRule {
        schedule: Schedule::Weekdays(days.iter().copied().collect()),
        ..daily()
    }
}

#[test]
fn an_edit_moves_only_the_weekdays_it_added_or_removed() {
    use Weekday::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday, Wednesday};
    let week = [
        Monday, Tuesday, Wednesday, Thursday, Friday, Saturday, Sunday,
    ];
    let no_friday = on_days(&[Monday, Tuesday, Wednesday, Thursday, Saturday, Sunday]);
    let no_tuesday = on_days(&[Monday, Wednesday, Thursday, Friday, Saturday, Sunday]);
    let neither = on_days(&[Monday, Wednesday, Thursday, Saturday, Sunday]);

    // #526: an editor opened on every day removes Tuesday, while the Friday
    // upgrade removed Friday. Friday stays off.
    assert_eq!(no_friday.with_edit(&daily(), &no_tuesday), neither);
    // Adding a day keeps a day another change removed.
    assert_eq!(neither.with_edit(&no_tuesday, &daily()), no_friday);
    // Nothing changed meanwhile: the edit's schedule as it is.
    assert_eq!(daily().with_edit(&daily(), &no_tuesday), no_tuesday);
    // All seven days is every day.
    assert_eq!(no_tuesday.with_edit(&neither, &no_friday), daily());
    assert_eq!(no_friday.with_edit(&no_tuesday, &on_days(&week)), no_friday);
    // No day left can not be saved, so the edit's own schedule wins.
    let mondays = on_days(&[Monday]);
    let tuesdays = on_days(&[Tuesday]);
    assert_eq!(
        mondays.with_edit(&on_days(&[Monday, Tuesday]), &tuesdays),
        tuesdays
    );
    // A schedule that is not a set of weekdays takes the whole edit.
    let weekly = DeedRule {
        schedule: Schedule::OnceAWeek,
        ..daily()
    };
    assert_eq!(weekly.with_edit(&daily(), &no_tuesday), no_tuesday);
    assert_eq!(no_friday.with_edit(&daily(), &weekly), weekly);
}

#[test]
fn a_weekday_edit_reaches_later_rules_that_still_hold_the_day() -> Result<(), Error> {
    use Weekday::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday, Wednesday};
    let no_friday = on_days(&[Monday, Tuesday, Wednesday, Thursday, Saturday, Sunday]);
    let no_tuesday = on_days(&[Monday, Wednesday, Thursday, Friday, Saturday, Sunday]);
    let neither = on_days(&[Monday, Wednesday, Thursday, Saturday, Sunday]);
    let mut deed = Deed::new(DeedId(1), day(20)?, daily());
    // #567: the Friday upgrade queued this rule after the edit day.
    deed.change_rule(day(22)?, no_friday)?;

    let edited = deed
        .with_field_edit(day(21)?, &daily(), &no_tuesday)
        .ok_or(Error::RuleBeforeCreation)?;

    assert_eq!(edited.rule_on(day(20)?), Some(&daily()));
    assert_eq!(edited.rule_on(day(21)?), Some(&no_tuesday));
    assert_eq!(edited.rule_on(day(22)?), Some(&neither));
    Ok(())
}

#[test]
fn a_weekday_a_later_rule_set_for_itself_stays_as_that_rule_left_it() -> Result<(), Error> {
    use Weekday::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday, Wednesday};
    let no_tuesday = on_days(&[Monday, Wednesday, Thursday, Friday, Saturday, Sunday]);
    let neither = on_days(&[Monday, Wednesday, Thursday, Saturday, Sunday]);
    let weekly = DeedRule {
        schedule: Schedule::OnceAWeek,
        ..daily()
    };
    let mut deed = Deed::new(DeedId(1), day(20)?, daily());
    deed.change_rule(day(22)?, no_tuesday.clone())?;
    // Tuesday back on, on purpose: the edit does not return from here on.
    deed.change_rule(day(23)?, daily())?;
    deed.change_rule(day(24)?, on_days(&[Tuesday]))?;
    deed.change_rule(day(25)?, weekly.clone())?;
    deed.change_rule(day(26)?, daily())?;

    let without_both = deed
        .with_field_edit(
            day(21)?,
            &daily(),
            &on_days(&[Monday, Wednesday, Thursday, Saturday, Sunday]),
        )
        .ok_or(Error::RuleBeforeCreation)?;

    assert_eq!(without_both.rule_on(day(22)?), Some(&neither));
    // Tuesday is this rule's own from here, Friday still follows the edit.
    let no_friday = on_days(&[Monday, Tuesday, Wednesday, Thursday, Saturday, Sunday]);
    assert_eq!(without_both.rule_on(day(23)?), Some(&no_friday));
    // Removing Friday would leave Tuesday only as it is.
    assert_eq!(without_both.rule_on(day(24)?), Some(&on_days(&[Tuesday])));
    // Another kind of schedule is the rule's own, and ends the carry.
    assert_eq!(without_both.rule_on(day(25)?), Some(&weekly));
    assert_eq!(without_both.rule_on(day(26)?), Some(&daily()));

    // A later rule with no day left keeps its own schedule.
    let mut deed = Deed::new(DeedId(1), day(20)?, daily());
    deed.change_rule(day(22)?, on_days(&[Tuesday]))?;
    let edited = deed
        .with_field_edit(day(21)?, &daily(), &no_tuesday)
        .ok_or(Error::RuleBeforeCreation)?;
    assert_eq!(edited.rule_on(day(22)?), Some(&on_days(&[Tuesday])));
    Ok(())
}
