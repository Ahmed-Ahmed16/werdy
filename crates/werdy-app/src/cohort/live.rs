use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{DeedId, DeedNote, ExcuseCredit, Pin, Weight, WerdyDay};
use werdy_store::{DeedName, OwnerData};
use werdy_sync::{Cohort, CohortFlagContext, MyCohort, Pending, WatcherOps};

use super::{CohortError, CohortInfo, CohortSource, DeedScope, NewDeed, StudentInfo};

#[derive(Clone, PartialEq)]
pub enum Request {
    Load,
    Push(DeedScope, Vec<Pending>),
    EditStarter {
        student: String,
        operation: Box<Pending>,
        expected_cursor: u64,
    },
    ArchiveNote(String, Box<Pending>),
    SaveDeedNote {
        student: String,
        operation: Box<Pending>,
        expected_cursor: u64,
        edit: bool,
    },
    Assign {
        student: String,
        cohort: String,
    },
}

impl Request {
    pub(crate) fn is_retryable_write(&self) -> bool {
        matches!(
            self,
            Self::Push(..)
                | Self::EditStarter { .. }
                | Self::ArchiveNote(..)
                | Self::SaveDeedNote { .. }
        )
    }
}

#[derive(Default)]
pub struct Snapshot {
    pub cohorts: Vec<Cohort>,
    pub mine: Option<MyCohort>,
    pub records: BTreeMap<String, OwnerData>,
    pub student_cursors: BTreeMap<String, u64>,
    pub assignment_candidates: BTreeMap<String, Vec<werdy_sync::CohortPerson>>,
    pub flag_context: Option<CohortFlagContext>,
}

impl Snapshot {
    pub fn roster(&self, cohort: &str) -> &[werdy_sync::CohortStudent] {
        self.cohorts
            .iter()
            .find(|candidate| candidate.id == cohort)
            .map_or(&[], |cohort| cohort.students.as_slice())
    }

    pub fn unavailable_students(
        &self,
        cohort: &str,
    ) -> impl Iterator<Item = &werdy_sync::CohortStudent> {
        self.roster(cohort)
            .iter()
            .filter(|student| !self.records.contains_key(&student.id))
    }

    pub fn assignment(&self, cohort: &str, student: &str) -> Option<Request> {
        self.assignment_candidates
            .get(cohort)?
            .iter()
            .any(|candidate| candidate.id == student)
            .then(|| Request::Assign {
                student: student.to_owned(),
                cohort: cohort.to_owned(),
            })
    }
}

/// What Support typed in a deed note editor. It is kept until the save lands,
/// so a stream cursor conflict does not throw the typing away (#257).
/// `original` is the note as Support opened it, or none for a new note.
#[derive(Clone, Debug, PartialEq)]
pub struct SupportNoteDraft {
    pub student: String,
    pub day: WerdyDay,
    pub original: Option<DeedNote>,
    pub text: String,
    pub credit: ExcuseCredit,
    pub deeds: Vec<DeedId>,
}

/// A kept draft made ready to edit again on refreshed records.
#[derive(Clone, Debug, PartialEq)]
pub struct ResumedDraft {
    /// The refreshed note the save will replace, or none for a new note.
    pub existing: Option<DeedNote>,
    pub text: String,
    pub credit: ExcuseCredit,
    pub deeds: Vec<DeedId>,
    /// The student changed a field that Support also changed, to a
    /// different value. Support's value is shown; the editor says so.
    pub both_changed: bool,
}

/// Why a kept draft can not be resumed as it is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DraftProblem {
    /// The student deleted the note Support was editing.
    NoteDeleted,
}

impl SupportNoteDraft {
    /// Rebases the draft on refreshed records. Each field Support did not
    /// change takes the student's newer value, so resuming never writes an
    /// old value back over the student's change. Deeds that are no longer
    /// yellow and not already in the note are dropped. A note the student
    /// deleted comes back only when `as_new` says Support chose to save a
    /// new note.
    pub fn rebase(&self, records: &OwnerData, as_new: bool) -> Result<ResumedDraft, DraftProblem> {
        let refreshed = self.original.as_ref().and_then(|original| {
            records
                .deed_notes
                .iter()
                .find(|note| note.id() == original.id())
                .cloned()
        });
        if self.original.is_some() && refreshed.is_none() && !as_new {
            return Err(DraftProblem::NoteDeleted);
        }
        let mut both_changed = false;
        let (text, credit, mut deeds) = match (&self.original, &refreshed) {
            (Some(original), Some(theirs)) => (
                merge_field(
                    self.text.as_str(),
                    original.text(),
                    theirs.text(),
                    &mut both_changed,
                )
                .to_owned(),
                *merge_field(
                    &self.credit,
                    &original.credit(),
                    &theirs.credit(),
                    &mut both_changed,
                ),
                merge_field(
                    &self.deeds,
                    &original.deeds().to_vec(),
                    &theirs.deeds().to_vec(),
                    &mut both_changed,
                )
                .clone(),
            ),
            _ => (self.text.clone(), self.credit, self.deeds.clone()),
        };
        let eligible = werdy_core::yellow_deeds_on(&records.records(), self.day);
        deeds.retain(|deed| {
            eligible.contains(deed) || refreshed.as_ref().is_some_and(|note| note.covers(*deed))
        });
        Ok(ResumedDraft {
            existing: refreshed,
            text,
            credit,
            deeds,
            both_changed,
        })
    }
}

