//! Checks that the borrowing JSON writer gives the same text as the copying
//! one it replaced (#447).
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use werdy_core::{
    Amount, CategoryKey, ExcuseCredit, HalfAyahs, Mark, QuranLog, QuranLogKind, SlotKey,
};

/// The `to_json` that copied every collection into a `DataFile` before #447.
/// Kept here so the borrowing writer can be checked against it byte for byte.
fn to_json_by_copy(data: &OwnerData) -> Result<String, StoreError> {
    let file = DataFile {
        schema_version: SCHEMA_VERSION,
        added_by: data.added_by.clone(),
        cohort_locked_deeds: data.cohort_locked_deeds.clone(),
        deed_keys: data
            .deed_keys
            .iter()
            .map(|(deed_id, key)| DeedKeyEntry {
                deed_id: *deed_id,
                key: key.clone(),
            })
            .collect(),
        starter_deed_aliases: data.starter_deed_aliases.clone(),
        demo_generation: data.demo_generation.clone(),
        first_run_complete: data.first_run_complete,
        first_run: data.first_run.clone(),
        chosen_sets: data.chosen_sets.iter().cloned().collect(),
        starter_keys: data
            .starter_keys
            .iter()
            .map(|(deed_id, key)| StarterKeyEntry {
                deed_id: *deed_id,
                key: key.clone(),
            })
            .collect(),
        level_group_move_handled: data.level_group_move_handled.clone(),
        friday_upgrade_handled: data.friday_upgrade_handled.clone(),
        sign_up_window: data.sign_up_window.clone(),
        history_imported: data.history_imported,
        deeds: data.deeds.clone(),
        last_deed_id: data
            .last_deed_id
            .max(data.deeds.iter().map(|deed| deed.id.0).max().unwrap_or(0)),
        deleted_deeds: data.deleted_deeds.iter().copied().collect(),
        names: data
            .names
            .iter()
            .map(|(deed_id, name)| NameEntry {
                deed_id: *deed_id,
                name: name.clone(),
            })
            .collect(),
        marks: data
            .marks
            .iter()
            .map(|((deed_id, day), entry)| MarkRecord {
                deed_id: *deed_id,
                day: *day,
                entry: *entry,
                changed_at: data
                    .mark_revisions
                    .get(&(*deed_id, *day))
                    .copied()
                    .unwrap_or(0),
            })
            .collect(),
        cleared_marks: data
            .cleared_marks
            .iter()
            .map(|((deed_id, day), changed_at)| ClearRecord {
                deed_id: *deed_id,
                day: *day,
                changed_at: *changed_at,
            })
            .collect(),
        day_notes: data
            .day_notes
            .iter()
            .map(|(day, note)| NoteRecord {
                day: *day,
                note: note.clone(),
                changed_at: data.note_revisions.get(day).copied().unwrap_or(0),
            })
            .collect(),
        cleared_notes: data
            .cleared_notes
            .iter()
            .map(|(day, changed_at)| NoteClearRecord {
                day: *day,
                changed_at: *changed_at,
            })
            .collect(),
        deed_notes: data
            .deed_notes
            .iter()
            .map(|note| DeedNoteRecord {
                note: note.clone(),
                changed_at: data.deed_note_time(note.id()).unwrap_or(0),
            })
            .collect(),
        cleared_deed_notes: data.cleared_deed_notes.clone(),
        quran_logs: data
            .quran_logs
            .iter()
            .map(|log| QuranLogRecord {
                log: log.clone(),
                changed_at: data.quran_log_time(log.id()).unwrap_or(0),
            })
            .collect(),
        cleared_quran_logs: data.cleared_quran_logs.clone(),
        dismissed_milestones: data.dismissed_milestones.iter().copied().collect(),
        celebrated_badges: data
            .celebrated_badges
            .as_ref()
            .map(|ids| ids.iter().cloned().collect()),
        streak_moment_seen: data.streak_moment_seen,
        last_welcome_day: data.last_welcome_day,
        last_seen_version: data.last_seen_version.clone(),
        streak_intro_seen: data.streak_intro_seen,
        settings: data.settings.clone(),
    };
    serde_json::to_string(&file)
        .map_err(|error| StoreError::Corrupt(crate::Corruption::Json(error.to_string())))
}

