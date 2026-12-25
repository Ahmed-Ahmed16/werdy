//! Import of past history into the sign up window (#499).

use werdy_core::{Amount, BadReason, CalendarSettings, DeedId, Mark, WerdyDay};
use werdy_store::MemoryStore;

use super::{AppState, EditorError, Screen, Tap};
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
    let written = state.apply_import(&preview).ok_or("import closed")?;
    assert_eq!((written.marks, written.days), (1, 1));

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
fn import_covers_the_ninety_days_before_today_once_sign_up_is_ninety_days_back() -> TestResult {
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
    assert_eq!(
        state.import_window(),
        Some((werdy_core::first_markable_day(sign_up()?), later))
    );
    let past = later.next()?;
    state.today = past;
    assert_eq!(
        state.import_window(),
        Some((werdy_core::first_markable_day(past), past))
    );

    state.data.setup.sign_up_window = None;
    state.today = sign_up()?;
    assert_eq!(
        state.import_window(),
        Some((werdy_core::first_markable_day(sign_up()?), sign_up()?))
    );
    Ok(())
}

#[test]
fn import_works_once() -> TestResult {
    let store = MemoryStore::default();
    let mut state = signed_up()?;
    let [(deed, name), _] = two_deeds(&state)?;
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {name} | done\nEND");
    let written = state
        .apply_import_with(&text, &super::ImportChoices::default())
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(written.marks, 1);
    assert!(
        state
            .data
            .marks
            .contains_key(&(deed, WerdyDay::new(2026, 12, 1)?))
    );
    assert!(state.import_window().is_none());
    assert!(state.import_preview(&text).is_none());
    assert!(
        state
            .import_prompt(
                crate::i18n::Language::English,
                super::ImportSource::default()
            )
            .is_none()
    );

    state.save_to(&store);
    let reloaded = AppState::start(&store, sign_up()?, slot_order());
    assert!(
        reloaded.import_window().is_none(),
        "the import stays used after a reload"
    );
    Ok(())
}

#[test]
fn a_second_tab_cannot_import_after_the_first_one_did() -> TestResult {
    let store = MemoryStore::default();
    let mut first = signed_up()?;
    first.save_to(&store);
    let mut second = AppState::start(&store, sign_up()?, slot_order());
    let [(_, name), (other, other_name)] = two_deeds(&first)?;
    let picks = super::ImportChoices::default();
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {name} | done\nEND");
    first
        .apply_import_from(&store, &text, &picks)
        .map_err(|error| format!("{error:?}"))?;
    first.save_to(&store);

    let late = format!("WERDY IMPORT 1\n2026-12-02 | {other_name} | done\nEND");
    assert!(
        second.import_window().is_some(),
        "the old tab still shows import"
    );
    assert_eq!(
        second
            .apply_import_from(&store, &late, &picks)
            .map(|written| written.marks),
        Err(EditorError::RuleChange)
    );
    assert!(
        !second
            .data
            .marks
            .contains_key(&(other, WerdyDay::new(2026, 12, 2)?)),
        "the old tab writes nothing"
    );
    assert!(second.import_window().is_none(), "and closes import");
    Ok(())
}

