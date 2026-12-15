//! Import of past history into the sign up window (#499).

use werdy_core::{BadReason, CalendarSettings, DeedId, Mark, WerdyDay};
use werdy_store::MemoryStore;

use super::{AppState, Screen, Tap};
use crate::starter::slot_order;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn sign_up() -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 12, 15)
}

fn signed_up() -> Result<AppState, Box<dyn std::error::Error>> {
    let mut state = AppState::start(&MemoryStore::default(), sign_up()?, slot_order());
    state.toggle_set("five_prayers")?;
    state.finish_first_run(Screen::Sheet);
    Ok(state)
}

fn due(state: &AppState, id: DeedId, day: WerdyDay) -> bool {
    let calendar: &CalendarSettings = &state.data.settings.calendar;
    state
        .data
        .deeds
        .iter()
        .any(|deed| deed.id == id && deed.is_due_on(day, calendar, &state.data.marks))
}

/// The first two deeds, with their English names.
fn two_deeds(state: &AppState) -> Result<[(DeedId, String); 2], Box<dyn std::error::Error>> {
    let deeds = state.import_deeds();
    let pick = |index: usize| -> Result<(DeedId, String), Box<dyn std::error::Error>> {
        let deed = deeds.get(index).ok_or("too few deeds")?;
        Ok((deed.id, deed.names.last().ok_or("no name")?.clone()))
    };
    Ok([pick(0)?, pick(1)?])
}

#[test]
fn an_import_fills_window_days_and_blanks_sit_out() -> TestResult {
    let mut state = signed_up()?;
    let [(first, first_name), (second, _)] = two_deeds(&state)?;
    let day = WerdyDay::new(2026, 12, 1)?;
    let other = WerdyDay::new(2026, 12, 2)?;
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {first_name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(state.apply_import(&preview), 1);

    let entry = state.data.marks.get(&(first, day)).ok_or("no mark")?;
    assert_eq!(entry.mark, Mark::Done);
    assert!(
        entry.is_late_for(day),
        "an imported mark shows as added later"
    );
    assert!(due(&state, first, day));
    // A deed the import left blank does not count as missed there.
    assert!(!due(&state, second, day));
    // A day outside the import is unchanged.
    assert!(!due(&state, first, other));

    // A later mark of its own counts the blank deed again.
    state.select_day(day);
    state.tap(second, Tap::Done);
    assert!(due(&state, second, day));
    Ok(())
}

#[test]
fn reading_changes_nothing_and_reports_what_it_leaves_out() -> TestResult {
    let state = signed_up()?;
    let [(_, name), _] = two_deeds(&state)?;
    let text =
        format!("WERDY IMPORT 1\n2026-12-01 | Tahajjud | done\n2026-12-01 | {name} | soon\nEND");
    let before = state.data.marks.clone();
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert!(preview.fills.is_empty());
    assert_eq!(preview.unknown_names.len(), 1);
    assert_eq!(preview.bad[0].reason, BadReason::UnknownValue);
    assert_eq!(state.data.marks, before);
    Ok(())
}

#[test]
fn import_closes_ninety_days_after_sign_up_and_without_a_window() -> TestResult {
    let mut state = signed_up()?;
    assert_eq!(
        state.import_window(),
        Some((werdy_core::first_markable_day(sign_up()?), sign_up()?))
    );
    let mut later = sign_up()?;
    for _ in 0..89 {
        later = later.next()?;
    }
    state.today = later;
    assert!(state.import_window().is_some());
    state.today = later.next()?;
    assert!(state.import_window().is_none());

    state.data.sign_up_window = None;
    state.today = sign_up()?;
    assert!(state.import_window().is_none());
    Ok(())
}
