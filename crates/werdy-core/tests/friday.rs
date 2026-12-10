//! Friday coverage for issue #356 and decision 0059.

use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, Consistency, DayDot, DayStatus, Deed, DeedId, DeedRule, Error,
    Mark, MarkEntry, Marks, OwnerRecords, Period, PrayerSource, PrayerTally, Report, Schedule,
    Score, ScoreBands, ScoreValue, SlotKey, SunnahSource, Target, TodaySummary, Weekday, WerdyDay,
    build_report, consistency, daily_sheet, finished_day_summary, kept_days, prayer_grid,
    prayers_score, score, sunnah_score,
};

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, number)
}

fn deed(
    id: DeedId,
    slot: &str,
    weekdays: &[Weekday],
    target: Option<Target>,
) -> Result<Deed, Error> {
    Ok(Deed::new(
        id,
        day(24)?,
        DeedRule {
            weight: werdy_core::Weight::DEFAULT,
            catch_up: true,
            schedule: Schedule::Weekdays(weekdays.iter().copied().collect()),
            target,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new(slot),
        },
    ))
}

const DHUHR_DAYS: [Weekday; 6] = [
    Weekday::Saturday,
    Weekday::Sunday,
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
];

fn report(deeds: &[Deed], marks: &Marks) -> Result<Report, Error> {
    let records = OwnerRecords {
        deeds,
        marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };
    build_report(&records, Period::Week, 0, day(31)?, ScoreBands::default())
}

#[test]
fn friday_group_replaces_hidden_dhuhr_in_sheet_counts_and_scores() -> Result<(), Error> {
    let dhuhr = DeedId(1);
    let friday_group_deed = DeedId(2);
    let deeds = [
        deed(dhuhr, "dhuhr", &DHUHR_DAYS, None)?,
        deed(friday_group_deed, "jumuah", &[Weekday::Friday], None)?,
    ];
    let friday = day(30)?;
    let today = day(31)?;
    let weekdays = (24..=29).map(day).collect::<Result<Vec<_>, _>>()?;
    let mut marks: Marks = weekdays
        .iter()
        .map(|&on| ((dhuhr, on), MarkEntry::new(Mark::Done, on)))
        .collect();
    marks.insert(
        (friday_group_deed, friday),
        MarkEntry::new(Mark::Done, friday),
    );
    let calendar = CalendarSettings::default();
    for on in weekdays {
        assert_eq!(deeds[0].status_on(on, &calendar, &marks), DayStatus::Due);
        assert_eq!(deeds[1].status_on(on, &calendar, &marks), DayStatus::NotDue);
    }
    assert_eq!(
        deeds[0].status_on(friday, &calendar, &marks),
        DayStatus::NotDue
    );
    assert_eq!(
        deeds[1].status_on(friday, &calendar, &marks),
        DayStatus::Due
    );

    let sheet = daily_sheet(&deeds, &marks, friday, &[], calendar.clone());
    assert_eq!(sheet.slots.len(), 1);
    assert_eq!(sheet.slots[0].slot, SlotKey::new("jumuah"));
    assert_eq!(sheet.slots[0].rows.len(), 1);
    assert_eq!(sheet.slots[0].rows[0].deed_id, friday_group_deed);
    assert_eq!(
        finished_day_summary(&deeds, &marks, friday, &calendar),
        TodaySummary {
            done: 1,
            partial: 0,
            open: 0,
            missed: 0
        },
    );

    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar,
    };
    assert_eq!(
        score(&records, &[friday], today)?,
        Score {
            earned: ScoreValue::from_ratio(1, 1)?,
            possible: 1,
            due: 1,
            percent: Some(100),
        }
    );
    assert_eq!(
        consistency(&records, dhuhr, today, 7),
        Consistency { done: 6, of: 6 }
    );
    assert_eq!(kept_days(&records, today), 7);

    let report = report(&deeds, &marks)?;
    assert_eq!(
        report.overall,
        Score {
            earned: ScoreValue::from_ratio(7, 1)?,
            possible: 7,
            due: 7,
            percent: Some(100),
        }
    );
    assert!(report.missed.is_empty());
    Ok(())
}

