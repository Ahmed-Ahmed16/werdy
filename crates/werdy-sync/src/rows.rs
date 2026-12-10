use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use werdy_core::{
    CalendarSettings, DayNote, Deed, DeedId, DeedNote, DeedRule, ExcuseCredit, Fraction, MarkEntry,
    NoteId, Pin, PinEvent, Weight, WerdyDay,
};
use werdy_store::{DeedName, Digits, OwnerData, Palette, Settings, Theme};

use crate::{Pending, Sync, SyncError, incoming::DeedDependency, invalid};

pub use werdy_core::MAX_NOTE_BYTES;
pub const MAX_NAME_BYTES: usize = 1024;

pub use werdy_store::DeedKey;

/// Deed metadata is one row. Rules are separate rows keyed by their start day,
/// so edits to different dated rules do not discard one another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeedRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_by: Option<String>,
    /// None means this header carries no lock update.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cohort_locked: Option<bool>,
    pub created_on: WerdyDay,
    pub archived_from: Option<WerdyDay>,
    pub past_archives: Vec<(WerdyDay, WerdyDay)>,
    pub name: Option<DeedName>,
    pub starter_key: Option<String>,
    /// Omission lets older headers leave the Friday upgrade marker intact.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub friday_upgraded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starter_edit: Option<StarterEdit>,
}

/// Fields explicitly edited on an unlocked Support starter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StarterEdit {
    pub rename: bool,
    pub archive: StarterArchiveEdit,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StarterArchiveEdit {
    Keep,
    Archive(WerdyDay),
    Restore(WerdyDay),
}

impl StarterArchiveEdit {
    fn between(previous: &DeedRow, current: &DeedRow) -> Option<Self> {
        let earlier = previous.past_archives.as_slice();
        let later = current.past_archives.as_slice();
        match (previous.archived_from, current.archived_from) {
            (before, after) if before == after && earlier == later => Some(Self::Keep),
            (None, Some(day)) if earlier == later => Some(Self::Archive(day)),
            (Some(from), None) => match later.strip_prefix(earlier)? {
                [] => Some(Self::Restore(from)),
                [(start, end)] if *start == from => Some(Self::Restore(*end)),
                _ => None,
            },
            _ => None,
        }
    }
}

pub(crate) fn capture_starter_edit(change: &mut Change, observed: &[Change], records: &OwnerData) {
    let Change::Deed { id, row: Some(row) } = change else {
        return;
    };
    if row.starter_key.is_none()
        || !id.install.starts_with(werdy_store::WATCHER_INSTALL_PREFIX)
        || !records
            .deed_keys
            .iter()
            .any(|(local, key)| key == id && !records.cohort_locked_deeds.contains(local))
    {
        return;
    }
    for previous in observed {
        if let Change::Deed {
            id: old_id,
            row: Some(old),
        } = previous
            && old_id == id
        {
            row.starter_edit = StarterArchiveEdit::between(old, row).map(|archive| StarterEdit {
                rename: old.name != row.name,
                archive,
            });
            return;
        }
    }
}

// Older apps hold cohort headers until they can enforce the lock. Keep the
// surrounding deed id visible so they can also defer its rules and marks.
fn read_deed_row<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<DeedRow>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Header {
        Cohort { cohort_deed: DeedRow },
        Ordinary(DeedRow),
    }
    Ok(
        Option::<Header>::deserialize(input)?.map(|header| match header {
            Header::Cohort { cohort_deed } => cohort_deed,
            Header::Ordinary(row) => row,
        }),
    )
}

/// Each setting has its own conflict key. Location and prayer method stay local.
/// Setup, demo identity, issued local ids and welcome notices also stay local.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Setting {
    Language(String),
    Theme(Theme),
    Palette(Palette),
    Digits(Digits),
    Calendar(CalendarSettings),
    CatchUpFactor(Fraction),
    /// Applying defaults is permanent. Only true is valid on the wire.
    CatchUpDefaultsApplied(#[serde(deserialize_with = "read_applied_catch_up_defaults")] bool),
}

fn read_applied_catch_up_defaults<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<bool, D::Error> {
    let applied = bool::deserialize(input)?;
    validate_applied_catch_up_defaults(applied).map_err(serde::de::Error::custom)?;
    Ok(applied)
}

fn validate_applied_catch_up_defaults(applied: bool) -> Result<(), &'static str> {
    if applied {
        Ok(())
    } else {
        Err("catch up defaults marker must be true")
    }
}

