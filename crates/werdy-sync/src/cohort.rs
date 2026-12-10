//! Cohorts (decision 0053). Pure types and rules, no network.
//!
//! A cohort watcher (Support) writes deeds, rules and notes into a student's
//! stream, never marks and never a delete. [`WatcherOps`] builds those
//! operations and [`check_watcher_batch`] refuses anything else before it
//! leaves the phone. The server checks the same rules again.

use std::collections::BTreeMap;

use serde::Deserialize;
use werdy_core::{DayBoundaryPlan, DayNote, DeedNote, DeedRule, Pin, Weight, WerdyDay};

use crate::rows::{self, Change, DeedKey, DeedNoteRow, DeedRow};
use crate::{Pending, SyncError, invalid};

pub use werdy_store::WATCHER_INSTALL_PREFIX;

/// A person in a cohort listing. The email may be missing.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CohortPerson {
    pub id: String,
    pub email: Option<String>,
}

/// A student a watcher follows. Unknown fields from a newer server are ignored (0052).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CohortStudent {
    pub id: String,
    pub email: Option<String>,
    pub created_at: u64,
}

/// A cohort the caller watches, with its watchers and students.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Cohort {
    pub id: String,
    pub name: String,
    pub watchers: Vec<CohortPerson>,
    pub students: Vec<CohortStudent>,
}

/// Flag rule inputs at the time a watcher loaded the cohort dashboard.
#[derive(Clone, Debug, Deserialize)]
pub struct CohortFlagContext {
    pub under_logged_percent: u8,
    pub flag_run_days: u16,
    pub now_ms: i64,
    pub plans: BTreeMap<String, DayBoundaryPlan>,
}

/// The student's own view: the cohort name and its watchers, read only.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MyCohort {
    pub id: String,
    pub name: String,
    pub watchers: Vec<CohortPerson>,
}

/// A fresh namespace for one watcher session. Keep the original operations
/// when retrying a request so the server can recognize the retry.
#[derive(Debug)]
pub struct WatcherOps {
    install: String,
    next: u64,
}

impl WatcherOps {
    pub fn new() -> Result<Self, SyncError> {
        let mut nonce = [0_u8; 16];
        getrandom::getrandom(&mut nonce)
            .map_err(|_| SyncError::Backend("watcher session randomness unavailable".into()))?;
        let suffix = u128::from_be_bytes(nonce);
        Ok(Self {
            install: format!("{WATCHER_INSTALL_PREFIX}{suffix:032x}"),
            next: 1,
        })
    }

    pub fn install(&self) -> &str {
        &self.install
    }

    fn take(&mut self) -> Result<u64, SyncError> {
        let n = self.next;
        self.next = n.checked_add(1).ok_or(SyncError::Exhausted)?;
        Ok(n)
    }

    fn pending(&mut self, mut change: Change) -> Result<Pending, SyncError> {
        if let Change::Deed { row: Some(row), .. } = &mut change {
            row.added_by = None;
            row.cohort_locked = None;
        }
        Ok(Pending {
            install: self.install.clone(),
            operation: self.take()?,
            change,
        })
    }

    /// A fresh id for a new deed.
    pub fn new_deed_key(&mut self) -> Result<DeedKey, SyncError> {
        Ok(DeedKey {
            install: self.install.clone(),
            sequence: self.take()?,
        })
    }

    /// Adds a deed with its first rule.
    pub fn add_deed(
        &mut self,
        id: &DeedKey,
        row: DeedRow,
        from_day: WerdyDay,
        rule: DeedRule,
    ) -> Result<Vec<Pending>, SyncError> {
        if from_day != row.created_on {
            return Err(invalid("first rule must start on the creation day"));
        }
        let deed = self.pending(Change::Deed {
            id: id.clone(),
            row: Some(row),
        })?;
        let rule = self.pending(Change::Rule {
            id: id.clone(),
            from_day,
            rule,
        })?;
        Ok(vec![deed, rule])
    }

