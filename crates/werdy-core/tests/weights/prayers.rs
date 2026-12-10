use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error, HabitPrayer, HabitSource, Mark,
    MarkEntry, Marks, OwnerRecords, Period, PrayerSource, Report, Schedule, Score, ScoreBands,
    ScoreValue, SlotKey, SunnahSource, Weight, WerdyDay, build_report, habit_scores,
    prayer_column_scores, prayers_score, sunnah_score,
};

fn prayer_report() -> Result<(Report, [WerdyDay; 2]), Error> {
    let first_day = WerdyDay::new(2026, 10, 24)?;
    let second_day = WerdyDay::new(2026, 10, 25)?;
    let today = WerdyDay::new(2026, 10, 26)?;
    let fajr_rule = DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new("fajr"),
        weight: Weight::new(2)?,
        catch_up: true,
    };
    let mut fajr = Deed::new(DeedId(1), first_day, fajr_rule.clone());
    fajr.change_rule(
        second_day,
        DeedRule {
            weight: Weight::DEFAULT,
            ..fajr_rule.clone()
        },
    )?;
    let dhuhr = Deed::new(
        DeedId(2),
        second_day,
        DeedRule {
            slot: SlotKey::new("dhuhr"),
            weight: Weight::DEFAULT,
            ..fajr_rule
        },
    );
    let marks = Marks::from([((DeedId(1), first_day), MarkEntry::new(Mark::Done, today))]);
    let report = build_report(
        &OwnerRecords {
            deeds: &[fajr, dhuhr],
            marks: &marks,
            day_notes: &BTreeMap::new(),
            deed_notes: &[],
            calendar: CalendarSettings::default(),
        },
        Period::ThreeDays,
        0,
        today,
        ScoreBands::default(),
    )?;
    Ok((report, [first_day, second_day]))
}

fn fard(prayer: &str, deed_id: u64) -> PrayerSource {
    PrayerSource {
        binary_congregation: None,
        prayer: SlotKey::new(prayer),
        congregation: Vec::new(),
        on_time: Some(DeedId(deed_id)),
    }
}

#[test]
fn habit_rows_and_total_use_the_weights_on_the_scored_days() -> Result<(), Error> {
    let (report, days) = prayer_report()?;
    let habits = [HabitSource {
        key: "on_time".to_owned(),
        prayers: vec![
            HabitPrayer {
                prayer: SlotKey::new("fajr"),
                deeds: vec![DeedId(1)],
            },
            HabitPrayer {
                prayer: SlotKey::new("dhuhr"),
                deeds: vec![DeedId(2)],
            },
        ],
    }];

    let scores = habit_scores(&report, &habits, &days)?;

    assert_eq!(scores[0].1.per_prayer[0].1.percent, Some(67));
    assert_eq!(
        scores[0].1.score,
        Score {
            earned: ScoreValue::from_ratio(2, 1)?,
            due: 3,
            possible: 4,
            percent: Some(50),
        }
    );
    Ok(())
}

#[test]
fn fard_total_pools_possible_weight_across_prayers() -> Result<(), Error> {
    let (report, days) = prayer_report()?;

    let scores = prayers_score(&report, &[fard("fajr", 1), fard("dhuhr", 2)], &days)?;

    assert_eq!(scores.per_prayer[0].1.percent, Some(67));
    assert_eq!(
        scores.total,
        Score {
            earned: ScoreValue::from_ratio(2, 1)?,
            due: 3,
            possible: 4,
            percent: Some(50),
        }
    );
    Ok(())
}

#[test]
fn sunnah_pools_all_weighted_deeds_for_one_prayer() -> Result<(), Error> {
    let (report, days) = prayer_report()?;
    let sources = [SunnahSource {
        prayer: SlotKey::new("fajr"),
        deeds: vec![DeedId(1), DeedId(2)],
    }];

    let scores = sunnah_score(&report, &sources, &days)?;

    assert_eq!(scores.per_prayer[0].1.percent, Some(50));
    assert_eq!(scores.total.possible, 4);
    assert_eq!(scores.total.earned, ScoreValue::from_ratio(2, 1)?);
    assert_eq!(scores.total.due, 3);
    Ok(())
}

#[test]
fn a_prayer_column_pools_the_weights_of_its_days() -> Result<(), Error> {
    let (report, days) = prayer_report()?;

    let columns = prayer_column_scores(
        &report,
        &[fard("fajr", 1), fard("dhuhr", 2)],
        &[days.to_vec()],
    )?;

    assert_eq!(
        columns[0].scores,
        [Score {
            earned: ScoreValue::from_ratio(2, 1)?,
            due: 2,
            possible: 3,
            percent: Some(67),
        }]
    );
    assert_eq!(
        (columns[1].scores[0].possible, columns[1].scores[0].percent),
        (1, Some(0))
    );
    Ok(())
}