#[test]
fn a_confirm_that_writes_nothing_leaves_import_open() -> TestResult {
    let mut state = signed_up()?;
    let [(_, name), _] = two_deeds(&state)?;
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    state.apply_import(&preview).ok_or("import closed")?;
    state.data.setup.history_imported = false;
    let again = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(
        state.apply_import(&again),
        Some(super::import::ImportWritten::default())
    );
    assert!(!state.data.setup.history_imported);
    assert!(state.import_window().is_some());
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
    let written = state.apply_import(&preview).ok_or("import closed")?;
    assert_eq!((written.marks, written.days), (1, 1));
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

    let written = state.apply_import_with(&text, &choices)?;
    let (written, days) = (written.marks, written.days);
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
        Some(Mark::Count(Amount::whole(4)))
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

    let written = state.apply_import_with(&text, &choices)?;
    assert_eq!((written.marks, written.days), (1, 1));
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
    let mut choices_after = choices.clone();
    state
        .import_reread(text, &mut choices_after)
        .ok_or("no window")??;
    let choices = choices_after;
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
    assert!(!state.data.setup.first_run_complete);

    state.finish_first_run_with_import();
    assert_eq!(state.screen, Screen::FirstRunImport);
    assert!(state.data.setup.first_run_complete);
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
    let written = state.apply_import_with(&text, &super::ImportChoices::default())?;
    let (written, days) = (written.marks, written.days);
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

/// The deed at `index` in sheet order, with its English name.
fn deed_at(state: &AppState, index: usize) -> Result<(DeedId, String), Box<dyn std::error::Error>> {
    let deeds = state.import_deeds();
    let deed = deeds.get(index).ok_or("too few deeds")?;
    Ok((deed.id, deed.names.last().ok_or("no name")?.clone()))
}

#[test]
fn an_imported_day_reads_with_the_goal_the_deed_had_that_day() -> TestResult {
    let mut state = signed_up()?;
    let (id, name) = deed_at(&state, 0)?;
    // Five days after sign up, the deed gets a count goal of 3.
    let mut later = sign_up()?;
    for _ in 0..5 {
        later = later.next()?;
    }
    state.today = later;
    let mut draft = state.draft_for(id).ok_or("no draft")?;
    draft.target_enabled = true;
    draft.target_amount = Amount::whole(3);
    state.save_deed(Some(id), &draft)?;
    let today_goal = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .and_then(|deed| deed.rule_on(later))
        .and_then(|rule| rule.target.as_ref())
        .map(|target| target.amount());
    assert_eq!(today_goal, Some(Amount::whole(3)));

    let text = format!("WERDY IMPORT 1\n2026-12-01 | {name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    // On 1 December the deed was a plain yes or no, so done stays a tick
    // and does not become 3 of 3.
    assert_eq!(preview.fills.len(), 1);
    assert_eq!(preview.fills[0].mark, Mark::Done);
    Ok(())
}

#[test]
fn confirm_counts_only_what_it_wrote() -> TestResult {
    let mut state = signed_up()?;
    let [(first, first_name), (second, second_name)] = two_deeds(&state)?;
    let day = WerdyDay::new(2026, 12, 1)?;
    let text = format!(
        "WERDY IMPORT 1\n2026-12-01 | {first_name} | done\n2026-12-01 | {second_name} | done\nEND"
    );
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(preview.fills.len(), 2);
    // The owner marks the second deed by hand before confirming.
    state.select_day(day);
    state.tap(second, Tap::Missed);
    let written = state.apply_import(&preview).ok_or("import closed")?;
    assert_eq!((written.marks, written.days), (1, 1));
    assert_eq!(
        state.data.marks.get(&(second, day)).map(|entry| entry.mark),
        Some(Mark::Missed),
        "a mark already there is kept"
    );
    assert!(state.data.marks.contains_key(&(first, day)));
    Ok(())
}

#[test]
fn confirm_skips_a_deed_archived_since_the_preview() -> TestResult {
    let mut state = signed_up()?;
    let [(first, first_name), (second, second_name)] = two_deeds(&state)?;
    let text = format!(
        "WERDY IMPORT 1\n2026-12-01 | {first_name} | done\n2026-12-01 | {second_name} | done\nEND"
    );
    let preview = state.import_preview(&text).ok_or("no window")??;
    state.archive_deed(second)?;
    let written = state.apply_import(&preview).ok_or("import closed")?;
    assert_eq!(written.marks, 1);
    let day = WerdyDay::new(2026, 12, 1)?;
    assert!(state.data.marks.contains_key(&(first, day)));
    assert!(!state.data.marks.contains_key(&(second, day)));
    Ok(())
}

#[test]
fn confirm_writes_nothing_once_import_has_closed() -> TestResult {
    let mut state = signed_up()?;
    let [(_, name), _] = two_deeds(&state)?;
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    state.data.setup.history_imported = true;
    let before = state.data.clone();
    assert_eq!(state.apply_import(&preview), None);
    assert_eq!(state.data.marks, before.marks);
    assert_eq!(state.data.setup.sign_up_window, before.setup.sign_up_window);
    Ok(())
}

#[test]
fn a_blank_on_a_day_that_already_had_a_mark_still_counts() -> TestResult {
    let mut state = signed_up()?;
    let (first, _) = deed_at(&state, 0)?;
    let (second, _) = deed_at(&state, 1)?;
    let (third, third_name) = deed_at(&state, 2)?;
    let day = WerdyDay::new(2026, 12, 1)?;
    // The day already has one mark of the owner's own.
    state.select_day(day);
    state.tap(first, Tap::Done);
    let text = format!("WERDY IMPORT 1\n2026-12-01 | {third_name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    let written = state.apply_import(&preview).ok_or("import closed")?;
    assert_eq!(written.marks, 1);
    assert!(state.data.marks.contains_key(&(third, day)));
    // The second deed was blank in the import, but the day was not empty
    // before it, so the blank is not taken out of the count.
    assert!(due(&state, second, day));
    Ok(())
}

#[test]
fn a_rename_still_reads_lines_under_the_old_name() -> TestResult {
    use super::{ImportChoices, NameChoice};

    let mut state = signed_up()?;
    let [(first, first_name), _] = two_deeds(&state)?;
    let text = format!(
        "WERDY IMPORT 1\n\
         2026-12-01 | {first_name} | done\n\
         2026-12-02 | New name | done\n\
         END"
    );
    let mut choices = ImportChoices::default();
    choices.names.insert(
        "New name".into(),
        NameChoice::SameAs {
            deed: first,
            rename: true,
        },
    );
    let trial = state
        .import_preview_with(&text, &choices)
        .ok_or("no window")??;
    assert!(
        trial.unknown_names.is_empty(),
        "the old name still reads its line"
    );
    assert_eq!(trial.fills.len(), 2);

    let written = state.apply_import_with(&text, &choices)?;
    assert_eq!((written.marks, written.days), (2, 2));
    for day in [WerdyDay::new(2026, 12, 1)?, WerdyDay::new(2026, 12, 2)?] {
        assert_eq!(
            state.data.marks.get(&(first, day)).map(|entry| entry.mark),
            Some(Mark::Done)
        );
    }
    Ok(())
}

#[test]
fn a_conflict_pick_that_needs_a_name_pick_survives_a_reread() -> TestResult {
    use super::{ImportChoices, NameChoice};

    let mut state = signed_up()?;
    let [(first, first_name), _] = two_deeds(&state)?;
    let day = WerdyDay::new(2026, 12, 3)?;
    state.select_day(day);
    state.tap(first, Tap::Missed);
    let text =
        format!("WERDY IMPORT 1\n2026-12-03 | My {first_name} | done\n2026-13-40 | x | done\nEND");
    let mut choices = ImportChoices::default();
    choices.names.insert(
        format!("My {first_name}"),
        NameChoice::SameAs {
            deed: first,
            rename: false,
        },
    );
    choices.use_import.insert((first, day));
    choices.skipped_lines.insert(3);

    let (base, current) = state
        .import_reread(&text, &mut choices)
        .ok_or("no window")??;
    assert!(
        base.conflicts.is_empty(),
        "the conflict needs the name pick"
    );
    assert_eq!(current.conflicts.len(), 1);
    assert!(
        choices.use_import.contains(&(first, day)),
        "a Fix or an upload keeps the Use import pick"
    );
    assert_eq!(choices.skipped_lines.iter().collect::<Vec<_>>(), [&3]);
    Ok(())
}

#[test]
fn weekly_and_when_it_comes_up_deeds_take_import_lines() -> TestResult {
    use super::editor::EditorDraft;
    use werdy_core::Schedule;

    let mut state = signed_up()?;
    let mut add = |name: &str, schedule: Schedule| -> Result<DeedId, Box<dyn std::error::Error>> {
        let draft = EditorDraft {
            name: name.into(),
            schedule,
            ..EditorDraft::default()
        };
        Ok(state.save_deed(None, &draft)?)
    };
    let weekly = add("Visit", Schedule::OnceAWeek)?;
    let rare = add("Istikhara", Schedule::WhenItComesUp)?;
    state.join_sign_up_window(&[weekly, rare]);
    // Tuesday and Wednesday of one week; the week starts on Saturday.
    let text = "WERDY IMPORT 1\n\
                2026-11-03 | Visit | done\n\
                2026-11-04 | Visit | done\n\
                2026-11-04 | Istikhara | done\n\
                END";
    let preview = state.import_preview(text).ok_or("no window")??;
    let filled: Vec<(DeedId, WerdyDay)> = preview
        .fills
        .iter()
        .map(|fill| (fill.deed, fill.day))
        .collect();
    assert_eq!(filled.len(), 2);
    assert!(filled.contains(&(weekly, WerdyDay::new(2026, 11, 3)?)));
    assert!(filled.contains(&(rare, WerdyDay::new(2026, 11, 4)?)));
    let bad: Vec<(usize, BadReason)> = preview
        .bad
        .iter()
        .map(|bad| (bad.line, bad.reason))
        .collect();
    assert_eq!(
        bad,
        [(3, BadReason::WeekTaken)],
        "a once a week deed takes one mark a week, the earlier day on a tie"
    );
    Ok(())
}

#[test]
fn a_confirm_that_writes_nothing_keeps_no_new_deed() -> TestResult {
    use super::{ImportChoices, NameChoice};

    let mut state = signed_up()?;
    let text = "WERDY IMPORT 1\n2026-12-01 | Duha |\nEND";
    let mut choices = ImportChoices::default();
    choices
        .names
        .insert("Duha".into(), NameChoice::NewDeed { goal: None });
    let before = state.data.clone();
    assert!(state.apply_import_with(text, &choices).is_err());
    assert_eq!(state.data, before, "nothing written, nothing added");
    Ok(())
}

/// An account set up on `day` by the app before the sign up window
/// existed: setup finished without moving deeds back or opening a window.
fn set_up_before_the_window(
    store: &MemoryStore,
    day: WerdyDay,
) -> Result<AppState, Box<dyn std::error::Error>> {
    let mut state = AppState::start(store, day, slot_order());
    state.toggle_set("five_prayers")?;
    state.data.setup.first_run_complete = true;
    state.data.setup.first_run = Default::default();
    state.screen = Screen::Sheet;
    state.save_to(store);
    Ok(state)
}

/// Every deed and day due in the 150 days before `today`.
fn due_days(
    state: &AppState,
    today: WerdyDay,
) -> Result<Vec<(DeedId, WerdyDay)>, werdy_core::Error> {
    let mut due_list = Vec::new();
    let mut day = today;
    for _ in 0..150 {
        day = day.previous()?;
        for deed in &state.data.deeds {
            if due(state, deed.id, day) {
                due_list.push((deed.id, day));
            }
        }
    }
    Ok(due_list)
}

/// The month reports reaching back 150 days, and the streak.
fn scores(
    state: &AppState,
) -> Result<(Vec<werdy_core::Report>, werdy_core::Streak), Box<dyn std::error::Error>> {
    let mut reports = Vec::new();
    for steps_back in 0..5 {
        reports.push((*state.build_report(werdy_core::Period::Month, steps_back)?).clone());
    }
    Ok((reports, state.streak()))
}

#[test]
fn an_account_set_up_before_the_window_can_import_from_its_first_day() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    let mut old = set_up_before_the_window(&store, first)?;
    let [(deed, _), _] = two_deeds(&old)?;
    old.tap(deed, Tap::Done);
    old.save_to(&store);

    let today = WerdyDay::new(2026, 12, 16)?;
    let state = AppState::start(&store, today, slot_order());
    assert_eq!(
        state.import_window(),
        Some((werdy_core::first_markable_day(first), today)),
        "Settings shows import"
    );
    assert!(
        state.data.setup.sign_up_window.is_none(),
        "nothing changes on load"
    );
    assert!(!state.has_unsaved_changes());
    assert!(
        state
            .import_prompt(
                crate::i18n::Language::English,
                super::ImportSource::Spreadsheet
            )
            .is_some()
    );
    Ok(())
}

#[test]
fn opening_the_window_for_an_older_account_changes_no_score() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 11, 20)?;
    let mut old = set_up_before_the_window(&store, first)?;
    let [(one, _), (two, _)] = two_deeds(&old)?;
    old.tap(one, Tap::Done);
    old.select_day(WerdyDay::new(2026, 11, 22)?);
    old.tap(one, Tap::Done);
    old.tap(two, Tap::Missed);
    old.save_to(&store);

    let today = WerdyDay::new(2026, 12, 16)?;
    let before = AppState::start(&store, today, slot_order());
    let mut after = before.clone();
    assert!(after.open_window_for_older_account());
    let window = after
        .data
        .setup
        .sign_up_window
        .as_ref()
        .ok_or("no window")?;
    assert_eq!(window.end, first);
    assert_eq!(window.deeds.len(), after.data.deeds.len());

    assert_eq!(due_days(&after, today)?, due_days(&before, today)?);
    assert_eq!(scores(&after)?, scores(&before)?);
    Ok(())
}

