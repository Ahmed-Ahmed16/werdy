//! Writing amounts such as 20.5 (#530): the switch, and the places of a
//! deed's unit.

use werdy_core::{
    Amount, BadReason, CategoryKey, Deed, DeedId, DeedRule, Mark, Schedule, SlotKey, Target,
};
use werdy_core::{ImportPreview, MarkEntry, WerdyDay};
use werdy_store::{DeedName, MemoryStore, OwnerData, Store};

use super::{AppState, EditorDraft, EditorError, Screen, Tap};
use super::{ImportChoices, ImportSource, NameChoice};
use crate::i18n::Language;

fn amount(hundredths: u64) -> Amount {
    Amount::from_hundredths(hundredths).unwrap_or_else(|| unreachable!())
}

/// A deed counted toward `target` in `unit`, with `mark` on its only day,
/// in a copy that writes decimals.
#[allow(clippy::unwrap_used)]
fn counted(target: Amount, unit: &str, mark: Option<Mark>) -> AppState {
    let day = WerdyDay::new(2026, 12, 9).unwrap();
    let store = MemoryStore::default();
    let mut records = OwnerData::default();
    records.deeds.push(Deed::new(
        DeedId(1),
        day,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: Some(Target::new(target, unit).unwrap()),
            category: CategoryKey::new("quran"),
            slot: SlotKey::new("fajr"),
        },
    ));
    let name = DeedName::Text("Reading".to_owned());
    records.names.insert(DeedId(1), name);
    let entry = mark.map(|mark| MarkEntry::new(mark, day));
    records.set_mark(DeedId(1), day, entry, 1);
    store.save(&records).unwrap();
    let mut app = AppState::start(&store, day, vec![SlotKey::new("fajr")]);
    app.write_decimals = true;
    app
}

#[test]
fn decimals_are_written_only_with_the_switch_on_or_in_the_demo() {
    let mut app = counted(amount(2000), "pages", None);
    assert!(app.writes_decimals());
    assert_eq!(app.places("pages"), 2);
    for unit in ["times", "rakaat", "hours", "no_such_unit"] {
        assert_eq!(app.places(unit), 0, "{unit}");
    }

    app.write_decimals = false;
    assert!(!app.writes_decimals());
    assert_eq!(app.places("pages"), 0);

    app.data.demo_generation = Some("demo".to_owned());
    assert!(app.writes_decimals());
    assert_eq!(app.places("pages"), 2);
}

#[test]
fn a_pages_count_takes_a_decimal_in_any_digit_set() {
    let mut app = counted(amount(2000), "pages", None);
    for (text, hundredths) in [
        ("20.5", 2050),
        ("٢٠٫٥", 2050),
        ("۲۰,۵", 2050),
        (" .5 ", 50),
        ("21", 2100),
        ("0", 0),
    ] {
        assert!(app.type_count(DeedId(1), text), "{text}");
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(amount(hundredths))));
    }
    // More than two places is refused, never rounded.
    for text in ["1,000", "0.125", "-1", "", "x"] {
        assert!(!app.type_count(DeedId(1), text), "{text}");
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(amount(0))));
    }
}

#[test]
fn a_whole_unit_count_still_takes_whole_numbers_only() {
    let mut app = counted(amount(10_000), "times", None);
    for text in ["20.5", "20.0", "۲۰"] {
        assert!(!app.type_count(DeedId(1), text), "{text}");
        assert_eq!(app.mark(DeedId(1)), None);
    }
    assert!(app.type_count(DeedId(1), "٢٠"));
    assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(amount(2000))));
}

/// The draft of the counted deed with its target unit and typed text changed.
fn retyped(app: &AppState, unit: &str, typed: Option<&str>) -> EditorDraft {
    let mut draft = app.draft_for(DeedId(1)).unwrap_or_else(|| unreachable!());
    draft.target_unit = unit.to_owned();
    draft.target_typed = typed.map(str::to_owned);
    draft
}