fn rule(slot: &str) -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new(slot),
    }
}

/// Every field filled, with some revisions at zero and some missing.
fn every_field() -> OwnerData {
    let start = WerdyDay::new(2026, 10, 1).unwrap();
    let mut data = OwnerData {
        added_by: BTreeMap::from([(DeedId(1), "mentor".to_owned())]),
        cohort_locked_deeds: [DeedId(1)].into(),
        demo_generation: Some("demo-1".to_owned()),
        first_run_complete: true,
        first_run: FirstRunProgress {
            step: "summary".to_owned(),
            own_deed_ids: [DeedId(2)].into(),
            ..FirstRunProgress::default()
        },
        chosen_sets: ["five_prayers".to_owned(), "quran".to_owned()].into(),
        starter_keys: BTreeMap::from([(DeedId(1), "fajr_on_time".to_owned())]),
        level_group_move_handled: [DeedId(1)].into(),
        friday_upgrade_handled: [DeedId(2)].into(),
        deeds: vec![
            Deed::new(DeedId(1), start, rule("fajr")),
            Deed::new(DeedId(2), start, rule("morning")),
            Deed::new(DeedId(9), start, rule("night")),
        ],
        last_deed_id: 4,
        deleted_deeds: [DeedId(5)].into(),
        names: BTreeMap::from([
            (DeedId(1), DeedName::Key("starter-fajr-on-time".to_owned())),
            (DeedId(2), DeedName::Text("ورد \"القرآن\"".to_owned())),
        ]),
        dismissed_milestones: [7, 30].into(),
        celebrated_badges: Some(["record-3".to_owned()].into()),
        streak_moment_seen: Some(start),
        last_welcome_day: Some(start),
        last_seen_version: Some("0.8.5".to_owned()),
        streak_intro_seen: true,
        ..OwnerData::default()
    };
    data.deed_keys.insert(
        DeedId(1),
        DeedKey {
            install: "install_1".to_owned(),
            sequence: 3,
        },
    );
    data.keep_starter_deed_alias(DeedId(9), DeedId(1));
    let mut day = start;
    for step in 0..12_u64 {
        let mark = match step % 3 {
            0 => Mark::Done,
            1 => Mark::Missed,
            _ => Mark::Count(Amount::whole(2)),
        };
        data.set_mark(DeedId(1), day, Some(MarkEntry::new(mark, day)), step * 10);
        if step % 4 == 0 {
            data.set_mark(DeedId(2), day, None, 50 + step);
        }
        day = day.next().unwrap();
    }
    let note = DayNote::new("ill", ExcuseCredit::Full, day).unwrap();
    data.set_day_note(start, Some(note.clone()), 0);
    data.set_day_note(day, Some(note), 70);
    data.set_day_note(day.next().unwrap(), None, 80);
    let deed_note = DeedNote::new(
        NoteId(4),
        start,
        "travel",
        ExcuseCredit::Half,
        vec![DeedId(2)],
        start,
    )
    .unwrap();
    data.set_deed_note(NoteId(4), Some(deed_note), 90).unwrap();
    data.set_deed_note(NoteId(6), None, 95).unwrap();
    let log = QuranLog {
        kind: QuranLogKind::Revised,
        day: Some(start),
        ranges: HalfAyahs::new(std::iter::once(0..10)),
    };
    let entry = QuranLogEntry::new(QuranLogId(8), log, vec![DeedId(2)], start).unwrap();
    data.replace_quran_log(QuranLogId(8), Some(entry), 96)
        .unwrap();
    data.replace_quran_log(QuranLogId(9), None, 97).unwrap();
    data.settings.quran_plan.new_paused = true;
    data.settings.location = Location::new(None, Some("EG".to_owned()), 30.03, 31.47);
    data.settings
        .reminders
        .deeds
        .insert(DeedId(1), ClockTime::new(20, 0).unwrap());
    data
}

#[test]
fn borrowed_json_matches_the_copied_json() {
    for data in [OwnerData::default(), every_field()] {
        assert_eq!(to_json(&data).unwrap(), to_json_by_copy(&data).unwrap());
    }
}
