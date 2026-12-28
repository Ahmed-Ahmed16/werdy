use std::collections::BTreeMap;

use werdy_core::{
    Amount, CalendarSettings, CategoryKey, DayNote, Deed, DeedId, DeedNote, DeedRule, ExcuseCredit,
    HijriOffset, Mark, MarkEntry, NoteId, Period, Schedule, ScoreBands, SlotKey, Target, WerdyDay,
    build_report,
};
use werdy_store::{
    DeedName, Digits, MemoryStore, OwnerData, SCHEMA_VERSION, Settings, SignUpWindow, Store,
    StoreError, Theme, from_json, to_json,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn old_first_run_progress_loads_without_a_location_choice() -> TestResult {
    use werdy_store::{FirstRunProgress, LocationChoice};

    let progress: FirstRunProgress =
        serde_json::from_str(r#"{"step":"location","extra_ticks":["prayers"]}"#)?;
    assert_eq!(progress.step, "location");
    assert!(progress.extra_ticks.contains("prayers"));
    assert_eq!(progress.location_choice, LocationChoice::Undecided);
    for location_choice in [
        LocationChoice::Manual,
        LocationChoice::Fallback,
        LocationChoice::Automatic,
    ] {
        let saved = FirstRunProgress {
            location_choice,
            ..progress.clone()
        };
        assert_eq!(
            serde_json::from_str::<FirstRunProgress>(&serde_json::to_string(&saved)?)?,
            saved
        );
    }
    Ok(())
}

fn rule(slot: &str, target: Option<Target>) -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        target,
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new(slot),
    }
}

fn sample() -> Result<OwnerData, Box<dyn std::error::Error>> {
    let start = WerdyDay::new(2026, 10, 1)?;
    let later = WerdyDay::new(2026, 10, 15)?;
    let mut quran = Deed::new(DeedId(2), start, rule("morning", None));
    quran.change_rule(later, rule("morning", Some(Target::new(5, "page")?)))?;
    let fajr = Deed::new(DeedId(1), start, rule("fajr", None));

    let mut marks = BTreeMap::new();
    let mut day = start;
    for step in 0..20u32 {
        let mark = match step % 4 {
            0 => Mark::Done,
            1 => Mark::partial_without_target(),
            2 => Mark::Missed,
            _ => Mark::Count(Amount::whole(3)),
        };
        marks.insert((DeedId(1), day), MarkEntry::new(mark, day));
        marks.insert(
            (DeedId(2), day),
            MarkEntry::new(Mark::Count(Amount::whole(step % 6)), day),
        );
        day = day.next()?;
    }
    let day_notes = BTreeMap::from([(
        WerdyDay::new(2026, 10, 5)?,
        DayNote::new("ill", ExcuseCredit::Full, WerdyDay::new(2026, 10, 9)?)?,
    )]);

    Ok(OwnerData {
        setup: werdy_store::SetupState {
            chosen_sets: ["five_prayers".to_owned()].into(),
            first_run: Default::default(),
            level_group_move_handled: Default::default(),
            history_imported: true,
            sign_up_window: None,
            friday_upgrade_handled: Default::default(),
            demo_generation: None,
            first_run_complete: true,
            starter_keys: BTreeMap::from([(DeedId(1), "fajr_on_time".to_owned())]),
        },
        sync: werdy_store::SyncMeta {
            added_by: BTreeMap::from([(DeedId(1), "mentor".to_owned())]),
            cohort_locked_deeds: [DeedId(1)].into(),
            deed_keys: BTreeMap::new(),
            starter_deed_aliases: BTreeMap::new(),
        },
        seen: werdy_store::SeenState {
            dismissed_milestones: [7, 30].into(),
            celebrated_badges: Some(["record-3".to_owned()].into()),
            last_welcome_day: Some(WerdyDay::new(2026, 10, 20)?),
            streak_intro_seen: true,
            last_seen_version: None,
            streak_moment_seen: Some(WerdyDay::new(2026, 10, 18)?),
        },
        deeds: vec![fajr, quran],
        last_deed_id: 2,
        deleted_deeds: Default::default(),
        names: BTreeMap::from([
            (DeedId(1), DeedName::Key("starter-fajr-on-time".to_owned())),
            (DeedId(2), DeedName::Text("ورد القرآن".to_owned())),
        ]),
        marks,
        mark_revisions: BTreeMap::new(),
        cleared_marks: BTreeMap::new(),
        day_notes,
        note_revisions: BTreeMap::new(),
        cleared_notes: BTreeMap::new(),
        deed_notes: Vec::new(),
        deed_note_revisions: BTreeMap::new(),
        cleared_deed_notes: BTreeMap::new(),
        quran_logs: Vec::new(),
        quran_log_revisions: BTreeMap::new(),
        cleared_quran_logs: BTreeMap::new(),
        settings: Settings {
            language: "ar".to_owned(),
            theme: Theme::Dark,
            palette: palette("cream")?,
            digits: Digits::ArabicIndic,
            calendar: CalendarSettings::new(HijriOffset::PLUS_ONE),
            location: werdy_store::Location::new(
                Some("cairo".to_owned()),
                Some("EG".to_owned()),
                30.04,
                31.24,
            ),
            prayer_method: werdy_store::PrayerMethod::EgyptianGeneralAuthority,
            reminders: Default::default(),
            show_streak: false,
            quran_plan: Default::default(),
        },
    })
}