fn saved_target(app: &AppState) -> Option<(Amount, String)> {
    let target = app.data.deeds[0].rule_on(app.today)?.target.as_ref()?;
    Some((target.amount(), target.unit().to_owned()))
}

#[test]
fn a_pages_target_can_be_typed_with_a_fraction() {
    for text in ["20.5", "٢٠٫٥"] {
        let mut app = counted(amount(100), "pages", None);
        let draft = retyped(&app, "pages", Some(text));
        assert_eq!(app.save_deed(Some(DeedId(1)), &draft), Ok(DeedId(1)));
        assert_eq!(saved_target(&app), Some((amount(2050), "pages".to_owned())));
    }
}

#[test]
fn a_target_is_never_rounded() {
    for (unit, text, problem) in [
        ("pages", "0.125", EditorError::TargetNotAmount),
        ("pages", "", EditorError::TargetNotAmount),
        ("pages", "0", EditorError::InvalidTarget),
        ("times", "20.5", EditorError::FractionTarget),
    ] {
        let mut app = counted(amount(100), "pages", None);
        let draft = retyped(&app, unit, Some(text));
        assert_eq!(
            app.save_deed(Some(DeedId(1)), &draft),
            Err(problem),
            "{text}"
        );
        assert_eq!(saved_target(&app), Some((amount(100), "pages".to_owned())));
    }
}

#[test]
fn changing_to_a_whole_unit_asks_for_a_whole_target() {
    let mut app = counted(amount(2050), "pages", None);
    let kept = retyped(&app, "times", None);
    assert_eq!(
        app.save_deed(Some(DeedId(1)), &kept),
        Err(EditorError::FractionTarget)
    );
    // The field stays open on the fraction, so it can be typed again.
    assert!(app.types_target(None, amount(2050), "times"));
    let typed = retyped(&app, "times", Some("21"));
    assert_eq!(app.save_deed(Some(DeedId(1)), &typed), Ok(DeedId(1)));
    assert_eq!(saved_target(&app), Some((amount(2100), "times".to_owned())));
}

#[test]
fn a_fraction_already_on_a_whole_unit_survives_an_unrelated_save() {
    let mut app = counted(amount(2050), "times", None);
    let draft = retyped(&app, "times", None);
    assert_eq!(app.save_deed(Some(DeedId(1)), &draft), Ok(DeedId(1)));
    assert_eq!(saved_target(&app), Some((amount(2050), "times".to_owned())));
}

#[test]
fn with_the_switch_off_the_target_saves_as_it_did() {
    let mut app = counted(amount(2050), "pages", None);
    app.write_decimals = false;
    let draft = retyped(&app, "times", None);
    assert_eq!(app.save_deed(Some(DeedId(1)), &draft), Ok(DeedId(1)));
    assert!(!app.types_target(None, amount(2050), "pages"));
}

#[test]
fn the_field_shows_for_a_unit_with_decimals_and_stays_while_typing() {
    let app = counted(amount(100), "pages", None);
    assert!(app.types_target(None, amount(100), "pages"));
    assert!(!app.types_target(None, amount(100), "times"));
    assert!(app.types_target(Some("2"), amount(100), "times"));
}

#[test]
fn the_target_buttons_step_from_what_was_typed() {
    let mut draft = EditorDraft {
        target_typed: Some("20.5".to_owned()),
        ..EditorDraft::default()
    };
    draft.step_target(true);
    assert_eq!(
        (draft.target_amount, &draft.target_typed),
        (amount(2150), &None)
    );
    // Text that is not an amount gives way to the last amount.
    draft.target_typed = Some("x".to_owned());
    draft.step_target(false);
    assert_eq!(
        (draft.target_amount, &draft.target_typed),
        (amount(2050), &None)
    );
}

#[test]
fn a_typed_target_for_a_new_deed_is_checked_against_its_unit() {
    let app = counted(amount(100), "pages", None);
    let read = |typed, unit| app.read_target(typed, amount(100), unit);
    assert_eq!(read(Some("۲۰٫۵"), "pages"), Ok(amount(2050)));
    assert_eq!(read(None, "times"), Ok(amount(100)));
    assert_eq!(read(Some("1.5"), "times"), Err(EditorError::FractionTarget));
    assert_eq!(
        read(Some("1.234"), "pages"),
        Err(EditorError::TargetNotAmount)
    );
}

