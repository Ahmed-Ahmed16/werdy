//! Cohort RPCs (decision 0053). Reading a student's deeds, marks and notes is
//! `SupabaseBackend::watch_pull` plus `WatchView`: the server lets a cohort
//! watcher pull a cohort student's stream the same way a share does.

use serde::Serialize;

use crate::cohort::{Cohort, MyCohort, check_cohort_batch, check_watcher_batch};
use crate::{Pending, SupabaseBackend, SyncError, invalid};

#[derive(Serialize)]
struct SetStudent<'a> {
    owner_id: &'a str,
    cohort: Option<&'a str>,
}
#[derive(Serialize)]
struct StudentBatch<'a> {
    owner_id: &'a str,
    batch: &'a [Pending],
}
#[derive(Serialize)]
struct CohortBatch<'a> {
    cohort: &'a str,
    batch: &'a [Pending],
}

fn id_ok(id: &str) -> Result<(), SyncError> {
    if id.is_empty() || id.len() > 64 {
        return Err(invalid("invalid id"));
    }
    Ok(())
}

impl SupabaseBackend {
    /// The cohorts the signed in person watches, with watchers and students.
    pub async fn my_cohorts(&self) -> Result<Vec<Cohort>, SyncError> {
        self.rpc("werdy_cohort_mine", &super::TimeRequest {}).await
    }

    /// The signed in student's own cohort, or none.
    pub async fn my_cohort(&self) -> Result<Option<MyCohort>, SyncError> {
        self.rpc("werdy_my_cohort", &super::TimeRequest {}).await
    }

    /// Puts a connected student in a cohort, moves them, or takes them out
    /// (`cohort` is `None`). Only a watcher may. A student who joins gets the
    /// cohort deeds. A student who leaves keeps them, unlocked.
    pub async fn set_student_cohort(
        &self,
        owner_id: &str,
        cohort: Option<&str>,
    ) -> Result<(), SyncError> {
        id_ok(owner_id)?;
        if let Some(cohort) = cohort {
            id_ok(cohort)?;
        }
        let reply: serde_json::Value = self
            .rpc("werdy_cohort_set_student", &SetStudent { owner_id, cohort })
            .await?;
        ok_reply(&reply)
    }

    /// Adds, edits or archives deeds and rules, and writes notes, for one
    /// student. Marks and deletes are refused here and by the server.
    pub async fn watcher_push(&self, owner_id: &str, batch: &[Pending]) -> Result<(), SyncError> {
        id_ok(owner_id)?;
        check_watcher_batch(batch)?;
        let reply: serde_json::Value = self
            .rpc("werdy_watcher_push", &StudentBatch { owner_id, batch })
            .await?;
        ok_reply(&reply)
    }

    /// Adds or edits deeds and rules once for the whole cohort. Every student
    /// gets a locked copy, and so does a student who joins later.
    pub async fn cohort_push(&self, cohort: &str, batch: &[Pending]) -> Result<(), SyncError> {
        id_ok(cohort)?;
        check_cohort_batch(batch)?;
        let reply: serde_json::Value = self
            .rpc("werdy_cohort_push", &CohortBatch { cohort, batch })
            .await?;
        ok_reply(&reply)
    }
}

fn ok_reply(reply: &serde_json::Value) -> Result<(), SyncError> {
    if reply.get("ok") == Some(&serde_json::Value::Bool(true)) {
        Ok(())
    } else {
        Err(invalid("cohort request refused"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cohort::WatcherOps;

    fn backend() -> SupabaseBackend {
        SupabaseBackend::new("https://example.test", "sb_publishable_test", "jwt").unwrap()
    }

    #[test]
    fn wire_requests_have_the_names_the_server_defines() {
        let backend = backend();
        let batch: Vec<Pending> = Vec::new();
        for (name, body, expected) in [
            (
                "werdy_cohort_set_student",
                serde_json::to_value(SetStudent {
                    owner_id: "s",
                    cohort: None,
                })
                .unwrap(),
                serde_json::json!({"owner_id":"s","cohort":null}),
            ),
            (
                "werdy_cohort_set_student",
                serde_json::to_value(SetStudent {
                    owner_id: "s",
                    cohort: Some("c"),
                })
                .unwrap(),
                serde_json::json!({"owner_id":"s","cohort":"c"}),
            ),
            (
                "werdy_watcher_push",
                serde_json::to_value(StudentBatch {
                    owner_id: "s",
                    batch: &batch,
                })
                .unwrap(),
                serde_json::json!({"owner_id":"s","batch":[]}),
            ),
            (
                "werdy_cohort_push",
                serde_json::to_value(CohortBatch {
                    cohort: "c",
                    batch: &batch,
                })
                .unwrap(),
                serde_json::json!({"cohort":"c","batch":[]}),
            ),
        ] {
            let request = backend.request(name, &body).unwrap();
            assert!(request.url().path().ends_with(name));
            assert_eq!(
                serde_json::from_slice::<serde_json::Value>(
                    request.body().unwrap().as_bytes().unwrap()
                )
                .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn ok_reply_accepts_only_true() {
        assert!(ok_reply(&serde_json::json!({"ok":true})).is_ok());
        assert!(ok_reply(&serde_json::json!({"ok":false})).is_err());
        assert!(ok_reply(&serde_json::json!({})).is_err());
        assert!(ok_reply(&serde_json::json!(null)).is_err());
    }

    #[tokio::test]
    async fn bad_input_is_refused_before_the_network() {
        let backend = SupabaseBackend::new("https://example.invalid", "sb_publishable_test", "jwt")
            .unwrap();
        assert!(matches!(
            backend.set_student_cohort("", None).await,
            Err(SyncError::Invalid(_))
        ));
        assert!(matches!(
            backend.set_student_cohort("s", Some("")).await,
            Err(SyncError::Invalid(_))
        ));
        // A mark is refused locally, so no request is sent.
        let mut ops = WatcherOps::new("abc", 1_800_000_000_000).unwrap();
        let id = ops.new_deed_key().unwrap();
        let mark = Pending {
            install: ops.install().to_owned(),
            operation: 1,
            change: crate::Change::Mark {
                id,
                day: werdy_core::WerdyDay::from_unix_days(1).unwrap(),
                entry: None,
            },
        };
        assert!(matches!(
            backend
                .watcher_push("s", std::slice::from_ref(&mark))
                .await,
            Err(SyncError::Invalid(_))
        ));
        assert!(matches!(
            backend.cohort_push("c", &[mark]).await,
            Err(SyncError::Invalid(_))
        ));
    }
}