/// A deed note with lasting deed identities in place of local deed ids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeedNoteRow {
    pub day: WerdyDay,
    pub text: String,
    pub credit: ExcuseCredit,
    pub deeds: Vec<DeedKey>,
    pub entered_on: WerdyDay,
}

/// A whole row replacement. `None` is a lasting tombstone, never an omission.
/// Entry days are display history and do not determine conflict order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Deed {
        id: DeedKey,
        #[serde(default, deserialize_with = "read_deed_row")]
        row: Option<DeedRow>,
    },
    Rule {
        id: DeedKey,
        from_day: WerdyDay,
        rule: DeedRule,
    },
    Tune {
        id: DeedKey,
        from_day: WerdyDay,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "read_pin"
        )]
        weight: Option<Pin<Weight>>,
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "read_pin"
        )]
        catch_up: Option<Pin<bool>>,
    },
    Mark {
        id: DeedKey,
        day: WerdyDay,
        entry: Option<MarkEntry>,
    },
    Note {
        day: WerdyDay,
        note: Option<DayNote>,
    },
    DeedNote {
        id: NoteId,
        note: Option<DeedNoteRow>,
    },
    StarterDeedAlias {
        from: DeedKey,
        into: DeedKey,
    },
    Setting(Setting),
    ChosenSet {
        key: String,
        chosen: bool,
    },
}

fn read_pin<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    input: D,
) -> Result<Option<Pin<T>>, D::Error> {
    Pin::deserialize(input).map(Some)
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum RowKey {
    Deed(DeedKey),
    Rule(DeedKey, WerdyDay),
    Tune(DeedKey, WerdyDay),
    TuneEvent(u64),
    Mark(DeedKey, WerdyDay),
    Note(WerdyDay),
    DeedNote(NoteId),
    StarterDeedAlias(DeedKey),
    Setting(u8),
    ChosenSet(String),
}

impl Change {
    pub(crate) fn inherit_deed_metadata(&mut self, previous: &Self) {
        if let (
            Self::Deed { row: Some(row), .. },
            Self::Deed {
                row: Some(previous),
                ..
            },
        ) = (self, previous)
        {
            if row.cohort_locked.is_none() && row.added_by.is_none() {
                row.cohort_locked = previous.cohort_locked;
                row.added_by.clone_from(&previous.added_by);
            }
            row.friday_upgraded |= previous.friday_upgraded;
        }
    }

    pub(crate) fn deed_id(&self) -> Option<&DeedKey> {
        match self {
            Self::Deed { id, .. } | Self::Rule { id, .. } | Self::Mark { id, .. } => Some(id),
            _ => None,
        }
    }
    pub(crate) fn key(&self) -> RowKey {
        match self {
            Self::Deed { id, .. } => RowKey::Deed(id.clone()),
            Self::Rule { id, from_day, .. } => RowKey::Rule(id.clone(), *from_day),
            Self::Tune { id, from_day, .. } => RowKey::Tune(id.clone(), *from_day),
            Self::Mark { id, day, .. } => RowKey::Mark(id.clone(), *day),
            Self::Note { day, .. } => RowKey::Note(*day),
            Self::DeedNote { id, .. } => RowKey::DeedNote(*id),
            Self::StarterDeedAlias { from, .. } => RowKey::StarterDeedAlias(from.clone()),
            Self::ChosenSet { key, .. } => RowKey::ChosenSet(key.clone()),
            Self::Setting(setting) => RowKey::Setting(match setting {
                Setting::Language(_) => 0,
                Setting::Theme(_) => 1,
                Setting::Digits(_) => 2,
                Setting::Calendar(_) => 3,
                Setting::Palette(_) => 4,
                Setting::CatchUpFactor(_) => 5,
                Setting::CatchUpDefaultsApplied(_) => 6,
            }),
        }
    }
}

pub(crate) fn validate_install(install: &str) -> Result<(), SyncError> {
    if install.is_empty()
        || install.len() > 128
        || !install
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        return Err(invalid(
            "install id must be 1 to 128 ASCII letters, digits or underscores",
        ));
    }
    Ok(())
}

pub(crate) fn validate_pending(pending: &Pending) -> Result<(), SyncError> {
    validate_limits(&pending.change)?;
    validate_operation(&pending.install, pending.operation)?;
    match &pending.change {
        Change::Deed { id, .. }
        | Change::Rule { id, .. }
        | Change::Tune { id, .. }
        | Change::Mark { id, .. } => {
            validate_deed_key(id)?;
        }
        _ => {}
    }
    Ok(())
}

