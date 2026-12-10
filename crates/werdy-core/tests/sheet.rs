use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error, HijriOffset, HijriRange, Mark,
    MarkEntry, Schedule, SlotKey, Target, Weekday, Weight, WerdyDay, daily_sheet, today_summary,
};

type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

fn day() -> Result<WerdyDay, Error> {
    // 2026-10-27 is a Tuesday.
    WerdyDay::new(2026, 10, 27)
}

fn slot_order() -> Vec<SlotKey> {
    [
        "fajr", "morning", "dhuhr", "asr", "maghrib", "isha", "night", "any_time",
    ]
    .into_iter()
    .map(SlotKey::new)
    .collect()
}

fn rule(slot: &str, schedule: Schedule, target: Option<Target>) -> DeedRule {
    DeedRule {
        schedule,
        target,
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new(slot),
        weight: Weight::DEFAULT,
        catch_up: true,
    }
}

fn deed(id: u64, slot: &str, created_on: WerdyDay) -> Deed {
    Deed::new(DeedId(id), created_on, rule(slot, Schedule::EveryDay, None))
}

fn slot_keys(deeds: &[Deed], marks: &Marks, on: WerdyDay) -> Vec<String> {
    daily_sheet(deeds, marks, on, &slot_order(), CalendarSettings::default())
        .slots
        .into_iter()
        .map(|slot| slot.slot.0)
        .collect()
}

#[test]
fn slots_follow_the_given_order_and_empty_slots_are_hidden() -> Result<(), Error> {
    let today = day()?;
    let deeds = vec![
        deed(1, "isha", today),
        deed(2, "fajr", today),
        deed(3, "asr", today),
    ];

    assert_eq!(
        slot_keys(&deeds, &Marks::new(), today),
        ["fajr", "asr", "isha"]
    );
    Ok(())
}

#[test]
fn rows_keep_deed_order_and_carry_their_mark() -> Result<(), Error> {
    let today = day()?;
    let deeds = vec![deed(1, "fajr", today), deed(2, "fajr", today)];
    let marks = Marks::from([((DeedId(2), today), MarkEntry::new(Mark::Missed, today))]);

    let sheet = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::default(),
    );

    let rows: Vec<_> = sheet.slots[0]
        .rows
        .iter()
        .map(|row| (row.deed_id, row.mark))
        .collect();
    assert_eq!(rows, [(DeedId(1), None), (DeedId(2), Some(Mark::Missed))]);
    Ok(())
}

#[test]
fn sheet_rows_flag_marks_more_than_two_days_late() -> Result<(), Error> {
    let marked_day = day()?;
    let next_day = marked_day.next()?;
    let two_days_later = next_day.next()?;
    let three_days_later = two_days_later.next()?;
    let deeds = vec![
        deed(1, "fajr", marked_day),
        deed(2, "fajr", marked_day),
        deed(3, "fajr", marked_day),
    ];
    let marks = Marks::from([
        (
            (DeedId(1), marked_day),
            MarkEntry::new(Mark::Done, marked_day),
        ),
        (
            (DeedId(2), marked_day),
            MarkEntry::new(Mark::Done, two_days_later),
        ),
        (
            (DeedId(3), marked_day),
            MarkEntry::new(Mark::Done, three_days_later),
        ),
    ]);

    let sheet = daily_sheet(
        &deeds,
        &marks,
        marked_day,
        &slot_order(),
        CalendarSettings::default(),
    );
    assert!(sheet.slots[0].complete);
    assert_eq!(
        sheet.slots[0]
            .rows
            .iter()
            .map(|row| row.added_later)
            .collect::<Vec<_>>(),
        [false, false, true]
    );
    Ok(())
}

#[test]
fn deeds_not_due_that_day_are_left_out() -> Result<(), Error> {
    let today = day()?;
    let fridays = Schedule::Weekdays(BTreeSet::from([Weekday::Friday]));
    let deeds = vec![
        Deed::new(DeedId(1), today, rule("dhuhr", fridays, None)),
        deed(2, "night", today.next()?),
    ];

    assert!(slot_keys(&deeds, &Marks::new(), today).is_empty());
    Ok(())
}