#[test]
fn save_then_load_returns_identical_data() -> TestResult {
    let data = sample()?;
    let store = MemoryStore::default();

    store.save(&data)?;

    assert_eq!(store.load()?, Some(data));
    Ok(())
}

#[test]
fn records_without_a_palette_keep_their_mode_and_use_gold() -> TestResult {
    let mut original = sample()?;
    let mut json: serde_json::Value = serde_json::from_str(&to_json(&original)?)?;
    json["settings"]
        .as_object_mut()
        .ok_or("settings missing")?
        .remove("palette");
    original.settings.palette = palette("gold")?;
    assert_eq!(from_json(&json.to_string())?, original);
    Ok(())
}

fn palette(code: &str) -> Result<werdy_store::Palette, String> {
    werdy_store::Palette::from_code(code).ok_or(format!("no {code} palette"))
}

#[test]
fn saved_green_and_gold_palettes_round_trip_with_expected_codes() -> TestResult {
    // Codes saved by earlier builds must keep loading.
    for code in ["gold", "fajr", "green", "cream", "sky", "gray"] {
        assert!(werdy_store::Palette::from_code(code).is_some(), "{code}");
    }
    for &palette in werdy_store::Palette::ALL {
        let code = palette.code();
        let mut data = sample()?;
        data.settings.palette = palette;
        let text = to_json(&data)?;
        let json: serde_json::Value = serde_json::from_str(&text)?;
        assert_eq!(json["settings"]["palette"], code);
        assert_eq!(from_json(&text)?.settings.palette, palette);
    }
    Ok(())
}

#[test]
fn theme_codes_match_the_saved_json() -> TestResult {
    for theme in Theme::ALL {
        assert_eq!(serde_json::to_value(theme)?, theme.code());
    }
    assert_eq!(Theme::ALL.len(), 3);
    Ok(())
}

#[test]
fn new_note_round_trips_through_json() -> TestResult {
    let mut data = sample()?;
    let day = WerdyDay::new(2026, 10, 5)?;
    let note = DeedNote::new(
        NoteId(10),
        day,
        "Ill after morning prayers",
        ExcuseCredit::Full,
        vec![DeedId(1)],
        day.next()?,
    )?;
    data.set_deed_note(note.id(), Some(note.clone()), 42)?;

    let loaded = from_json(&to_json(&data)?)?;
    assert_eq!(loaded.records().deed_notes, &[note]);
    assert_eq!(loaded, data);
    Ok(())
}

#[test]
fn wide_and_legacy_note_ids_keep_distinct_wire_shapes() -> TestResult {
    let wide = NoteId(u128::MAX);
    let legacy = NoteId(u64::MAX.into());
    assert_eq!(
        serde_json::to_string(&wide)?,
        "\"ffffffffffffffffffffffffffffffff\""
    );
    assert_eq!(serde_json::to_string(&legacy)?, "18446744073709551615");
    let mut records = OwnerData::default();
    records.set_deed_note(wide, None, 2)?;
    records.set_deed_note(legacy, None, 3)?;
    assert_eq!(from_json(&to_json(&records)?)?, records);
    for id in [
        "\"fffffffffffffffffffffffffffffff\"",
        "\"gggggggggggggggggggggggggggggggg\"",
        "\"0000000000000000ffffffffffffffff\"",
    ] {
        assert!(
            serde_json::from_str::<NoteId>(id).is_err(),
            "invalid id {id}"
        );
    }
    Ok(())
}

#[test]
fn old_saved_json_with_day_note_loads_and_scores_the_same() -> TestResult {
    let date = WerdyDay::new(2026, 10, 5)?;
    let data = sample()?;
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&data)?)?;
    old["schema_version"] = 13.into();
    old.as_object_mut()
        .ok_or("expected owner data")?
        .remove("deed_notes");
    let loaded = from_json(&old.to_string())?;
    let today = date.next()?;
    let score = |data: &OwnerData| werdy_core::score(&data.records(), &[date], today);
    assert_eq!(loaded.day_notes, data.day_notes);
    assert!(loaded.records().deed_notes.is_empty());
    assert_eq!(score(&loaded), score(&data));
    assert_eq!(score(&loaded)?.percent, Some(100));
    Ok(())
}