#[test]
fn an_older_account_can_import_before_and_after_its_first_day() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    set_up_before_the_window(&store, first)?;
    let mut state = AppState::start(&store, WerdyDay::new(2026, 12, 16)?, slot_order());
    let [(deed, name), _] = two_deeds(&state)?;
    let text =
        format!("WERDY IMPORT 1\n2026-11-10 | {name} | done\n2026-12-05 | {name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(preview.fills.len(), 2);
    assert!(
        state.data.setup.sign_up_window.is_none(),
        "a preview changes nothing"
    );
    state
        .apply_import_with(&text, &super::ImportChoices::default())
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        state
            .data
            .setup
            .sign_up_window
            .as_ref()
            .map(|window| window.end),
        Some(first)
    );
    for day in [WerdyDay::new(2026, 11, 10)?, WerdyDay::new(2026, 12, 5)?] {
        assert!(state.data.marks.contains_key(&(deed, day)));
        assert!(due(&state, deed, day));
    }
    assert!(
        !due(&state, deed, WerdyDay::new(2026, 11, 11)?),
        "an untouched day before the first day still counts nowhere"
    );
    Ok(())
}

#[test]
fn an_older_account_past_ninety_days_imports_its_last_ninety_days() -> TestResult {
    let store = MemoryStore::default();
    set_up_before_the_window(&store, WerdyDay::new(2026, 9, 1)?)?;
    let today = WerdyDay::new(2026, 12, 16)?;
    let mut state = AppState::start(&store, today, slot_order());
    let first = werdy_core::first_markable_day(today);
    assert_eq!(state.import_window(), Some((first, today)));
    let before = scores(&state)?;
    let due_before = due_days(&state, today)?;

    let [(deed, name), _] = two_deeds(&state)?;
    let inside = WerdyDay::new(2026, 11, 10)?;
    // The first of the 90 days is 2026-09-17, so 2026-09-16 is outside.
    assert_eq!(first, WerdyDay::new(2026, 9, 17)?);
    let text =
        format!("WERDY IMPORT 1\n2026-11-10 | {name} | done\n2026-09-16 | {name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(
        preview.fills.len(),
        1,
        "a day before the 90 days is refused"
    );
    let written = state
        .apply_import_with(&text, &super::ImportChoices::default())
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(written.marks, 1);
    assert!(state.data.marks.contains_key(&(deed, inside)));
    assert!(state.data.setup.sign_up_window.is_none(), "no window opens");
    assert!(state.import_window().is_none());

    // The imported day was a missed day before. No day becomes due or
    // stops being due; only the report changes.
    assert_eq!(due_days(&state, today)?, due_before);
    assert!(due(&state, deed, inside));
    assert_ne!(scores(&state)?, before);
    Ok(())
}

