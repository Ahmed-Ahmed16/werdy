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

pub async fn perform(backend: &SupabaseBackend, request: &Request) -> Result<Reply, SyncError> {
    match request {
        Request::Load => {
            let mut snapshot = Snapshot {
                cohorts: backend.my_cohorts().await?,
                mine: backend.my_cohort().await?,
                ..Snapshot::default()
            };
            for cohort in &snapshot.cohorts {
                snapshot.assignment_candidates.insert(
                    cohort.id.clone(),
                    backend.cohort_candidates(&cohort.id).await?,
                );
                for student in &cohort.students {
                    let mut view = WatchView::new()?;
                    loop {
                        let page = backend.watch_pull(&student.id, view.cursor(), 500).await?;
                        let more = page.has_more;
                        view.apply(page.batch())?;
                        if !more {
                            break;
                        }
                    }
                    snapshot
                        .records
                        .insert(student.id.clone(), view.records().clone());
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
        Request::Assign { student, cohort } => {
            backend.add_student_to_cohort(student, cohort).await?;
            Ok(Reply::Changed)
        }
        Request::ArchiveNote(student, expected) => {
            backend.archive_watched_note(student, expected).await?;
            Ok(Reply::Changed)
        }
        Request::Invite(id) => Ok(Reply::Invite(backend.create_cohort_invite(id).await?)),
        Request::Redeem(code) => {
            backend.redeem_cohort_invite(code).await?;
            Ok(Reply::Changed)
        }
    }
}
