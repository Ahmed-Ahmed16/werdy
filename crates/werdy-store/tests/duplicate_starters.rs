use std::collections::BTreeSet;

use werdy_core::Target;
use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Mark, MarkEntry, Schedule, SlotKey,
    Weekday, WerdyDay,
};
use werdy_store::{ClockTime, DeedKey, DeedName, OwnerData};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn day(date: u8) -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 10, date)
}

fn rule() -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new("fajr"),
    }
}

/// Adds a starter deed made by `install`, created on `created`.
fn add(records: &mut OwnerData, id: u64, created: WerdyDay, install: &str, key: &str) {
    records.deeds.push(Deed::new(DeedId(id), created, rule()));
    records
        .setup
        .starter_keys
        .insert(DeedId(id), key.to_owned());
    records.sync.deed_keys.insert(
        DeedId(id),
        DeedKey {
            install: install.to_owned(),
            sequence: id,
        },
    );
    records.last_deed_id = records.last_deed_id.max(id);
}

fn mark(records: &mut OwnerData, id: u64, on: WerdyDay, mark: Mark, now: u64) {
    records.set_mark(DeedId(id), on, Some(MarkEntry::new(mark, on)), now);
}

#[test]
fn held_copy_blocks_its_whole_starter_group_until_readable() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(25)?, "phone", "fajr_on_time");
    add(&mut records, 3, day(30)?, "tablet", "fajr_on_time");
    add(&mut records, 4, day(20)?, "web", "dhuhr_on_time");
    add(&mut records, 5, day(30)?, "phone", "dhuhr_on_time");
    let unsent = BTreeSet::new();
    let held = BTreeSet::from([DeedId(2)]);

    assert!(records.merge_duplicate_starters(&unsent, &held));
    assert_eq!(records.deleted_deeds, BTreeSet::from([DeedId(5)]));
    assert!(!records.merge_duplicate_starters(&unsent, &held));

    assert!(records.merge_duplicate_starters(&unsent, &BTreeSet::new()));
    assert_eq!(
        records.deleted_deeds,
        BTreeSet::from([DeedId(2), DeedId(3), DeedId(5)])
    );
    Ok(())
}

#[test]
fn oldest_copy_is_kept_and_takes_the_other_copys_marks() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(30)?, "phone", "fajr_on_time");
    add(&mut records, 2, day(20)?, "web", "fajr_on_time");
    mark(&mut records, 1, day(30)?, Mark::Done, 500);
    mark(&mut records, 2, day(25)?, Mark::Missed, 400);

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    let ids: Vec<DeedId> = records.deeds.iter().map(|deed| deed.id).collect();
    assert_eq!(ids, [DeedId(2)]);
    assert_eq!(records.marks[&(DeedId(2), day(30)?)].mark, Mark::Done);
    assert_eq!(records.marks[&(DeedId(2), day(25)?)].mark, Mark::Missed);
    assert_eq!(records.marks.len(), 2);
    assert!(records.deleted_deeds.contains(&DeedId(1)));
    assert!(!records.setup.starter_keys.contains_key(&DeedId(1)));
    Ok(())
}