#[test]
fn dhuhr_and_jumuah_red_crosses_have_distinct_meanings_in_one_report() -> Result<(), Error> {
    let dhuhr = DeedId(1);
    let jumuah = DeedId(2);
    let deeds = [
        deed(dhuhr, "dhuhr", &DHUHR_DAYS, None)?,
        deed(jumuah, "dhuhr", &[Weekday::Friday], None)?,
    ];
    let thursday = day(29)?;
    let friday = day(30)?;
    let mut marks = Marks::new();
    for number in 24..=30 {
        let on = day(number)?;
        marks.insert((dhuhr, on), MarkEntry::new(Mark::Done, on));
    }
    marks.insert((dhuhr, thursday), MarkEntry::new(Mark::Missed, thursday));
    marks.insert((jumuah, friday), MarkEntry::new(Mark::Missed, friday));
    let report = report(&deeds, &marks)?;
    let source = [PrayerSource {
        prayer: SlotKey::new("dhuhr"),
        congregation: vec![dhuhr, jumuah],
        binary_congregation: Some(jumuah),
        on_time: None,
    }];
    let grid = prayer_grid(&report, &source, &report.days)?;
    let row = &grid[0];
    let entries: Vec<_> = row
        .days
        .iter()
        .map(|cell| (cell.deed_id, cell.dot, cell.congregation))
        .collect();
    assert_eq!(&entries[..5], &[(Some(dhuhr), DayDot::Done, true); 5]);
    assert_eq!(entries[5], (Some(dhuhr), DayDot::Missed, true));
    assert_eq!(entries[6], (Some(jumuah), DayDot::Missed, false));
    assert_eq!(
        row.tally(),
        PrayerTally {
            done: 5,
            alone: 1,
            missed: 1,
            due: 7,
            ..PrayerTally::default()
        }
    );
    let prayers = prayers_score(&report, &source, &report.days)?;
    assert_eq!((prayers.total.due, prayers.total.percent), (7, Some(71)));
    Ok(())
}

#[test]
fn congregation_without_a_binary_deed_counts_first_later_and_alone() -> Result<(), Error> {
    let dhuhr = DeedId(1);
    let deeds = [deed(dhuhr, "dhuhr", &DHUHR_DAYS, None)?];
    let days = [day(24)?, day(25)?, day(26)?];
    let marks = days
        .into_iter()
        .zip([Mark::Done, Mark::partial_without_target(), Mark::Missed])
        .map(|(on, mark)| ((dhuhr, on), MarkEntry::new(mark, on)))
        .collect();
    let report = report(&deeds, &marks)?;
    let source = [PrayerSource {
        prayer: SlotKey::new("dhuhr"),
        congregation: vec![dhuhr],
        binary_congregation: None,
        on_time: None,
    }];
    let grid = prayer_grid(&report, &source, &days)?;
    let row = &grid[0];
    let entries: Vec<_> = row
        .days
        .iter()
        .map(|cell| (cell.dot, cell.congregation))
        .collect();
    assert_eq!(
        entries,
        [
            (DayDot::Done, true),
            (DayDot::Partial, true),
            (DayDot::Missed, true)
        ]
    );
    assert_eq!(
        row.tally(),
        PrayerTally {
            done: 1,
            partial: 1,
            alone: 1,
            due: 3,
            ..PrayerTally::default()
        }
    );
    Ok(())
}

#[test]
fn dhuhr_sunnah_score_counts_two_rakaat_after_jumuah_as_half_on_friday() -> Result<(), Error> {
    let dhuhr_sunnah = DeedId(1);
    let jumuah_sunnah = DeedId(2);
    let target = Target::new(4, "rakaat")?;
    let deeds = [
        deed(dhuhr_sunnah, "dhuhr", &DHUHR_DAYS, Some(target.clone()))?,
        deed(jumuah_sunnah, "dhuhr", &[Weekday::Friday], Some(target))?,
    ];
    let thursday = day(29)?;
    let friday = day(30)?;
    let marks = Marks::from([
        (
            (dhuhr_sunnah, thursday),
            MarkEntry::new(Mark::Count(4), thursday),
        ),
        (
            (dhuhr_sunnah, friday),
            MarkEntry::new(Mark::Count(4), friday),
        ),
        (
            (jumuah_sunnah, thursday),
            MarkEntry::new(Mark::Count(4), thursday),
        ),
        (
            (jumuah_sunnah, friday),
            MarkEntry::new(Mark::Count(2), friday),
        ),
    ]);
    let report = report(&deeds, &marks)?;
    let source = [SunnahSource {
        prayer: SlotKey::new("dhuhr"),
        deeds: vec![dhuhr_sunnah, jumuah_sunnah],
    }];
    let weekday_score = sunnah_score(&report, &source, &[thursday])?.total;
    assert_eq!((weekday_score.due, weekday_score.percent), (1, Some(100)));
    let friday_score = sunnah_score(&report, &source, &[friday])?.total;
    assert_eq!((friday_score.due, friday_score.percent), (1, Some(50)));
    Ok(())
}
