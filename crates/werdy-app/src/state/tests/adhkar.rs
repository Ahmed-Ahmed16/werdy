//! Marking a deed from a finished list of adhkar (issue #528).

use std::collections::BTreeSet;

use werdy_core::{Amount, Deed, DeedId, Mark, Schedule, Target, Weekday};
use werdy_data::adhkar::List;
use werdy_store::MemoryStore;

use super::{AppState, Tap, TestResult, started, today};

fn list(key: &str) -> Result<&'static List, Box<dyn std::error::Error>> {
    let data = crate::adhkar::data().ok_or("no adhkar data")?;
    Ok(data
        .lists
        .iter()
        .find(|list| list.key == key)
        .ok_or("no such list")?)
}

/// Adds the starter deed with this key, as `change` leaves its rule.
fn add(
    state: &mut AppState,
    key: &str,
    change: impl FnOnce(&mut werdy_core::DeedRule),
) -> Result<DeedId, Box<dyn std::error::Error>> {
    let catalog = crate::editor_data::catalog()?;
    let starter = catalog.deed(key).ok_or("no such starter deed")?;
    let mut rule = crate::starter::rule(starter).ok_or("invalid starter rule")?;
    change(&mut rule);
    let id = state.data.next_deed_id();
    state.data.last_deed_id = id.0;
    state.data.deeds.push(Deed::new(id, today()?, rule));
    state.data.setup.starter_keys.insert(id, key.to_owned());
    Ok(id)
}

fn offered(state: &AppState) -> Result<Vec<DeedId>, Box<dyn std::error::Error>> {
    let offer = state.adhkar_offer(list("morning")?);
    Ok(offer.iter().map(|row| row.deed).collect())
}

#[test]
fn every_open_row_of_the_list_is_marked_done_and_only_on_the_call() -> TestResult {
    for before in [None, Some(Tap::Partial), Some(Tap::Missed)] {
        let mut state = started(&MemoryStore::default())?;
        let morning = add(&mut state, "morning_adhkar", |_| {})?;
        let short = add(&mut state, "lv_morning_adhkar", |_| {})?;
        let evening = add(&mut state, "evening_adhkar", |_| {})?;
        if let Some(tap) = before {
            state.tap(morning, tap);
            state.tap(short, tap);
        }
        let marked = state.data.marks.clone();
        let open = state.summary().open;

        assert_eq!(offered(&state)?, [morning, short], "{before:?}");
        assert_eq!(state.data.marks, marked, "asking marks nothing");
        state.mark_adhkar_done(list("morning")?, today()?);

        assert_eq!(state.mark(morning), Some(Mark::Done), "{before:?}");
        assert_eq!(state.mark(short), Some(Mark::Done), "{before:?}");
        assert_eq!(state.mark(evening), None, "{before:?}");
        assert!(
            state
                .adhkar_offer(list("morning")?)
                .iter()
                .all(|row| row.is_done())
        );
        let fewer = if before.is_none() { 2 } else { 0 };
        assert_eq!(state.summary().open, open - fewer, "{before:?}");

        let done = state.data.marks.clone();
        state.mark_adhkar_done(list("morning")?, today()?);
        assert_eq!(state.data.marks, done, "a second tap changes nothing");
    }
    Ok(())
}

#[test]
fn a_counted_deed_is_done_at_its_target_and_a_higher_count_stays() -> TestResult {
    let target = Target::new(10, "times")?;
    for (before, after) in [(None, 10), (Some(0), 10), (Some(3), 10), (Some(12), 12)] {
        let mut state = started(&MemoryStore::default())?;
        let id = add(&mut state, "morning_adhkar", |rule| {
            rule.target = Some(target.clone());
        })?;
        if let Some(count) = before {
            state.set_count(id, Amount::whole(count));
        }

        state.mark_adhkar_done(list("morning")?, today()?);

        assert_eq!(
            state.mark(id),
            Some(Mark::Count(Amount::whole(after))),
            "from {before:?}"
        );
    }
    Ok(())
}

#[test]
fn a_deed_that_is_archived_or_not_due_is_not_offered_or_marked() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    // 27 October 2026 is a Tuesday.
    add(&mut state, "morning_adhkar", |rule| {
        rule.schedule = Schedule::Weekdays(BTreeSet::from([Weekday::Friday]));
    })?;
    let archived = add(&mut state, "lv_morning_adhkar", |_| {})?;
    for deed in &mut state.data.deeds {
        if deed.id == archived {
            deed.archive(today()?)?;
        }
    }

    assert_eq!(offered(&state)?, []);
    state.mark_adhkar_done(list("morning")?, today()?);

    assert!(state.data.marks.is_empty());
    Ok(())
}

#[test]
fn a_deed_a_mentor_locked_can_be_marked() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let id = add(&mut state, "morning_adhkar", |_| {})?;
    state.data.sync.cohort_locked_deeds.insert(id);

    state.mark_adhkar_done(list("morning")?, today()?);

    assert_eq!(state.mark(id), Some(Mark::Done));
    Ok(())
}

#[test]
fn a_list_read_yesterday_marks_nothing() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    add(&mut state, "morning_adhkar", |_| {})?;

    state.mark_adhkar_done(list("morning")?, today()?.previous()?);

    assert!(state.data.marks.is_empty());
    Ok(())
}

#[test]
fn the_mark_goes_on_today_while_a_past_day_is_on_screen() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let id = add(&mut state, "morning_adhkar", |_| {})?;
    state.show_previous_day();

    state.mark_adhkar_done(list("morning")?, today()?);

    assert!(state.is_today());
    assert_eq!(state.mark(id), Some(Mark::Done));
    assert_eq!(state.data.marks.len(), 1);
    Ok(())
}
