//! Cohort RPCs (decision 0053). Reading a student's deeds, marks and notes is
//! `SupabaseBackend::watch_pull` plus `WatchView`: the server lets a cohort
//! watcher pull a cohort student's stream the same way a share does.

use serde::Serialize;

use crate::cohort::{
    Cohort, CohortFlagContext, CohortInvite, CohortInviteInfo, JoinedCohort, MyCohort,
    check_cohort_batch, check_watcher_batch,
};
use crate::{Pending, SupabaseBackend, SyncError, invalid};

#[derive(Serialize)]
struct CohortOnly<'a> {
    cohort: &'a str,
}
#[derive(Serialize)]
struct Redeem<'a> {
    code: &'a str,
}
#[derive(Serialize)]
struct SetStudent<'a> {
    owner_id: &'a str,
    cohort: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    only_if_unassigned: Option<bool>,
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
    pub async fn cohort_flag_context(&self) -> Result<CohortFlagContext, SyncError> {
        self.rpc("werdy_cohort_flag_context", &super::TimeRequest {})
            .await
    }

    /// A watcher makes a one time code (10 characters, 24 hours, at most 5 unused
    /// per cohort) for another person to become a watcher of the cohort.
    pub async fn create_cohort_invite(&self, cohort: &str) -> Result<CohortInvite, SyncError> {
        id_ok(cohort)?;
        let reply: CohortInvite = self
            .rpc("werdy_cohort_invite_create", &CohortOnly { cohort })
            .await?;
        if reply.code.len() != 10
            || !reply
                .code
                .bytes()
                .all(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&b))
        {
            return Err(invalid("invalid invite reply"));
        }
        Ok(reply)
    }

    /// The unused invites of a cohort, without their codes. Watchers only.
    pub async fn list_cohort_invites(
        &self,
        cohort: &str,
    ) -> Result<Vec<CohortInviteInfo>, SyncError> {
        id_ok(cohort)?;
        self.rpc("werdy_cohort_invite_list", &CohortOnly { cohort })
            .await
    }

    /// Any signed in person redeems a code and becomes a watcher of its cohort.
    /// A wrong, used or expired code is an error. A full cohort is
    /// `SyncError::CohortFull`.
    pub async fn redeem_cohort_invite(&self, code: &str) -> Result<JoinedCohort, SyncError> {
        if code.is_empty() || code.len() > 32 {
            return Err(invalid("invite refused"));
        }
        #[derive(serde::Deserialize)]
        struct Reply {
            ok: bool,
            id: Option<String>,
            name: Option<String>,
        }
        let reply: Reply = self
            .rpc("werdy_cohort_invite_redeem", &Redeem { code })
            .await?;
        match (reply.ok, reply.id, reply.name) {
            (true, Some(id), Some(name)) => Ok(JoinedCohort { id, name }),
            _ => Err(invalid("invite refused")),
        }
    }

    /// The cohorts the signed in person watches, with watchers and students.
    pub async fn my_cohorts(&self) -> Result<Vec<Cohort>, SyncError> {
        self.rpc("werdy_cohort_mine", &super::TimeRequest {}).await
    }

    /// The signed in student's own cohort, or none.
    pub async fn my_cohort(&self) -> Result<Option<MyCohort>, SyncError> {
        self.rpc("werdy_my_cohort", &super::TimeRequest {}).await
    }

    /// Lists accepted connections that can be added to this cohort.
    pub async fn cohort_candidates(
        &self,
        cohort: &str,
    ) -> Result<Vec<crate::cohort::CohortPerson>, SyncError> {
        id_ok(cohort)?;
        self.rpc("werdy_cohort_candidates", &CohortOnly { cohort })
            .await
    }

    /// Adds an eligible student without moving them from another cohort.
    pub async fn add_student_to_cohort(
        &self,
        owner_id: &str,
        cohort: &str,
    ) -> Result<(), SyncError> {
        self.write_student_cohort(owner_id, Some(cohort), Some(true))
            .await
    }

    /// Puts a connected student in a cohort, moves them, or takes them out
    /// (`cohort` is `None`). Only a watcher may. A student who joins gets the
    /// cohort deeds. A student who leaves keeps them, unlocked.
    pub async fn set_student_cohort(
        &self,
        owner_id: &str,
        cohort: Option<&str>,
    ) -> Result<(), SyncError> {
        self.write_student_cohort(owner_id, cohort, None).await
    }

    async fn write_student_cohort(
        &self,
        owner_id: &str,
        cohort: Option<&str>,
        only_if_unassigned: Option<bool>,
    ) -> Result<(), SyncError> {
        id_ok(owner_id)?;
        if let Some(cohort) = cohort {
            id_ok(cohort)?;
        }
        let reply: serde_json::Value = self
            .rpc(
                "werdy_cohort_set_student",
                &SetStudent {
                    owner_id,
                    cohort,
                    only_if_unassigned,
                },
            )
            .await?;
        ok_reply(&reply)
    }

    /// Archives the exact note the watcher saw. A changed note must be read again.
    pub async fn archive_watched_note(
        &self,
        owner_id: &str,
        expected: &Pending,
    ) -> Result<(), SyncError> {
        id_ok(owner_id)?;
        check_watcher_batch(std::slice::from_ref(expected))?;
        let rpc = match expected.change {
            crate::Change::Note { note: Some(_), .. } => "werdy_watcher_archive_note",
            crate::Change::DeedNote { note: Some(_), .. } => "werdy_watcher_archive_deed_note",
            _ => return Err(invalid("note required")),
        };
        #[derive(Serialize)]
        struct ArchiveNote<'a> {
            owner_id: &'a str,
            expected: &'a Pending,
        }
        ok_reply(&self.rpc(rpc, &ArchiveNote { owner_id, expected }).await?)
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

    /// Edits a starter while the student's stream still matches the loaded records.
    pub async fn edit_watched_starter(
        &self,
        owner_id: &str,
        operation: &Pending,
        expected_cursor: u64,
    ) -> Result<(), SyncError> {
        id_ok(owner_id)?;
        check_watcher_batch(std::slice::from_ref(operation))?;
        #[derive(Serialize)]
        struct EditStarter<'a> {
            owner_id: &'a str,
            operation: &'a Pending,
            expected_cursor: u64,
        }
        let reply = self
            .rpc(
                "werdy_watcher_edit_starter",
                &EditStarter {
                    owner_id,
                    operation,
                    expected_cursor,
                },
            )
            .await?;
        ok_reply(&reply)
    }

    /// Writes a note only while the student's stream still matches the picker.
    pub async fn save_watched_deed_note(
        &self,
        owner_id: &str,
        op: &Pending,
        expected_cursor: u64,
        edit: bool,
    ) -> Result<(), SyncError> {
        id_ok(owner_id)?;
        check_watcher_batch(std::slice::from_ref(op))?;
        if !matches!(op.change, crate::Change::DeedNote { note: Some(_), .. }) {
            return Err(invalid("deed note required"));
        }
        #[derive(Serialize)]
        struct SaveDeedNote<'a> {
            owner_id: &'a str,
            op: &'a Pending,
            expected_cursor: u64,
            edit: bool,
        }
        let reply = self
            .rpc(
                "werdy_watcher_save_deed_note",
                &SaveDeedNote {
                    owner_id,
                    op,
                    expected_cursor,
                    edit,
                },
            )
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
                    only_if_unassigned: None,
                })
                .unwrap(),
                serde_json::json!({"owner_id":"s","cohort":null}),
            ),
            (
                "werdy_cohort_set_student",
                serde_json::to_value(SetStudent {
                    owner_id: "s",
                    cohort: Some("c"),
                    only_if_unassigned: Some(true),
                })
                .unwrap(),
                serde_json::json!({"owner_id":"s","cohort":"c","only_if_unassigned":true}),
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
    fn invite_wire_requests() {
        let backend = backend();
        for (name, body, expected) in [
            (
                "werdy_cohort_invite_create",
                serde_json::to_value(CohortOnly { cohort: "c" }).unwrap(),
                serde_json::json!({"cohort":"c"}),
            ),
            (
                "werdy_cohort_invite_redeem",
                serde_json::to_value(Redeem { code: "X" }).unwrap(),
                serde_json::json!({"code":"X"}),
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

    #[tokio::test]
    async fn bad_invite_input_is_refused_before_the_network() {
        let backend =
            SupabaseBackend::new("https://example.invalid", "sb_publishable_test", "jwt").unwrap();
        assert!(backend.redeem_cohort_invite("").await.is_err());
        assert!(backend.redeem_cohort_invite(&"A".repeat(33)).await.is_err());
        assert!(backend.create_cohort_invite("").await.is_err());
        assert!(backend.list_cohort_invites("").await.is_err());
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
        let backend =
            SupabaseBackend::new("https://example.invalid", "sb_publishable_test", "jwt").unwrap();
        assert!(matches!(
            backend.set_student_cohort("", None).await,
            Err(SyncError::Invalid(_))
        ));
        assert!(matches!(
            backend.set_student_cohort("s", Some("")).await,
            Err(SyncError::Invalid(_))
        ));
        // A mark is refused locally, so no request is sent.
        let mut ops = WatcherOps::new().unwrap();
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
            backend.watcher_push("s", std::slice::from_ref(&mark)).await,
            Err(SyncError::Invalid(_))
        ));
        assert!(matches!(
            backend.cohort_push("c", &[mark]).await,
            Err(SyncError::Invalid(_))
        ));
    }
}