#[test]
fn a_partial_becomes_half_a_page_where_the_unit_takes_it() {
    for (on, count) in [(true, 50), (false, 100)] {
        let mut app = counted(amount(100), "pages", None);
        app.write_decimals = on;
        // The deed starts with a button mark, then gets a 1 page target.
        let mut draft = retyped(&app, "pages", None);
        draft.target_enabled = false;
        assert_eq!(app.save_deed(Some(DeedId(1)), &draft), Ok(DeedId(1)));
        app.tap(DeedId(1), Tap::Partial);
        let mut draft = retyped(&app, "pages", None);
        draft.target_enabled = true;
        draft.target_amount = amount(100);
        assert_eq!(app.save_deed(Some(DeedId(1)), &draft), Ok(DeedId(1)));
        assert_eq!(
            app.mark(DeedId(1)),
            Some(Mark::Count(amount(count))),
            "{on}"
        );
    }
}

/// Signed up on 2026-12-15 with the five prayers, a "Reading" deed counted in
/// pages and a "Dhikr" deed counted in times, in a copy that writes decimals.
#[allow(clippy::unwrap_used)]
fn importing() -> AppState {
    let day = WerdyDay::new(2026, 12, 15).unwrap();
    let mut app = AppState::start(&MemoryStore::default(), day, crate::starter::slot_order());
    app.write_decimals = true;
    app.toggle_set("five_prayers").unwrap();
    app.finish_first_run(Screen::Sheet);
    for (name, unit) in [("Reading", "pages"), ("Dhikr", "times")] {
        let draft = EditorDraft {
            name: name.to_owned(),
            target_enabled: true,
            target_amount: Amount::whole(20),
            target_unit: unit.to_owned(),
            ..EditorDraft::default()
        };
        let id = app.save_deed(None, &draft).unwrap();
        app.join_sign_up_window(&[id]);
    }
    app
}

fn lines(lines: &str) -> String {
    format!("WERDY IMPORT 1\n{lines}\nEND")
}

#[allow(clippy::unwrap_used)]
fn preview(app: &AppState, text: &str) -> ImportPreview {
    app.import_preview(&lines(text)).unwrap().unwrap()
}

#[test]
fn an_import_reads_a_decimal_for_a_deed_in_a_unit_that_takes_it() {
    let text = "2026-12-01 | Reading | ٢٠٫٥\n2026-12-01 | Dhikr | 0.5";
    let mut app = importing();
    let read = preview(&app, text);
    assert_eq!(read.fills.len(), 1);
    assert_eq!(read.fills[0].mark, Mark::Count(amount(2050)));
    assert_eq!(read.bad[0].reason, BadReason::NotWhole);

    app.write_decimals = false;
    let read = preview(&app, text);
    assert!(read.fills.is_empty());
    assert_eq!(read.bad[0].reason, BadReason::UnknownValue);
    assert_eq!(read.bad[1].reason, BadReason::UnknownValue);
}

#[test]
#[allow(clippy::unwrap_used)]
fn a_new_name_with_a_fraction_can_become_a_pages_deed() {
    let mut app = importing();
    let text = lines("2026-12-01 | Hifz | 0.5\n2026-12-02 | Hifz | 1.5");
    let goal = preview(&app, "2026-12-01 | Hifz | 1.5")
        .fraction_goal("Hifz")
        .unwrap();
    let mut choices = ImportChoices::default();
    choices
        .names
        .insert("Hifz".to_owned(), NameChoice::NewPagesDeed { goal });
    let written = app.apply_import_with(&text, &choices).unwrap();
    assert_eq!(written.marks, 2);
    let deed = app.data.deeds.last().unwrap();
    let target = deed.rule_on(app.today).unwrap().target.as_ref().unwrap();
    assert_eq!((target.amount(), target.unit()), (amount(150), "pages"));
    let day = WerdyDay::new(2026, 12, 1).unwrap();
    let mark = app.data.marks.get(&(deed.id, day)).map(|entry| entry.mark);
    assert_eq!(mark, Some(Mark::Count(amount(50))));
}

