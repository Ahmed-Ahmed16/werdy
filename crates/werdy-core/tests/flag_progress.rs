use std::collections::BTreeMap;
use werdy_core::{
    DAY_MILLIS, DayBoundary, DayBoundaryPlan, DayNote, Deed, DeedId, DeedRule, Error, ExcuseCredit,
    FlagSettings, FlagState, OwnerRecords, Schedule, WerdyDay, flag_progress,
    flag_progress_through,
};

#[test]
fn missed_app_opens_keep_finishing_days_and_a_late_note_breaks_the_run() -> Result<(), Error> {
    let first_day = WerdyDay::new(2026, 4, 23)?;
    let next_day = first_day.next()?;
    let start = first_day.days_since_unix_epoch() * DAY_MILLIS + 7_200_000;
    let end = start + 23 * 3_600_000;
    let plan = DayBoundaryPlan {
        first_day,
        boundaries: vec![DayBoundary {
            day: first_day,
            start_ms: start,
            end_ms: end,
        }],
    };
    let deeds = [Deed::new(
        DeedId(1),
        first_day,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: werdy_core::CategoryKey::new("other"),
            slot: werdy_core::SlotKey::new("any_time"),
            weight: werdy_core::Weight::DEFAULT,
            catch_up: true,
        },
    )];
    let settings = FlagSettings::new(50, 2)?;
    let marks = BTreeMap::new();
    let mut notes = BTreeMap::new();
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &notes,
        deed_notes: &[],
        calendar: Default::default(),
    };

    let unknown = flag_progress(&records, None, settings, end + DAY_MILLIS)?;
    assert_eq!(unknown.state, FlagState::Unknown);
    let in_progress = flag_progress(&records, Some(&plan), settings, end - 1)?;
    assert_eq!(in_progress.latest_finished_day, None);
    let one_day = flag_progress(&records, Some(&plan), settings, end + DAY_MILLIS - 1)?;
    assert_eq!(one_day.under_logged_days, 1);
    assert_eq!(one_day.state, FlagState::NotFlagged);
    let two_days = flag_progress(&records, Some(&plan), settings, end + DAY_MILLIS)?;
    assert_eq!(two_days.latest_finished_day, Some(next_day));
    assert_eq!(two_days.under_logged_days, 2);
    assert_eq!(two_days.run_start, Some(first_day));
    assert_eq!(two_days.state, FlagState::Flagged);

    // A new upload replaces the schedule but keeps both earlier finished days.
    let rolling = DayBoundaryPlan {
        first_day,
        boundaries: vec![DayBoundary {
            day: next_day.next()?,
            start_ms: end + DAY_MILLIS,
            end_ms: end + 2 * DAY_MILLIS,
        }],
    };
    assert_eq!(
        flag_progress(&records, Some(&rolling), settings, end + DAY_MILLIS)?,
        two_days
    );

    notes.insert(
        next_day,
        DayNote::new("Away", ExcuseCredit::None, next_day)?,
    );
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &notes,
        deed_notes: &[],
        calendar: Default::default(),
    };
    let cleared = flag_progress(&records, Some(&rolling), settings, end + DAY_MILLIS)?;
    assert_eq!(cleared.state, FlagState::NotFlagged);
    assert_eq!(cleared.under_logged_days, 0);
    Ok(())
}

#[test]
fn a_very_long_offline_run_is_reported_as_a_lower_bound() -> Result<(), Error> {
    let first_day = WerdyDay::from_unix_days(i64::from(i32::MIN))?;
    let start = first_day.days_since_unix_epoch() * DAY_MILLIS;
    let plan = DayBoundaryPlan {
        first_day,
        boundaries: vec![DayBoundary {
            day: first_day,
            start_ms: start,
            end_ms: start + DAY_MILLIS,
        }],
    };
    let deeds = [Deed::new(
        DeedId(1),
        first_day,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: werdy_core::CategoryKey::new("other"),
            slot: werdy_core::SlotKey::new("any_time"),
            weight: werdy_core::Weight::DEFAULT,
            catch_up: true,
        },
    )];
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &BTreeMap::new(),
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: Default::default(),
    };
    let progress = flag_progress(&records, Some(&plan), FlagSettings::new(50, 2)?, 0)?;
    assert_eq!(
        progress.latest_finished_day,
        Some(WerdyDay::from_unix_days(-1)?)
    );
    assert_eq!(progress.state, FlagState::Flagged);
    assert_eq!(progress.under_logged_days, 366);
    assert!(progress.run_may_continue);
    Ok(())
}

#[test]
fn enabling_fajr_before_dawn_leaves_the_previous_label_unfinished() -> Result<(), Error> {
    let midnight_label = WerdyDay::from_unix_days(2)?;
    let earlier = midnight_label.previous()?;
    let first_day = earlier.previous()?;
    let now = 2 * DAY_MILLIS + 2 * 3_600_000;
    let civil_plan = DayBoundaryPlan {
        first_day,
        boundaries: vec![DayBoundary {
            day: midnight_label,
            start_ms: 2 * DAY_MILLIS,
            end_ms: 3 * DAY_MILLIS,
        }],
    };
    let fajr_plan = DayBoundaryPlan {
        first_day,
        boundaries: vec![DayBoundary {
            day: earlier,
            start_ms: DAY_MILLIS + 4 * 3_600_000,
            end_ms: 2 * DAY_MILLIS + 4 * 3_600_000,
        }],
    };
    assert_eq!(civil_plan.latest_finished(now)?, Some(earlier));
    assert_eq!(fajr_plan.latest_finished(now)?, Some(first_day));
    Ok(())
}