#[test]
fn deeds_that_already_moved_back_open_no_second_window() -> TestResult {
    // Another device imported and synced the moved deeds, but the window
    // itself stays on that device (#495).
    let store = MemoryStore::default();
    set_up_before_the_window(&store, WerdyDay::new(2026, 12, 1)?)?;
    let today = WerdyDay::new(2026, 12, 16)?;
    let mut moved = AppState::start(&store, today, slot_order());
    assert!(moved.open_window_for_older_account());
    moved.data.setup.sign_up_window = None;

    let other = MemoryStore::default();
    moved.save_to(&other);
    let mut state = AppState::start(&other, today, slot_order());
    assert_eq!(
        state.import_window(),
        Some((werdy_core::first_markable_day(today), today)),
        "it falls back to the 90 days before today"
    );
    assert!(!state.open_window_for_older_account());
    Ok(())
}

#[test]
fn a_window_from_setup_and_an_unfinished_setup_stay_as_they_are() -> TestResult {
    let mut state = signed_up()?;
    let window = state.data.setup.sign_up_window.clone();
    assert!(!state.open_window_for_older_account());
    assert_eq!(state.data.setup.sign_up_window, window);

    let mut setup = AppState::start(&MemoryStore::default(), sign_up()?, slot_order());
    setup.toggle_set("five_prayers")?;
    assert!(setup.import_window().is_none());
    assert!(!setup.open_window_for_older_account());
    Ok(())
}