#[test]
fn starter_upgrade_markers_round_trip_and_old_saves_load() -> TestResult {
    let old = sample()?;
    let mut updated = old.clone();
    updated.setup.level_group_move_handled.insert(DeedId(2));
    updated.setup.friday_upgrade_handled.insert(DeedId(1));
    let json = to_json(&updated)?;
    assert_eq!(from_json(&json)?, updated);

    let mut legacy: serde_json::Value = serde_json::from_str(&json)?;
    let fields = legacy
        .as_object_mut()
        .ok_or("expected an owner data object")?;
    for name in ["level_group_move_handled", "friday_upgrade_handled"] {
        assert!(fields.remove(name).is_some());
    }
    assert_eq!(from_json(&legacy.to_string())?, old);
    Ok(())
}

#[test]
fn the_sign_up_window_round_trips_and_old_saves_load_without_it() -> TestResult {
    let old = sample()?;
    let mut updated = old.clone();
    updated.setup.sign_up_window = Some(SignUpWindow {
        end: WerdyDay::new(2026, 12, 15)?,
        deeds: [DeedId(1), DeedId(2), DeedId(3)].into(),
        sit_out: [(DeedId(3), [WerdyDay::new(2026, 12, 1)?].into())].into(),
    });
    let json = to_json(&updated)?;
    assert_eq!(from_json(&json)?, updated);
    assert!(!to_json(&old)?.contains("sign_up_window"));
    assert_eq!(from_json(&to_json(&old)?)?, old);

    // A save over a copy stored before setup ended keeps the window.
    let merged = werdy_store::merge_records(&old, &updated)?;
    assert_eq!(merged.setup.sign_up_window, updated.setup.sign_up_window);
    let kept = werdy_store::merge_records(&updated, &old)?;
    assert_eq!(kept.setup.sign_up_window, updated.setup.sign_up_window);

    // A set that joined later on one tab survives a save over a stored copy
    // whose window lacks it, and deeds another tab added stay in too.
    let mut joined = updated.clone();
    if let Some(window) = joined.setup.sign_up_window.as_mut() {
        window.deeds.insert(DeedId(4));
        window
            .sit_out
            .insert(DeedId(4), [WerdyDay::new(2026, 12, 2)?].into());
        window
            .sit_out
            .entry(DeedId(3))
            .or_default()
            .insert(WerdyDay::new(2026, 12, 3)?);
    }
    let mut other_tab = updated.clone();
    if let Some(window) = other_tab.setup.sign_up_window.as_mut() {
        window.deeds.insert(DeedId(5));
    }
    let merged = werdy_store::merge_records(&other_tab, &joined)?;
    let window = merged.setup.sign_up_window.ok_or("no window")?;
    assert_eq!(window.end, WerdyDay::new(2026, 12, 15)?);
    assert_eq!(window.deeds, [1, 2, 3, 4, 5].map(DeedId).into());
    assert_eq!(
        window.sit_out[&DeedId(4)],
        [WerdyDay::new(2026, 12, 2)?].into()
    );
    assert_eq!(
        window.sit_out[&DeedId(3)],
        [WerdyDay::new(2026, 12, 1)?, WerdyDay::new(2026, 12, 3)?].into()
    );
    Ok(())
}

#[test]
fn a_group_place_and_its_clock_reminder_round_trip() -> TestResult {
    let mut data = sample()?;
    let start = WerdyDay::new(2026, 10, 1)?;
    data.deeds
        .push(Deed::new(DeedId(3), start, rule("self_review", None)));
    data.last_deed_id = 3;
    data.settings.reminders.slots.insert(
        SlotKey::new("self_review"),
        werdy_store::SlotReminder::Clock(werdy_store::ClockTime::new(21, 30)?),
    );
    let loaded = from_json(&to_json(&data)?)?;
    assert_eq!(loaded, data);
    let place = loaded
        .deeds
        .iter()
        .find(|deed| deed.id == DeedId(3))
        .and_then(|deed| deed.rule_on(start))
        .map(|rule| rule.slot.clone());
    assert_eq!(place, Some(SlotKey::new("self_review")));
    Ok(())
}

#[test]
fn first_run_setup_ids_round_trip_and_old_file_defaults() -> TestResult {
    let mut data = sample()?;
    data.setup.first_run.step = "own_deeds".to_owned();
    data.setup.first_run.pending_level = Some("level_1".to_owned());
    data.setup.first_run.own_deed_ids.insert(DeedId(2));
    data.setup.first_run.setup_deed_ids.insert(DeedId(1));
    data.setup.first_run.setup_deed_ids.insert(DeedId(2));
    let json = to_json(&data)?;
    assert_eq!(from_json(&json)?.setup.first_run, data.setup.first_run);
    let mut old: serde_json::Value = serde_json::from_str(&json)?;
    old.get_mut("first_run")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or("expected first run object")?
        .remove("setup_deed_ids");
    let loaded = from_json(&old.to_string())?;
    assert!(loaded.setup.first_run.setup_deed_ids.is_empty());
    assert_eq!(
        loaded.setup.first_run.own_deed_ids,
        data.setup.first_run.own_deed_ids
    );
    old.as_object_mut()
        .ok_or("expected object")?
        .remove("first_run");
    assert_eq!(
        from_json(&old.to_string())?.setup.first_run,
        Default::default()
    );
    Ok(())
}

