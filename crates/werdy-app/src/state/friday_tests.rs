use std::collections::BTreeSet;

use werdy_core::{
    CategoryKey, Deed, DeedId, Fraction, Mark, MarkEntry, Period, Pin, PinEvent, Schedule, Weekday,
    Weight, WerdyDay,
};
use werdy_store::{DeedName, MemoryStore, OwnerData, Store};

use super::{AppState, SaveStatus, Tap};
use crate::{
    editor_data::catalog,
    starter::{rule, slot_order},
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const OLD_ID: DeedId = DeedId(1);

#[test]
fn friday_sync_keeps_catch_up_off_after_the_dhuhr_switch() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = friday.previous()?;
    let saturday = friday.next()?;
    let mut sheet = fixture(REPLACEMENTS[2], Source::Active, friday)?;
    let mut legacy_rule = sheet.deeds[0]
        .rule_on(thursday)
        .ok_or("missing legacy Dhuhr rule")?
        .clone();
    legacy_rule.catch_up = true;
    sheet.deeds[0].change_rule(thursday, legacy_rule)?;
    let pinned_weight = Weight::new(4)?;
    sheet.project_deed_pins(
        sheet.deeds[0].clone(),
        vec![PinEvent {
            from_day: thursday,
            by: "mentor".into(),
            at: 10,
            weight: Some(Pin::Set(pinned_weight)),
            catch_up: None,
        }],
    );
    let store = MemoryStore::default();
    store.save(&sheet)?;
    let mut state = AppState::start(&store, friday, slot_order());

    state.accept_successful_sync(sheet, &store, &BTreeSet::new());

    let saved = store.load()?.ok_or("missing upgraded sheet")?;
    let source = saved.owner_deed(OLD_ID).ok_or("missing Dhuhr deed")?;
    assert!(source.rule_on(thursday).ok_or("missing old rule")?.catch_up);
    assert!(
        !source
            .rule_on(friday)
            .ok_or("missing Friday rule")?
            .catch_up
    );
    let saturday_rule = source.rule_on(saturday).ok_or("missing Saturday rule")?;
    assert!(!saturday_rule.catch_up);
    assert_eq!(saturday_rule.weight, Weight::DEFAULT);
    let projected_rule = saved.deeds[0]
        .rule_on(saturday)
        .ok_or("missing effective Saturday rule")?;
    assert_eq!(projected_rule.weight, pinned_weight);
    assert_eq!(projected_rule.schedule, saturday_rule.schedule);
    assert_eq!(
        saturday_rule.schedule,
        Schedule::EveryDay
            .without_weekday(Weekday::Friday)
            .ok_or("missing schedule")?
    );
    let replacement = saved
        .starter_keys
        .iter()
        .find_map(|(&id, key)| (key == "jumuah_opening_takbir").then_some(id))
        .and_then(|id| saved.owner_deed(id))
        .ok_or("missing Jumuah replacement")?;
    assert!(
        !replacement
            .rule_on(saturday)
            .ok_or("missing replacement rule")?
            .catch_up
    );
    assert!(saved.catch_up_defaults_applied);
    Ok(())
}

#[test]
fn friday_sync_preserves_catch_up_in_queued_owner_rules() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = friday.previous()?;
    let saturday = friday.next()?;
    let pair = REPLACEMENTS[2];
    let mut sheet = fixture(pair, Source::Active, friday)?;
    let replacement = add_catalog_deed(&mut sheet, pair.friday, thursday, false)?;
    for deed in &mut sheet.deeds {
        let mut next_rule = deed.rule_on(friday).ok_or("missing current rule")?.clone();
        next_rule.catch_up = true;
        deed.change_rule(saturday, next_rule)?;
    }
    let store = MemoryStore::default();
    store.save(&sheet)?;
    let mut state = AppState::start(&store, friday, slot_order());

    state.accept_successful_sync(sheet, &store, &BTreeSet::new());

    let saved = store.load()?.ok_or("missing upgraded sheet")?;
    for id in [OLD_ID, replacement] {
        let deed = saved.owner_deed(id).ok_or("missing Friday pair")?;
        assert!(
            deed.rule_on(saturday)
                .ok_or("missing queued rule")?
                .catch_up
        );
    }
    assert!(saved.friday_upgrade_handled.contains(&OLD_ID));
    assert!(saved.catch_up_defaults_applied);
    Ok(())
}

