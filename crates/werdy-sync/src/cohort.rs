//! Cohorts (decision 0053). Pure types and rules, no network.
//!
//! A cohort watcher (Support) writes deeds, rules and notes into a student's
//! stream, never marks and never a delete. [`WatcherOps`] builds those
//! operations and [`check_watcher_batch`] refuses anything else before it
//! leaves the phone. The server checks the same rules again.

use serde::Deserialize;
use werdy_core::{DayNote, DeedRule, WerdyDay};

use crate::rows::{self, Change, DeedKey, DeedRow};
use crate::{Pending, SyncError, invalid};

/// Every operation a watcher writes uses an install that starts with this, so
/// it can never collide with a deed id or install of the student's own phone.
pub const WATCHER_INSTALL_PREFIX: &str = "cohort_";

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

/// The student's own view: the cohort name and its watchers, read only.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MyCohort {
    pub id: String,
    pub name: String,
    pub watchers: Vec<CohortPerson>,
}

/// A one time mentor invite code. A bearer secret: no Debug, no Serialize.
#[derive(Clone, PartialEq, Deserialize)]
pub struct CohortInvite {
    pub code: String,
    pub expires_at: u64,
}

/// An unused invite as a watcher sees it. The code itself is never listed.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CohortInviteInfo {
    pub expires_at: u64,
    pub created_by: Option<String>,
}

/// What a redeemed code joined.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct JoinedCohort {
    pub id: String,
    pub name: String,
}

/// Builds the operations of one watcher. Install and numbers need no storage:
/// the install comes from the watcher's account id, and operation numbers start
/// from the clock in milliseconds times 1000, so two sessions never meet.
/// Keep the returned operations until the server accepts them, and retry the
/// same ones: a retry is safe, a rebuilt batch gets new numbers.
#[derive(Clone, Debug)]
pub struct WatcherOps {
    install: String,
    next: u64,
}

impl WatcherOps {
    /// `watcher_id` is the watcher's account id. `now_ms` is Unix milliseconds.
    pub fn new(watcher_id: &str, now_ms: u64) -> Result<Self, SyncError> {
        let digits: String = watcher_id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect();
        if digits.is_empty() || digits.len() > 100 {
            return Err(invalid("watcher id is empty or too long"));
        }
        let next = now_ms
            .checked_mul(1000)
            .filter(|n| *n > 0)
            .ok_or_else(|| invalid("clock out of range"))?;
        Ok(Self {
            install: format!("{WATCHER_INSTALL_PREFIX}{digits}"),
            next,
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

    fn pending(&mut self, change: Change) -> Result<Pending, SyncError> {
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
}

/// Refuses what a watcher may not write: marks, settings, a delete of a deed or
/// a note, an install that is not a cohort install, or a deed id of the student.
pub fn check_watcher_batch(batch: &[Pending]) -> Result<(), SyncError> {
    if batch.len() > 256 {
        return Err(invalid("watcher batch exceeds 256 operations"));
    }
    for pending in batch {
        rows::validate_pending(pending)?;
        if !pending.install.starts_with(WATCHER_INSTALL_PREFIX) {
            return Err(invalid("watcher operations use a cohort install"));
        }
        match &pending.change {
            Change::Deed { row: None, .. } => {
                return Err(invalid("a watcher can not delete a deed, archive it"));
            }
            Change::Note { note: None, .. } => {
                return Err(invalid("a watcher can not delete a note"));
            }
            Change::Mark { .. } => return Err(invalid("a watcher can not write marks")),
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

/// Notes belong to one student, so a cohort wide batch holds deeds and rules only.
pub fn check_cohort_batch(batch: &[Pending]) -> Result<(), SyncError> {
    check_watcher_batch(batch)?;
    if batch
        .iter()
        .any(|pending| matches!(pending.change, Change::Note { .. }))
    {
        return Err(invalid("notes belong to one student"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use werdy_core::{CategoryKey, ExcuseCredit, Schedule, SlotKey};

    fn day(n: i64) -> WerdyDay {
        WerdyDay::from_unix_days(n).unwrap()
    }
    fn rule() -> DeedRule {
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new("fajr"),
        }
    }
    fn row() -> DeedRow {
        DeedRow {
            added_by: None,
            created_on: day(20754),
            archived_from: None,
            past_archives: vec![],
            name: None,
            starter_key: None,
        }
    }
    fn ops() -> WatcherOps {
        WatcherOps::new("1234abcd-0000-4000-8000-00000000ffff", 1_800_000_000_000).unwrap()
    }

    #[test]
    fn install_starts_with_the_cohort_prefix_and_has_no_dashes() {
        assert_eq!(ops().install(), "cohort_1234abcd00004000800000000000ffff");
    }

    #[test]
    fn bad_ids_and_clocks_are_errors_not_panics() {
        assert!(WatcherOps::new("", 1).is_err());
        assert!(WatcherOps::new("----", 1).is_err());
        assert!(WatcherOps::new(&"a".repeat(101), 1).is_err());
        assert!(WatcherOps::new("abc", 0).is_err());
        assert!(WatcherOps::new("abc", u64::MAX).is_err());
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
        let mut own_install = ops.add_deed(&id, row(), day(1), rule()).unwrap();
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
    fn invite_replies_parse() {
        let invite: CohortInvite =
            serde_json::from_str(r#"{"code":"ABCDEFGHJK","expires_at":9}"#).unwrap();
        assert_eq!(invite.expires_at, 9);
        let list: Vec<CohortInviteInfo> =
            serde_json::from_str(r#"[{"expires_at":9,"created_by":null}]"#).unwrap();
        assert_eq!(list[0].created_by, None);
        let joined: JoinedCohort =
            serde_json::from_str(r#"{"ok":true,"id":"c","name":"Cohort 1"}"#).unwrap();
        assert_eq!(joined.name, "Cohort 1");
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