#[test]
fn a_tab_from_before_an_older_account_import_keeps_the_imported_days() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    set_up_before_the_window(&store, first)?;
    let today = WerdyDay::new(2026, 12, 16)?;
    let mut importer = AppState::start(&store, today, slot_order());
    let mut stale = AppState::start(&store, today, slot_order());
    let [(deed, name), _] = two_deeds(&importer)?;
    let text = format!("WERDY IMPORT 1\n2026-11-10 | {name} | done\nEND");
    importer
        .apply_import_with(&text, &super::ImportChoices::default())
        .map_err(|error| format!("{error:?}"))?;
    importer.save_to(&store);

    let mut rename = stale.draft_for(deed).ok_or("no draft")?;
    rename.name = "Renamed in another tab".into();
    stale.save_deed(Some(deed), &rename)?;
    stale.save_to(&store);

    let reloaded = AppState::start(&store, today, slot_order());
    assert!(
        due(&reloaded, deed, WerdyDay::new(2026, 11, 10)?),
        "the imported day still counts"
    );
    assert!(!due(&reloaded, deed, WerdyDay::new(2026, 11, 11)?));
    Ok(())
}

#[test]
fn an_older_account_can_import_for_a_deed_it_paused() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    set_up_before_the_window(&store, first)?;
    let mut paused = AppState::start(&store, WerdyDay::new(2026, 12, 5)?, slot_order());
    let [(deed, name), _] = two_deeds(&paused)?;
    paused.archive_deed(deed)?;
    paused.update_today(WerdyDay::new(2026, 12, 8)?);
    paused.restore_deed(deed)?;
    paused.save_to(&store);

    let today = WerdyDay::new(2026, 12, 16)?;
    let before = AppState::start(&store, today, slot_order());
    let held: Vec<_> = before
        .data
        .deeds
        .iter()
        .find(|item| item.id == deed)
        .ok_or("no deed")?
        .past_archives()
        .to_vec();
    assert!(!held.is_empty(), "the deed was paused");

    let mut state = before.clone();
    let text = format!("WERDY IMPORT 1\n2026-11-10 | {name} | done\nEND");
    let preview = state.import_preview(&text).ok_or("no window")??;
    assert_eq!(preview.fills.len(), 1, "the paused deed takes the line");
    state
        .apply_import_with(&text, &super::ImportChoices::default())
        .map_err(|error| format!("{error:?}"))?;
    assert!(due(&state, deed, WerdyDay::new(2026, 11, 10)?));
    for day in [WerdyDay::new(2026, 12, 6)?, WerdyDay::new(2026, 12, 7)?] {
        assert_eq!(
            due(&state, deed, day),
            due(&before, deed, day),
            "the pause stays"
        );
    }
    Ok(())
}