#[test]
fn friday_upgrade_on_creation_day_survives_duplicate_merge() -> TestResult {
    let mut records = OwnerData::default();
    let thursday = day(29)?;
    let friday = day(30)?;
    add(&mut records, 1, day(20)?, "web", "dhuhr_congregation");
    add(&mut records, 2, thursday, "phone", "dhuhr_congregation");
    add(&mut records, 3, thursday, "phone", "jumuah_prayer");
    let retained_rule = DeedRule {
        target: Some(Target::new(2, "rakah")?),
        slot: SlotKey::new("dhuhr"),
        ..rule()
    };
    records.deeds[0].change_rule(day(20)?, retained_rule.clone())?;
    let later_target = Some(Target::new(3, "rakah")?);
    let saturday = day(31)?;
    let later_rule = DeedRule {
        target: later_target,
        ..retained_rule.clone()
    };
    records.deeds[0].change_rule(saturday, later_rule.clone())?;
    let next_week = WerdyDay::new(2026, 11, 6)?;
    let friday_only = DeedRule {
        schedule: Schedule::Weekdays([Weekday::Friday].into()),
        ..later_rule.clone()
    };
    records.deeds[0].change_rule(next_week, friday_only.clone())?;
    records.deeds[1].change_rule(thursday, dhuhr_without_friday())?;
    records.deeds[2].change_rule(
        thursday,
        DeedRule {
            schedule: Schedule::Weekdays([Weekday::Friday].into()),
            slot: SlotKey::new("dhuhr"),
            ..rule()
        },
    )?;
    records.setup.friday_upgrade_handled.insert(DeedId(2));

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    let ids: Vec<_> = records.deeds.iter().map(|deed| deed.id).collect();
    assert_eq!(ids, [DeedId(1), DeedId(3)]);
    assert_eq!(records.deeds[0].rule_on(day(23)?), Some(&retained_rule));
    assert_eq!(
        records.deeds[0].rule_on(thursday),
        Some(&DeedRule {
            schedule: dhuhr_without_friday().schedule,
            ..retained_rule
        })
    );
    let due: Vec<_> = records
        .deeds
        .iter()
        .filter(|deed| deed.is_due_on(friday, &CalendarSettings::default(), &records.marks))
        .map(|deed| deed.id)
        .collect();
    assert_eq!(due, [DeedId(3)]);
    assert_eq!(
        records.deeds[0].rule_on(saturday),
        Some(&DeedRule {
            schedule: dhuhr_without_friday().schedule,
            ..later_rule
        })
    );
    assert_eq!(records.deeds[0].rule_on(next_week), Some(&friday_only));
    assert_eq!(records.setup.friday_upgrade_handled, [DeedId(1)].into());
    Ok(())
}

#[test]
fn later_friday_upgrade_preserves_retained_starter_customizations() -> TestResult {
    let mut records = OwnerData::default();
    let kept_start = day(20)?;
    let monday = day(26)?;
    let wednesday = day(28)?;
    let thursday = day(29)?;
    let friday = day(30)?;
    add(&mut records, 1, kept_start, "web", "dhuhr_congregation");
    add(&mut records, 2, monday, "phone", "dhuhr_congregation");
    let retained_rule = DeedRule {
        target: Some(Target::new(5, "rakah")?),
        category: CategoryKey::new("custom_prayer"),
        slot: SlotKey::new("custom_dhuhr"),
        ..rule()
    };
    let upgraded_copy_rule = dhuhr_without_friday();
    let copy_rule = DeedRule {
        schedule: Schedule::EveryDay,
        ..upgraded_copy_rule.clone()
    };
    records.deeds[0].change_rule(kept_start, retained_rule.clone())?;
    records.deeds[1].change_rule(monday, copy_rule)?;
    records.deeds[1].change_rule(thursday, upgraded_copy_rule.clone())?;
    records.setup.friday_upgrade_handled.insert(DeedId(2));

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    assert_eq!(records.deeds.len(), 1);
    let kept = &records.deeds[0];
    assert_eq!(kept.id, DeedId(1));
    assert_eq!(kept.rule_on(wednesday), Some(&retained_rule));
    let upgraded_retained_rule = DeedRule {
        schedule: upgraded_copy_rule.schedule,
        ..retained_rule
    };
    assert_eq!(kept.rule_on(thursday), Some(&upgraded_retained_rule));
    assert_eq!(kept.rule_on(friday), Some(&upgraded_retained_rule));
    assert!(!kept.is_due_on(friday, &CalendarSettings::default(), &records.marks));
    Ok(())
}

fn dhuhr_without_friday() -> DeedRule {
    DeedRule {
        schedule: Schedule::Weekdays(
            [
                Weekday::Monday,
                Weekday::Tuesday,
                Weekday::Wednesday,
                Weekday::Thursday,
                Weekday::Saturday,
                Weekday::Sunday,
            ]
            .into(),
        ),
        slot: SlotKey::new("dhuhr"),
        ..rule()
    }
}

