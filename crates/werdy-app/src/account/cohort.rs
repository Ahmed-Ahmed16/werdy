use werdy_sync::{CohortInvite, SupabaseBackend, SyncError, WatchView};

use crate::cohort::{
    DeedScope,
    live::{Request, Snapshot},
};

pub enum Reply {
    Loaded(Snapshot),
    Invite(CohortInvite),
    Changed,
}

async fn load_student(
    backend: &SupabaseBackend,
    student: &str,
) -> Result<(werdy_store::OwnerData, u64), SyncError> {
    let mut view = WatchView::new()?;
    loop {
        let page = backend.watch_pull(student, view.cursor(), 500).await?;
        let more = page.has_more;
        view.apply(page.batch())?;
        if !more {
            return Ok((view.records().clone(), view.cursor()));
        }
    }
}

pub async fn perform(backend: &SupabaseBackend, request: &Request) -> Result<Reply, SyncError> {
    match request {
        Request::Load => {
            let mut snapshot = Snapshot {
                cohorts: backend.my_cohorts().await?,
                mine: backend.my_cohort().await?,
                ..Snapshot::default()
            };
            // The student pushes marks before publishing boundaries. Read the
            // plans first so their marks are at least as recent as the plans.
            if !snapshot.cohorts.is_empty() {
                snapshot.flag_context = match backend.cohort_flag_context().await {
                    Ok(context) => Some(context),
                    Err(error @ SyncError::Http(401)) => return Err(error),
                    Err(_) => None,
                };
            }
            for cohort in &snapshot.cohorts {
                snapshot.assignment_candidates.insert(
                    cohort.id.clone(),
                    backend.cohort_candidates(&cohort.id).await?,
                );
                for student in &cohort.students {
                    match load_student(backend, &student.id).await {
                        Ok((records, cursor)) => {
                            snapshot.records.insert(student.id.clone(), records);
                            snapshot.student_cursors.insert(student.id.clone(), cursor);
                        }
                        // Let the account executor refresh its token and retry.
                        Err(error @ SyncError::Http(401)) => return Err(error),
                        // A partial or failed stream must not be scored.
                        Err(_) => {}
                    }
                }
            }
            Ok(Reply::Loaded(snapshot))
        }
        Request::Push(scope, batch) => {
            match scope {
                DeedScope::Cohort(id) => backend.cohort_push(id, batch).await?,
                DeedScope::Student(id) => backend.watcher_push(id, batch).await?,
            }
            Ok(Reply::Changed)
        }
        Request::EditStarter {
            student,
            operation,
            expected_cursor,
        } => {
            backend
                .edit_watched_starter(student, operation, *expected_cursor)
                .await?;
            Ok(Reply::Changed)
        }
        Request::Assign { student, cohort } => {
            backend.add_student_to_cohort(student, cohort).await?;
            Ok(Reply::Changed)
        }
        Request::ArchiveNote(student, expected) => {
            backend.archive_watched_note(student, expected).await?;
            Ok(Reply::Changed)
        }
        Request::SaveDeedNote {
            student,
            operation,
            expected_cursor,
            edit,
        } => {
            backend
                .save_watched_deed_note(student, operation, *expected_cursor, *edit)
                .await?;
            Ok(Reply::Changed)
        }
        Request::Invite(id) => Ok(Reply::Invite(backend.create_cohort_invite(id).await?)),
        Request::Redeem(code) => {
            backend.redeem_cohort_invite(code).await?;
            Ok(Reply::Changed)
        }
    }
}