#[test]
fn first_run_progress_uses_stored_state_during_merge() -> TestResult {
    let mut stored = sample()?;
    stored.setup.first_run.step = "location".to_owned();
    let mut local = stored.clone();
    local.setup.first_run.step = "summary".to_owned();
    assert_eq!(
        werdy_store::merge_records(&stored, &local)?
            .setup
            .first_run
            .step,
        "location"
    );
    Ok(())
}

#[test]
fn umm_al_qura_round_trips_and_schema_eleven_still_loads() -> TestResult {
    let mut data = sample()?;
    data.settings.prayer_method = werdy_store::PrayerMethod::UmmAlQura;
    let json = to_json(&data)?;
    let mut value: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(value["schema_version"], werdy_store::SCHEMA_VERSION);
    assert_eq!(value["settings"]["prayer_method"], "umm_al_qura");
    assert_eq!(from_json(&json)?, data);
    value["schema_version"] = 11.into();
    if let Some(object) = value.as_object_mut() {
        object.remove("deed_keys");
    }
    assert_eq!(from_json(&value.to_string())?, data);
    Ok(())
}

#[test]
fn schema_ten_method_migrates_without_change() -> TestResult {
    let data = sample()?;
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&data)?)?;
    old["schema_version"] = 10.into();
    assert_eq!(from_json(&old.to_string())?, data);
    Ok(())
}

#[test]
fn older_file_loads_without_notice_history() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    old["schema_version"] = 9.into();
    let object = old.as_object_mut().ok_or("expected object")?;
    object.remove("dismissed_milestones");
    object.remove("last_welcome_day");
    let loaded = from_json(&old.to_string())?;
    assert!(loaded.seen.dismissed_milestones.is_empty());
    assert_eq!(loaded.seen.last_welcome_day, None);
    Ok(())
}

#[test]
fn a_file_from_before_badges_loads_with_no_celebrated_set() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    let object = old.as_object_mut().ok_or("expected object")?;
    object.remove("celebrated_badges");
    let loaded = from_json(&old.to_string())?;
    assert_eq!(
        loaded.seen.celebrated_badges, None,
        "None means the badges never ran here"
    );
    Ok(())
}

#[test]
fn celebrated_badges_merge_from_stale_tabs() -> TestResult {
    let mut first = sample()?;
    let mut stale = first.clone();
    first.seen.celebrated_badges = Some(["record-7".to_owned()].into());
    stale.seen.celebrated_badges = Some(["ramadan".to_owned()].into());
    let merged = werdy_store::merge_records(&first, &stale)?;
    assert_eq!(
        merged.seen.celebrated_badges,
        Some(["ramadan".to_owned(), "record-7".to_owned()].into())
    );
    stale.seen.celebrated_badges = None;
    let merged = werdy_store::merge_records(&stale, &first)?;
    assert_eq!(merged.seen.celebrated_badges, first.seen.celebrated_badges);
    Ok(())
}

#[test]
fn a_file_from_before_streak_moments_loads_with_none_seen() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    let object = old.as_object_mut().ok_or("expected object")?;
    object.remove("streak_moment_seen");
    let loaded = from_json(&old.to_string())?;
    assert_eq!(loaded.seen.streak_moment_seen, None);
    Ok(())
}

#[test]
fn the_newest_seen_streak_moment_wins_a_merge() -> TestResult {
    let mut first = sample()?;
    let mut stale = first.clone();
    first.seen.streak_moment_seen = Some(WerdyDay::new(2026, 10, 20)?);
    stale.seen.streak_moment_seen = Some(WerdyDay::new(2026, 10, 12)?);
    let merged = werdy_store::merge_records(&first, &stale)?;
    assert_eq!(
        merged.seen.streak_moment_seen,
        first.seen.streak_moment_seen
    );
    let merged = werdy_store::merge_records(&stale, &first)?;
    assert_eq!(
        merged.seen.streak_moment_seen,
        first.seen.streak_moment_seen
    );
    stale.seen.streak_moment_seen = None;
    let merged = werdy_store::merge_records(&stale, &first)?;
    assert_eq!(
        merged.seen.streak_moment_seen,
        first.seen.streak_moment_seen
    );
    Ok(())
}