#[test]
fn friday_upgrade_marker_follows_the_retained_starter_through_merges() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "dhuhr_on_time");
    add(&mut records, 2, day(25)?, "phone", "dhuhr_on_time");
    records.deeds[0].change_rule(day(20)?, dhuhr_without_friday())?;
    records.deeds[1].change_rule(day(25)?, dhuhr_without_friday())?;
    let unmarked = records.clone();
    records.setup.friday_upgrade_handled.insert(DeedId(2));
    let stale = records.clone();

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    assert_eq!(records.setup.friday_upgrade_handled, [DeedId(1)].into());

    let mut folded_elsewhere = unmarked;
    assert!(folded_elsewhere.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    let merged = werdy_store::merge_records(&folded_elsewhere, &stale)?;
    assert_eq!(merged.setup.friday_upgrade_handled, [DeedId(1)].into());
    Ok(())
}

#[test]
fn merged_upgrade_marker_cannot_override_retained_friday_rule() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "dhuhr_on_time");
    add(&mut records, 2, day(29)?, "phone", "dhuhr_on_time");
    let friday = day(30)?;
    let retained_rule = DeedRule {
        schedule: Schedule::Weekdays([Weekday::Friday].into()),
        slot: SlotKey::new("dhuhr"),
        ..rule()
    };
    records.deeds[0].change_rule(friday, retained_rule.clone())?;
    records.deeds[1].change_rule(day(29)?, dhuhr_without_friday())?;
    records.setup.friday_upgrade_handled.insert(DeedId(2));
    let stale = records.clone();

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    assert_eq!(records.deeds[0].rule_on(friday), Some(&retained_rule));
    assert!(records.setup.friday_upgrade_handled.is_empty());
    let merged = werdy_store::merge_records(&records, &stale)?;
    assert!(merged.setup.friday_upgrade_handled.is_empty());
    Ok(())
}

#[test]
fn merging_starters_keeps_note_credit_on_the_retained_deed() -> TestResult {
    use werdy_core::{DeedNote, ExcuseCredit, NoteId, score};

    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(25)?, "phone", "fajr_on_time");
    let date = day(25)?;
    mark(&mut records, 2, date, Mark::partial_without_target(), 500);
    let id = NoteId(1);
    let note = DeedNote::new(id, date, "Ill", ExcuseCredit::Full, vec![DeedId(2)], date)?;
    records.set_deed_note(id, Some(note), 501)?;

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    assert_eq!(records.deed_notes[0].deeds(), &[DeedId(1)]);
    assert_eq!(
        score(&records.records(), &[date], day(26)?)?.percent,
        Some(100)
    );
    Ok(())
}

#[test]
fn on_a_day_both_copies_marked_the_later_change_wins() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    let today = day(30)?;
    mark(&mut records, 1, today, Mark::Missed, 100);
    mark(&mut records, 2, today, Mark::Done, 200);
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    assert_eq!(records.marks[&(DeedId(1), today)].mark, Mark::Done);

    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    mark(&mut records, 2, today, Mark::Done, 100);
    // The kept copy was cleared after the other copy was marked.
    mark(&mut records, 1, today, Mark::Missed, 50);
    records.set_mark(DeedId(1), today, None, 300);
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    assert!(!records.marks.contains_key(&(DeedId(1), today)));
    Ok(())
}

#[test]
fn every_device_keeps_the_same_copy_whatever_its_local_ids() -> TestResult {
    let mut here = OwnerData::default();
    add(&mut here, 1, day(20)?, "b_install", "fajr_on_time");
    add(&mut here, 2, day(20)?, "a_install", "fajr_on_time");
    let mut there = OwnerData::default();
    add(&mut there, 7, day(20)?, "a_install", "fajr_on_time");
    add(&mut there, 9, day(20)?, "b_install", "fajr_on_time");
    // Same lasting keys, different local ids.
    there.sync.deed_keys.insert(
        DeedId(7),
        DeedKey {
            install: "a_install".into(),
            sequence: 2,
        },
    );
    there.sync.deed_keys.insert(
        DeedId(9),
        DeedKey {
            install: "b_install".into(),
            sequence: 1,
        },
    );

    here.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    there.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());

    assert_eq!(
        here.sync.deed_keys[&here.deeds[0].id],
        there.sync.deed_keys[&there.deeds[0].id]
    );
    Ok(())
}

