use werdy_core::{Error, WerdyDay};
use werdy_store::{ClockTime, MemoryStore, PrayerDelay, SlotReminder, Store};

use crate::state::*;
type TestResult = Result<(), Box<dyn std::error::Error>>;

fn start(store: &dyn Store) -> Result<AppState, Error> {
    Ok(AppState::start(
        store,
        WerdyDay::new(2026, 10, 28)?,
        crate::starter::slot_order(),
    ))
}

#[test]
fn reminder_changes_survive_save_reload_and_deed_deletion() -> TestResult {
    let store = MemoryStore::default();
    let mut app = start(&store)?;
    let time = ClockTime::new(8, 30)?;
    let id = app.save_deed(
        None,
        &EditorDraft {
            name: "Read".into(),
            reminder: Some(time),
            ..Default::default()
        },
    )?;
    app.set_slot_reminder(
        SlotKey::new("asr"),
        Some(SlotReminder::Prayer {
            offset_minutes: PrayerDelay::try_from(10)?,
        }),
    );
    app.save_to(&store);
    let mut loaded = start(&store)?;
    assert_eq!(
        loaded.draft_for(id).ok_or("missing draft")?.reminder,
        Some(time)
    );
    assert_eq!(
        loaded.data.settings.reminders.slots,
        app.data.settings.reminders.slots
    );
    loaded.delete_deed_confirmed(id, true)?;
    loaded.set_slot_reminder(SlotKey::new("asr"), None);
    loaded.save_to(&store);
    let saved = start(&store)?;
    assert!(saved.data.settings.reminders.slots.is_empty());
    assert!(!saved.data.settings.reminders.deeds.contains_key(&id));
    Ok(())
}

#[test]
fn the_streak_reminder_switch_survives_a_reload_and_a_stale_save() -> TestResult {
    let store = MemoryStore::default();
    let mut first = start(&store)?;
    let mut stale = start(&store)?;
    assert!(first.data.settings.reminders.streak);
    first.set_streak_reminder(false);
    first.save_to(&store);
    assert!(!start(&store)?.data.settings.reminders.streak);
    // Another tab that never touched the switch keeps it off.
    stale.set_slot_reminder(
        SlotKey::new("asr"),
        Some(SlotReminder::Prayer {
            offset_minutes: PrayerDelay::try_from(10)?,
        }),
    );
    stale.save_to(&store);
    let loaded = start(&store)?;
    assert!(!loaded.data.settings.reminders.streak);
    assert!(
        loaded
            .data
            .settings
            .reminders
            .slots
            .contains_key(&SlotKey::new("asr"))
    );
    Ok(())
}

#[test]
fn the_streak_reminder_waits_for_a_location_and_the_isha_reminder() -> TestResult {
    use werdy_reminders::StreakReminderWait as Wait;
    let isha = || -> Result<SlotReminder, Box<dyn std::error::Error>> {
        Ok(SlotReminder::Prayer {
            offset_minutes: PrayerDelay::try_from(10)?,
        })
    };
    let store = MemoryStore::default();
    let mut app = start(&store)?;
    app.data.settings.show_streak = true;
    app.set_streak_reminder(true);
    app.data.settings.location = None;
    app.set_slot_reminder(SlotKey::new("isha"), None);
    assert_eq!(app.streak_reminder_wait(), Some(Wait::IshaReminder));
    assert!(
        !app.reminders_need_location(),
        "the default streak reminder alone does not ask for a location"
    );
    app.set_slot_reminder(SlotKey::new("isha"), Some(isha()?));
    assert_eq!(app.streak_reminder_wait(), Some(Wait::Location));
    assert!(
        app.reminders_need_location(),
        "the Isha reminder offers the location the streak line asks for"
    );
    app.data.settings.location = werdy_store::Location::new(
        Some("cairo".to_owned()),
        Some("EG".to_owned()),
        30.04,
        31.24,
    );
    assert!(app.data.settings.location.is_some());
    assert_eq!(app.streak_reminder_wait(), None);
    app.set_slot_reminder(SlotKey::new("isha"), None);
    assert_eq!(app.streak_reminder_wait(), Some(Wait::IshaReminder));
    Ok(())
}

#[test]
fn stale_save_keeps_other_reminders_and_remaps_new_deed_reminder_on_id_collision() -> TestResult {
    let store = MemoryStore::default();
    let mut first = start(&store)?;
    let mut stale = start(&store)?;
    let slot = SlotKey::new("night");
    first.set_slot_reminder(
        slot.clone(),
        Some(SlotReminder::Clock(ClockTime::new(21, 0)?)),
    );
    let first_id = first.save_deed(
        None,
        &EditorDraft {
            name: "First".into(),
            ..Default::default()
        },
    )?;
    first.save_to(&store);
    let time = ClockTime::new(9, 0)?;
    stale.save_deed(
        None,
        &EditorDraft {
            name: "Second".into(),
            reminder: Some(time),
            ..Default::default()
        },
    )?;
    stale.save_to(&store);
    let loaded = start(&store)?;
    let second_id = loaded
        .data
        .names
        .iter()
        .find_map(|(id, name)| (*name == DeedName::Text("Second".into())).then_some(*id))
        .ok_or("missing second deed")?;
    assert_ne!(first_id, second_id);
    assert_eq!(
        loaded.data.settings.reminders.deeds.get(&second_id),
        Some(&time)
    );
    assert!(!loaded.data.settings.reminders.deeds.contains_key(&first_id));
    assert!(loaded.data.settings.reminders.slots.contains_key(&slot));
    Ok(())
}

#[test]
fn select_day_clamps_to_today_and_dismisses_pending_note_prompt() -> TestResult {
    let store = MemoryStore::default();
    let today = WerdyDay::new(2026, 12, 9)?;
    let past = WerdyDay::new(2026, 12, 5)?;
    let future = WerdyDay::new(2026, 12, 12)?;
    let mut app = AppState::start(&store, today, Vec::new());
    app.pending_note_prompt = Some(NotePrompt {
        day: today,
        deed: DeedId(1),
    });

    // Selecting the day already on screen leaves the prompt alone.
    app.select_day(today);
    assert_eq!(app.viewing, today);
    assert!(app.pending_note_prompt.is_some());

    // Selecting a past day moves viewing and dismisses the pending prompt.
    app.select_day(past);
    assert_eq!(app.viewing, past);
    assert!(app.pending_note_prompt.is_none());

    // Selecting a future day clamps to today and dismisses any prompt.
    app.pending_note_prompt = Some(NotePrompt {
        day: past,
        deed: DeedId(1),
    });
    app.select_day(future);
    assert_eq!(app.viewing, today);
    assert!(app.pending_note_prompt.is_none());
    Ok(())
}
