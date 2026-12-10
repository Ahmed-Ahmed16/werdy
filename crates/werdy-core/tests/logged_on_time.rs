use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    CalendarSettings, CategoryKey, DayNote, Deed, DeedId, DeedRule, Error, ExcuseCredit,
    LoggedOnTime, Mark, MarkEntry, Marks, OwnerRecords, Schedule, SlotKey, Weight, WerdyDay,
    logged_on_time,
};

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 11, number)
}

fn deed(id: u64, start: WerdyDay, schedule: Schedule) -> Deed {
    Deed::new(
        DeedId(id),
        start,
        DeedRule {
            schedule,
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
            weight: Weight::DEFAULT,
            catch_up: true,
        },
    )
}

#[test]
fn counts_entry_day_offsets_for_present_marks() -> Result<(), Error> {
    let deeds = [
        deed(1, day(1)?, Schedule::EveryDay),
        deed(2, day(1)?, Schedule::EveryDay),
    ];
    let marks = Marks::from([
        ((DeedId(1), day(1)?), MarkEntry::new(Mark::Missed, day(1)?)),
        ((DeedId(2), day(1)?), MarkEntry::new(Mark::Done, day(2)?)),
        ((DeedId(1), day(2)?), MarkEntry::new(Mark::Done, day(4)?)),
        ((DeedId(2), day(2)?), MarkEntry::new(Mark::Done, day(5)?)),
        ((DeedId(1), day(3)?), MarkEntry::new(Mark::Done, day(2)?)),
    ]);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };

    let result = logged_on_time(&records, &[day(1)?, day(2)?, day(3)?]);

    assert_eq!(
        result,
        LoggedOnTime {
            same_day: 1,
            next_day: 1,
            two_or_more: 2,
            unknown: 1,
        }
    );
    assert_eq!(result.known(), 4);
    assert_eq!(result.total(), 5);
    assert_eq!(result.same_day_percent(), Some(25));
    Ok(())
}

#[test]
fn only_marks_for_due_deeds_in_the_period_count() -> Result<(), Error> {
    let first = day(1)?;
    let second = day(2)?;
    let deeds = [
        deed(1, first, Schedule::EveryDay),
        deed(
            2,
            first,
            Schedule::Weekdays(BTreeSet::from([first.weekday()])),
        ),
        deed(3, first, Schedule::EveryDay),
    ];
    let marks = Marks::from([
        ((DeedId(1), first), MarkEntry::new(Mark::Done, first)),
        ((DeedId(1), second), MarkEntry::new(Mark::Done, second)),
        ((DeedId(2), second), MarkEntry::new(Mark::Done, second)),
        ((DeedId(4), second), MarkEntry::new(Mark::Done, second)),
    ]);
    let day_notes = BTreeMap::from([(second, DayNote::new("Ill", ExcuseCredit::Half, second)?)]);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &day_notes,
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };

    assert_eq!(
        logged_on_time(&records, &[second]),
        LoggedOnTime {
            same_day: 1,
            ..LoggedOnTime::default()
        }
    );
    assert_eq!(logged_on_time(&records, &[]), LoggedOnTime::default());
    assert_eq!(
        logged_on_time(
            &OwnerRecords {
                marks: &Marks::new(),
                ..records
            },
            &[second]
        ),
        LoggedOnTime::default()
    );
    Ok(())
}

#[test]
fn known_entry_share_rounds_down_and_skips_unknown_entries() {
    for (same_day, next_day, unknown, expected) in [
        (0, 0, 0, None),
        (0, 0, 1, None),
        (0, 1, 0, Some(0)),
        (2, 1, 1, Some(66)),
        (199, 1, 0, Some(99)),
        (1, 0, 1, Some(100)),
    ] {
        let result = LoggedOnTime {
            same_day,
            next_day,
            two_or_more: 0,
            unknown,
        };
        assert_eq!(result.same_day_percent(), expected);
    }
}

#[test]
fn large_counts_saturate_totals_but_keep_exact_share() {
    let result = LoggedOnTime {
        same_day: usize::MAX,
        next_day: 1,
        two_or_more: 0,
        unknown: 1,
    };
    assert_eq!(result.known(), usize::MAX);
    assert_eq!(result.total(), usize::MAX);
    assert_eq!(result.same_day_percent(), Some(99));
    assert_eq!(
        LoggedOnTime {
            next_day: usize::MAX,
            ..result
        }
        .same_day_percent(),
        Some(50)
    );
}