/// Three way merge of one field: Support's value if Support changed it,
/// else the student's.
fn merge_field<'a, T: PartialEq + ?Sized>(
    mine: &'a T,
    original: &T,
    theirs: &'a T,
    both_changed: &mut bool,
) -> &'a T {
    if mine == original {
        return theirs;
    }
    if theirs != original && theirs != mine {
        *both_changed = true;
    }
    mine
}

#[derive(Default)]
pub struct LiveCohorts {
    pub generation: Option<u64>,
    pub snapshot: Snapshot,
    /// A load answered for this generation, so the snapshot is real data and
    /// not the empty start.
    pub loaded: bool,
    pub ops: Option<WatcherOps>,
    pub pending: Option<Request>,
    pub busy: bool,
    pub error: Option<&'static str>,
    /// At most one kept draft per student, so a save for one student never
    /// replaces the draft kept for another. Use the `note_draft` methods.
    pub(crate) note_drafts: BTreeMap<String, SupportNoteDraft>,
}

pub fn locked_deeds(own: &OwnerData) -> BTreeSet<DeedId> {
    own.deeds
        .iter()
        .filter(|deed| own.cohort_locked_deeds.contains(&deed.id))
        .map(|deed| deed.id)
        .collect()
}

impl LiveCohorts {
    pub fn is_current(&self, generation: Option<u64>) -> bool {
        generation.is_some() && self.generation == generation
    }

    pub fn set_generation(&mut self, generation: Option<u64>) -> bool {
        if self.generation == generation {
            return false;
        }
        *self = Self {
            generation,
            ..Self::default()
        };
        true
    }

    pub fn note_draft(&self, student: &str) -> Option<&SupportNoteDraft> {
        self.note_drafts.get(student)
    }

    pub fn keep_note_draft(&mut self, draft: SupportNoteDraft) {
        self.note_drafts.insert(draft.student.clone(), draft);
    }

    pub fn discard_note_draft(&mut self, student: &str) {
        self.note_drafts.remove(student);
    }

    fn ops(&mut self) -> Result<&mut WatcherOps, CohortError> {
        if self.busy || self.pending.is_some() {
            return Err(CohortError::Unavailable);
        }
        self.ops.as_mut().ok_or(CohortError::Unavailable)
    }

    pub fn save_student_note(
        &mut self,
        student: &str,
        day: WerdyDay,
        note: werdy_core::DayNote,
    ) -> Result<Request, CohortError> {
        if !self.snapshot.records.contains_key(student) {
            return Err(CohortError::UnknownStudent);
        }
        if day > note.entered_on() {
            return Err(CohortError::Day(werdy_core::Error::InvalidDate));
        }
        let operation = self
            .ops()?
            .note(day, note)
            .map_err(|_| CohortError::Unavailable)?;
        Ok(Request::Push(
            DeedScope::Student(student.to_owned()),
            vec![operation],
        ))
    }

    pub fn archive_student_note(
        &mut self,
        student: &str,
        day: WerdyDay,
        expected: &werdy_core::DayNote,
    ) -> Result<Request, CohortError> {
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        if records.day_notes.get(&day) != Some(expected) {
            return Err(CohortError::Unavailable);
        }
        let operation = self
            .ops()?
            .note(day, expected.clone())
            .map_err(|_| CohortError::Unavailable)?;
        Ok(Request::ArchiveNote(
            student.to_owned(),
            Box::new(operation),
        ))
    }

    pub fn save_student_deed_note(
        &mut self,
        student: &str,
        existing: Option<&DeedNote>,
        note: &DeedNote,
        expected_cursor: u64,
    ) -> Result<Option<Request>, CohortError> {
        // A kept draft is resumed or discarded first, so this save can not
        // replace it.
        if self.note_drafts.contains_key(student) {
            return Err(CohortError::Unavailable);
        }
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        if existing.is_some_and(|saved| {
            saved.id() == note.id()
                && saved.day() == note.day()
                && saved.text() == note.text()
                && saved.credit() == note.credit()
                && saved.deeds() == note.deeds()
        }) {
            return Ok(None);
        }
        if self.snapshot.student_cursors.get(student).copied() != Some(expected_cursor) {
            return Err(CohortError::Unavailable);
        }
        let current = records
            .deed_notes
            .iter()
            .find(|saved| saved.id() == note.id());
        if current != existing || existing.is_some_and(|saved| saved.day() != note.day()) {
            return Err(CohortError::Unavailable);
        }
        let eligible = werdy_core::yellow_deeds_on(&records.records(), note.day());
        if note.day() > note.entered_on()
            || note.deeds().iter().any(|id| {
                !eligible.contains(id) && !existing.is_some_and(|saved| saved.covers(*id))
            })
        {
            return Err(CohortError::UnknownDeed);
        }
        let operation = self.student_deed_note_operation(student, note)?;
        // Kept until the save lands, so a conflict keeps the typing (#257).
        self.keep_note_draft(SupportNoteDraft {
            student: student.to_owned(),
            day: note.day(),
            original: existing.cloned(),
            text: note.text().to_owned(),
            credit: note.credit(),
            deeds: note.deeds().to_vec(),
        });
        Ok(Some(Request::SaveDeedNote {
            student: student.to_owned(),
            operation: Box::new(operation),
            expected_cursor,
            edit: existing.is_some(),
        }))
    }