    /// A new rule from `from_day` on. Past days keep their old rule (0020).
    pub fn edit_rule(
        &mut self,
        id: &DeedKey,
        from_day: WerdyDay,
        rule: DeedRule,
    ) -> Result<Pending, SyncError> {
        self.pending(Change::Rule {
            id: id.clone(),
            from_day,
            rule,
        })
    }

    /// Pins or releases one or both fields for a single student.
    pub fn tune_deed(
        &mut self,
        id: &DeedKey,
        from_day: WerdyDay,
        weight: Option<Pin<Weight>>,
        catch_up: Option<Pin<bool>>,
    ) -> Result<Pending, SyncError> {
        let change = Change::Tune {
            id: id.clone(),
            from_day,
            weight,
            catch_up,
        };
        rows::validate_limits(&change)?;
        self.pending(change)
    }

    /// Replaces the deed header, for a new name for example.
    pub fn edit_deed(&mut self, id: &DeedKey, row: DeedRow) -> Result<Pending, SyncError> {
        self.pending(Change::Deed {
            id: id.clone(),
            row: Some(row),
        })
    }

    /// Archives from `from_day`. A watcher never deletes.
    pub fn archive(
        &mut self,
        id: &DeedKey,
        mut row: DeedRow,
        from_day: WerdyDay,
    ) -> Result<Pending, SyncError> {
        row.archived_from = Some(from_day);
        self.edit_deed(id, row)
    }

    /// Writes a day note. Only for one student: a cohort wide push refuses notes.
    pub fn note(&mut self, day: WerdyDay, note: DayNote) -> Result<Pending, SyncError> {
        self.pending(Change::Note {
            day,
            note: Some(note),
        })
    }

    /// Writes a note for one student using the keys from that student's sheet.
    pub fn deed_note(
        &mut self,
        note: &DeedNote,
        mut deeds: Vec<DeedKey>,
    ) -> Result<Pending, SyncError> {
        deeds.sort_unstable();
        if deeds.len() != note.source_deeds().len()
            || deeds.windows(2).any(|pair| pair[0] == pair[1])
        {
            return Err(invalid("a deed note must name each covered deed once"));
        }
        let change = Change::DeedNote {
            id: note.id(),
            note: Some(DeedNoteRow {
                day: note.day(),
                text: note.text().to_owned(),
                credit: note.credit(),
                deeds,
                entered_on: note.entered_on(),
            }),
        };
        rows::validate_capture_limits(&change)?;
        self.pending(change)
    }
}