#[test]
fn stale_friday_selection_keeps_a_saved_saturday_catch_up_choice() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let saturday = friday.next()?;
    let store = MemoryStore::default();
    let mut sheet = fixture(REPLACEMENTS[2], Source::Active, friday)?;
    let mut legacy_rule = sheet.deeds[0]
        .rule_on(friday)
        .ok_or("missing legacy Dhuhr rule")?
        .clone();
    legacy_rule.catch_up = true;
    sheet.deeds[0].change_rule(friday, legacy_rule)?;
    store.save(&sheet)?;
    let mut stale = AppState::start(&store, friday, slot_order());
    let mut current = AppState::start(&store, saturday, slot_order());

    stale.toggle_set("quran")?;
    let weight = Weight::new(3)?;
    let mut draft = current.draft_for(OLD_ID).ok_or("missing source draft")?;
    draft.weight = weight;
    current.save_deed(Some(OLD_ID), &draft)?;
    current.save_to(&store);
    stale.save_to(&store);

    let saved = store.load()?.ok_or("missing upgraded sheet")?;
    let rule = saved
        .owner_deed(OLD_ID)
        .and_then(|source| source.rule_on(saturday))
        .ok_or("missing saved source rule")?;
    assert!(rule.catch_up);
    assert_eq!(rule.weight, weight);
    assert_eq!(
        rule.schedule,
        Schedule::EveryDay
            .without_weekday(Weekday::Friday)
            .ok_or("missing schedule")?
    );
    Ok(())
}

