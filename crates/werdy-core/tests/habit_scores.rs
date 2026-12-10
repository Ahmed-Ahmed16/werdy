use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedNote, DeedRule, Error, ExcuseCredit,
    HabitPrayer, HabitSource, Mark, MarkEntry, Marks, NoteId, OwnerRecords, Period, Report,
    Schedule, Score, ScoreBands, ScoreValue, SlotKey, Weekday, Weight, WerdyDay, build_report,
    habit_scores, pooled_score,
};

fn day(number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, number)
}

fn deed(id: u64, created: WerdyDay, schedule: Schedule, slot: &str) -> Deed {
    Deed::new(
        DeedId(id),
        created,
        DeedRule {
            schedule,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new(slot),
            weight: Weight::DEFAULT,
            catch_up: true,
        },
    )
}

fn prayer(slot: &str, ids: &[u64]) -> HabitPrayer {
    HabitPrayer {
        prayer: SlotKey::new(slot),
        deeds: ids.iter().copied().map(DeedId).collect(),
    }
}

fn report(deeds: &[Deed], marks: &Marks, notes: &[DeedNote]) -> Result<Report, Error> {
    build_report(
        &OwnerRecords {
            deeds,
            marks,
            day_notes: &BTreeMap::new(),
            deed_notes: notes,
            calendar: CalendarSettings::default(),
        },
        Period::ThreeDays,
        0,
        day(27)?,
        ScoreBands::default(),
    )
}

#[test]
fn a_habit_pools_exact_deed_values_across_prayers() -> Result<(), Error> {
    let monday = day(26)?;
    let mondays = Schedule::Weekdays([Weekday::Monday].into());
    let deeds = [
        deed(1, day(24)?, Schedule::EveryDay, "dhuhr"),
        deed(2, day(24)?, mondays.clone(), "fajr"),
        deed(3, day(24)?, mondays, "fajr"),
        deed(4, day(24)?, Schedule::EveryDay, "any_time"),
    ];
    let mut marks = Marks::from([
        ((DeedId(1), day(24)?), MarkEntry::new(Mark::Done, day(24)?)),
        (
            (DeedId(2), monday),
            MarkEntry::new(Mark::partial_without_target(), monday),
        ),
    ]);
    for date in [day(24)?, day(25)?, monday] {
        marks.insert((DeedId(4), date), MarkEntry::new(Mark::Done, date));
    }
    let notes = [DeedNote::new(
        NoteId(1),
        monday,
        "Excused",
        ExcuseCredit::Full,
        vec![DeedId(3)],
        monday,
    )?];
    let habit_report = report(&deeds[..3], &marks, &notes)?;
    let full_report = report(&deeds, &marks, &notes)?;
    let habits = [HabitSource {
        key: "congregation".to_owned(),
        prayers: vec![prayer("dhuhr", &[1]), prayer("fajr", &[2, 3])],
    }];

    let scores = habit_scores(&full_report, &habits, &full_report.days)?;
    let habit_only = habit_scores(&habit_report, &habits, &habit_report.days)?;

    assert_eq!(full_report.overall.percent, Some(69));
    assert_eq!(scores.len(), 1);
    assert_eq!(scores[0].0, "congregation");
    assert_eq!(habit_only[0].1.score, habit_report.overall);
    assert_eq!(habit_only, scores);
    assert_eq!(
        scores[0].1.score,
        Score {
            earned: ScoreValue::from_ratio(5, 2)?,
            due: 5,
            possible: 5,
            percent: Some(50),
        }
    );
    assert_eq!(
        scores[0].1.per_prayer,
        [
            (
                SlotKey::new("dhuhr"),
                Score {
                    earned: ScoreValue::from_ratio(1, 1)?,
                    due: 3,
                    possible: 3,
                    percent: Some(33),
                },
            ),
            (
                SlotKey::new("fajr"),
                Score {
                    earned: ScoreValue::from_ratio(3, 2)?,
                    due: 2,
                    possible: 2,
                    percent: Some(75),
                },
            ),
        ]
    );
    let prayer_scores: Vec<_> = scores[0]
        .1
        .per_prayer
        .iter()
        .map(|(_, score)| *score)
        .collect();
    assert_eq!(pooled_score(&prayer_scores)?, scores[0].1.score);
    Ok(())
}

#[test]
fn the_selected_span_counts_only_due_days_before_archive_and_after_creation() -> Result<(), Error> {
    let saturday = day(24)?;
    let sunday = day(25)?;
    let monday = day(26)?;
    let mut archived = deed(1, saturday, Schedule::EveryDay, "fajr");
    archived.archive(monday)?;
    let added = deed(2, monday, Schedule::EveryDay, "fajr");
    let marks = Marks::from([
        ((DeedId(1), saturday), MarkEntry::new(Mark::Done, saturday)),
        ((DeedId(2), monday), MarkEntry::new(Mark::Done, monday)),
    ]);
    let report = report(&[archived, added], &marks, &[])?;
    let habits = [HabitSource {
        key: "on_time".to_owned(),
        prayers: vec![prayer("fajr", &[1, 2])],
    }];

    let scores = habit_scores(&report, &habits, &[sunday, monday])?;

    assert_eq!(
        scores[0].1.score,
        Score {
            earned: ScoreValue::from_ratio(1, 1)?,
            due: 2,
            possible: 2,
            percent: Some(50),
        }
    );
    Ok(())
}

#[test]
fn only_habits_and_prayers_with_due_deeds_keep_their_input_order() -> Result<(), Error> {
    let deeds = [
        deed(1, day(24)?, Schedule::EveryDay, "fajr"),
        deed(2, day(24)?, Schedule::EveryDay, "dhuhr"),
        deed(
            3,
            day(24)?,
            Schedule::Weekdays([Weekday::Friday].into()),
            "asr",
        ),
    ];
    let report = report(&deeds, &Marks::new(), &[])?;
    let habits = [
        HabitSource {
            key: "sunnah".to_owned(),
            prayers: vec![prayer("asr", &[3]), prayer("fajr", &[1, 99])],
        },
        HabitSource {
            key: "absent".to_owned(),
            prayers: vec![prayer("asr", &[3]), prayer("fajr", &[99])],
        },
        HabitSource {
            key: "empty".to_owned(),
            prayers: Vec::new(),
        },
        HabitSource {
            key: "on_time".to_owned(),
            prayers: vec![prayer("dhuhr", &[2])],
        },
    ];

    let scores = habit_scores(&report, &habits, &report.days)?;

    assert_eq!(
        scores
            .iter()
            .map(|(key, _)| key.as_str())
            .collect::<Vec<_>>(),
        ["sunnah", "on_time"]
    );
    assert_eq!(
        scores[0].1.per_prayer,
        [(
            SlotKey::new("fajr"),
            Score {
                earned: ScoreValue::ZERO,
                due: 3,
                possible: 3,
                percent: Some(0),
            },
        )]
    );
    assert!(habit_scores(&report, &habits, &[])?.is_empty());
    assert!(habit_scores(&report, &[], &report.days)?.is_empty());
    Ok(())
}