#[test]
fn slots_track_entry_and_completion_separately() -> Result<(), Error> {
    let today = day()?;
    let deeds = vec![
        deed(1, "fajr", today),
        deed(2, "fajr", today),
        deed(3, "asr", today),
        deed(4, "asr", today),
        deed(5, "asr", today),
        deed(6, "isha", today),
        deed(7, "isha", today),
    ];
    let marks = Marks::from([
        ((DeedId(1), today), MarkEntry::new(Mark::Done, today)),
        ((DeedId(2), today), MarkEntry::new(Mark::Done, today)),
        (
            (DeedId(3), today),
            MarkEntry::new(Mark::partial_without_target(), today),
        ),
        ((DeedId(4), today), MarkEntry::new(Mark::Missed, today)),
        ((DeedId(5), today), MarkEntry::new(Mark::Done, today)),
        ((DeedId(6), today), MarkEntry::new(Mark::Done, today)),
    ]);

    let sheet = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::default(),
    );
    let states: Vec<_> = sheet
        .slots
        .iter()
        .map(|slot| (slot.slot.0.as_str(), slot.all_entered, slot.complete))
        .collect();
    assert_eq!(
        states,
        [
            ("fajr", true, true),
            ("asr", true, false),
            ("isha", false, false)
        ]
    );
    Ok(())
}

#[test]
fn a_count_at_its_target_completes_the_slot() -> Result<(), Error> {
    let today = day()?;
    let pages = Target::new(5, "page")?;
    let deeds = vec![Deed::new(
        DeedId(1),
        today,
        rule("morning", Schedule::EveryDay, Some(pages.clone())),
    )];
    let marks = Marks::from([((DeedId(1), today), MarkEntry::new(Mark::Count(5), today))]);

    let sheet = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::default(),
    );

    assert!(sheet.slots[0].complete);
    assert_eq!(sheet.slots[0].rows[0].target, Some(pages));
    Ok(())
}

#[test]
fn slots_missing_from_the_order_come_last_in_key_order() -> Result<(), Error> {
    let today = day()?;
    let deeds = vec![
        deed(1, "zuhr_typo", today),
        deed(2, "duha", today),
        deed(3, "isha", today),
    ];

    assert_eq!(
        slot_keys(&deeds, &Marks::new(), today),
        ["isha", "duha", "zuhr_typo"]
    );
    Ok(())
}

#[test]
fn the_slot_is_read_from_the_rule_in_force_that_day() -> Result<(), Error> {
    let today = day()?;
    let tomorrow = today.next()?;
    let mut moved = deed(1, "fajr", today);
    moved.change_rule(tomorrow, rule("night", Schedule::EveryDay, None))?;
    let deeds = vec![moved];

    assert_eq!(slot_keys(&deeds, &Marks::new(), today), ["fajr"]);
    assert_eq!(slot_keys(&deeds, &Marks::new(), tomorrow), ["night"]);
    Ok(())
}

#[test]
fn hijri_schedule_uses_the_owner_offset() -> Result<(), Error> {
    let today = day()?;
    let created = WerdyDay::new(2026, 10, 1)?;
    let deeds = [Deed::new(
        DeedId(1),
        created,
        rule(
            "morning",
            Schedule::Hijri(HijriRange::new(Some(5), 16, 16)?),
            None,
        ),
    )];
    let marks = Marks::new();
    let zero = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::default(),
    );
    let plus_one = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::new(HijriOffset::PLUS_ONE),
    );
    assert!(zero.slots.is_empty());
    assert_eq!(plus_one.slots[0].rows[0].deed_id, DeedId(1));
    Ok(())
}

#[test]
fn unmarked_only_keeps_rows_without_a_mark_and_drops_emptied_slots() -> Result<(), Error> {
    let today = day()?;
    let deeds = vec![
        deed(1, "fajr", today),
        deed(2, "fajr", today),
        deed(3, "dhuhr", today),
        deed(4, "isha", today),
        deed(5, "isha", today),
    ];
    let marks = Marks::from([
        ((DeedId(1), today), MarkEntry::new(Mark::Done, today)),
        ((DeedId(3), today), MarkEntry::new(Mark::Missed, today)),
        (
            (DeedId(5), today),
            MarkEntry::new(Mark::partial_without_target(), today),
        ),
    ]);

    let sheet = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::default(),
    )
    .unmarked_only();

    let rows: Vec<_> = sheet
        .slots
        .iter()
        .map(|slot| {
            let ids: Vec<_> = slot.rows.iter().map(|row| row.deed_id).collect();
            (slot.slot.0.as_str(), ids, slot.all_entered)
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("fajr", vec![DeedId(2)], false),
            ("isha", vec![DeedId(4)], false)
        ]
    );
    assert_eq!(
        today_summary(&deeds, &marks, today, &CalendarSettings::default()).open,
        2
    );
    Ok(())
}

#[test]
fn unmarked_only_is_empty_when_every_due_deed_has_a_mark() -> Result<(), Error> {
    let today = day()?;
    let deeds = vec![deed(1, "fajr", today)];
    let marks = Marks::from([((DeedId(1), today), MarkEntry::new(Mark::Missed, today))]);

    let sheet = daily_sheet(
        &deeds,
        &marks,
        today,
        &slot_order(),
        CalendarSettings::default(),
    )
    .unmarked_only();

    assert!(sheet.slots.is_empty());
    Ok(())
}