#[test]
fn notice_history_merges_from_stale_tabs() -> TestResult {
    let mut first = sample()?;
    let mut stale = first.clone();
    first.seen.dismissed_milestones.insert(100);
    first.seen.last_welcome_day = Some(WerdyDay::new(2026, 10, 22)?);
    stale.seen.dismissed_milestones.insert(7);
    stale.seen.last_welcome_day = Some(WerdyDay::new(2026, 10, 21)?);
    let merged = werdy_store::merge_records(&first, &stale)?;
    assert_eq!(merged.seen.dismissed_milestones, [7, 30, 100].into());
    assert_eq!(merged.seen.last_welcome_day, first.seen.last_welcome_day);
    Ok(())
}

#[test]
fn version_eight_loads_western_digits() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    old["schema_version"] = 8.into();
    old["settings"]
        .as_object_mut()
        .ok_or("settings missing")?
        .remove("digits");
    let loaded = from_json(&old.to_string())?;
    assert_eq!(loaded.settings.digits, Digits::Western);
    Ok(())
}

#[test]
fn note_edits_and_clears_merge_across_tabs() -> TestResult {
    let store = MemoryStore::default();
    let mut first = sample()?;
    store.save(&first)?;
    let mut stale = store.load()?.ok_or("missing data")?;
    let day = WerdyDay::new(2026, 10, 6)?;
    first.set_day_note(day, Some(DayNote::new("Ill", ExcuseCredit::Half, day)?), 10);
    store.save(&first)?;
    stale.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Done, day)), 11);
    store.save(&werdy_store::merge_records(&first, &stale)?)?;
    let merged = store.load()?.ok_or("missing merged data")?;
    assert_eq!(
        merged.day_notes.get(&day).map(|note| note.credit()),
        Some(ExcuseCredit::Half)
    );
    let mut deleting = merged.clone();
    deleting.set_day_note(day, None, 12);
    let restored = werdy_store::merge_records(&deleting, &stale)?;
    assert!(!restored.day_notes.contains_key(&day));
    assert_eq!(from_json(&to_json(&restored)?)?, restored);
    Ok(())
}

#[test]
fn version_six_notes_load_without_revisions() -> TestResult {
    let original = sample()?;
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&original)?)?;
    old["schema_version"] = 6.into();
    old.as_object_mut()
        .ok_or("expected object")?
        .remove("cleared_notes");
    for note in old["day_notes"].as_array_mut().ok_or("expected notes")? {
        note.as_object_mut()
            .ok_or("expected note")?
            .remove("changed_at");
    }
    assert_eq!(from_json(&serde_json::to_string(&old)?)?, original);
    Ok(())
}

#[test]
fn both_version_seven_formats_still_load() -> TestResult {
    let original = sample()?;
    let current: serde_json::Value = serde_json::from_str(&to_json(&original)?)?;

    let mut main = current.clone();
    main["schema_version"] = 7.into();
    let main_fields = main.as_object_mut().ok_or("expected object")?;
    main_fields.remove("day_notes");
    main_fields.remove("cleared_notes");
    let mut without_notes = original.clone();
    without_notes.day_notes.clear();
    assert_eq!(from_json(&main.to_string())?, without_notes);

    let mut branch = current;
    branch["schema_version"] = 7.into();
    let branch_fields = branch.as_object_mut().ok_or("expected object")?;
    branch_fields.remove("first_run_complete");
    branch_fields.remove("chosen_sets");
    branch_fields.remove("starter_keys");
    let settings = branch_fields["settings"]
        .as_object_mut()
        .ok_or("expected settings")?;
    settings.remove("location");
    settings.remove("prayer_method");
    let mut without_first_run = original;
    without_first_run.setup.chosen_sets.clear();
    without_first_run.setup.starter_keys.clear();
    without_first_run.settings.location = None;
    without_first_run.settings.prayer_method = werdy_store::PrayerMethod::default();
    assert_eq!(from_json(&branch.to_string())?, without_first_run);
    Ok(())
}

#[test]
fn later_note_edit_wins_for_same_day() -> TestResult {
    let day = WerdyDay::new(2026, 10, 6)?;
    let mut earlier = sample()?;
    let mut later = earlier.clone();
    earlier.set_day_note(day, Some(DayNote::new("Ill", ExcuseCredit::Half, day)?), 10);
    later.set_day_note(
        day,
        Some(DayNote::new("Travelled", ExcuseCredit::Full, day)?),
        11,
    );
    let merged = werdy_store::merge_records(&earlier, &later)?;
    assert_eq!(
        merged.day_notes.get(&day).map(|note| note.credit()),
        Some(ExcuseCredit::Full)
    );
    Ok(())
}

#[test]
fn restored_archive_periods_survive_round_trip_and_version_four_still_loads() -> TestResult {
    let mut data = sample()?;
    let archived = WerdyDay::new(2026, 10, 6)?;
    let restored = WerdyDay::new(2026, 10, 9)?;
    data.deeds[0].archive(archived)?;
    data.deeds[0].restore(restored)?;
    let json = to_json(&data)?;
    assert_eq!(from_json(&json)?, data);

    let older_data = sample()?;
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&older_data)?)?;
    old["schema_version"] = 4.into();
    if let Some(deeds) = old["deeds"].as_array_mut() {
        for deed in deeds {
            if let Some(fields) = deed.as_object_mut() {
                fields.remove("past_archives");
            }
        }
    }
    assert_eq!(from_json(&serde_json::to_string(&old)?)?, older_data);
    Ok(())
}

