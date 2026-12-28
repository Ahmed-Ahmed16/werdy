//! The numbers on screen are built once per change of their inputs, and
//! after a change they equal numbers built fresh from the data.

use werdy_core::{Mark, MarkEntry, Period, ScoreBands, WerdyDay, build_report};
use werdy_store::MemoryStore;

use super::{AppState, Screen, Tap};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn today() -> TestResult<WerdyDay> {
    Ok(WerdyDay::new(2026, 12, 9)?)
}

/// Five prayers from two weeks ago, every finished day kept.
fn app() -> TestResult<AppState> {
    let mut start = today()?;
    for _ in 0..14 {
        start = start.previous()?;
    }
    let mut app = AppState::start(&MemoryStore::default(), start, Vec::new());
    app.toggle_set("five_prayers")?;
    app.data.setup.first_run_complete = true;
    let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
    let mut day = start;
    while day < today()? {
        for id in &ids {
            app.data
                .marks
                .insert((*id, day), MarkEntry::new(Mark::Done, day));
        }
        day = day.next()?;
    }
    app.today = today()?;
    app.viewing = today()?;
    app.data.settings.show_streak = true;
    Ok(app)
}

/// Reads every cached number the way the screens do.
fn read_all(app: &AppState) -> TestResult {
    app.report()?;
    app.recent_week()?;
    app.previous_report_score()?;
    app.summary();
    app.summary_today();
    app.viewing_score()?;
    app.streak();
    app.badges();
    app.streak_moment();
    app.badge_moment();
    Ok(())
}

fn total_builds(app: &AppState) -> usize {
    app.derived_builds().values().sum()
}

#[test]
fn reading_again_builds_nothing() -> TestResult {
    let app = app()?;
    read_all(&app)?;
    let built = total_builds(&app);
    for _ in 0..3 {
        read_all(&app)?;
    }
    assert_eq!(total_builds(&app), built);
    Ok(())
}

#[test]
fn moving_around_without_changing_data_keeps_the_report_and_streak() -> TestResult {
    let mut app = app()?;
    read_all(&app)?;
    let before = app.derived_builds();
    app.show_previous_day();
    app.show_screen(Screen::Reports);
    app.welcome_visible = true;
    app.dismiss_note_prompt();
    read_all(&app)?;
    let after = app.derived_builds();
    for name in ["report", "previous score", "streak", "badges"] {
        assert_eq!(after[name], before[name], "{name} was built again");
    }
    Ok(())
}

#[test]
fn a_tap_builds_each_number_once_more() -> TestResult {
    let mut app = app()?;
    read_all(&app)?;
    let before = app.derived_builds();
    let fajr = app.data.deeds[0].id;
    app.tap(fajr, Tap::Done);
    read_all(&app)?;
    read_all(&app)?;
    let after = app.derived_builds();
    for name in ["report", "summary", "streak", "badges", "previous score"] {
        assert_eq!(after[name], before[name] + 1, "{name}");
    }
    Ok(())
}

#[test]
fn numbers_after_a_change_match_numbers_built_fresh() -> TestResult {
    let mut app = app()?;
    read_all(&app)?;
    let old_week = app.recent_week()?;
    let yesterday = today()?.previous()?;
    let fajr = app.data.deeds[0].id;
    app.data
        .marks
        .insert((fajr, yesterday), MarkEntry::new(Mark::Missed, yesterday));
    app.invalidate_kept_days();
    let fresh = build_report(
        &app.data.records(),
        Period::Week,
        0,
        app.today,
        ScoreBands::default(),
    )?;
    assert_ne!(*old_week, fresh);
    assert_eq!(*app.recent_week()?, fresh);
    assert_eq!(*app.report()?, fresh);
    let mut rebuilt = AppState::start(&MemoryStore::default(), app.today, Vec::new());
    *rebuilt.data = super::OwnerData::clone(&app.data);
    assert_eq!(app.streak(), rebuilt.streak());
    assert_eq!(app.badges(), rebuilt.badges());
    assert_eq!(app.summary(), rebuilt.summary());
    Ok(())
}

#[test]
fn a_new_day_or_period_builds_the_report_again() -> TestResult {
    let mut app = app()?;
    let week = app.report()?;
    app.select_report_period(Period::Month);
    let month = app.report()?;
    assert_ne!(week.days, month.days);
    app.show_previous_period();
    assert_ne!(app.report()?.days, month.days);
    let built = app.derived_builds()["report"];
    app.update_today(today()?.next()?);
    app.report()?;
    assert_eq!(app.derived_builds()["report"], built + 1);
    Ok(())
}

#[test]
fn the_latest_week_report_is_shared_with_the_week_beside_the_sheet() -> TestResult {
    let app = app()?;
    assert_eq!(app.report_period, Period::Week);
    assert!(std::rc::Rc::ptr_eq(&app.report()?, &app.recent_week()?));
    assert_eq!(app.derived_builds()["report"], 1);
    Ok(())
}

#[test]
fn a_copy_that_changes_does_not_change_the_original() -> TestResult {
    let original = app()?;
    let before = original.recent_week()?;
    let mut copy = original.clone();
    let fajr = copy.data.deeds[0].id;
    let yesterday = today()?.previous()?;
    copy.data
        .marks
        .insert((fajr, yesterday), MarkEntry::new(Mark::Missed, yesterday));
    assert_ne!(copy.recent_week()?, before);
    assert!(std::rc::Rc::ptr_eq(&original.recent_week()?, &before));
    Ok(())
}