#[test]
fn sync_copies_only_marks_that_describe_the_friday_replacement() -> TestResult {
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let saturday = friday.next()?;
    let partial = Mark::partial_without_target();
    let mut failures = Vec::new();
    for (source, destination, mark, expected) in [
        ("dhuhr_on_time", "jumuah_prayer", Mark::Done, None),
        (
            "lv_dhuhr_congregation",
            "jumuah_prayer",
            partial,
            Some(Mark::Done),
        ),
        (
            "sunnah_after_dhuhr",
            "sunnah_after_jumuah",
            Mark::Done,
            Some(Mark::Done),
        ),
        ("sunnah_after_dhuhr", "sunnah_after_jumuah", partial, None),
        (
            "lv_dhuhr_sunnah_after",
            "sunnah_after_jumuah",
            Mark::Missed,
            Some(Mark::Missed),
        ),
        (
            "sunnah_before_dhuhr",
            "sunnah_after_jumuah",
            Mark::Done,
            None,
        ),
        (
            "dhuhr_opening_takbir",
            "jumuah_opening_takbir",
            Mark::Done,
            None,
        ),
        (
            "dhuhr_dua_before_iqama",
            "jumuah_dua_between",
            Mark::Done,
            None,
        ),
    ] {
        let store = MemoryStore::default();
        let mut data = OwnerData {
            first_run_complete: true,
            ..OwnerData::default()
        };
        let source_id = add_catalog_deed(&mut data, source, thursday.previous()?, true)?;
        store.save(&data)?;
        let mut state = AppState::start(&store, thursday, slot_order());
        state.apply_starter_rule_upgrades(&store, &BTreeSet::new());
        let mut synced = store.load()?.ok_or("missing upgraded sheet")?;
        let destination_id = synced
            .starter_keys
            .iter()
            .find_map(|(&id, key)| (key == destination).then_some(id))
            .ok_or("missing Friday replacement")?;
        let original = MarkEntry::new(mark, saturday);
        synced.set_mark(source_id, friday, Some(original), 3000);
        store.save(&synced)?;
        state.update_today(saturday);
        state.accept_successful_sync(synced.clone(), &store, &BTreeSet::new());
        let saved = store.load()?.ok_or("missing synced sheet")?;
        assert_eq!(saved.marks.get(&(source_id, friday)), Some(&original));
        let copied = saved.marks.get(&(destination_id, friday)).copied();
        let expected = expected.map(|mark| MarkEntry::new(mark, saturday));
        if copied != expected {
            failures.push(format!(
                "{source} {mark:?} copied {copied:?}, expected {expected:?}"
            ));
        }
        state.accept_successful_sync(saved.clone(), &store, &BTreeSet::new());
        assert_eq!(store.load()?.as_ref(), Some(&saved), "{source} {mark:?}");
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[test]
fn stale_unrelated_set_toggle_keeps_saved_jumuah() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = friday.previous()?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    let store = MemoryStore::default();
    let replacement = REPLACEMENTS[0];
    store.save(&fixture(replacement, Source::Active, thursday)?)?;
    let mut stale = AppState::start(&store, thursday, slot_order());
    let mut current = AppState::start(&store, thursday, slot_order());
    current.apply_starter_rule_upgrades(&store, &BTreeSet::new());
    let id = current
        .data
        .starter_keys
        .iter()
        .find_map(|(&id, key)| (key == replacement.friday).then_some(id))
        .ok_or("missing Jumuah replacement")?;
    current.update_today(next_friday);
    let mut draft = current.draft_for(id).ok_or("missing replacement draft")?;
    draft.name = "Friday at my mosque".into();
    draft.reminder = Some(werdy_store::ClockTime::new(12, 30)?);
    current.save_deed(Some(id), &draft)?;
    current.tap(id, Tap::Done);
    current.save_to(&store);
    let before = store.load()?.ok_or("missing upgraded sheet")?;

    stale.update_today(friday);
    stale.toggle_set("quran")?;
    stale.save_to(&store);

    assert_eq!(stale.save_status, SaveStatus::Saved);
    let saved = store.load()?.ok_or("missing sheet after toggle")?;
    let replacements: Vec<_> = saved
        .starter_keys
        .iter()
        .filter_map(|(&id, key)| (key == replacement.friday).then_some(id))
        .collect();
    assert_eq!(
        (replacements, read_day(&saved, replacement, friday)?),
        (vec![id], DayRead::only(replacement.friday, false))
    );
    assert_eq!(saved.names[&id], before.names[&id]);
    assert_eq!(
        saved.settings.reminders.deeds[&id],
        before.settings.reminders.deeds[&id]
    );
    assert_eq!(
        saved.marks[&(id, next_friday)],
        before.marks[&(id, next_friday)]
    );
    assert!(saved.chosen_sets.contains("quran"));
    assert_eq!(stale.data, saved);
    Ok(())
}

#[test]
fn stale_unrelated_set_toggle_preserves_newer_dhuhr_rule() -> TestResult {
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let saturday = friday.next()?;
    let monday = WerdyDay::new(2026, 12, 14)?;
    let replacement = REPLACEMENTS[0];
    for (edit_day, saved_replacement) in [(thursday, false), (monday, false), (monday, true)] {
        let store = MemoryStore::default();
        let mut sheet = fixture(replacement, Source::Active, thursday)?;
        store.save(&sheet)?;
        let mut stale = AppState::start(&store, thursday, slot_order());
        if saved_replacement {
            add_catalog_deed(&mut sheet, replacement.friday, thursday, false)?;
            store.save(&sheet)?;
        }
        let mut current = AppState::start(&store, edit_day, slot_order());

        let mut draft = current.draft_for(OLD_ID).ok_or("missing Dhuhr draft")?;
        draft.name = "Dhuhr at my mosque".into();
        draft.target_enabled = true;
        draft.target_amount = 5;
        draft.target_unit = "rakaat".into();
        if edit_day == monday {
            draft.schedule = Schedule::Weekdays([Weekday::Monday, Weekday::Friday].into());
        }
        current.save_deed(Some(OLD_ID), &draft)?;
        current.save_to(&store);
        let updated = store.load()?.ok_or("missing updated Dhuhr")?;
        let owner_dhuhr = updated
            .deeds
            .iter()
            .find(|deed| deed.id == OLD_ID)
            .ok_or("missing updated Dhuhr deed")?;

        stale.toggle_set("quran")?;
        stale.save_to(&store);

        assert_eq!(stale.save_status, SaveStatus::Saved);
        let saved = store.load()?.ok_or("missing sheet after toggle")?;
        let dhuhr = saved
            .deeds
            .iter()
            .find(|deed| deed.id == OLD_ID)
            .ok_or("missing Dhuhr deed")?;
        assert_eq!(saved.names[&OLD_ID], updated.names[&OLD_ID]);
        for day in [thursday, saturday, monday] {
            assert_eq!(
                dhuhr.rule_on(day).and_then(|rule| rule.target.as_ref()),
                owner_dhuhr
                    .rule_on(day)
                    .and_then(|rule| rule.target.as_ref()),
                "target on {day:?} after owner edit on {edit_day:?}"
            );
        }
        if edit_day == monday {
            assert_eq!(
                dhuhr.rule_on(monday).map(|rule| &rule.schedule),
                Some(&Schedule::Weekdays([Weekday::Monday].into()))
            );
        }
        let next_friday = WerdyDay::new(2026, 12, 18)?;
        for day in [friday, next_friday] {
            assert_eq!(
                read_day(&saved, replacement, day)?,
                DayRead::only(replacement.friday, false)
            );
        }
        assert!(saved.chosen_sets.contains("quran"));
    }
    Ok(())
}

#[test]
fn stale_friday_toggle_keeps_dhuhr_editable_when_saved_rule_already_skips_friday() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let store = MemoryStore::default();
    store.save(&fixture(REPLACEMENTS[0], Source::Active, friday)?)?;
    let mut stale = AppState::start(&store, friday, slot_order());
    let mut current = AppState::start(&store, friday, slot_order());
    let mut draft = current.draft_for(OLD_ID).ok_or("missing Dhuhr draft")?;
    draft.schedule = Schedule::Weekdays([Weekday::Monday].into());
    current.save_deed(Some(OLD_ID), &draft)?;
    current.save_to(&store);

    stale.toggle_set("quran")?;
    stale.save_to(&store);

    assert_eq!(stale.save_status, SaveStatus::Saved);
    draft.schedule = Schedule::Weekdays([Weekday::Tuesday].into());
    assert_eq!(stale.save_deed(Some(OLD_ID), &draft)?.id, OLD_ID);
    Ok(())
}

