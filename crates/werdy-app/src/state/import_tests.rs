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

#[test]
fn import_also_fills_empty_days_since_sign_up_but_not_today() -> TestResult {
    let mut state = signed_up()?;
    let [(first, first_name), (second, _)] = two_deeds(&state)?;
    let after = sign_up()?.next()?.next()?;
    state.today = after.next()?.next()?;
    let (start, end) = state.import_window().ok_or("no window")?;
    assert_eq!(start, werdy_core::first_markable_day(sign_up()?));
    assert_eq!(end, state.today, "today itself stays outside");

    let text = format!(
        "WERDY IMPORT 1\n2026-12-17 | {first_name} | done\n2026-12-19 | {first_name} | done\nEND"
    );
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(preview.fills.len(), 1, "the day after sign up fills");
    assert_eq!(
        preview.bad[0].reason,
        BadReason::OutsideWindow,
        "today does not"
    );
    assert_eq!(state.apply_import(&preview), 1);
    assert_eq!(
        state
            .data
            .marks
            .get(&(first, after))
            .map(|entry| entry.mark),
        Some(Mark::Done)
    );
    // A day since sign up is an ordinary day: the blank deed stays due.
    assert!(due(&state, second, after));
    Ok(())
}

#[test]
fn the_prompt_names_the_deeds_the_days_and_the_source() -> TestResult {
    use super::ImportSource;
    use crate::i18n::Language;

    let mut state = signed_up()?;
    let [(_, english), _] = two_deeds(&state)?;
    state.today = sign_up()?.next()?.next()?;
    let prompt = state
        .import_prompt(Language::English, ImportSource::ScannedPdf)
        .ok_or("no prompt")?;
    assert!(prompt.starts_with("You will turn my deed tracking record"));
    assert!(prompt.contains("The file is a scan of a printed tracker."));
    assert!(prompt.contains(&english));
    assert!(
        prompt.contains("from 2026-09-16 to 2026-12-16."),
        "{prompt}"
    );
    assert!(prompt.ends_with("Put nothing between them but those lines."));
    assert!(!prompt.contains(['\u{2068}', '\u{2069}']));
    assert_eq!(prompt.matches("\n\n").count(), 6, "seven paragraphs");

    let arabic = state
        .import_prompt(Language::Arabic, ImportSource::Spreadsheet)
        .ok_or("no prompt")?;
    assert!(arabic.starts_with("حوّل سجل أعمالي"));
    assert!(arabic.contains("الملف جدول بيانات."));
    assert!(arabic.contains("من 2026-09-16 إلى 2026-12-16"));
    assert!(!arabic.contains(&english), "Arabic names only");
    Ok(())
}

#[test]
fn picks_for_unknown_names_add_link_rename_or_drop() -> TestResult {
    use super::{ImportChoices, NameChoice};
    use werdy_store::DeedName;

    let mut state = signed_up()?;
    let [(first, first_name), (second, _)] = two_deeds(&state)?;
    let text = format!(
        "WERDY IMPORT 1\n\
         2026-12-01 | Duha | done\n\
         2026-12-01 | Quran pages | 4\n\
         2026-12-01 | My {first_name} | done\n\
         2026-12-02 | Other thing | done\n\
         2026-12-02 | Renamed | done\n\
         END"
    );
    let base = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(base.unknown_names.len(), 5);
    assert_eq!(base.similar.get(&format!("My {first_name}")), Some(&first));

    let mut choices = ImportChoices::default();
    choices
        .names
        .insert("Duha".into(), NameChoice::NewDeed { goal: None });
    choices
        .names
        .insert("Quran pages".into(), NameChoice::NewDeed { goal: Some(4) });
    choices.names.insert(
        format!("My {first_name}"),
        NameChoice::SameAs {
            deed: first,
            rename: false,
        },
    );
    choices.names.insert("Other thing".into(), NameChoice::Drop);
    choices.names.insert(
        "Renamed".into(),
        NameChoice::SameAs {
            deed: second,
            rename: true,
        },
    );

    let before = state.data.clone();
    let trial = state
        .import_preview_with(&text, &choices)
        .ok_or("no window")??;
    assert_eq!(trial.fills.len(), 4, "all but the dropped name");
    assert_eq!(
        trial.unknown_names.len(),
        1,
        "only the dropped name stays unknown"
    );
    assert_eq!(state.data, before, "a trial changes nothing");

    let (written, days) = state.apply_import_with(&text, &choices)?;
    assert_eq!((written, days), (4, 2));
    let day = WerdyDay::new(2026, 12, 1)?;
    assert_eq!(
        state.data.marks.get(&(first, day)).map(|entry| entry.mark),
        Some(Mark::Done)
    );
    assert_eq!(
        state.data.names.get(&second),
        Some(&DeedName::Text("Renamed".into()))
    );
    let named = |name: &str| {
        state
            .data
            .names
            .iter()
            .find(|(_, stored)| **stored == DeedName::Text(name.into()))
            .map(|(id, _)| *id)
    };
    let duha = named("Duha").ok_or("Duha was not added")?;
    let pages = named("Quran pages").ok_or("Quran pages was not added")?;
    assert_eq!(
        state.data.marks.get(&(duha, day)).map(|entry| entry.mark),
        Some(Mark::Done)
    );
    assert_eq!(
        state.data.marks.get(&(pages, day)).map(|entry| entry.mark),
        Some(Mark::Count(4))
    );
    assert!(
        due(&state, duha, day),
        "a new deed counts on the day it filled"
    );
    assert!(named("Other thing").is_none());
    Ok(())
}