#[test]
fn an_empty_store_loads_nothing() -> TestResult {
    assert_eq!(MemoryStore::default().load()?, None);
    Ok(())
}

#[test]
fn a_report_is_the_same_before_and_after_a_round_trip() -> TestResult {
    let data = sample()?;
    let loaded = from_json(&to_json(&data)?)?;
    let today = WerdyDay::new(2026, 10, 21)?;

    for period in [Period::ThreeDays, Period::Week, Period::Month] {
        assert_eq!(
            build_report(&loaded.records(), period, 0, today, ScoreBands::default()),
            build_report(&data.records(), period, 0, today, ScoreBands::default()),
        );
    }
    Ok(())
}

#[test]
fn corrupt_json_is_an_error() {
    for text in ["", "{", "not json", "[1, 2]", r#"{"schema_version": 1}"#] {
        assert!(
            matches!(from_json(text), Err(StoreError::Corrupt(_))),
            "{text:?} should be corrupt"
        );
    }
}

#[test]
fn invalid_values_inside_valid_json_are_an_error() -> TestResult {
    let original = to_json(&sample()?)?;
    let json = original.replace(
        "\"numerator\":1,\"denominator\":2",
        "\"numerator\":7,\"denominator\":2",
    );
    assert_ne!(json, original);

    assert!(matches!(from_json(&json), Err(StoreError::Corrupt(_))));
    Ok(())
}

#[test]
fn a_newer_schema_version_is_refused() -> TestResult {
    let json = to_json(&sample()?)?.replace(
        &format!("\"schema_version\":{SCHEMA_VERSION}"),
        "\"schema_version\":99",
    );

    assert_eq!(from_json(&json), Err(StoreError::UnsupportedVersion(99)));
    Ok(())
}

#[test]
fn location_outside_earth_is_rejected_on_load() -> TestResult {
    let json = to_json(&sample()?)?.replace(
        "\"latitude_hundredths\":3004",
        "\"latitude_hundredths\":9001",
    );
    assert!(matches!(from_json(&json), Err(StoreError::Corrupt(_))));
    Ok(())
}

#[test]
fn merge_keeps_marks_from_both_tabs() -> TestResult {
    let mut left = OwnerData::default();
    let mut right = OwnerData::default();
    let day = WerdyDay::new(2026, 10, 27)?;
    left.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Done, day)), 10);
    right.set_mark(DeedId(2), day, Some(MarkEntry::new(Mark::Missed, day)), 11);

    let merged = werdy_store::merge_records(&left, &right)?;
    assert_eq!(merged.marks.len(), 2);
    Ok(())
}

#[test]
fn later_change_wins_for_same_mark() -> TestResult {
    let mut first = OwnerData::default();
    let mut later = OwnerData::default();
    let day = WerdyDay::new(2026, 10, 27)?;
    first.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Done, day)), 10);
    later.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Missed, day)), 11);

    let merged = werdy_store::merge_records(&later, &first)?;
    assert_eq!(merged.marks[&(DeedId(1), day)].mark, Mark::Missed);
    Ok(())
}

#[test]
fn clear_survives_round_trip_and_stale_merge() -> TestResult {
    let mut stale = OwnerData::default();
    let day = WerdyDay::new(2026, 10, 27)?;
    stale.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Done, day)), 10);
    let mut cleared = stale.clone();
    cleared.set_mark(DeedId(1), day, None, 11);
    let loaded = from_json(&to_json(&cleared)?)?;

    let merged = werdy_store::merge_records(&loaded, &stale)?;
    assert!(!merged.marks.contains_key(&(DeedId(1), day)));
    assert_eq!(merged.cleared_marks.get(&(DeedId(1), day)), Some(&11));
    Ok(())
}

#[test]
fn version_one_marks_load_with_zero_revision() -> TestResult {
    let mut json: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    json["schema_version"] = 1.into();
    json["settings"]["hijri_offset"] = 1.into();
    json["settings"]
        .as_object_mut()
        .ok_or("settings is not an object")?
        .remove("calendar");
    let object = json.as_object_mut().ok_or("file is not an object")?;
    object.remove("cleared_marks");
    for mark in object["marks"]
        .as_array_mut()
        .ok_or("marks is not a list")?
    {
        mark.as_object_mut()
            .ok_or("mark is not an object")?
            .remove("changed_at");
    }

    let loaded = from_json(&json.to_string())?;
    assert_eq!(loaded.mark_revisions, BTreeMap::new());
    assert_eq!(loaded.marks, sample()?.marks);
    Ok(())
}