fn validate_deed_key(id: &DeedKey) -> Result<(), SyncError> {
    validate_install(&id.install)?;
    if id.sequence == 0 {
        return Err(invalid("deed sequence is zero"));
    }
    Ok(())
}

pub(crate) fn validate_operation(install: &str, operation: u64) -> Result<(), SyncError> {
    validate_install(install)?;
    if operation == 0 {
        return Err(invalid("operation id is zero"));
    }
    Ok(())
}

fn validate_key(key: &str, reason: &str) -> Result<(), SyncError> {
    if key.is_empty() || key.len() > 128 {
        return Err(invalid(reason));
    }
    Ok(())
}

pub(crate) fn validate_limits(change: &Change) -> Result<(), SyncError> {
    match change {
        Change::Tune {
            weight: None,
            catch_up: None,
            ..
        } => {
            return Err(invalid("tune must affect at least one field"));
        }
        Change::Setting(Setting::CatchUpDefaultsApplied(applied)) => {
            validate_applied_catch_up_defaults(*applied).map_err(invalid)?;
        }
        Change::Note {
            note: Some(note), ..
        } if note.text().len() > MAX_NOTE_BYTES => {
            return Err(invalid("note text exceeds 8192 bytes"));
        }
        Change::DeedNote { id, note } => {
            if id.0 == 0 {
                return Err(invalid("note id is zero"));
            }
            if let Some(note) = note {
                if note.text.len() > MAX_NOTE_BYTES {
                    return Err(invalid("note text exceeds 8192 bytes"));
                }
                if note.deeds.is_empty()
                    || (note.text.is_empty() && note.credit == ExcuseCredit::None)
                {
                    return Err(invalid("invalid deed note"));
                }
                for deed in &note.deeds {
                    validate_deed_key(deed)?;
                }
            }
        }
        Change::StarterDeedAlias { from, into } => {
            validate_deed_key(from)?;
            validate_deed_key(into)?;
            if from == into {
                return Err(invalid("starter deed aliases need distinct ids"));
            }
        }
        Change::Deed { row: Some(row), .. } => {
            match &row.name {
                Some(DeedName::Text(name)) if name.len() > MAX_NAME_BYTES => {
                    return Err(invalid("deed name exceeds 1024 bytes"));
                }
                Some(DeedName::Key(key)) => {
                    validate_key(key, "deed name key must be 1 to 128 bytes")?
                }
                _ => {}
            }
            if let Some(key) = &row.starter_key {
                validate_key(key, "starter key must be 1 to 128 bytes")?;
            }
        }
        Change::Rule { rule, .. } => {
            validate_key(&rule.category.0, "category key must be 1 to 128 bytes")?;
            validate_key(&rule.slot.0, "slot key must be 1 to 128 bytes")?;
            if let Some(target) = &rule.target {
                validate_key(target.unit(), "target unit key must be 1 to 128 bytes")?;
            }
        }
        Change::ChosenSet { key, .. } => {
            validate_key(key, "chosen set key must be 1 to 128 bytes")?
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn validate_capture_limits(change: &Change) -> Result<(), SyncError> {
    validate_limits(change)?;
    if let Change::DeedNote {
        note: Some(note), ..
    } = change
    {
        if note.text.contains('\0') {
            return Err(invalid("note text contains a zero character"));
        }
        let bytes =
            serde_json::to_vec(change).map_err(|_| invalid("could not encode deed note"))?;
        // Allow for the longest operation envelope and Postgres JSONB's spaces.
        let overhead = 256usize.saturating_add(note.deeds.len().saturating_mul(4));
        if bytes.len().saturating_add(overhead) > 16_384 {
            return Err(invalid("deed note exceeds sync row size"));
        }
    }
    Ok(())
}

pub(crate) fn snapshot(engine: &mut Sync, records: &OwnerData) -> Result<Vec<Change>, SyncError> {
    validate_install(&engine.install)?;
    validate_records(records)?;
    let mut snapshot = Vec::new();
    for deed in records.deeds_with_owner_rules() {
        let id = engine.wire_id(deed.id)?;
        snapshot.push(Change::Deed {
            id: id.clone(),
            row: Some(DeedRow {
                added_by: None,
                cohort_locked: None,
                created_on: deed.created_on(),
                archived_from: deed.archived_from(),
                past_archives: deed.past_archives().to_vec(),
                name: records.names.get(&deed.id).cloned(),
                starter_key: records.starter_keys.get(&deed.id).cloned(),
                friday_upgraded: records.friday_upgrade_handled.contains(&deed.id),
                starter_edit: None,
            }),
        });
        snapshot.extend(deed.rule_versions().map(|(from_day, rule)| Change::Rule {
            id: id.clone(),
            from_day,
            rule: rule.clone(),
        }));
    }
    for (&from, &into) in &records.starter_deed_aliases {
        snapshot.push(Change::StarterDeedAlias {
            from: engine.wire_id(from)?,
            into: engine.wire_id(into)?,
        });
    }
    for local in &records.deleted_deeds {
        snapshot.push(Change::Deed {
            id: engine.wire_id(*local)?,
            row: None,
        });
    }
    for ((local, day), entry) in &records.marks {
        snapshot.push(Change::Mark {
            id: engine.wire_id(*local)?,
            day: *day,
            entry: Some(*entry),
        });
    }
    for (local, day) in records.cleared_marks.keys() {
        if !records.deleted_deeds.contains(local) {
            snapshot.push(Change::Mark {
                id: engine.wire_id(*local)?,
                day: *day,
                entry: None,
            });
        }
    }
    snapshot.extend(records.day_notes.iter().map(|(day, note)| Change::Note {
        day: *day,
        note: Some(note.clone()),
    }));
    snapshot.extend(records.cleared_notes.keys().map(|day| Change::Note {
        day: *day,
        note: None,
    }));
    for note in &records.deed_notes {
        let mut deeds = note
            .source_deeds()
            .iter()
            .map(|id| engine.wire_id(*id))
            .collect::<Result<Vec<_>, _>>()?;
        deeds.sort_unstable();
        snapshot.push(Change::DeedNote {
            id: note.id(),
            note: Some(DeedNoteRow {
                day: note.day(),
                text: note.text().to_owned(),
                credit: note.credit(),
                deeds,
                entered_on: note.entered_on(),
            }),
        });
    }
    snapshot.extend(
        records
            .cleared_deed_notes
            .keys()
            .map(|id| Change::DeedNote {
                id: *id,
                note: None,
            }),
    );
    snapshot.extend(settings_snapshot(&records.settings));
    if records.catch_up_defaults_applied {
        snapshot.push(Change::Setting(Setting::CatchUpDefaultsApplied(true)));
    }
    snapshot.extend(records.chosen_sets.iter().map(|key| Change::ChosenSet {
        key: key.clone(),
        chosen: true,
    }));
    retain_removals(&mut snapshot, &engine.observed)?;
    Ok(snapshot)
}

pub(crate) fn settings_snapshot(settings: &Settings) -> Vec<Change> {
    [
        Setting::Language(settings.language.clone()),
        Setting::Theme(settings.theme),
        Setting::Palette(settings.palette),
        Setting::Digits(settings.digits),
        Setting::Calendar(settings.calendar.clone()),
        Setting::CatchUpFactor(settings.catch_up_factor),
    ]
    .into_iter()
    .map(Change::Setting)
    .collect()
}

fn validate_records(records: &OwnerData) -> Result<(), SyncError> {
    let mut ids = BTreeSet::new();
    for deed in &records.deeds {
        if !ids.insert(deed.id) || records.deleted_deeds.contains(&deed.id) {
            return Err(invalid("duplicate or deleted local deed"));
        }
    }
    if records
        .marks
        .keys()
        .any(|key| !ids.contains(&key.0) || records.cleared_marks.contains_key(key))
        || records
            .day_notes
            .keys()
            .any(|day| records.cleared_notes.contains_key(day))
    {
        return Err(invalid("orphan mark or conflicting tombstone"));
    }
    Ok(())
}

fn retain_removals(snapshot: &mut Vec<Change>, previous: &[Change]) -> Result<(), SyncError> {
    let keys: BTreeSet<_> = snapshot.iter().map(Change::key).collect();
    let live_deeds: BTreeSet<_> = snapshot
        .iter()
        .filter_map(|change| match change {
            Change::Deed { id, row: Some(_) } => Some(id.clone()),
            _ => None,
        })
        .collect();
    for old in previous.iter().filter(|old| !keys.contains(&old.key())) {
        let tombstone = match old {
            // The deed tombstone already removes its history. A separate clear
            // could reach the server even if it refuses the deed deletion.
            Change::Mark { id, .. } if !live_deeds.contains(id) => continue,
            Change::Mark { id, day, .. } => Change::Mark {
                id: id.clone(),
                day: *day,
                entry: None,
            },
            Change::Note { day, .. } => Change::Note {
                day: *day,
                note: None,
            },
            Change::DeedNote { id, .. } => Change::DeedNote {
                id: *id,
                note: None,
            },
            Change::ChosenSet { key, .. } => Change::ChosenSet {
                key: key.clone(),
                chosen: false,
            },
            Change::StarterDeedAlias { .. } => continue,
            Change::Deed { id, .. } => Change::Deed {
                id: id.clone(),
                row: None,
            },
            Change::Rule { id, .. }
                if snapshot.iter().any(
                    |row| matches!(row, Change::Deed { id: deleted, row: None } if deleted == id),
                ) =>
            {
                continue;
            }
            Change::Rule { .. } => return Err(invalid("dated rule removal is not supported")),
            Change::Tune { .. } => continue,
            Change::Setting(Setting::CatchUpDefaultsApplied(true)) => old.clone(),
            Change::Setting(_) => return Err(invalid("setting missing from snapshot")),
        };
        snapshot.push(tombstone);
    }
    Ok(())
}

pub(crate) fn project(engine: &mut Sync, records: &mut OwnerData) -> Result<(), SyncError> {
    let mut changes: Vec<_> = engine
        .accepted
        .iter()
        .map(|row| (row.pending.change.clone(), row.stamp.received_at))
        .collect();
    overlay(&mut changes, engine, records);
    project_changes(engine, records, &changes)
}

pub(crate) fn project_with_outbox(
    engine: &mut Sync,
    records: &mut OwnerData,
) -> Result<(), SyncError> {
    let mut changes: Vec<_> = engine
        .accepted
        .iter()
        .map(|row| (row.pending.change.clone(), row.stamp.received_at))
        .collect();
    overlay(&mut changes, engine, records);
    for pending in &engine.outbox {
        let change = &pending.change;
        overlay_change(
            &mut changes,
            change,
            local_change_time(change, engine, records),
        );
    }
    project_changes(engine, records, &changes)
}

fn overlay(changes: &mut Vec<(Change, u64)>, engine: &Sync, records: &OwnerData) {
    for change in &engine.local_only {
        overlay_change(changes, change, local_change_time(change, engine, records));
    }
}

fn overlay_change(changes: &mut Vec<(Change, u64)>, change: &Change, time: u64) {
    let key = change.key();
    let mut change = change.clone();
    if let Some(index) = changes.iter().position(|(row, _)| row.key() == key) {
        let (previous, _) = changes.remove(index);
        change.inherit_deed_metadata(&previous);
    }
    changes.push((change, time));
}

fn local_change_time(change: &Change, engine: &Sync, records: &OwnerData) -> u64 {
    let time = match change {
        Change::Note { day, .. } => records
            .note_revisions
            .get(day)
            .or_else(|| records.cleared_notes.get(day)),
        Change::DeedNote { id, .. } => records
            .deed_note_revisions
            .get(id)
            .or_else(|| records.cleared_deed_notes.get(id)),
        Change::Mark { id, day, .. } => engine
            .bindings
            .iter()
            .find(|binding| &binding.remote == id)
            .and_then(|binding| {
                let key = (binding.local, *day);
                records
                    .mark_revisions
                    .get(&key)
                    .or_else(|| records.cleared_marks.get(&key))
            }),
        _ => None,
    };
    time.copied().unwrap_or(0)
}

fn project_changes(
    engine: &mut Sync,
    records: &mut OwnerData,
    changes: &[(Change, u64)],
) -> Result<(), SyncError> {
    let mut ids = BTreeMap::new();
    let mut deferred = BTreeSet::new();
    let mut held_rules = BTreeSet::new();
    let mut pins = accepted_pins(engine);
    for held in &engine.held {
        match &held.dependency {
            Some(DeedDependency::Deed { id }) => {
                deferred.insert(id.clone());
            }
            Some(DeedDependency::Rule { id, from_day }) => {
                held_rules.insert((id.clone(), *from_day));
            }
            Some(DeedDependency::Mark { .. } | DeedDependency::Tune { .. }) | None => {}
        }
    }
    for (change, _) in changes {
        if let Change::Deed { id, row } = change {
            if let Some(header) = row
                && rules_deferred(changes, id, header.created_on, &held_rules)
            {
                deferred.insert(id.clone());
                continue;
            }
            deferred.remove(id);
            let local = engine.local_id(id, records)?;
            records.deed_keys.insert(local, id.clone());
            ids.insert(id.clone(), (local, row.is_some()));
            let replacement = row
                .as_ref()
                .map(|header| build_deed(local, id, header, changes).map(|deed| (deed, header)))
                .transpose()?;
            replace_deed(
                records,
                local,
                replacement,
                pins.remove(id).unwrap_or_default(),
            );
        }
    }
    records.starter_deed_aliases.clear();
    for (change, _) in changes {
        if let Change::StarterDeedAlias { from, into } = change {
            let from = engine.local_id(from, records)?;
            let into = engine.local_id(into, records)?;
            if records.deleted_deeds.contains(&from) {
                records.keep_starter_deed_alias(from, into);
            }
        }
    }
    for (change, time) in changes {
        if matches!(change, Change::Mark { id, .. } | Change::Rule { id, .. } if deferred.contains(id))
        {
            continue;
        }
        if let Change::DeedNote { id, note } = change {
            apply_deed_note(engine, records, *id, note.as_ref(), *time)?;
        } else {
            apply_row(records, change, *time, &ids)?;
        }
    }
    records.deeds.sort_by_key(|deed| deed.id);
    records.resolve_note_deeds();
    records.resolve_friday_upgrade_markers();
    engine.remember_deed_keys(records);
    validate_records(records)
}

fn accepted_pins(engine: &Sync) -> BTreeMap<DeedKey, Vec<PinEvent>> {
    let mut sorted = BTreeMap::new();
    for row in &engine.accepted {
        if let Change::Tune {
            id,
            from_day,
            weight,
            catch_up,
        } = &row.pending.change
            && let Some(by) = &row.added_by
        {
            sorted
                .entry(id.clone())
                .or_insert_with(BTreeMap::new)
                .insert(
                    row.stamp.sequence,
                    PinEvent {
                        from_day: *from_day,
                        weight: *weight,
                        catch_up: *catch_up,
                        by: by.clone(),
                        at: row.stamp.received_at,
                    },
                );
        }
    }
    sorted
        .into_iter()
        .map(|(id, events)| (id, events.into_values().collect()))
        .collect()
}

fn apply_deed_note(
    engine: &mut Sync,
    records: &mut OwnerData,
    id: NoteId,
    row: Option<&DeedNoteRow>,
    time: u64,
) -> Result<(), SyncError> {
    let replacement = if let Some(row) = row {
        let mut deeds = Vec::with_capacity(row.deeds.len());
        for remote in &row.deeds {
            let local = engine.local_id(remote, records)?;
            deeds.push(local);
        }
        Some(
            DeedNote::new(id, row.day, &row.text, row.credit, deeds, row.entered_on)
                .map_err(|error| invalid(&error.to_string()))?,
        )
    } else {
        None
    };
    records
        .replace_deed_note(id, replacement, time)
        .map_err(|error| invalid(&error.to_string()))
}

fn rules_deferred(
    changes: &[(Change, u64)],
    id: &DeedKey,
    created_on: WerdyDay,
    held_rules: &BTreeSet<(DeedKey, WerdyDay)>,
) -> bool {
    let first = changes
        .iter()
        .filter_map(|(row, _)| match row {
            Change::Rule {
                id: rule_id,
                from_day,
                ..
            } if rule_id == id => Some(*from_day),
            _ => None,
        })
        .min();
    // A readable rule before creation is invalid, so it is never deferred.
    first.is_none() || (first > Some(created_on) && held_rules.contains(&(id.clone(), created_on)))
}

fn replace_deed(
    records: &mut OwnerData,
    local: DeedId,
    replacement: Option<(Deed, &DeedRow)>,
    events: Vec<PinEvent>,
) {
    records.names.remove(&local);
    records.starter_keys.remove(&local);
    if let Some((deed, header)) = replacement {
        if let Some(locked) = header.cohort_locked {
            records.added_by.remove(&local);
            if locked {
                records.cohort_locked_deeds.insert(local);
            } else {
                records.cohort_locked_deeds.remove(&local);
            }
        }
        if let Some(watcher) = &header.added_by {
            records.added_by.insert(local, watcher.clone());
        }
        records.project_deed_pins(deed, events);
        records.deleted_deeds.remove(&local);
        if let Some(name) = &header.name {
            records.names.insert(local, name.clone());
        }
        if let Some(key) = &header.starter_key {
            records.starter_keys.insert(local, key.clone());
        }
        if header.friday_upgraded {
            records.friday_upgrade_handled.insert(local);
        }
    } else {
        records.deeds.retain(|deed| deed.id != local);
        records.owner_deeds.remove(&local);
        records.pin_events.remove(&local);
        records.added_by.remove(&local);
        records.cohort_locked_deeds.remove(&local);
        records.deleted_deeds.insert(local);
        records.marks.retain(|(id, _), _| *id != local);
        records.mark_revisions.retain(|(id, _), _| *id != local);
        records.cleared_marks.retain(|(id, _), _| *id != local);
    }
}

fn build_deed(
    local: DeedId,
    remote: &DeedKey,
    header: &DeedRow,
    changes: &[(Change, u64)],
) -> Result<Deed, SyncError> {
    let rules: BTreeMap<_, _> = changes
        .iter()
        .filter_map(|(row, _)| match row {
            Change::Rule { id, from_day, rule } if id == remote => Some((*from_day, rule.clone())),
            _ => None,
        })
        .collect();
    let mut versions = rules.into_iter();
    let (created_on, rule) = versions
        .next()
        .ok_or_else(|| invalid("deed has no initial rule"))?;
    if created_on != header.created_on {
        return Err(invalid("initial rule differs from creation day"));
    }
    let mut deed = Deed::new(local, created_on, rule);
    for (day, rule) in versions {
        deed.change_rule(day, rule)
            .map_err(|error| invalid(&error.to_string()))?;
    }
    for (start, end) in &header.past_archives {
        if end <= start {
            return Err(invalid("archive period is empty or reversed"));
        }
        deed.archive(*start)
            .map_err(|error| invalid(&error.to_string()))?;
        deed.restore(*end)
            .map_err(|error| invalid(&error.to_string()))?;
    }
    if let Some(start) = header.archived_from {
        deed.archive(start)
            .map_err(|error| invalid(&error.to_string()))?;
    }
    Ok(deed)
}

fn apply_row(
    records: &mut OwnerData,
    change: &Change,
    time: u64,
    ids: &BTreeMap<DeedKey, (DeedId, bool)>,
) -> Result<(), SyncError> {
    match change {
        Change::Mark { id, day, entry } => {
            let (local, live) = ids
                .get(id)
                .ok_or_else(|| invalid("mark references unknown deed"))?;
            if *live {
                let key = (*local, *day);
                records.marks.remove(&key);
                records.mark_revisions.remove(&key);
                records.cleared_marks.remove(&key);
                if let Some(entry) = entry {
                    records.marks.insert(key, *entry);
                    records.mark_revisions.insert(key, time);
                } else {
                    records.cleared_marks.insert(key, time);
                }
            }
        }
        Change::Rule { id, .. } if !ids.contains_key(id) => {
            return Err(invalid("rule references unknown deed"));
        }
        Change::Note { day, note } => {
            records.day_notes.remove(day);
            records.note_revisions.remove(day);
            records.cleared_notes.remove(day);
            if let Some(note) = note {
                records.day_notes.insert(*day, note.clone());
                records.note_revisions.insert(*day, time);
            } else {
                records.cleared_notes.insert(*day, time);
            }
        }
        Change::Setting(setting) => apply_setting(records, setting),
        Change::ChosenSet { key, chosen } => {
            if *chosen {
                records.chosen_sets.insert(key.clone());
            } else {
                records.chosen_sets.remove(key);
            }
        }
        _ => {}
    }
    Ok(())
}

fn apply_setting(records: &mut OwnerData, setting: &Setting) {
    match setting {
        Setting::Language(language) => records.settings.language = language.clone(),
        Setting::Theme(theme) => records.settings.theme = *theme,
        Setting::Palette(palette) => records.settings.palette = *palette,
        Setting::Digits(digits) => records.settings.digits = *digits,
        Setting::Calendar(calendar) => records.settings.calendar = calendar.clone(),
        Setting::CatchUpFactor(factor) => records.settings.catch_up_factor = *factor,
        Setting::CatchUpDefaultsApplied(applied) => records.catch_up_defaults_applied |= *applied,
    }
}