#[derive(Clone, Copy)]
struct Replacement {
    set: &'static str,
    source: &'static str,
    friday: &'static str,
}

const REPLACEMENTS: [Replacement; 4] = [
    Replacement {
        set: "five_prayers",
        source: "dhuhr_on_time",
        friday: "jumuah_prayer",
    },
    Replacement {
        set: "sunnah_prayers",
        source: "sunnah_before_dhuhr",
        friday: "sunnah_after_jumuah",
    },
    Replacement {
        set: "mosque_prayer",
        source: "dhuhr_opening_takbir",
        friday: "jumuah_opening_takbir",
    },
    Replacement {
        set: "with_every_prayer",
        source: "dhuhr_dua_before_iqama",
        friday: "jumuah_dua_between",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    Active,
    ActiveMarked,
    Archived,
    ArchivedMarked,
    Absent,
    Migrated,
}

impl Source {
    fn marked_today(self) -> bool {
        matches!(self, Self::ActiveMarked | Self::ArchivedMarked)
    }

    fn archived(self) -> bool {
        matches!(self, Self::Archived | Self::ArchivedMarked)
    }

    fn selected(self) -> bool {
        matches!(self, Self::Active | Self::ActiveMarked | Self::Migrated)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Automatic,
    UnrelatedToggle,
    Reselect,
}

fn add_catalog_deed(
    data: &mut OwnerData,
    key: &str,
    created: WerdyDay,
    legacy: bool,
) -> TestResult<DeedId> {
    let definition = catalog()?.deed(key).ok_or("missing starter deed")?;
    let mut deed_rule = rule(definition).ok_or("invalid starter rule")?;
    if legacy {
        deed_rule.schedule = Schedule::EveryDay;
    }
    let id = data.next_deed_id();
    data.deeds.push(Deed::new(id, created, deed_rule));
    data.names
        .insert(id, DeedName::Key(definition.name.clone()));
    data.starter_keys.insert(id, key.into());
    data.last_deed_id = id.0;
    Ok(id)
}

fn fixture(replacement: Replacement, source: Source, today: WerdyDay) -> TestResult<OwnerData> {
    let mut data = OwnerData {
        first_run_complete: true,
        ..OwnerData::default()
    };
    if source == Source::Absent {
        return Ok(data);
    }
    let created = WerdyDay::new(2026, 11, 20)?;
    let source_id = add_catalog_deed(&mut data, replacement.source, created, true)?;
    if source.selected() {
        data.chosen_sets.insert(replacement.set.into());
    }
    if source.archived() {
        data.deeds[0].archive(today)?;
    }
    let previous_friday = WerdyDay::new(2026, 12, 4)?;
    let previously_due = if source == Source::Migrated {
        let migrated = WerdyDay::new(2026, 11, 28)?;
        let definition = catalog()?
            .deed(replacement.source)
            .ok_or("missing source")?;
        data.deeds[0].change_rule(migrated, rule(definition).ok_or("invalid source rule")?)?;
        add_catalog_deed(&mut data, replacement.friday, migrated, false)?
    } else {
        source_id
    };
    data.marks.insert(
        (previously_due, previous_friday),
        MarkEntry::new(Mark::Done, previous_friday),
    );
    if source.marked_today() {
        data.marks
            .insert((source_id, today), MarkEntry::new(Mark::Done, today));
    }
    Ok(data)
}

#[derive(Debug, Default, PartialEq, Eq)]
struct DayRead {
    due: Vec<String>,
    counted: Vec<(String, bool, Fraction)>,
}

impl DayRead {
    fn only(key: &str, marked: bool) -> Self {
        Self {
            due: vec![key.into()],
            counted: vec![(
                key.into(),
                marked,
                if marked {
                    Fraction::ONE
                } else {
                    Fraction::ZERO
                },
            )],
        }
    }
}

fn read_day(data: &OwnerData, replacement: Replacement, day: WerdyDay) -> TestResult<DayRead> {
    let report = werdy_core::build_report(
        &data.records(),
        Period::Week,
        0,
        day.next()?,
        Default::default(),
    )?;
    let mut read = DayRead::default();
    for deed in &data.deeds {
        let Some(key) = data.starter_keys.get(&deed.id) else {
            continue;
        };
        if key != replacement.source && key != replacement.friday {
            continue;
        }
        if deed.is_due_on(day, &data.settings.calendar, &data.marks) {
            read.due.push(key.clone());
        }
        if let Some(entry) = report
            .per_deed_days
            .get(&deed.id)
            .and_then(|entries| entries.iter().find(|entry| entry.day == day))
        {
            read.counted.push((key.clone(), entry.marked, entry.value));
        }
    }
    Ok(read)
}

fn probes(today: WerdyDay) -> TestResult<Vec<WerdyDay>> {
    let mut day = today;
    for _ in 0..14 {
        day = day.previous()?;
    }
    let mut days = Vec::new();
    for _ in -14..=21 {
        if day <= today || day.weekday() == Weekday::Friday {
            days.push(day);
        }
        day = day.next()?;
    }
    Ok(days)
}

#[test]
fn stale_deed_name_and_reminder_edits_keep_the_saved_friday_rule() -> TestResult {
    let replacement = REPLACEMENTS[0];
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let store = MemoryStore::default();
    store.save(&fixture(replacement, Source::Active, thursday)?)?;
    let mut rename_tab = AppState::start(&store, thursday, slot_order());
    let mut reminder_tab = AppState::start(&store, thursday, slot_order());
    let mut current = AppState::start(&store, thursday, slot_order());

    current.apply_starter_rule_upgrades(&store, &BTreeSet::new());
    let mut current_draft = current.draft_for(OLD_ID).ok_or("missing upgraded draft")?;
    current_draft.reminder = Some(werdy_store::ClockTime::new(12, 30)?);
    current.save_deed(Some(OLD_ID), &current_draft)?;
    current.update_today(friday.next()?);
    current.archive_deed(OLD_ID)?;
    current.save_to(&store);
    assert_eq!(current.save_status, SaveStatus::Saved);

    let mut rename = rename_tab.draft_for(OLD_ID).ok_or("missing stale draft")?;
    rename.name = "My Dhuhr prayer".into();
    rename_tab.save_deed(Some(OLD_ID), &rename)?;
    rename_tab.save_to(&store);
    assert_eq!(rename_tab.save_status, SaveStatus::Saved);
    let renamed = store.load()?.ok_or("missing renamed sheet")?;
    assert_eq!(
        read_day(&renamed, replacement, friday)?.due,
        [replacement.friday]
    );
    assert_eq!(renamed.deeds, current.data.deeds);
    assert_eq!(
        renamed.settings.reminders.deeds.get(&OLD_ID).copied(),
        current_draft.reminder
    );

    let mut reminder = reminder_tab
        .draft_for(OLD_ID)
        .ok_or("missing stale draft")?;
    reminder.reminder = Some(werdy_store::ClockTime::new(12, 45)?);
    reminder_tab.save_deed(Some(OLD_ID), &reminder)?;
    reminder_tab.save_to(&store);
    assert_eq!(reminder_tab.save_status, SaveStatus::Saved);
    let saved = store.load()?.ok_or("missing sheet after reminder edit")?;
    assert_eq!(saved.deeds, current.data.deeds);
    assert!(saved.friday_upgrade_handled.contains(&OLD_ID));
    assert_eq!(saved.names[&OLD_ID], DeedName::Text(rename.name));
    assert_eq!(
        saved.settings.reminders.deeds.get(&OLD_ID).copied(),
        reminder.reminder
    );
    Ok(())
}

#[test]
fn restoring_friday_to_dhuhr_on_upgrade_day_survives_the_next_sync() -> TestResult {
    let replacement = REPLACEMENTS[0];
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let store = MemoryStore::default();
    store.save(&fixture(replacement, Source::Active, thursday)?)?;
    let mut state = AppState::start(&store, thursday, slot_order());
    state.apply_starter_rule_upgrades(&store, &BTreeSet::new());
    assert_eq!(state.save_status, SaveStatus::Saved);
    assert_eq!(
        read_day(&state.data, replacement, friday)?.due,
        [replacement.friday]
    );

    let mut draft = state.draft_for(OLD_ID).ok_or("missing Dhuhr draft")?;
    draft.schedule = Schedule::EveryDay;
    state.save_deed(Some(OLD_ID), &draft)?;
    draft.name = "My Dhuhr prayer".into();
    state.save_deed(Some(OLD_ID), &draft)?;
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);

    let mut resumed = AppState::start(&store, thursday, slot_order());
    let saved = store.load()?.ok_or("missing sheet")?;
    resumed.accept_successful_sync(saved, &store, &BTreeSet::new());
    assert_eq!(resumed.save_status, SaveStatus::Saved);
    assert_eq!(
        read_day(&resumed.data, replacement, friday)?.due,
        [replacement.source, replacement.friday]
    );
    assert_eq!(resumed.data.names[&OLD_ID], DeedName::Text(draft.name));
    Ok(())
}

#[test]
fn friday_upgrade_and_set_selection_preserve_due_days_and_reports() -> TestResult {
    let mut failures = Vec::new();
    for replacement in REPLACEMENTS {
        for date in [10, 11, 12, 16] {
            let today = WerdyDay::new(2026, 12, date)?;
            for source in [
                Source::Active,
                Source::ActiveMarked,
                Source::Archived,
                Source::ArchivedMarked,
                Source::Absent,
                Source::Migrated,
            ] {
                for trigger in [
                    Trigger::Automatic,
                    Trigger::UnrelatedToggle,
                    Trigger::Reselect,
                ] {
                    let context = format!(
                        "{} {:?} {source:?} {trigger:?}",
                        replacement.source,
                        today.date_parts()
                    );
                    for failure in check_case(replacement, today, source, trigger)
                        .map_err(|error| format!("{context}: {error}"))?
                    {
                        failures.push(format!("{context} {failure}"));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    Ok(())
}

#[test]
fn restoring_marked_friday_dhuhr_keeps_existing_jumuah_history() -> TestResult {
    let replacement = REPLACEMENTS[0];
    let friday = WerdyDay::new(2026, 12, 11)?;
    let last_friday = WerdyDay::new(2026, 12, 4)?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    let future_edit = WerdyDay::new(2026, 12, 25)?;
    let created = last_friday.previous()?;
    let mut before = fixture(replacement, Source::ArchivedMarked, friday)?;
    before.deeds[0].restore(friday)?;
    before.deeds[0].archive(created)?;
    before.chosen_sets.insert("mosque_prayer".into());
    let jumuah = add_catalog_deed(&mut before, replacement.friday, created, false)?;
    let original_jumuah = before.deeds.last_mut().ok_or("missing Jumuah deed")?;
    let mut future_rule = original_jumuah
        .rule_on(future_edit)
        .ok_or("missing Jumuah rule")?
        .clone();
    future_rule.category = CategoryKey::new("personal");
    original_jumuah.change_rule(future_edit, future_rule.clone())?;
    before.marks.insert(
        (jumuah, last_friday),
        MarkEntry::new(Mark::Done, last_friday),
    );

    let store = MemoryStore::default();
    store.save(&before)?;
    let mut state = AppState::start(&store, friday, slot_order());
    state.toggle_set(replacement.set)?;
    state.save_to(&store);
    let saved = store.load()?.ok_or("set toggle did not save")?;
    state.accept_successful_sync(saved.clone(), &store, &BTreeSet::new());
    for (stage, data) in [("before sync", &saved), ("after sync", &state.data)] {
        assert_eq!(data.marks, before.marks, "{stage}");
        assert_eq!(
            read_day(data, replacement, last_friday)?,
            read_day(&before, replacement, last_friday)?,
            "{stage}"
        );
        assert_eq!(
            read_day(data, replacement, friday)?,
            DayRead::only(replacement.source, true),
            "{stage}"
        );
        assert_eq!(
            read_day(data, replacement, next_friday)?,
            DayRead::only(replacement.friday, false),
            "{stage}"
        );
        let restored_jumuah = data
            .deeds
            .iter()
            .find(|deed| deed.id == jumuah)
            .ok_or("existing Jumuah deed missing")?;
        assert_eq!(restored_jumuah.created_on(), created, "{stage}");
        assert_eq!(
            restored_jumuah.rule_on(future_edit),
            Some(&future_rule),
            "{stage}"
        );
    }
    Ok(())
}

#[test]
fn syncing_restored_friday_dhuhr_preserves_jumuah_and_any_dhuhr_mark() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = friday.previous()?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    let replacement = Replacement {
        source: "dhuhr_congregation",
        ..REPLACEMENTS[0]
    };
    for mark_dhuhr in [false, true] {
        let mut data = fixture(REPLACEMENTS[0], Source::Active, thursday)?;
        let created = data.deeds[0].created_on();
        let dhuhr = add_catalog_deed(&mut data, replacement.source, created, true)?;
        data.deeds
            .last_mut()
            .ok_or("missing Dhuhr deed")?
            .archive(thursday)?;
        let level_dhuhr = add_catalog_deed(&mut data, "lv_dhuhr_congregation", created, true)?;
        data.deeds
            .last_mut()
            .ok_or("missing level Dhuhr deed")?
            .archive(thursday)?;
        let store = MemoryStore::default();
        store.save(&data)?;
        let mut state = AppState::start(&store, thursday, slot_order());
        state.apply_starter_rule_upgrades(&store, &BTreeSet::new());
        let jumuah = state
            .data
            .starter_keys
            .iter()
            .find_map(|(&id, key)| (key == replacement.friday).then_some(id))
            .ok_or("missing Jumuah deed")?;

        state.update_today(friday);
        state.tap(jumuah, Tap::Done);
        state.restore_deed(dhuhr)?;
        if mark_dhuhr {
            state.restore_deed(level_dhuhr)?;
            state.tap(dhuhr, Tap::Done);
        }
        state.save_to(&store);
        let saved = store.load()?.ok_or("restore did not save")?;
        let marks = saved.marks.clone();
        state.accept_successful_sync(saved, &store, &BTreeSet::new());

        let mut expected = DayRead::only(replacement.friday, true);
        if mark_dhuhr {
            expected.due.insert(0, replacement.source.into());
            expected
                .counted
                .insert(0, (replacement.source.into(), true, Fraction::ONE));
        }
        assert_eq!(state.data.marks, marks);
        assert_eq!(read_day(&state.data, replacement, friday)?, expected);
        assert_eq!(
            read_day(&state.data, replacement, next_friday)?,
            DayRead::only(replacement.friday, false),
        );

        state.update_today(friday.next()?);
        let sources = crate::starter::fard_prayer_sources(&state.data);
        let report = state.report()?;
        assert!(
            !report
                .per_deed_days
                .get(&level_dhuhr)
                .is_some_and(|days| { days.iter().any(|entry| entry.day == friday) })
        );
        let grid = werdy_core::prayer_grid(&report, &sources, &[friday])?;
        let row = grid
            .iter()
            .find(|row| row.prayer.0 == "dhuhr")
            .ok_or("missing Dhuhr row")?;
        // The first due congregation deed in catalog order supplies the grid cell.
        assert_eq!(
            row.days[0].deed_id,
            Some(if mark_dhuhr { dhuhr } else { jumuah })
        );
        assert_eq!(row.days[0].dot, werdy_core::DayDot::Done);
    }
    Ok(())
}

fn check_case(
    replacement: Replacement,
    today: WerdyDay,
    source: Source,
    trigger: Trigger,
) -> TestResult<Vec<String>> {
    let before = fixture(replacement, source, today)?;
    let store = MemoryStore::default();
    store.save(&before)?;
    let mut state = AppState::start(&store, today, slot_order());
    let mut failures = Vec::new();
    match trigger {
        Trigger::Automatic => state.apply_starter_rule_upgrades(&store, &BTreeSet::new()),
        Trigger::UnrelatedToggle => state.toggle_set("quran")?,
        Trigger::Reselect => {
            if source.selected() {
                state.toggle_set(replacement.set)?;
            }
            state.toggle_set(replacement.set)?;
        }
    }
    let stage = if trigger == Trigger::Automatic {
        "automatic"
    } else {
        "before sync"
    };
    let checks = Checks {
        replacement,
        source,
        trigger,
        today,
        before: &before,
    };
    failures.extend(checks.verify(&state.data, stage)?);
    if trigger != Trigger::Automatic {
        state.save_to(&store);
        let saved = store.load()?.ok_or("set toggle did not save")?;
        state.accept_successful_sync(saved, &store, &BTreeSet::new());
        failures.extend(checks.verify(&state.data, "after sync")?);
    }
    if state.save_status != SaveStatus::Saved {
        failures.push(format!("save status {:?}", state.save_status));
    }
    Ok(failures)
}

struct Checks<'a> {
    replacement: Replacement,
    source: Source,
    trigger: Trigger,
    today: WerdyDay,
    before: &'a OwnerData,
}

impl Checks<'_> {
    fn verify(&self, data: &OwnerData, stage: &str) -> TestResult<Vec<String>> {
        let reselected = self.trigger == Trigger::Reselect;
        let activated = self.source.selected() || reselected;
        let preserve_open_friday = self.today.weekday() == Weekday::Friday
            && match self.trigger {
                Trigger::Automatic | Trigger::UnrelatedToggle => self.source.selected(),
                Trigger::Reselect => self.source.marked_today(),
            };
        let cutover = if self.source == Source::Migrated {
            Some(WerdyDay::new(2026, 11, 28)?)
        } else if !activated {
            None
        } else if preserve_open_friday {
            Some(self.today.next()?)
        } else {
            Some(self.today)
        };
        let existing = self.source != Source::Absent;
        let expected_source_created = if existing {
            Some(WerdyDay::new(2026, 11, 20)?)
        } else {
            reselected.then_some(self.today)
        };
        let deeds = |key: &'static str| {
            data.deeds.iter().filter(move |deed| {
                data.starter_keys
                    .get(&deed.id)
                    .is_some_and(|value| value == key)
            })
        };
        let old = deeds(self.replacement.source).next();
        let replacement_dates: Vec<_> = deeds(self.replacement.friday)
            .map(Deed::created_on)
            .collect();
        let expected_replacement_dates: Vec<_> = cutover.into_iter().collect();
        let actual_source_created = old.map(Deed::created_on);
        let source_version = old.and_then(|deed| deed.rule_versions().last().map(|(day, _)| day));
        let expected_source_version = cutover.or(expected_source_created);
        let mut failures = Vec::new();
        if actual_source_created != expected_source_created
            || existing && old.is_some_and(|deed| deed.id != OLD_ID)
        {
            failures.push(format!("source creation {actual_source_created:?}, expected {expected_source_created:?} and original ID when present"));
        }
        if source_version != expected_source_version {
            failures.push(format!(
                "source rule version {source_version:?}, expected {expected_source_version:?}"
            ));
        }
        if replacement_dates != expected_replacement_dates {
            failures.push(format!("replacement creation {replacement_dates:?}, expected {expected_replacement_dates:?}"));
        }
        if old.is_some_and(|deed| deed.is_archived_on(self.today))
            != (self.source.archived() && !reselected)
        {
            failures.push("unexpected archive state".into());
        }
        if self.before.marks != data.marks {
            failures.push("existing marks changed".into());
        }
        for day in probes(self.today)? {
            let expected = if day < self.today {
                read_day(self.before, self.replacement, day)?
            } else if !activated {
                // A mark on an archived deed stays stored and counts only after restoration.
                DayRead::default()
            } else if day.weekday() == Weekday::Friday && cutover.is_some_and(|start| day >= start)
            {
                DayRead::only(self.replacement.friday, false)
            } else {
                DayRead::only(
                    self.replacement.source,
                    day == self.today && self.source.marked_today(),
                )
            };
            let actual = read_day(data, self.replacement, day)?;
            if actual != expected {
                failures.push(format!(
                    "{:?} due and report {actual:?}, expected {expected:?}",
                    day.date_parts()
                ));
            }
        }
        Ok(failures
            .into_iter()
            .map(|failure| format!("{stage}: {failure}"))
            .collect())
    }
}