#[test]
fn an_older_account_with_no_deeds_opens_no_window() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    let mut old = set_up_before_the_window(&store, first)?;
    let ids: Vec<_> = old.data.deeds.iter().map(|deed| deed.id).collect();
    old.data.deeds.clear();
    old.data.marks.retain(|(id, _), _| !ids.contains(id));
    assert!(!old.open_window_for_older_account());
    assert!(old.data.setup.sign_up_window.is_none());
    Ok(())
}

#[test]
fn a_tab_from_before_an_older_account_import_can_archive_and_keep_the_imported_days() -> TestResult
{
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    set_up_before_the_window(&store, first)?;
    let today = WerdyDay::new(2026, 12, 16)?;
    let mut importer = AppState::start(&store, today, slot_order());
    let mut stale = AppState::start(&store, today, slot_order());
    let [(deed, name), (other, _)] = two_deeds(&importer)?;
    let text = format!("WERDY IMPORT 1\n2026-11-10 | {name} | done\nEND");
    importer
        .apply_import_with(&text, &super::ImportChoices::default())
        .map_err(|error| format!("{error:?}"))?;
    importer.save_to(&store);

    stale.archive_deed(deed)?;
    let mut weekly = stale.draft_for(other).ok_or("no draft")?;
    weekly.reminder = Some(werdy_store::ClockTime::new(5, 0)?);
    stale.save_deed(Some(other), &weekly)?;
    stale.save_to(&store);

    let reloaded = AppState::start(&store, today, slot_order());
    assert!(
        due(&reloaded, deed, WerdyDay::new(2026, 11, 10)?),
        "the imported day still counts after another tab archived the deed"
    );
    assert!(!due(&reloaded, deed, WerdyDay::new(2026, 11, 11)?));
    assert!(!due(&reloaded, deed, today), "the archive holds");
    let window = reloaded
        .data
        .setup
        .sign_up_window
        .as_ref()
        .ok_or("no window")?;
    assert_eq!(window.end, first);
    Ok(())
}

#[test]
fn an_older_account_leaves_a_mentor_locked_deed_where_it_is() -> TestResult {
    let store = MemoryStore::default();
    let first = WerdyDay::new(2026, 12, 1)?;
    set_up_before_the_window(&store, first)?;
    let mut state = AppState::start(&store, WerdyDay::new(2026, 12, 16)?, slot_order());
    let [(locked, _), (free, _)] = two_deeds(&state)?;
    state.data.sync.cohort_locked_deeds.insert(locked);
    let before = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == locked)
        .cloned();
    assert!(state.open_window_for_older_account());
    let window = state
        .data
        .setup
        .sign_up_window
        .as_ref()
        .ok_or("no window")?;
    assert!(!window.deeds.contains(&locked));
    assert!(window.deeds.contains(&free));
    assert_eq!(
        state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == locked)
            .cloned(),
        before
    );
    Ok(())
}