#[test]
fn an_older_archived_copy_is_kept_with_its_history_and_comes_back_live() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    mark(&mut records, 1, day(21)?, Mark::Done, 100);
    records.deeds[0].archive(day(25)?)?;
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());

    let kept = &records.deeds[0];
    assert_eq!(records.deeds.len(), 1);
    assert_eq!(kept.id, DeedId(1));
    // The day marked before the live copy existed still has a due rule.
    assert!(kept.rule_on(day(21)?).is_some());
    assert!(!kept.is_archived_on(day(21)?));
    assert!(kept.is_archived_on(day(27)?));
    assert!(!kept.is_archived_on(day(30)?));
    Ok(())
}

#[test]
fn an_unsent_mark_on_the_copy_beats_a_synced_one_on_the_kept_deed() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    let today = day(30)?;
    // A synced mark carries the server time; an unsent one carries zero.
    mark(&mut records, 1, today, Mark::Missed, 1_800_000_000_000);
    records
        .marks
        .insert((DeedId(2), today), MarkEntry::new(Mark::Done, today));
    records.mark_revisions.insert((DeedId(2), today), 0);
    let unsent = BTreeSet::from([(DeedId(2), today)]);
    records.merge_duplicate_starters(&unsent, &BTreeSet::new());
    assert_eq!(records.marks[&(DeedId(1), today)].mark, Mark::Done);
    Ok(())
}

#[test]
fn a_reminder_on_the_removed_copy_moves_to_the_kept_one() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    let time = ClockTime::new(5, 30)?;
    records.settings.reminders.deeds.insert(DeedId(2), time);
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    assert_eq!(
        records.settings.reminders.deeds.get(&DeedId(1)),
        Some(&time)
    );
    assert!(!records.settings.reminders.deeds.contains_key(&DeedId(2)));
    Ok(())
}

#[test]
fn a_later_clear_on_the_removed_copy_clears_the_kept_deed() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    let today = day(30)?;
    mark(&mut records, 1, today, Mark::Done, 100);
    mark(&mut records, 2, today, Mark::Missed, 150);
    records.set_mark(DeedId(2), today, None, 300);
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    assert!(!records.marks.contains_key(&(DeedId(1), today)));
    assert!(records.cleared_marks.contains_key(&(DeedId(1), today)));
    Ok(())
}

#[test]
fn a_rule_edit_on_the_removed_copy_moves_to_the_kept_deed() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(25)?, "phone", "fajr_on_time");
    let edited = DeedRule {
        target: Some(Target::new(2, "rakah")?),
        ..rule()
    };
    records.deeds[1].change_rule(day(28)?, edited.clone())?;
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    let kept = &records.deeds[0];
    assert_eq!(kept.id, DeedId(1));
    assert_eq!(kept.rule_on(day(27)?), Some(&rule()));
    assert_eq!(kept.rule_on(day(28)?), Some(&edited));
    Ok(())
}

#[test]
fn a_typed_name_on_the_removed_copy_is_kept() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(30)?, "phone", "fajr_on_time");
    records
        .names
        .insert(DeedId(1), DeedName::Key("starter-fajr-on-time".into()));
    records
        .names
        .insert(DeedId(2), DeedName::Text("Fajr at the mosque".into()));
    records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    assert_eq!(
        records.names.get(&DeedId(1)),
        Some(&DeedName::Text("Fajr at the mosque".into()))
    );
    assert!(!records.names.contains_key(&DeedId(2)));
    Ok(())
}

