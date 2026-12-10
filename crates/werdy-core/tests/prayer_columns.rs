//! Columns of the prayer grid for each report period (#244 follow up): a
//! column per day up to a month, then a column per week, then per month.

use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error, GridStep, Mark, MarkEntry,
    OwnerRecords, Period, PrayerSource, Schedule, ScoreBands, SlotKey, Weight, WerdyDay,
    build_report, grid_layout, prayer_column_scores,
};

fn today() -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 12, 1)
}

fn labels(days: &[WerdyDay]) -> Vec<Option<u8>> {
    grid_layout(days)
        .columns
        .iter()
        .map(|column| column.label)
        .collect()
}

#[test]
fn short_periods_and_a_month_get_a_column_per_day() -> Result<(), Error> {
    for period in [Period::ThreeDays, Period::Week, Period::Month] {
        let days = period.days(today()?, 0);
        let layout = grid_layout(&days);
        assert_eq!(layout.step, GridStep::Day);
        assert_eq!(layout.columns.len(), days.len());
        let firsts: Vec<_> = layout
            .columns
            .iter()
            .map(|column| &column.days[..])
            .collect();
        let expected: Vec<_> = days.iter().map(std::slice::from_ref).collect();
        assert_eq!(firsts, expected);
    }
    Ok(())
}

#[test]
fn a_week_labels_every_day() -> Result<(), Error> {
    let days = Period::Week.days(today()?, 0);
    assert_eq!(
        labels(&days),
        [24, 25, 26, 27, 28, 29, 30].map(Some).to_vec()
    );
    Ok(())
}

#[test]
fn a_month_labels_every_fifth_day_counted_back_from_the_newest() -> Result<(), Error> {
    let days = Period::Month.days(today()?, 0);
    let shown: Vec<u8> = labels(&days).into_iter().flatten().collect();
    assert_eq!(shown, [5, 10, 15, 20, 25, 30]);
    assert_eq!(labels(&days).last(), Some(&Some(30)));
    Ok(())
}

#[test]
fn six_months_get_a_column_per_week_ending_on_the_newest_day() -> Result<(), Error> {
    let days = Period::SixMonths.days(today()?, 0);
    let layout = grid_layout(&days);
    assert_eq!(layout.step, GridStep::Week);
    assert_eq!(layout.columns.len(), 26);
    assert!(layout.columns.iter().all(|column| column.days.len() == 7));
    let flat: Vec<WerdyDay> = layout
        .columns
        .iter()
        .flat_map(|column| column.days.iter().copied())
        .collect();
    assert_eq!(flat, days);
    Ok(())
}

#[test]
fn an_uneven_week_split_leaves_the_short_week_oldest() -> Result<(), Error> {
    let days = Period::SixMonths.days(today()?, 0);
    let layout = grid_layout(&days[3..]);
    assert_eq!(layout.columns.len(), 26);
    assert_eq!(layout.columns[0].days.len(), 4);
    assert_eq!(layout.columns[25].days.last(), days.last());
    Ok(())
}

#[test]
fn week_columns_name_the_month_where_a_new_one_starts() -> Result<(), Error> {
    let days = Period::SixMonths.days(today()?, 0);
    let layout = grid_layout(&days);
    let mut previous = None;
    for column in &layout.columns {
        let month = column.days[0].year_month().1;
        let expected = (previous != Some(month)).then_some(month);
        assert_eq!(column.label, expected);
        previous = Some(month);
    }
    let shown: Vec<u8> = labels(&days).into_iter().flatten().collect();
    assert_eq!(shown, [6, 7, 8, 9, 10, 11]);
    Ok(())
}

#[test]
fn a_year_gets_a_column_per_calendar_month() -> Result<(), Error> {
    let days = Period::Year.days(today()?, 0);
    let layout = grid_layout(&days);
    assert_eq!(layout.step, GridStep::Month);
    assert_eq!(
        labels(&days),
        [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11].map(Some).to_vec()
    );
    assert_eq!(layout.columns[0].days.len(), 31);
    assert_eq!(layout.columns[11].days.len(), 30);
    Ok(())
}

#[test]
fn no_days_give_no_columns() {
    assert!(grid_layout(&[]).columns.is_empty());
}

#[test]
fn column_scores_share_out_each_column_on_its_own() -> Result<(), Error> {
    let created = WerdyDay::new(2026, 9, 1)?;
    let deeds = vec![Deed::new(
        DeedId(1),
        created,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new("fajr"),
            weight: Weight::DEFAULT,
            catch_up: true,
        },
    )];
    let days = Period::Month.days(today()?, 0);
    let mut marks = BTreeMap::new();
    for day in &days[..10] {
        marks.insert((DeedId(1), *day), MarkEntry::new(Mark::Done, *day));
    }
    let report = build_report(
        &OwnerRecords {
            deeds: &deeds,
            marks: &marks,
            day_notes: &BTreeMap::new(),
            deed_notes: &[],
            calendar: CalendarSettings::default(),
        },
        Period::Month,
        0,
        today()?,
        ScoreBands::default(),
    )?;
    let source = PrayerSource {
        prayer: SlotKey::new("fajr"),
        on_time: Some(DeedId(1)),
        congregation: Vec::new(),
        binary_congregation: None,
    };
    let unknown = PrayerSource {
        prayer: SlotKey::new("isha"),
        on_time: Some(DeedId(9)),
        congregation: Vec::new(),
        binary_congregation: None,
    };
    let columns = vec![days[..7].to_vec(), days[7..14].to_vec()];
    let rows = prayer_column_scores(&report, &[source, unknown], &columns)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].prayer, SlotKey::new("fajr"));
    let percents: Vec<_> = rows[0].scores.iter().map(|score| score.percent).collect();
    assert_eq!(percents, [Some(100), Some(43)]);
    assert_eq!(rows[0].scores[1].due, 7);
    Ok(())
}