#[test]
fn equal_change_times_keep_stored_mark() -> TestResult {
    let day = WerdyDay::new(2026, 10, 27)?;
    let mut stored = OwnerData::default();
    let mut local = OwnerData::default();
    stored.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Done, day)), 10);
    local.set_mark(DeedId(1), day, Some(MarkEntry::new(Mark::Missed, day)), 10);

    let merged = werdy_store::merge_records(&stored, &local)?;
    assert_eq!(merged.marks[&(DeedId(1), day)].mark, Mark::Done);
    Ok(())
}

#[test]
fn two_marks_for_the_same_deed_and_day_are_an_error() -> TestResult {
    let mut value: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    let marks = value["marks"].as_array_mut().ok_or("marks is not a list")?;
    let first = marks.first().cloned().ok_or("no marks")?;
    marks.push(first);

    assert_eq!(
        from_json(&value.to_string()),
        Err(StoreError::DuplicateEntry)
    );
    Ok(())
}

#[test]
fn two_deeds_with_the_same_id_are_an_error_on_load() -> TestResult {
    let mut value: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    let deeds = value["deeds"].as_array_mut().ok_or("deeds is not a list")?;
    let first = deeds.first().cloned().ok_or("no deeds")?;
    deeds.push(first);

    assert_eq!(
        from_json(&value.to_string()),
        Err(StoreError::DuplicateEntry)
    );
    Ok(())
}

#[test]
fn the_next_deed_id_follows_the_highest_id() -> TestResult {
    assert_eq!(sample()?.next_deed_id(), DeedId(3));
    assert_eq!(OwnerData::default().next_deed_id(), DeedId(1));
    Ok(())
}

#[test]
fn deleted_highest_id_stays_reserved_after_round_trip_and_merge() -> TestResult {
    let mut data = sample()?;
    data.deleted_deeds.insert(DeedId(2));
    data.deeds.retain(|deed| deed.id != DeedId(2));
    let loaded = from_json(&to_json(&data)?)?;
    assert_eq!(loaded.next_deed_id(), DeedId(3));
    let merged = werdy_store::merge_records(&loaded, &sample()?)?;
    assert_eq!(merged.next_deed_id(), DeedId(3));
    assert!(!merged.deeds.iter().any(|deed| deed.id == DeedId(2)));
    Ok(())
}

#[test]
fn old_version_derives_issued_id_from_live_deeds() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    old["schema_version"] = 5.into();
    old.as_object_mut()
        .ok_or("file is not an object")?
        .remove("last_deed_id");
    old.as_object_mut()
        .ok_or("file is not an object")?
        .remove("deleted_deeds");
    assert_eq!(from_json(&old.to_string())?.next_deed_id(), DeedId(3));
    Ok(())
}

#[test]
fn hijri_offset_history_is_saved_and_old_settings_migrate() -> TestResult {
    let mut data = sample()?;
    let change_day = WerdyDay::new(2026, 10, 27)?;
    let past_day = change_day.previous()?;
    data.settings
        .calendar
        .change_offset(change_day, HijriOffset::new(-1)?)?;
    let saved = to_json(&data)?;
    let loaded = from_json(&saved)?;
    assert_eq!(
        loaded.settings.calendar.offset_on(past_day),
        HijriOffset::PLUS_ONE
    );
    assert_eq!(loaded.settings.calendar.offset_on(change_day).days(), -1);
    assert_eq!(loaded.settings.calendar, data.settings.calendar);

    let mut old: serde_json::Value = serde_json::from_str(&saved)?;
    old["schema_version"] = 3.into();
    old["settings"]
        .as_object_mut()
        .ok_or("settings is not an object")?
        .remove("calendar");
    old["settings"]["hijri_offset"] = (-1).into();
    let loaded = from_json(&old.to_string())?;
    assert_eq!(loaded.settings.calendar.offset_on(past_day).days(), -1);
    assert_eq!(loaded.settings.calendar.offset_on(change_day).days(), -1);

    old["settings"]
        .as_object_mut()
        .ok_or("settings is not an object")?
        .remove("hijri_offset");
    let loaded = from_json(&old.to_string())?;
    assert_eq!(
        loaded.settings.calendar.offset_on(past_day),
        HijriOffset::PLUS_ONE
    );
    Ok(())
}

#[test]
fn version_two_decimal_marks_still_load() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    old["schema_version"] = 2.into();
    old["settings"]
        .as_object_mut()
        .ok_or("settings is not an object")?
        .remove("calendar");
    let marks = old["marks"].as_array_mut().ok_or("marks is not a list")?;
    let partial = marks
        .iter_mut()
        .find_map(|record| record["entry"]["mark"].get_mut("partial"))
        .ok_or("no partial mark")?;
    *partial = serde_json::json!(0.5);
    let loaded = from_json(&old.to_string())?;
    assert_eq!(loaded.marks, sample()?.marks);
    assert_eq!(
        loaded
            .settings
            .calendar
            .offset_on(WerdyDay::new(2026, 10, 1)?),
        HijriOffset::PLUS_ONE
    );
    Ok(())
}