#[test]
fn distinct_starters_and_own_deeds_are_left_alone() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(20)?, "web", "fajr_sunnah");
    records.deeds.push(Deed::new(DeedId(3), day(20)?, rule()));
    records.deeds.push(Deed::new(DeedId(4), day(20)?, rule()));
    let before = records.clone();
    assert!(!records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    assert_eq!(records, before);
    Ok(())
}

#[test]
fn an_unlocked_support_starter_keeps_its_history_separate_from_the_personal_starter() -> TestResult
{
    let mut records = OwnerData::default();
    let first = day(20)?;
    let overlap = day(21)?;
    add(&mut records, 1, first, "cohort_mentor", "fajr_on_time");
    add(&mut records, 2, overlap, "phone", "fajr_on_time");
    records.deeds[0].archive(overlap)?;
    mark(&mut records, 1, first, Mark::Done, 400);
    mark(&mut records, 2, overlap, Mark::Done, 500);

    assert!(!records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    assert_eq!(records.marks[&(DeedId(1), first)].mark, Mark::Done);
    assert_eq!(records.marks[&(DeedId(2), overlap)].mark, Mark::Done);
    for date in [first, overlap] {
        let score = werdy_core::score(&records.records(), &[date], day(22)?)?;
        assert_eq!(score.due, 1);
        assert_eq!(score.percent, Some(100));
    }
    Ok(())
}

#[test]
fn a_rule_edit_on_the_copy_before_the_kept_deeds_latest_rule_is_left_out() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(25)?, "phone", "fajr_on_time");
    let kept_edit = DeedRule {
        target: Some(Target::new(3, "rakah")?),
        ..rule()
    };
    let copy_edit = DeedRule {
        target: Some(Target::new(2, "rakah")?),
        ..rule()
    };
    records.deeds[0].change_rule(day(29)?, kept_edit.clone())?;
    records.deeds[1].change_rule(day(28)?, copy_edit)?;
    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    let kept = &records.deeds[0];
    assert_eq!(kept.id, DeedId(1));
    assert_eq!(kept.rule_on(day(28)?), Some(&rule()));
    assert_eq!(kept.rule_on(day(29)?), Some(&kept_edit));
    Ok(())
}

#[test]
fn a_window_gap_on_the_kept_copy_never_hides_the_other_copys_marks() -> TestResult {
    let mut records = OwnerData::default();
    // The account's copy, made on the 2nd, has a mark on the 11th.
    add(&mut records, 1, day(2)?, "web", "quran_reading");
    mark(&mut records, 1, day(11)?, Mark::Done, 400);
    // A new device's copy joined its sign up window: it starts on the 1st,
    // but the days from sign up (the 10th) to the day it was added (the
    // 13th) stay out.
    let joined = Deed::new(DeedId(2), day(13)?, rule())
        .joined_to_window(day(1)?, day(10)?)
        .ok_or("did not join")?;
    records.deeds.push(joined);
    records
        .setup
        .starter_keys
        .insert(DeedId(2), "quran_reading".to_owned());
    records.sync.deed_keys.insert(
        DeedId(2),
        DeedKey {
            install: "phone".to_owned(),
            sequence: 2,
        },
    );

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    let kept = records
        .deeds
        .iter()
        .find(|deed| deed.id == DeedId(2))
        .ok_or("no kept deed")?;
    assert!(records.deeds.iter().all(|deed| deed.id != DeedId(1)));
    // The account copy counted the 10th to the 12th, so the kept copy does too.
    assert!(!kept.is_archived_on(day(11)?));
    assert!(!kept.is_archived_on(day(10)?));
    assert_eq!(records.marks[&(DeedId(2), day(11)?)].mark, Mark::Done);
    // Days before the account copy existed keep the window's own rule.
    assert_eq!(kept.created_on(), day(1)?);
    Ok(())
}