#[test]
#[allow(clippy::unwrap_used)]
fn the_import_prompt_asks_for_any_number_where_decimals_are_read() {
    let mut app = importing();
    let prompt = |app: &AppState, language| {
        app.import_prompt(language, ImportSource::Spreadsheet)
            .unwrap()
    };
    let english = prompt(&app, Language::English);
    assert!(
        english.contains("partial, missed, a number, or"),
        "{english}"
    );
    assert!(!english.contains("whole number"), "{english}");
    assert!(!prompt(&app, Language::Arabic).contains("رقم صحيح"));

    app.write_decimals = false;
    assert!(prompt(&app, Language::English).contains("a whole number"));
    assert!(prompt(&app, Language::Arabic).contains("رقم صحيح"));
}

#[test]
#[allow(clippy::unwrap_used)]
fn typing_the_same_amount_again_keeps_the_day_it_was_entered() {
    let logged = WerdyDay::new(2026, 12, 9).unwrap();
    let today = WerdyDay::new(2026, 12, 20).unwrap();
    for (unit, on, held, text, entered_on) in [
        ("pages", true, 550, "5.5", logged),
        ("pages", true, 550, "٥٫٥", logged),
        ("pages", true, 2000, "20", logged),
        ("pages", true, 550, "6.5", today),
        // Whole units, and every unit with the switch off, write the entry
        // again as before.
        ("times", true, 2000, "20", today),
        ("pages", false, 2000, "20", today),
    ] {
        let mut app = counted(amount(10_000), unit, Some(Mark::Count(amount(held))));
        app.write_decimals = on;
        app.today = today;
        assert!(app.type_count(DeedId(1), text), "{text}");
        let entry = app.data.marks.get(&(DeedId(1), logged)).unwrap();
        assert_eq!(entry.entered_on, entered_on, "{unit} {on} {text}");
    }
}

#[test]
#[allow(clippy::unwrap_used)]
fn a_counted_pick_takes_the_goal_of_the_corrected_lines() {
    for (first, picked) in [
        // Whole until the correction brings a fraction.
        ("1", NameChoice::NewDeed { goal: Some(1) }),
        ("0.5", NameChoice::NewPagesDeed { goal: amount(50) }),
    ] {
        let mut app = importing();
        let mut choices = ImportChoices::default();
        choices.names.insert("Hifz".to_owned(), picked);
        let fixed = lines(&format!(
            "2026-12-01 | Hifz | {first}\n2026-12-02 | Hifz | 1.5"
        ));
        app.import_reread(&fixed, &mut choices).unwrap().unwrap();
        let goal = amount(150);
        assert_eq!(
            choices.names.get("Hifz"),
            Some(&NameChoice::NewPagesDeed { goal }),
            "{first}"
        );
        let written = app.apply_import_with(&fixed, &choices).unwrap();
        assert_eq!(written.marks, 2, "{first}");
        let deed = app.data.deeds.last().unwrap();
        let target = deed.rule_on(app.today).unwrap().target.as_ref().unwrap();
        assert_eq!((target.amount(), target.unit()), (goal, "pages"));
    }
}

#[test]
#[allow(clippy::unwrap_used)]
fn a_pick_without_a_count_stays_when_a_fraction_appears() {
    for picked in [NameChoice::NewDeed { goal: None }, NameChoice::Drop] {
        let app = importing();
        let mut choices = ImportChoices::default();
        choices.names.insert("Hifz".to_owned(), picked);
        let text = lines("2026-12-01 | Hifz | 1.5");
        app.import_reread(&text, &mut choices).unwrap().unwrap();
        assert_eq!(choices.names.get("Hifz"), Some(&picked));
    }
}