#[test]
fn a_conflict_keeps_the_owners_mark_unless_the_import_is_picked() -> TestResult {
    use super::ImportChoices;

    let mut state = signed_up()?;
    let [(first, first_name), (second, second_name)] = two_deeds(&state)?;
    let day = WerdyDay::new(2026, 12, 3)?;
    state.select_day(day);
    state.tap(first, Tap::Missed);
    state.tap(second, Tap::Missed);
    let text = format!(
        "WERDY IMPORT 1\n2026-12-03 | {first_name} | done\n2026-12-03 | {second_name} | done\nEND"
    );
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(preview.conflicts.len(), 2);

    let mut choices = ImportChoices::default();
    choices.use_import.insert((second, day));
    assert_eq!(choices.marks_to_write(&preview), 1);
    assert_eq!(choices.days_to_write(&preview), 1);

    assert_eq!(state.apply_import_with(&text, &choices)?, (1, 1));
    let mark = |id| state.data.marks.get(&(id, day)).map(|entry| entry.mark);
    assert_eq!(mark(first), Some(Mark::Missed), "kept");
    assert_eq!(mark(second), Some(Mark::Done), "replaced");
    assert!(
        state
            .data
            .marks
            .get(&(second, day))
            .is_some_and(|entry| entry.is_late_for(day)),
        "a replaced mark shows as added later"
    );
    Ok(())
}

#[test]
fn picks_for_names_lines_and_conflicts_that_are_gone_are_forgotten() -> TestResult {
    use super::{ImportChoices, NameChoice};

    let state = signed_up()?;
    let mut choices = ImportChoices::default();
    choices
        .names
        .insert("Duha".into(), NameChoice::NewDeed { goal: None });
    choices
        .names
        .insert("Gone".into(), NameChoice::NewDeed { goal: None });
    choices.skipped_lines.insert(2);
    choices.skipped_lines.insert(9);
    let text = "WERDY IMPORT 1\n2026-13-01 | Duha | done\n2026-12-01 | Duha | done\nEND";
    let preview = state.import_preview(text).ok_or("no window")??;
    choices.keep_only(&preview);
    assert_eq!(choices.names.keys().collect::<Vec<_>>(), ["Duha"]);
    assert_eq!(choices.skipped_lines.iter().collect::<Vec<_>>(), [&2]);
    Ok(())
}

/// A new owner on the setup summary, one set picked.
fn on_summary(store: &MemoryStore) -> Result<AppState, Box<dyn std::error::Error>> {
    let mut state = AppState::start(store, sign_up()?, slot_order());
    state.toggle_set("five_prayers")?;
    state.continue_first_run_sets();
    state.continue_first_run_own_deeds();
    state.continue_first_run_location(false);
    assert_eq!(state.screen, Screen::FirstRunSummary);
    Ok(state)
}

#[test]
fn setup_ends_on_the_import_step_and_skip_changes_nothing() -> TestResult {
    let mut state = on_summary(&MemoryStore::default())?;
    assert!(state.first_run_import_follows());
    // Asking does not end setup.
    assert!(!state.data.first_run_complete);

    state.finish_first_run_with_import();
    assert_eq!(state.screen, Screen::FirstRunImport);
    assert!(state.data.first_run_complete);
    assert!(state.import_window().is_some());
    assert!(
        state
            .import_prompt(
                crate::i18n::Language::English,
                super::ImportSource::default()
            )
            .is_some()
    );

    let before = format!("{:?}", state.data);
    state.leave_first_run_import();
    assert_eq!(state.screen, Screen::Sheet);
    assert_eq!(format!("{:?}", state.data), before);
    Ok(())
}

#[test]
fn confirm_on_the_import_step_imports_as_from_settings() -> TestResult {
    let mut state = on_summary(&MemoryStore::default())?;
    state.finish_first_run_with_import();
    let [(first, first_name), _] = two_deeds(&state)?;
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {first_name} | done\nEND");
    let (written, days) = state.apply_import_with(&text, &super::ImportChoices::default())?;
    assert_eq!((written, days), (1, 1));
    state.leave_first_run_import();
    assert_eq!(state.screen, Screen::Sheet);
    let entry = state
        .data
        .marks
        .get(&(first, WerdyDay::new(2026, 12, 1)?))
        .ok_or("no mark")?;
    assert_eq!(entry.mark, Mark::Done);
    Ok(())
}

#[test]
fn a_reload_on_the_import_step_opens_the_sheet() -> TestResult {
    let store = MemoryStore::default();
    let mut state = on_summary(&store)?;
    state.save_to(&store);
    // A setup saved on the summary, before this step existed, resumes there.
    let resumed = AppState::start(&store, sign_up()?, slot_order());
    assert_eq!(resumed.screen, Screen::FirstRunSummary);

    state.finish_first_run_with_import();
    state.save_to(&store);
    let resumed = AppState::start(&store, sign_up()?, slot_order());
    assert_eq!(resumed.screen, Screen::Sheet);
    assert!(
        resumed.import_window().is_some(),
        "Settings still offers import"
    );
    Ok(())
}