#[test]
fn last_seen_version_round_trips_and_old_file_defaults() -> TestResult {
    let mut data = sample()?;
    data.seen.last_seen_version = Some("0.2.0".into());
    let json = to_json(&data)?;
    assert_eq!(
        from_json(&json)?.seen.last_seen_version,
        data.seen.last_seen_version
    );
    let mut old: serde_json::Value = serde_json::from_str(&json)?;
    old["schema_version"] = 12.into();
    old.as_object_mut()
        .ok_or("expected object")?
        .remove("last_seen_version");
    assert_eq!(from_json(&old.to_string())?.seen.last_seen_version, None);
    Ok(())
}
#[test]
fn last_seen_version_merge_never_lowers_valid_version() -> TestResult {
    for (stored, local, expected) in [
        (Some("0.9.3"), Some("0.10.0"), Some("0.10.0")),
        (Some("0.10.0"), Some("0.9.3"), Some("0.10.0")),
        (Some("bad"), Some("0.2.0"), Some("0.2.0")),
        (Some("0.2.0"), Some("bad"), Some("0.2.0")),
        (Some("0.2.0"), None, Some("0.2.0")),
        (None, Some("0.2.0"), Some("0.2.0")),
    ] {
        let mut first = sample()?;
        first.seen.last_seen_version = stored.map(str::to_owned);
        let mut second = first.clone();
        second.seen.last_seen_version = local.map(str::to_owned);
        assert_eq!(
            werdy_store::merge_records(&first, &second)?
                .seen
                .last_seen_version
                .as_deref(),
            expected
        );
    }
    Ok(())
}

#[test]
fn a_once_a_week_rule_round_trips() -> TestResult {
    let mut data = sample()?;
    let weekly = DeedRule {
        schedule: Schedule::OnceAWeek,
        ..rule("any_time", None)
    };
    data.deeds[0].change_rule(WerdyDay::new(2026, 10, 20)?, weekly.clone())?;

    let loaded = from_json(&to_json(&data)?)?;

    assert_eq!(
        loaded.deeds[0].rule_on(WerdyDay::new(2026, 10, 20)?),
        Some(&weekly)
    );
    assert_eq!(loaded, data);
    Ok(())
}

#[test]
fn a_when_it_comes_up_rule_round_trips() -> TestResult {
    let mut data = sample()?;
    let comes_up = DeedRule {
        schedule: Schedule::WhenItComesUp,
        ..rule("any_time", None)
    };
    data.deeds[0].change_rule(WerdyDay::new(2026, 10, 20)?, comes_up.clone())?;

    let loaded = from_json(&to_json(&data)?)?;

    assert_eq!(
        loaded.deeds[0].rule_on(WerdyDay::new(2026, 10, 20)?),
        Some(&comes_up)
    );
    assert_eq!(loaded, data);
    Ok(())
}

#[test]
fn a_file_without_the_streak_intro_flag_loads_as_not_seen() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    let object = old.as_object_mut().ok_or("expected object")?;
    object.remove("streak_intro_seen");
    let loaded = from_json(&old.to_string())?;
    assert!(!loaded.seen.streak_intro_seen);
    Ok(())
}

#[test]
fn the_streak_intro_stays_seen_after_a_merge_from_a_stale_tab() -> TestResult {
    let mut seen = sample()?;
    let mut stale = seen.clone();
    seen.seen.streak_intro_seen = true;
    stale.seen.streak_intro_seen = false;
    assert!(
        werdy_store::merge_records(&seen, &stale)?
            .seen
            .streak_intro_seen
    );
    assert!(
        werdy_store::merge_records(&stale, &seen)?
            .seen
            .streak_intro_seen
    );
    Ok(())
}

#[test]
fn a_file_without_the_import_flag_loads_as_not_imported() -> TestResult {
    let mut old: serde_json::Value = serde_json::from_str(&to_json(&sample()?)?)?;
    let object = old.as_object_mut().ok_or("expected object")?;
    object.remove("history_imported");
    let loaded = from_json(&old.to_string())?;
    assert!(!loaded.setup.history_imported);
    Ok(())
}

#[test]
fn an_import_stays_used_after_a_merge_from_a_stale_tab() -> TestResult {
    let mut imported = sample()?;
    let mut stale = imported.clone();
    imported.setup.history_imported = true;
    stale.setup.history_imported = false;
    assert!(
        werdy_store::merge_records(&imported, &stale)?
            .setup
            .history_imported
    );
    assert!(
        werdy_store::merge_records(&stale, &imported)?
            .setup
            .history_imported
    );
    Ok(())
}