#[test]
fn a_missed_day_is_judged_as_if_it_had_just_finished() -> Result<(), Error> {
    let first_day = WerdyDay::from_unix_days(10)?;
    let window_day = WerdyDay::from_unix_days(14)?;
    let plan = DayBoundaryPlan {
        first_day,
        boundaries: vec![DayBoundary {
            day: window_day,
            start_ms: 14 * DAY_MILLIS + 3_600_000,
            end_ms: 15 * DAY_MILLIS + 3_600_000,
        }],
    };
    let deeds = [Deed::new(
        DeedId(1),
        first_day,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: werdy_core::CategoryKey::new("other"),
            slot: werdy_core::SlotKey::new("any_time"),
            weight: werdy_core::Weight::DEFAULT,
            catch_up: true,
        },
    )];
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &BTreeMap::new(),
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: Default::default(),
    };
    let settings = FlagSettings::new(50, 2)?;
    let day_12 = WerdyDay::from_unix_days(12)?;
    let missed = flag_progress_through(&records, Some(&plan), settings, Some(day_12))?;
    assert_eq!(missed.latest_finished_day, Some(day_12));
    assert_eq!(missed.run_start, Some(first_day));
    assert_eq!(missed.under_logged_days, 3);
    assert_eq!(missed.state, FlagState::Flagged);
    let now = 20 * DAY_MILLIS;
    assert_eq!(
        flag_progress_through(&records, Some(&plan), settings, plan.latest_finished(now)?)?,
        flag_progress(&records, Some(&plan), settings, now)?
    );
    assert_eq!(
        flag_progress_through(&records, None, settings, Some(day_12))?.state,
        FlagState::Unknown
    );

    // Before the uploaded window, each earlier day is taken as 24 hours long.
    let window_start = 14 * DAY_MILLIS + 3_600_000;
    assert_eq!(
        plan.finished_by(window_start, &[])?,
        Some(WerdyDay::from_unix_days(13)?)
    );
    assert_eq!(plan.finished_by(window_start - 1, &[])?, Some(day_12));
    assert_eq!(
        plan.finished_by(window_start - DAY_MILLIS, &[])?,
        Some(day_12)
    );
    assert_eq!(
        plan.finished_by(window_start - DAY_MILLIS - 1, &[])?,
        Some(WerdyDay::from_unix_days(11)?)
    );
    assert_eq!(
        plan.finished_by(window_start - 3 * DAY_MILLIS, &[])?,
        Some(first_day)
    );
    assert_eq!(
        plan.finished_by(window_start - 3 * DAY_MILLIS - 1, &[])?,
        None
    );
    assert_eq!(plan.finished_by(now, &[])?, plan.latest_finished(now)?);
    assert_eq!(plan.finished_by(i64::MIN, &[])?, None);
    Ok(())
}

#[test]
fn kept_boundaries_place_a_change_before_a_short_day() -> Result<(), Error> {
    const HOUR: i64 = 3_600_000;
    let day = WerdyDay::from_unix_days;
    let row = |label: i64, start_ms: i64, end_ms: i64| -> Result<DayBoundary, Error> {
        Ok(DayBoundary {
            day: day(label)?,
            start_ms,
            end_ms,
        })
    };
    // An earlier window held days 3 to 5, and day 5 lasted 23 hours. The new
    // window starts on day 6.
    let kept = [
        row(3, 3 * DAY_MILLIS, 4 * DAY_MILLIS)?,
        row(4, 4 * DAY_MILLIS, 5 * DAY_MILLIS)?,
        row(5, 5 * DAY_MILLIS, 6 * DAY_MILLIS - HOUR)?,
    ];
    let plan = DayBoundaryPlan {
        first_day: day(1)?,
        boundaries: vec![row(6, 6 * DAY_MILLIS - HOUR, 7 * DAY_MILLIS - HOUR)?],
    };
    let late_on_day_four = 5 * DAY_MILLIS - HOUR / 2;
    // Without the kept days, day 4 is taken to end an hour early.
    assert_eq!(plan.finished_by(late_on_day_four, &[])?, Some(day(4)?));
    assert_eq!(plan.finished_by(late_on_day_four, &kept)?, Some(day(3)?));
    assert_eq!(plan.finished_by(5 * DAY_MILLIS, &kept)?, Some(day(4)?));
    assert_eq!(
        plan.finished_by(6 * DAY_MILLIS - HOUR - 1, &kept)?,
        Some(day(4)?)
    );
    // Days the kept window did not cover still use 24 hour steps.
    assert_eq!(
        plan.finished_by(3 * DAY_MILLIS - HOUR, &kept)?,
        Some(day(2)?)
    );
    assert_eq!(plan.finished_by(i64::MIN, &kept)?, None);
    Ok(())
}