/// Refuses what a watcher may not write: marks, settings, a delete of a deed or
/// a note, an install that is not a cohort install, or a deed id of the student.
pub fn check_watcher_batch(batch: &[Pending]) -> Result<(), SyncError> {
    if batch.len() > 256 {
        return Err(invalid("watcher batch exceeds 256 operations"));
    }
    let has_tune = batch
        .iter()
        .any(|pending| matches!(pending.change, Change::Tune { .. }));
    if has_tune
        && batch.iter().any(|pending| {
            matches!(
                pending.change,
                Change::Note { .. } | Change::DeedNote { .. }
            )
        })
    {
        return Err(invalid("tunes and notes need separate batches"));
    }
    for pending in batch {
        rows::validate_pending(pending)?;
        if !pending.install.starts_with(WATCHER_INSTALL_PREFIX)
            || pending.install == "cohort_server"
        {
            return Err(invalid("watcher operations use a cohort install"));
        }
        match &pending.change {
            Change::Deed { row: Some(row), .. }
                if row.added_by.is_some() || row.cohort_locked.is_some() =>
            {
                return Err(invalid("deed author and lock are supplied by the server"));
            }
            Change::Deed { row: None, .. } => {
                return Err(invalid("a watcher can not delete a deed, archive it"));
            }
            Change::Note { note: None, .. } | Change::DeedNote { note: None, .. } => {
                return Err(invalid("a watcher can not delete a note"));
            }
            Change::Mark { .. } => return Err(invalid("a watcher can not write marks")),
            Change::StarterDeedAlias { .. } => {
                return Err(invalid("a watcher can not merge deeds"));
            }
            Change::Setting(_) | Change::ChosenSet { .. } => {
                return Err(invalid("a watcher can not write settings"));
            }
            Change::Deed { id, .. } | Change::Rule { id, .. }
                if !id.install.starts_with(WATCHER_INSTALL_PREFIX) =>
            {
                return Err(invalid("a watcher can not touch the student's own deeds"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Notes and pins belong to one student, so a cohort wide batch holds deeds and rules only.
pub fn check_cohort_batch(batch: &[Pending]) -> Result<(), SyncError> {
    check_watcher_batch(batch)?;
    if batch.iter().any(|pending| {
        matches!(
            pending.change,
            Change::Note { .. } | Change::DeedNote { .. }
        )
    }) {
        return Err(invalid("notes belong to one student"));
    }
    if batch
        .iter()
        .any(|pending| matches!(pending.change, Change::Tune { .. }))
    {
        return Err(invalid("pins belong to one student"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use werdy_core::{CategoryKey, ExcuseCredit, Schedule, SlotKey, Weight};

    fn day(n: i64) -> WerdyDay {
        WerdyDay::from_unix_days(n).unwrap()
    }
    fn rule() -> DeedRule {
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new("fajr"),
            weight: Weight::DEFAULT,
            catch_up: true,
        }
    }
    #[test]
    fn editing_a_pulled_header_preserves_friday_marker_and_drops_server_metadata() {
        let mut ops = ops();
        let id = ops.new_deed_key().unwrap();
        let mut header = row();
        header.added_by = Some("mentor".to_owned());
        header.cohort_locked = Some(true);
        header.friday_upgraded = true;
        let mut pending = ops.edit_deed(&id, header).unwrap();
        let encoded = serde_json::to_value(&pending).unwrap();
        assert!(encoded.pointer("/change/Deed/row/added_by").is_none());
        assert!(encoded.pointer("/change/Deed/row/cohort_locked").is_none());
        assert_eq!(encoded["change"]["Deed"]["row"]["friday_upgraded"], true);

        if let Change::Deed { row: Some(row), .. } = &mut pending.change {
            row.cohort_locked = Some(false);
        }
        assert!(check_watcher_batch(&[pending]).is_err());
    }

    fn row() -> DeedRow {
        DeedRow {
            added_by: None,
            cohort_locked: None,
            created_on: day(20754),
            archived_from: None,
            past_archives: vec![],
            name: None,
            starter_key: None,
            friday_upgraded: false,
            starter_edit: None,
        }
    }
    fn ops() -> WatcherOps {
        WatcherOps::new().unwrap()
    }

    #[test]
    fn separate_watcher_sessions_have_distinct_operation_namespaces() {
        assert_ne!(ops().install(), ops().install());
    }

    #[test]
    fn install_starts_with_the_cohort_prefix_and_has_no_dashes() {
        let ops = ops();
        let suffix = ops.install().strip_prefix(WATCHER_INSTALL_PREFIX).unwrap();
        assert_eq!(suffix.len(), 32);
        assert!(suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    }

    #[test]
    fn operation_numbers_never_repeat() {
        let mut ops = ops();
        let id = ops.new_deed_key().unwrap();
        let batch = ops.add_deed(&id, row(), day(20754), rule()).unwrap();
        let note = ops
            .note(
                day(20754),
                DayNote::new("well done", ExcuseCredit::None, day(20755)).unwrap(),
            )
            .unwrap();
        let mut numbers: Vec<u64> = batch.iter().map(|p| p.operation).collect();
        numbers.push(note.operation);
        numbers.push(id.sequence);
        let mut sorted = numbers.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), numbers.len());
    }

    #[test]
    fn built_batches_pass_the_check() {
        let mut ops = ops();
        let id = ops.new_deed_key().unwrap();
        let mut batch = ops.add_deed(&id, row(), day(20754), rule()).unwrap();
        batch.push(ops.edit_rule(&id, day(20760), rule()).unwrap());
        batch.push(ops.archive(&id, row(), day(20770)).unwrap());
        check_cohort_batch(&batch).unwrap();
        let archived = batch.last().unwrap();
        assert!(matches!(&archived.change,
            Change::Deed { row: Some(r), .. } if r.archived_from == Some(day(20770))));
    }

    #[test]
    fn a_watcher_can_tune_one_students_own_deed() {
        let mut ops = ops();
        let id = DeedKey {
            install: "owner".to_owned(),
            sequence: 1,
        };
        let today = day(20754);
        assert!(ops.tune_deed(&id, today, None, None).is_err());
        let tune = ops.tune_deed(&id, today, None, Some(Pin::Release)).unwrap();
        check_watcher_batch(std::slice::from_ref(&tune)).unwrap();
        assert!(check_cohort_batch(std::slice::from_ref(&tune)).is_err());

        let support_id = ops.new_deed_key().unwrap();
        let rule_edit = ops.edit_rule(&support_id, today, rule()).unwrap();
        check_watcher_batch(&[tune.clone(), rule_edit]).unwrap();

        let note = ops
            .note(
                today,
                DayNote::new("well done", ExcuseCredit::None, today).unwrap(),
            )
            .unwrap();
        check_watcher_batch(std::slice::from_ref(&note)).unwrap();
        assert!(check_watcher_batch(&[tune.clone(), note]).is_err());

        let mut reserved = tune;
        reserved.install = "cohort_server".to_owned();
        assert!(check_watcher_batch(&[reserved]).is_err());
    }

    #[test]
    fn a_watcher_never_writes_marks_settings_or_deletes() {
        let mut ops = ops();
        let id = ops.new_deed_key().unwrap();
        for change in [
            Change::Mark {
                id: id.clone(),
                day: day(1),
                entry: None,
            },
            Change::Setting(crate::Setting::Language("ar".to_owned())),
            Change::ChosenSet {
                key: "k".to_owned(),
                chosen: true,
            },
            Change::Deed {
                id: id.clone(),
                row: None,
            },
            Change::Note {
                day: day(1),
                note: None,
            },
        ] {
            let pending = ops.pending(change).unwrap();
            assert!(check_watcher_batch(&[pending]).is_err());
        }
    }

    #[test]
    fn a_watcher_keeps_to_cohort_installs_and_ids() {
        let mut ops = ops();
        let id = ops.new_deed_key().unwrap();
        let mut own_install = ops.add_deed(&id, row(), day(20754), rule()).unwrap();
        own_install[0].install = "phone".to_owned();
        assert!(check_watcher_batch(&own_install).is_err());
        let student_deed = DeedKey {
            install: "phone".to_owned(),
            sequence: 1,
        };
        let touch = ops.edit_rule(&student_deed, day(1), rule()).unwrap();
        assert!(check_watcher_batch(&[touch]).is_err());
    }

    #[test]
    fn cohort_wide_batches_refuse_notes_and_long_batches_are_refused() {
        let mut ops = ops();
        let note = ops
            .note(
                day(1),
                DayNote::new("x", ExcuseCredit::None, day(1)).unwrap(),
            )
            .unwrap();
        assert!(check_watcher_batch(std::slice::from_ref(&note)).is_ok());
        assert!(check_cohort_batch(std::slice::from_ref(&note)).is_err());
        assert!(check_watcher_batch(&vec![note; 257]).is_err());
    }

    #[test]
    fn cohort_replies_parse_and_ignore_fields_from_a_newer_server() {
        let cohorts: Vec<Cohort> = serde_json::from_str(
            r#"[{"id":"c","name":"Cohort 1","future":1,
                 "watchers":[{"id":"w","email":"m@x.test"}],
                 "students":[{"id":"s","email":null,"created_at":5,"flag":true}]}]"#,
        )
        .unwrap();
        assert_eq!(cohorts[0].name, "Cohort 1");
        assert_eq!(cohorts[0].students[0].email, None);
        let mine: Option<MyCohort> = serde_json::from_str("null").unwrap();
        assert!(mine.is_none());
        assert!(serde_json::from_str::<Vec<Cohort>>(r#"[{"id":"c"}]"#).is_err());
    }
}