#[test]
fn same_day_edits_of_different_fields_on_both_copies_are_both_kept() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(25)?, "phone", "fajr_on_time");
    let target = Some(Target::new(2, "rakah")?);
    let slot = SlotKey::new("dhuhr");
    records.deeds[0].change_rule(
        day(28)?,
        DeedRule {
            target: target.clone(),
            ..rule()
        },
    )?;
    records.deeds[1].change_rule(
        day(28)?,
        DeedRule {
            slot: slot.clone(),
            ..rule()
        },
    )?;

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    assert_eq!(
        records.deeds[0].rule_on(day(28)?),
        Some(&DeedRule {
            target,
            slot,
            ..rule()
        })
    );
    Ok(())
}

#[test]
fn an_older_edit_of_another_field_on_the_copy_reaches_the_kept_deeds_later_rule() -> TestResult {
    let mut records = OwnerData::default();
    add(&mut records, 1, day(20)?, "web", "fajr_on_time");
    add(&mut records, 2, day(25)?, "phone", "fajr_on_time");
    let target = Some(Target::new(3, "rakah")?);
    let slot = SlotKey::new("dhuhr");
    records.deeds[0].change_rule(
        day(29)?,
        DeedRule {
            target: target.clone(),
            ..rule()
        },
    )?;
    let moved = DeedRule {
        slot: slot.clone(),
        ..rule()
    };
    records.deeds[1].change_rule(day(28)?, moved.clone())?;

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    let kept = &records.deeds[0];
    assert_eq!(kept.rule_on(day(27)?), Some(&rule()));
    assert_eq!(kept.rule_on(day(28)?), Some(&moved));
    assert_eq!(kept.rule_on(day(29)?), Some(&DeedRule { target, ..moved }));
    Ok(())
}

#[test]
fn a_target_edit_on_the_copys_upgrade_day_survives_the_friday_merge() -> TestResult {
    let mut records = OwnerData::default();
    let thursday = day(29)?;
    add(&mut records, 1, day(20)?, "web", "dhuhr_on_time");
    add(&mut records, 2, day(25)?, "phone", "dhuhr_on_time");
    let upgraded = DeedRule {
        schedule: dhuhr_without_friday().schedule,
        target: Some(Target::new(2, "rakah")?),
        ..rule()
    };
    records.deeds[1].change_rule(thursday, upgraded.clone())?;
    records.setup.friday_upgrade_handled.insert(DeedId(2));

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    assert_eq!(records.deeds[0].rule_on(thursday), Some(&upgraded));
    assert_eq!(records.setup.friday_upgrade_handled, [DeedId(1)].into());
    Ok(())
}

#[test]
fn a_slot_edit_on_the_copys_upgrade_day_survives_the_friday_merge() -> TestResult {
    let mut records = OwnerData::default();
    let thursday = day(29)?;
    add(&mut records, 1, day(20)?, "web", "dhuhr_on_time");
    add(&mut records, 2, day(25)?, "phone", "dhuhr_on_time");
    let upgraded = DeedRule {
        schedule: dhuhr_without_friday().schedule,
        slot: SlotKey::new("asr"),
        ..rule()
    };
    records.deeds[1].change_rule(thursday, upgraded.clone())?;
    records.setup.friday_upgrade_handled.insert(DeedId(2));

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    assert_eq!(records.deeds[0].rule_on(day(28)?), Some(&rule()));
    assert_eq!(records.deeds[0].rule_on(thursday), Some(&upgraded));
    Ok(())
}

#[test]
fn the_upgrades_own_move_to_jumuah_is_not_taken_as_the_owners_slot_edit() -> TestResult {
    let mut records = OwnerData::default();
    let thursday = day(29)?;
    add(&mut records, 1, day(20)?, "web", "dhuhr_on_time");
    add(&mut records, 2, day(25)?, "phone", "dhuhr_on_time");
    let upgraded = DeedRule {
        schedule: dhuhr_without_friday().schedule,
        slot: SlotKey::new("jumuah"),
        ..rule()
    };
    records.deeds[1].change_rule(thursday, upgraded)?;
    records.setup.friday_upgrade_handled.insert(DeedId(2));

    assert!(records.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));

    let kept = records.deeds[0].rule_on(thursday).ok_or("kept rule")?;
    assert_eq!(kept.slot, SlotKey::new("fajr"));
    Ok(())
}