    pub fn archive_student_deed_note(
        &mut self,
        student: &str,
        expected: &DeedNote,
    ) -> Result<Request, CohortError> {
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        if !records.deed_notes.contains(expected) {
            return Err(CohortError::Unavailable);
        }
        let operation = self.student_deed_note_operation(student, expected)?;
        Ok(Request::ArchiveNote(
            student.to_owned(),
            Box::new(operation),
        ))
    }

    fn student_deed_note_operation(
        &mut self,
        student: &str,
        note: &DeedNote,
    ) -> Result<Pending, CohortError> {
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        let deeds = note
            .source_deeds()
            .iter()
            .map(|id| {
                records
                    .deed_keys
                    .get(id)
                    .cloned()
                    .ok_or(CohortError::UnknownDeed)
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.ops()?
            .deed_note(note, deeds)
            .map_err(|_| CohortError::Unavailable)
    }

    fn queue_deed_header(&mut self, student: &str, operation: Pending) -> Result<(), CohortError> {
        werdy_sync::check_watcher_batch(std::slice::from_ref(&operation))
            .map_err(|_| CohortError::Unavailable)?;
        let request = if matches!(&operation.change, werdy_sync::Change::Deed { row: Some(row), .. }
            if row.starter_key.is_some())
        {
            let expected_cursor = *self
                .snapshot
                .student_cursors
                .get(student)
                .ok_or(CohortError::Unavailable)?;
            Request::EditStarter {
                student: student.to_owned(),
                operation: Box::new(operation),
                expected_cursor,
            }
        } else {
            Request::Push(DeedScope::Student(student.to_owned()), vec![operation])
        };
        self.pending = Some(request);
        Ok(())
    }

    fn header(
        &self,
        student: &str,
        deed: DeedId,
    ) -> Result<(werdy_sync::DeedKey, werdy_sync::DeedRow), CohortError> {
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        if !records.cohort_locked_deeds.contains(&deed) {
            return Err(CohortError::UnknownDeed);
        }
        let stored = records
            .deeds
            .iter()
            .find(|candidate| candidate.id == deed)
            .ok_or(CohortError::UnknownDeed)?;
        let key = records
            .deed_keys
            .get(&deed)
            .cloned()
            .ok_or(CohortError::UnknownDeed)?;
        Ok((
            key,
            werdy_sync::DeedRow {
                created_on: stored.created_on(),
                archived_from: stored.archived_from(),
                past_archives: stored.past_archives().to_vec(),
                name: records.names.get(&deed).cloned(),
                starter_key: records.starter_keys.get(&deed).cloned(),
                friday_upgraded: records.friday_upgrade_handled.contains(&deed),
                starter_edit: None,
                added_by: None,
                cohort_locked: None,
            },
        ))
    }
}

impl CohortSource for LiveCohorts {
    fn cohorts(&self) -> Vec<CohortInfo> {
        self.snapshot
            .cohorts
            .iter()
            .map(|cohort| CohortInfo {
                id: cohort.id.clone(),
                name: cohort.name.clone(),
            })
            .collect()
    }

    fn students(&self, cohort: &str) -> Vec<StudentInfo> {
        self.snapshot
            .cohorts
            .iter()
            .filter(|candidate| candidate.id == cohort)
            .flat_map(|cohort| &cohort.students)
            .filter_map(|student| {
                let records = self.snapshot.records.get(&student.id)?.clone();
                Some(StudentInfo {
                    id: student.id.clone(),
                    name: student.email.clone().unwrap_or_else(|| student.id.clone()),
                    cohort: cohort.to_owned(),
                    support_deeds: locked_deeds(&records),
                    records,
                })
            })
            .collect()
    }

    fn add_deed(
        &mut self,
        scope: &DeedScope,
        deed: NewDeed,
        today: WerdyDay,
    ) -> Result<usize, CohortError> {
        if matches!(&deed.name, DeedName::Text(name) if name.trim().is_empty()) {
            return Err(CohortError::EmptyName);
        }
        let count = match scope {
            DeedScope::Cohort(id) => self
                .snapshot
                .cohorts
                .iter()
                .find(|cohort| &cohort.id == id)
                .map(|cohort| cohort.students.len())
                .ok_or(CohortError::UnknownStudent)?,
            DeedScope::Student(id) => {
                let records = self
                    .snapshot
                    .records
                    .get(id)
                    .ok_or(CohortError::UnknownStudent)?;
                if deed
                    .starter_key
                    .as_deref()
                    .is_some_and(|key| crate::cohort::tracks_starter(records, key, today))
                {
                    return Err(CohortError::AlreadyTracked);
                }
                1
            }
        };
        let ops = self.ops()?;
        let id = ops.new_deed_key().map_err(|_| CohortError::Unavailable)?;
        let batch = ops
            .add_deed(
                &id,
                werdy_sync::DeedRow {
                    created_on: today,
                    archived_from: None,
                    past_archives: vec![],
                    name: Some(deed.name),
                    starter_key: deed.starter_key,
                    friday_upgraded: false,
                    starter_edit: None,
                    added_by: None,
                    cohort_locked: None,
                },
                today,
                deed.rule,
            )
            .map_err(|_| CohortError::Unavailable)?;
        werdy_sync::check_cohort_batch(&batch).map_err(|_| CohortError::Unavailable)?;
        self.pending = Some(Request::Push(scope.clone(), batch));
        Ok(count)
    }

    fn rename_deed(&mut self, student: &str, deed: DeedId, name: &str) -> Result<(), CohortError> {
        if name.trim().is_empty() {
            return Err(CohortError::EmptyName);
        }
        let (id, mut row) = self.header(student, deed)?;
        row.name = Some(DeedName::Text(name.trim().to_owned()));
        let operation = self
            .ops()?
            .edit_deed(&id, row)
            .map_err(|_| CohortError::Unavailable)?;
        self.queue_deed_header(student, operation)
    }

    fn tune_deed(
        &mut self,
        student: &str,
        deed: DeedId,
        today: WerdyDay,
        weight: Option<Pin<Weight>>,
        catch_up: Option<Pin<bool>>,
    ) -> Result<(), CohortError> {
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        let stored = records.owner_deed(deed).ok_or(CohortError::UnknownDeed)?;
        if today < stored.created_on() {
            return Err(CohortError::UnknownDeed);
        }
        let key = records
            .deed_keys
            .get(&deed)
            .cloned()
            .ok_or(CohortError::UnknownDeed)?;
        let operation = self
            .ops()?
            .tune_deed(&key, today, weight, catch_up)
            .map_err(|_| CohortError::Unavailable)?;
        self.pending = Some(Request::Push(
            DeedScope::Student(student.to_owned()),
            vec![operation],
        ));
        Ok(())
    }

    fn archive_deed(
        &mut self,
        student: &str,
        deed: DeedId,
        today: WerdyDay,
    ) -> Result<(), CohortError> {
        let (id, row) = self.header(student, deed)?;
        let records = self
            .snapshot
            .records
            .get(student)
            .ok_or(CohortError::UnknownStudent)?;
        let mut stored = records
            .deeds
            .iter()
            .find(|candidate| candidate.id == deed)
            .cloned()
            .ok_or(CohortError::UnknownDeed)?;
        stored.archive(today).map_err(CohortError::Day)?;
        let operation = self
            .ops()?
            .archive(&id, row, today)
            .map_err(|_| CohortError::Unavailable)?;
        self.queue_deed_header(student, operation)
    }

    fn locked_deeds(&self, own: &OwnerData) -> BTreeSet<DeedId> {
        locked_deeds(own)
    }
    fn my_cohort(&self) -> Option<String> {
        self.snapshot
            .mine
            .as_ref()
            .map(|cohort| cohort.name.clone())
    }

    fn loaded(&self) -> bool {
        self.loaded
    }

    fn roster_ids(&self) -> Vec<String> {
        self.snapshot
            .cohorts
            .iter()
            .flat_map(|cohort| cohort.students.iter().map(|student| student.id.clone()))
            .collect()
    }

    fn my_cohort_mentors(&self) -> Vec<String> {
        self.snapshot.mine.as_ref().map_or_else(Vec::new, |cohort| {
            cohort
                .watchers
                .iter()
                .map(|person| person.id.clone())
                .collect()
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use werdy_core::{CategoryKey, Deed, DeedRule, ExcuseCredit, Schedule, SlotKey, Weight};
    use werdy_sync::{Change, CohortStudent, DeedKey};

    fn day() -> WerdyDay {
        WerdyDay::from_unix_days(20754).unwrap()
    }
    fn rule() -> DeedRule {
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
            weight: Weight::DEFAULT,
            catch_up: true,
        }
    }
    fn source() -> LiveCohorts {
        let mut own = OwnerData::default();
        own.deeds.push(Deed::new(DeedId(1), day(), rule()));
        own.deeds.push(Deed::new(DeedId(2), day(), rule()));
        own.added_by.insert(DeedId(1), "mentor".into());
        own.cohort_locked_deeds.insert(DeedId(1));
        own.deed_keys.insert(
            DeedId(1),
            DeedKey {
                install: "cohort_mentor".into(),
                sequence: 1,
            },
        );
        own.deed_keys.insert(
            DeedId(2),
            DeedKey {
                install: "phone".into(),
                sequence: 1,
            },
        );
        LiveCohorts {
            snapshot: Snapshot {
                cohorts: vec![Cohort {
                    id: "c".into(),
                    name: "Group".into(),
                    watchers: vec![],
                    students: vec![CohortStudent {
                        id: "s".into(),
                        email: Some("s@example.test".into()),
                        created_at: 1,
                    }],
                }],
                records: [("s".into(), own)].into_iter().collect(),
                student_cursors: [("s".into(), 12)].into_iter().collect(),
                mine: None,
                ..Snapshot::default()
            },
            ops: Some(WatcherOps::new().unwrap()),
            ..LiveCohorts::default()
        }
    }

    #[test]
    fn assignment_requires_an_eligible_student_in_the_selected_cohort() {
        let mut snapshot = source().snapshot;
        snapshot.assignment_candidates.insert(
            "c".into(),
            vec![werdy_sync::CohortPerson {
                id: "accepted".into(),
                email: None,
            }],
        );

        assert!(snapshot.assignment("c", "family-only").is_none());
        assert!(snapshot.assignment("other", "accepted").is_none());
        assert!(matches!(
            snapshot.assignment("c", "accepted"),
            Some(Request::Assign { student, cohort }) if student == "accepted" && cohort == "c"
        ));
    }

    #[test]
    fn student_note_write_targets_only_the_selected_student() {
        let mut live = source();
        let noted_day = day().previous().unwrap();
        let note =
            werdy_core::DayNote::new("Travel", werdy_core::ExcuseCredit::Half, day()).unwrap();

        assert!(matches!(
            live.save_student_note("unknown", noted_day, note.clone()),
            Err(CohortError::UnknownStudent)
        ));
        let request = live
            .save_student_note("s", noted_day, note.clone())
            .unwrap();
        let Request::Push(DeedScope::Student(student), operations) = request else {
            panic!("expected a student note write");
        };
        assert_eq!(student, "s");
        let [operation] = operations.as_slice() else {
            panic!("expected one note write");
        };
        assert!(matches!(
            &operation.change,
            Change::Note { day, note: Some(saved) } if *day == noted_day && saved == &note
        ));
        assert!(
            !live.snapshot.records["s"]
                .day_notes
                .contains_key(&noted_day)
        );
    }

    #[test]
    fn supporter_note_uses_student_deed_keys_and_cannot_move_days() {
        use werdy_core::{ExcuseCredit, Mark, MarkEntry, NoteId};

        let mut live = source();
        let student = live.snapshot.records.get_mut("s").unwrap();
        student.set_mark(
            DeedId(2),
            day(),
            Some(MarkEntry::new(Mark::partial_without_target(), day())),
            1,
        );
        let note = DeedNote::new(
            NoteId(5),
            day(),
            "Travel",
            ExcuseCredit::Full,
            vec![DeedId(2)],
            day(),
        )
        .unwrap();
        assert!(matches!(
            live.save_student_deed_note("family-only", None, &note, 12),
            Err(CohortError::UnknownStudent)
        ));
        let Some(Request::SaveDeedNote {
            student: owner,
            operation,
            expected_cursor: 12,
            edit: false,
        }) = live.save_student_deed_note("s", None, &note, 12).unwrap()
        else {
            panic!("expected one student note write")
        };
        assert_eq!(owner, "s");
        assert!(matches!(
            &operation.change, Change::DeedNote { id: NoteId(5), note: Some(row) }
                if row.deeds == [DeedKey { install: "phone".into(), sequence: 1 }]
        ));
        assert!(werdy_sync::check_cohort_batch(std::slice::from_ref(operation.as_ref())).is_err());
        assert!(live.save_student_deed_note("s", None, &note, 11).is_err());
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .set_deed_note(note.id(), Some(note.clone()), 2)
            .unwrap();
        let tomorrow = day().next().unwrap();
        let moved = DeedNote::new(
            note.id(),
            tomorrow,
            note.text(),
            note.credit(),
            note.deeds().to_vec(),
            tomorrow,
        )
        .unwrap();
        assert!(
            live.save_student_deed_note("s", Some(&note), &moved, 12)
                .is_err()
        );
        assert!(matches!(
            live.archive_student_deed_note("s", &note),
            Ok(Request::ArchiveNote(..))
        ));
    }

    /// The student "s" with deed 2 marked partial and a note on it.
    fn noted_source(credit: werdy_core::ExcuseCredit) -> (LiveCohorts, DeedNote) {
        use werdy_core::{Mark, MarkEntry, NoteId};
        let mut live = source();
        let student = live.snapshot.records.get_mut("s").unwrap();
        student.set_mark(
            DeedId(2),
            day(),
            Some(MarkEntry::new(Mark::partial_without_target(), day())),
            1,
        );
        let note = DeedNote::new(NoteId(7), day(), "Ill", credit, vec![DeedId(2)], day()).unwrap();
        student
            .set_deed_note(note.id(), Some(note.clone()), 2)
            .unwrap();
        (live, note)
    }

    fn kept(original: Option<DeedNote>, text: &str, credit: ExcuseCredit) -> SupportNoteDraft {
        SupportNoteDraft {
            student: "s".into(),
            day: day(),
            original,
            text: text.into(),
            credit,
            deeds: vec![DeedId(2)],
        }
    }

    fn student_saves(live: &mut LiveCohorts, note: &DeedNote, text: &str, credit: ExcuseCredit) {
        let newer =
            DeedNote::new(note.id(), day(), text, credit, note.deeds().to_vec(), day()).unwrap();
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .set_deed_note(note.id(), Some(newer), 3)
            .unwrap();
    }

    #[test]
    fn resumed_text_edit_keeps_the_students_newer_credit() {
        let (mut live, note) = noted_source(ExcuseCredit::Half);
        let draft = kept(Some(note.clone()), "Ill and travelling", ExcuseCredit::Half);
        student_saves(&mut live, &note, "Ill", ExcuseCredit::Full);

        let resumed = draft.rebase(&live.snapshot.records["s"], false).unwrap();
        assert_eq!(resumed.text, "Ill and travelling");
        assert_eq!(resumed.credit, ExcuseCredit::Full);
        assert!(!resumed.both_changed);
        assert_eq!(resumed.existing.unwrap().credit(), ExcuseCredit::Full);
    }

    #[test]
    fn resumed_draft_says_when_both_sides_changed_the_same_field() {
        let (mut live, note) = noted_source(ExcuseCredit::Half);
        let draft = kept(Some(note.clone()), "Ill", ExcuseCredit::None);
        student_saves(&mut live, &note, "Ill", ExcuseCredit::Full);

        let resumed = draft.rebase(&live.snapshot.records["s"], false).unwrap();
        assert_eq!(resumed.credit, ExcuseCredit::None);
        assert!(resumed.both_changed);
    }

    #[test]
    fn resumed_draft_drops_deeds_that_are_no_longer_yellow() {
        let (live, _) = noted_source(ExcuseCredit::Half);
        let mut draft = kept(None, "Travel", ExcuseCredit::Full);
        draft.deeds = vec![DeedId(1), DeedId(2)];

        let resumed = draft.rebase(&live.snapshot.records["s"], false).unwrap();
        assert_eq!(resumed.deeds, vec![DeedId(2)]);
    }

    #[test]
    fn a_deleted_note_comes_back_only_when_support_saves_it_as_new() {
        let (mut live, note) = noted_source(ExcuseCredit::Half);
        let draft = kept(Some(note.clone()), "Ill and travelling", ExcuseCredit::Half);
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .set_deed_note(note.id(), None, 3)
            .unwrap();

        assert_eq!(
            draft.rebase(&live.snapshot.records["s"], false),
            Err(DraftProblem::NoteDeleted)
        );
        let as_new = draft.rebase(&live.snapshot.records["s"], true).unwrap();
        assert!(as_new.existing.is_none());
        assert_eq!(as_new.text, "Ill and travelling");
    }

    fn typed(note: &DeedNote, text: &str) -> DeedNote {
        DeedNote::new(
            note.id(),
            day(),
            text,
            ExcuseCredit::Full,
            note.deeds().to_vec(),
            day(),
        )
        .unwrap()
    }

    #[test]
    fn a_kept_draft_blocks_saving_another_note_for_that_student() {
        let (mut live, note) = noted_source(ExcuseCredit::Half);
        assert!(
            live.save_student_deed_note("s", Some(&note), &typed(&note, "Typed"), 12)
                .unwrap()
                .is_some()
        );
        let other = DeedNote::new(
            werdy_core::NoteId(8),
            day(),
            "Other",
            ExcuseCredit::Full,
            vec![DeedId(2)],
            day(),
        )
        .unwrap();

        assert!(matches!(
            live.save_student_deed_note("s", None, &other, 12),
            Err(CohortError::Unavailable)
        ));
        assert_eq!(
            live.note_draft("s").map(|draft| draft.text.as_str()),
            Some("Typed")
        );
        live.discard_note_draft("s");
        assert!(
            live.save_student_deed_note("s", None, &other, 12)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn a_draft_kept_for_one_student_survives_a_save_for_another() {
        let (mut live, note) = noted_source(ExcuseCredit::Half);
        let records = live.snapshot.records["s"].clone();
        live.snapshot.records.insert("t".into(), records);
        live.snapshot.student_cursors.insert("t".into(), 12);

        assert!(
            live.save_student_deed_note("s", Some(&note), &typed(&note, "For s"), 12)
                .unwrap()
                .is_some()
        );
        let kept_for_s = live.note_draft("s").cloned();
        assert_eq!(
            kept_for_s.as_ref().map(|draft| draft.text.as_str()),
            Some("For s")
        );

        assert!(
            live.save_student_deed_note("t", Some(&note), &typed(&note, "For t"), 12)
                .unwrap()
                .is_some()
        );
        assert_eq!(live.note_draft("s").cloned(), kept_for_s);
        assert_eq!(
            live.note_draft("t").map(|draft| draft.text.as_str()),
            Some("For t")
        );
    }

    #[test]
    fn unchanged_support_note_does_not_replace_its_entry_day() {
        use werdy_core::{ExcuseCredit, NoteId};

        let mut live = source();
        let date = day();
        let id = NoteId(7);
        let original =
            DeedNote::new(id, date, "Ill", ExcuseCredit::Full, vec![DeedId(2)], date).unwrap();
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .set_deed_note(id, Some(original.clone()), 1)
            .unwrap();
        let later = date.next().unwrap().next().unwrap().next().unwrap();
        let unchanged = DeedNote::new(
            id,
            date,
            original.text(),
            original.credit(),
            original.deeds().to_vec(),
            later,
        )
        .unwrap();

        assert!(
            live.save_student_deed_note("s", Some(&original), &unchanged, 12)
                .unwrap()
                .is_none()
        );
        assert!(!live.snapshot.records["s"].deed_notes[0].is_late_for(date));
    }

    #[test]
    fn archive_uses_the_note_seen_for_the_selected_student() {
        let mut live = source();
        let current =
            werdy_core::DayNote::new("Rest", werdy_core::ExcuseCredit::None, day()).unwrap();
        let other =
            werdy_core::DayNote::new("Travel", werdy_core::ExcuseCredit::Half, day()).unwrap();
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .day_notes
            .insert(day(), current.clone());
        let mut second = OwnerData::default();
        second.day_notes.insert(day(), other.clone());
        live.snapshot.records.insert("second".into(), second);

        assert!(matches!(
            live.archive_student_note("s", day(), &other),
            Err(CohortError::Unavailable)
        ));
        let request = live.archive_student_note("s", day(), &current).unwrap();
        let Request::ArchiveNote(student, operation) = request else {
            panic!("expected student note archive");
        };
        assert_eq!(student, "s");
        assert!(matches!(
            operation.change,
            Change::Note { day: archived_day, note: Some(note) }
                if archived_day == day() && note == current
        ));
        assert_eq!(
            live.snapshot.records["s"].day_notes.get(&day()),
            Some(&current)
        );
        assert_eq!(
            live.snapshot.records["second"].day_notes.get(&day()),
            Some(&other)
        );
    }

    #[test]
    fn incomplete_student_stream_keeps_the_roster_and_other_students() {
        let mut live = source();
        live.snapshot.cohorts[0].students.push(CohortStudent {
            id: "unavailable".into(),
            email: Some("unavailable@example.test".into()),
            created_at: 2,
        });

        assert_eq!(live.snapshot.roster("c").len(), 2);
        let unavailable: Vec<_> = live
            .snapshot
            .unavailable_students("c")
            .map(|student| student.id.as_str())
            .collect();
        assert_eq!(unavailable, ["unavailable"]);
        let loaded = live.students("c");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "s");
    }

    #[test]
    fn loaded_students_keep_records_identity_and_ownership() {
        let live = source();
        let students = live.students("c");
        assert_eq!(live.cohorts()[0].name, "Group");
        assert_eq!(students[0].id, "s");
        assert_eq!(students[0].name, "s@example.test");
        assert_eq!(students[0].support_deeds, [DeedId(1)].into_iter().collect());
        assert_eq!(students[0].records.deeds.len(), 2);
        assert!(live.students("unknown").is_empty());
    }

    #[test]
    fn locks_use_metadata_even_for_custom_deeds_and_ignore_deleted_ids() {
        let mut own = source().snapshot.records.remove("s").unwrap();
        own.cohort_locked_deeds.insert(DeedId(99));
        own.starter_keys.insert(DeedId(2), "quran_reading".into());
        assert_eq!(locked_deeds(&own), [DeedId(1)].into_iter().collect());
        own.cohort_locked_deeds.remove(&DeedId(1));
        assert!(own.added_by.contains_key(&DeedId(1)));
        assert!(locked_deeds(&own).is_empty());
    }

    #[test]
    fn a_ready_pick_the_student_already_tracks_is_refused_and_queues_nothing() {
        let mut live = source();
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .starter_keys
            .insert(DeedId(2), "quran_reading".into());
        let pick = NewDeed {
            name: DeedName::Key("deed-quran-reading".into()),
            rule: rule(),
            starter_key: Some("quran_reading".into()),
        };
        assert_eq!(
            live.add_deed(&DeedScope::Student("s".into()), pick.clone(), day()),
            Err(CohortError::AlreadyTracked)
        );
        assert!(live.pending.is_none());
        assert_eq!(
            live.add_deed(&DeedScope::Cohort("c".into()), pick, day()),
            Ok(1)
        );
        assert!(live.pending.is_some());
    }

    #[test]
    fn a_cohort_ready_pick_lets_the_server_check_unloaded_students() {
        let mut live = source();
        live.snapshot.cohorts[0].students.push(CohortStudent {
            id: "unavailable".into(),
            email: None,
            created_at: 2,
        });
        let pick = NewDeed {
            name: DeedName::Key("deed-duha".into()),
            rule: rule(),
            starter_key: Some("duha".into()),
        };
        assert_eq!(
            live.add_deed(&DeedScope::Cohort("c".into()), pick, day()),
            Ok(2)
        );
        assert!(live.pending.is_some());
    }

    #[test]
    fn add_queues_cohort_batch_without_changing_confirmed_records() {
        let mut live = source();
        assert_eq!(
            live.add_deed(
                &DeedScope::Cohort("c".into()),
                NewDeed {
                    name: DeedName::Text("Read".into()),
                    rule: rule(),
                    starter_key: None
                },
                day()
            ),
            Ok(1)
        );
        let Some(Request::Push(DeedScope::Cohort(id), batch)) = &live.pending else {
            panic!("expected cohort batch")
        };
        assert_eq!(id, "c");
        werdy_sync::check_cohort_batch(batch).unwrap();
        assert_eq!(batch.len(), 2);
        assert_eq!(live.students("c")[0].records.deeds.len(), 2);
        assert_eq!(
            live.rename_deed("s", DeedId(1), "Again"),
            Err(CohortError::Unavailable)
        );
    }

    #[test]
    fn tune_queues_a_single_student_write_for_a_student_owned_deed() {
        let mut live = source();
        let weight = Weight::new(5).unwrap();
        assert_eq!(
            live.tune_deed(
                "family-only",
                DeedId(2),
                day(),
                Some(Pin::Set(weight)),
                None
            ),
            Err(CohortError::UnknownStudent)
        );
        live.tune_deed(
            "s",
            DeedId(2),
            day(),
            Some(Pin::Set(weight)),
            Some(Pin::Release),
        )
        .unwrap();
        let Some(Request::Push(DeedScope::Student(student), batch)) = live.pending else {
            panic!("expected single student write");
        };
        assert_eq!(student, "s");
        let [operation] = batch.as_slice() else {
            panic!("expected one tune operation");
        };
        assert_eq!(
            operation.change,
            Change::Tune {
                id: DeedKey {
                    install: "phone".into(),
                    sequence: 1
                },
                from_day: day(),
                weight: Some(Pin::Set(weight)),
                catch_up: Some(Pin::Release),
            }
        );
        assert!(werdy_sync::check_watcher_batch(&batch).is_ok());
        assert!(werdy_sync::check_cohort_batch(&batch).is_err());
        assert!(live.snapshot.records["s"].pin_events.is_empty());
    }

    #[test]
    fn edits_use_remote_ids_and_refuse_student_owned_deeds() {
        let mut live = source();
        assert!(live.rename_deed("s", DeedId(2), "Own").is_err());
        assert!(live.rename_deed("s", DeedId(1), " ").is_err());
        live.rename_deed("s", DeedId(1), "New").unwrap();
        let Some(Request::Push(DeedScope::Student(student), batch)) = live.pending.take() else {
            panic!("expected student batch")
        };
        assert_eq!(student, "s");
        assert!(
            matches!(&batch[0].change, Change::Deed { id, row: Some(row) } if id.install == "cohort_mentor" && row.name == Some(DeedName::Text("New".into())))
        );
        live.archive_deed("s", DeedId(1), day()).unwrap();
        let Some(Request::Push(_, batch)) = live.pending else {
            panic!("expected archive")
        };
        assert!(
            matches!(&batch[0].change, Change::Deed { row: Some(row), .. } if row.archived_from == Some(day()))
        );
    }

    #[test]
    fn starter_edits_require_the_cursor_of_the_loaded_student() {
        let mut live = source();
        live.snapshot
            .records
            .get_mut("s")
            .unwrap()
            .starter_keys
            .insert(DeedId(1), "quran_reading".into());
        live.snapshot.student_cursors.remove("s");
        assert_eq!(
            live.rename_deed("s", DeedId(1), "Fresh name"),
            Err(CohortError::Unavailable)
        );
        assert!(live.pending.is_none());

        live.snapshot.student_cursors.insert("s".into(), 42);
        live.rename_deed("s", DeedId(1), "Fresh name").unwrap();
        assert!(matches!(
            &live.pending,
            Some(Request::EditStarter { student, expected_cursor: 42, .. }) if student == "s"
        ));
    }
}
