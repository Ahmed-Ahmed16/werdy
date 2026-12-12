use crate::reasons::{InputError, Refusal, ReplyError};
use crate::{Batch, BatchRow, SupabaseBackend, SyncError, invalid, normalize_email};
use serde::{Deserialize, Serialize};

/// A bearer secret, intentionally without Debug or serialization for logging.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShareCode {
    pub code: String,
    pub expires_at: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharePerson {
    pub id: String,
    pub email: Option<String>,
    pub created_at: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchPage {
    pub changes: Vec<BatchRow>,
    pub cursor: u64,
    pub has_more: bool,
}

impl WatchPage {
    pub fn batch(self) -> Batch {
        Batch {
            changes: self.changes,
            cursor: self.cursor,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchDirection {
    WatchMe,
    WatchThem,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchRequest {
    pub id: String,
    pub email: Option<String>,
    pub direction: WatchDirection,
    pub created_at: u64,
    #[serde(default)]
    pub cohort_consent: bool,
    /// Set when the sender chose what the link is (a personal code request).
    /// None for an email request, where the follower chooses on accept.
    #[serde(default)]
    pub role: Option<LinkRole>,
    /// The cohort a student or co mentor request is for.
    #[serde(default)]
    pub cohort_id: Option<String>,
    /// That cohort's name. None when there is no cohort, or when the cohort
    /// was deleted while the request waited (the server joins it loosely).
    #[serde(default)]
    pub cohort_name: Option<String>,
}

#[derive(Serialize)]
struct SendWatch<'a> {
    email: &'a str,
    direction: WatchDirection,
    #[serde(skip_serializing_if = "Option::is_none")]
    cohort_consent: Option<bool>,
}

/// What a link between two people is. The person who follows chooses it.
/// Read from the server only: a role is sent through [`LinkRole::wire`],
/// which has no name for `Unknown`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkRole {
    /// Reads the records, changes nothing.
    View,
    /// Student of a cohort the follower runs.
    Student,
    /// Co mentor of a cohort the follower runs.
    CoMentor,
    /// A role this app does not know yet. A newer server may add one; the
    /// lists must still load, and the app leaves such a request alone.
    #[serde(other)]
    Unknown,
}

impl LinkRole {
    /// The role's name on the wire. None for `Unknown`, which is never sent.
    pub fn wire(self) -> Option<&'static str> {
        match self {
            Self::View => Some("view"),
            Self::Student => Some("student"),
            Self::CoMentor => Some("co_mentor"),
            Self::Unknown => None,
        }
    }
}

/// A person's own code. It only sends a request when someone enters it, so
/// it is shown and shared freely; still no Debug, to keep it out of logs.
#[derive(Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalCode {
    pub code: String,
}

#[derive(Serialize)]
struct CodeRequest<'a> {
    code: &'a str,
    role: &'static str,
    cohort: Option<&'a str>,
}

#[derive(Serialize)]
struct Answer<'a> {
    request_id: &'a str,
    role: Option<&'static str>,
    cohort: Option<&'a str>,
}

/// A code from the server must have the shape the server makes.
fn checked_code(reply: PersonalCode) -> Result<PersonalCode, SyncError> {
    if reply.code.len() != 10
        || !reply
            .code
            .bytes()
            .all(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&b))
    {
        return Err(invalid(ReplyError::PersonalCodeReply));
    }
    Ok(reply)
}

/// Mirrors the waiting sent request limit in werdy_request_send on the server.
pub const WATCH_REQUEST_LIMIT: u8 = 5;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SentWatchRequest {
    pub id: String,
    pub email: String,
    pub direction: WatchDirection,
    pub created_at: u64,
    pub expires_at: u64,
    /// Set when the sender chose what the link is (a personal code request).
    /// None for an email request, where the follower chooses on accept.
    #[serde(default)]
    pub role: Option<LinkRole>,
    /// The cohort a student or co mentor request is for.
    #[serde(default)]
    pub cohort_id: Option<String>,
    /// That cohort's name. None when there is no cohort, or when the cohort
    /// was deleted while the request waited (the server joins it loosely).
    #[serde(default)]
    pub cohort_name: Option<String>,
}
#[derive(Serialize)]
struct RequestId<'a> {
    request_id: &'a str,
}

#[derive(Serialize)]
struct AcceptWithConsent<'a> {
    request_id: &'a str,
    cohort_consent: bool,
}

#[derive(Serialize)]
struct Revoke<'a> {
    watcher_id: &'a str,
}
#[derive(Serialize)]
struct Leave<'a> {
    owner_id: &'a str,
}
#[derive(Serialize)]
struct Pull<'a> {
    owner_id: &'a str,
    after_cursor: u64,
    page_limit: u16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Outcome {
    ok: bool,
}

fn outcome(result: Outcome) -> Result<(), SyncError> {
    if result.ok {
        Ok(())
    } else {
        Err(invalid(Refusal::ShareRequest))
    }
}

impl SupabaseBackend {
    pub async fn send_watch_request(
        &self,
        email: &str,
        direction: WatchDirection,
    ) -> Result<(), SyncError> {
        self.send_watch_request_with_consent(email, direction, None)
            .await
    }

    /// Send only after the sender chooses cohort Support.
    pub async fn send_cohort_watch_request(
        &self,
        email: &str,
        direction: WatchDirection,
    ) -> Result<(), SyncError> {
        self.send_watch_request_with_consent(email, direction, Some(true))
            .await
    }

    async fn send_watch_request_with_consent(
        &self,
        email: &str,
        direction: WatchDirection,
        cohort_consent: Option<bool>,
    ) -> Result<(), SyncError> {
        let email = normalize_email(email)?;
        outcome(
            self.rpc(
                "werdy_request_send",
                &SendWatch {
                    email: &email,
                    direction,
                    cohort_consent,
                },
            )
            .await?,
        )
    }
    pub async fn incoming_watch_requests(&self) -> Result<Vec<WatchRequest>, SyncError> {
        self.rpc("werdy_request_incoming", &super::TimeRequest {})
            .await
    }
    pub async fn incoming_watch_requests_with_consent(
        &self,
    ) -> Result<Vec<WatchRequest>, SyncError> {
        self.rpc(
            "werdy_request_incoming_with_consent",
            &super::TimeRequest {},
        )
        .await
    }

    pub async fn outgoing_watch_requests(&self) -> Result<Vec<SentWatchRequest>, SyncError> {
        self.rpc("werdy_request_outgoing", &super::TimeRequest {})
            .await
    }
    pub async fn cancel_watch_request(&self, id: &str) -> Result<(), SyncError> {
        outcome(
            self.rpc("werdy_request_cancel", &RequestId { request_id: id })
                .await?,
        )
    }
    pub async fn accept_watch_request(&self, id: &str) -> Result<(), SyncError> {
        outcome(
            self.rpc("werdy_request_accept", &RequestId { request_id: id })
                .await?,
        )
    }
    /// Accept only after the recipient chooses cohort Support.
    pub async fn accept_cohort_watch_request(&self, id: &str) -> Result<(), SyncError> {
        outcome(
            self.rpc(
                "werdy_request_accept",
                &AcceptWithConsent {
                    request_id: id,
                    cohort_consent: true,
                },
            )
            .await?,
        )
    }

    pub async fn decline_watch_request(&self, id: &str) -> Result<(), SyncError> {
        outcome(
            self.rpc("werdy_request_decline", &RequestId { request_id: id })
                .await?,
        )
    }

    /// The caller's personal code, made on first use.
    pub async fn my_code(&self) -> Result<PersonalCode, SyncError> {
        checked_code(self.rpc("werdy_code_mine", &super::TimeRequest {}).await?)
    }
    /// A new personal code. The old one stops working at once.
    pub async fn renew_code(&self) -> Result<PersonalCode, SyncError> {
        checked_code(self.rpc("werdy_code_renew", &super::TimeRequest {}).await?)
    }
    /// Asks the owner of `code` to let the caller follow them as `role`. A
    /// student or co mentor role names one of the caller's cohorts.
    pub async fn request_by_code(
        &self,
        code: &str,
        role: LinkRole,
        cohort: Option<&str>,
    ) -> Result<(), SyncError> {
        if code.len() > 32 {
            return Err(invalid(InputError::CodeTooLong));
        }
        let role = role
            .wire()
            .ok_or_else(|| invalid(InputError::UnknownRole))?;
        outcome(
            self.rpc("werdy_code_request", &CodeRequest { code, role, cohort })
                .await?,
        )
    }
    /// Accepts a request. When the request already carries a role, the
    /// server keeps the sender's choice and ignores `role` and `cohort`.
    pub async fn answer_request(
        &self,
        id: &str,
        role: Option<LinkRole>,
        cohort: Option<&str>,
    ) -> Result<(), SyncError> {
        outcome(
            self.rpc(
                "werdy_request_answer",
                &Answer {
                    request_id: id,
                    role: match role {
                        Some(role) => Some(
                            role.wire()
                                .ok_or_else(|| invalid(InputError::UnknownRole))?,
                        ),
                        None => None,
                    },
                    cohort,
                },
            )
            .await?,
        )
    }

    pub async fn create_share_code(&self) -> Result<ShareCode, SyncError> {
        let reply: ShareCode = self
            .rpc("werdy_share_create", &super::TimeRequest {})
            .await?;
        if reply.code.len() != 10
            || !reply
                .code
                .bytes()
                .all(|b| b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789".contains(&b))
        {
            return Err(invalid(ReplyError::ShareReply));
        }
        Ok(reply)
    }
    pub async fn list_watchers(&self) -> Result<Vec<SharePerson>, SyncError> {
        self.rpc("werdy_share_watchers", &super::TimeRequest {})
            .await
    }
    pub async fn list_watched(&self) -> Result<Vec<SharePerson>, SyncError> {
        self.rpc("werdy_share_watched", &super::TimeRequest {})
            .await
    }
    pub async fn revoke_watcher(&self, watcher_id: &str) -> Result<(), SyncError> {
        outcome(
            self.rpc("werdy_share_revoke", &Revoke { watcher_id })
                .await?,
        )
    }
    /// Leave my cohort. Every mentor of that cohort stops reading my records.
    pub async fn leave_cohort(&self, cohort: &str) -> Result<(), SyncError> {
        outcome(
            self.rpc(
                "werdy_cohort_leave",
                &serde_json::json!({ "cohort": cohort }),
            )
            .await?,
        )
    }
    pub async fn leave_share(&self, owner_id: &str) -> Result<(), SyncError> {
        outcome(self.rpc("werdy_share_leave", &Leave { owner_id }).await?)
    }
    pub async fn watch_pull(
        &self,
        owner_id: &str,
        after_cursor: u64,
        page_limit: u16,
    ) -> Result<WatchPage, SyncError> {
        if !(1..=500).contains(&page_limit) {
            return Err(invalid(InputError::WatchLimit));
        }
        let page: WatchPage = self
            .rpc(
                "werdy_watch_pull",
                &Pull {
                    owner_id,
                    after_cursor,
                    page_limit,
                },
            )
            .await?;
        if page.changes.len() > usize::from(page_limit) || page.has_more && page.changes.is_empty()
        {
            return Err(invalid(ReplyError::WatchPage));
        }
        Ok(page)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server added role, cohort_id and cohort_name to both request lists
    /// (20261203000000_personal_codes.sql). Both shapes must parse, every
    /// field must land, and any other unknown field is still refused.
    #[test]
    fn request_lists_read_the_personal_code_fields() {
        let incoming: Vec<WatchRequest> = serde_json::from_str(
            r#"[{"id":"r1","email":"a@b.test","direction":"watch_them","created_at":1,
            "cohort_consent":true,"role":"student","cohort_id":"c1","cohort_name":"Fajr"}]"#,
        )
        .unwrap();
        assert_eq!(incoming[0].role, Some(LinkRole::Student));
        assert_eq!(incoming[0].cohort_id.as_deref(), Some("c1"));
        assert_eq!(incoming[0].cohort_name.as_deref(), Some("Fajr"));
        let outgoing: Vec<SentWatchRequest> = serde_json::from_str(
            r#"[{"id":"r2","email":"a@b.test","direction":"watch_me","created_at":1,
            "expires_at":2,"role":null,"cohort_id":null,"cohort_name":null}]"#,
        )
        .unwrap();
        assert_eq!(outgoing[0].role, None);
        assert_eq!(outgoing[0].cohort_name, None);
        let older: Vec<WatchRequest> = serde_json::from_str(
            r#"[{"id":"r3","email":null,"direction":"watch_me","created_at":1}]"#,
        )
        .unwrap();
        assert_eq!(older[0].role, None);
        // A role from a newer server still parses, so the lists keep loading.
        let newer: WatchRequest = serde_json::from_str(
            r#"{"id":"r","email":null,"direction":"watch_them","created_at":1,"role":"boss"}"#,
        )
        .unwrap();
        assert_eq!(newer.role, Some(LinkRole::Unknown));
        assert!(
            serde_json::from_str::<WatchRequest>(
                r#"{"id":"r","email":null,"direction":"watch_them","created_at":1,"kind":"view"}"#
            )
            .is_err()
        );
    }

    #[test]
    fn personal_code_bodies_match_the_sql_parameters() {
        assert_eq!(
            serde_json::to_value(CodeRequest {
                code: "K7Q2M9XA3P",
                role: "student",
                cohort: Some("c1"),
            })
            .unwrap(),
            serde_json::json!({"code":"K7Q2M9XA3P","role":"student","cohort":"c1"})
        );
        assert_eq!(
            serde_json::to_value(CodeRequest {
                code: "K7Q2M9XA3P",
                role: LinkRole::CoMentor.wire().unwrap(),
                cohort: Some("c1"),
            })
            .unwrap(),
            serde_json::json!({"code":"K7Q2M9XA3P","role":"co_mentor","cohort":"c1"})
        );
        // PostgREST picks the function by its argument names, so a missing
        // cohort is sent as null, never left out.
        assert_eq!(
            serde_json::to_value(CodeRequest {
                code: "K7Q2M9XA3P",
                role: "view",
                cohort: None,
            })
            .unwrap(),
            serde_json::json!({"code":"K7Q2M9XA3P","role":"view","cohort":null})
        );
        assert_eq!(
            serde_json::to_value(Answer {
                request_id: "r1",
                role: Some("co_mentor"),
                cohort: None,
            })
            .unwrap(),
            serde_json::json!({"request_id":"r1","role":"co_mentor","cohort":null})
        );
    }

    #[test]
    fn only_known_roles_have_a_wire_name() {
        assert_eq!(LinkRole::View.wire(), Some("view"));
        assert_eq!(LinkRole::Student.wire(), Some("student"));
        assert_eq!(LinkRole::CoMentor.wire(), Some("co_mentor"));
        assert_eq!(LinkRole::Unknown.wire(), None);
    }

    #[test]
    fn personal_code_replies_are_checked() {
        assert!(
            checked_code(PersonalCode {
                code: "K7Q2M9XA3P".into()
            })
            .is_ok()
        );
        for bad in ["K7Q2M9XA3", "K7Q2M9XA3PP", "K7Q2M9XA3O", "k7q2m9xa3p"] {
            assert!(
                checked_code(PersonalCode { code: bad.into() }).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn sent_requests_require_email_and_expiry_and_reject_extra_fields() {
        let reply = serde_json::json!([{
            "id":"request", "email":"receiver@example.test", "direction":"watch_them",
            "created_at":1, "expires_at":2592000001_u64
        }]);
        let requests: Vec<SentWatchRequest> =
            super::super::parse_response(&serde_json::to_vec(&reply).unwrap()).unwrap();
        assert_eq!(requests[0].email, "receiver@example.test");
        assert_eq!(requests[0].direction, WatchDirection::WatchThem);
        assert_eq!(requests[0].expires_at - requests[0].created_at, 2592000000);
        for field in ["email", "expires_at"] {
            let mut invalid = reply.clone();
            invalid[0].as_object_mut().unwrap().remove(field);
            assert!(
                super::super::parse_response::<Vec<SentWatchRequest>>(
                    &serde_json::to_vec(&invalid).unwrap()
                )
                .is_err()
            );
        }
        let mut extra = reply;
        extra[0]["declined"] = true.into();
        assert!(
            super::super::parse_response::<Vec<SentWatchRequest>>(
                &serde_json::to_vec(&extra).unwrap()
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn invalid_watch_email_is_refused_before_network() {
        let backend =
            SupabaseBackend::new("https://example.invalid", "sb_publishable_test", "jwt").unwrap();
        assert!(matches!(
            backend
                .send_watch_request("bad", WatchDirection::WatchMe)
                .await,
            Err(SyncError::Invalid(_))
        ));
    }

    #[test]
    fn watch_request_wire_contract_is_strict() {
        let backend =
            SupabaseBackend::new("https://example.test", "sb_publishable_test", "jwt").unwrap();
        for (name, body, expected) in [
            (
                "werdy_request_send",
                serde_json::to_value(SendWatch {
                    email: "a@b",
                    direction: WatchDirection::WatchMe,
                    cohort_consent: None,
                })
                .unwrap(),
                serde_json::json!({"email":"a@b","direction":"watch_me"}),
            ),
            (
                "werdy_request_send",
                serde_json::to_value(SendWatch {
                    email: "a@b",
                    direction: WatchDirection::WatchMe,
                    cohort_consent: Some(true),
                })
                .unwrap(),
                serde_json::json!({"email":"a@b","direction":"watch_me","cohort_consent":true}),
            ),
            (
                "werdy_request_accept",
                serde_json::to_value(AcceptWithConsent {
                    request_id: "id",
                    cohort_consent: true,
                })
                .unwrap(),
                serde_json::json!({"request_id":"id","cohort_consent":true}),
            ),
            (
                "werdy_request_incoming",
                serde_json::json!({}),
                serde_json::json!({}),
            ),
            (
                "werdy_request_outgoing",
                serde_json::to_value(super::super::TimeRequest {}).unwrap(),
                serde_json::json!({}),
            ),
            (
                "werdy_request_cancel",
                serde_json::to_value(RequestId { request_id: "id" }).unwrap(),
                serde_json::json!({"request_id":"id"}),
            ),
            (
                "werdy_request_accept",
                serde_json::to_value(RequestId { request_id: "id" }).unwrap(),
                serde_json::json!({"request_id":"id"}),
            ),
            (
                "werdy_request_decline",
                serde_json::to_value(RequestId { request_id: "id" }).unwrap(),
                serde_json::json!({"request_id":"id"}),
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
        let requests: Vec<WatchRequest> = super::super::parse_response(
            br#"[{"id":"id","email":null,"direction":"watch_me","created_at":1}]"#,
        )
        .unwrap();
        assert_eq!(requests[0].direction, WatchDirection::WatchMe);
        assert!(!requests[0].cohort_consent);
        let cohort: WatchRequest = super::super::parse_response(
            br#"{"id":"id","email":null,"direction":"watch_me","created_at":1,"cohort_consent":true}"#,
        )
        .unwrap();
        assert!(cohort.cohort_consent);
        assert_eq!(
            serde_json::to_value(WatchDirection::WatchThem).unwrap(),
            "watch_them"
        );
        assert!(
            super::super::parse_response::<WatchRequest>(
                br#"{"id":"id","email":null,"direction":"watch_me","created_at":1,"extra":true}"#
            )
            .is_err()
        );
        assert!(super::super::parse_response::<Outcome>(br#"{"ok":true,"extra":true}"#).is_err());
        assert!(outcome(super::super::parse_response(br#"{"ok":false}"#).unwrap()).is_err());
    }

    #[test]
    fn sharing_wire_requests_and_canned_replies_do_not_leak_secrets() {
        let backend =
            SupabaseBackend::new("https://example.test", "sb_publishable_test", "jwt").unwrap();
        for (name, body, expected) in [
            (
                "werdy_share_create",
                serde_json::json!({}),
                serde_json::json!({}),
            ),
            (
                "werdy_share_watchers",
                serde_json::json!({}),
                serde_json::json!({}),
            ),
            (
                "werdy_share_watched",
                serde_json::json!({}),
                serde_json::json!({}),
            ),
            (
                "werdy_share_revoke",
                serde_json::to_value(Revoke { watcher_id: "id" }).unwrap(),
                serde_json::json!({"watcher_id":"id"}),
            ),
            (
                "werdy_share_leave",
                serde_json::to_value(Leave { owner_id: "id" }).unwrap(),
                serde_json::json!({"owner_id":"id"}),
            ),
            (
                "werdy_watch_pull",
                serde_json::to_value(Pull {
                    owner_id: "id",
                    after_cursor: 3,
                    page_limit: 50,
                })
                .unwrap(),
                serde_json::json!({"owner_id":"id","after_cursor":3,"page_limit":50}),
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
        let code: ShareCode =
            super::super::parse_response(br#"{"code":"ABCDEFGHJK","expires_at":1000}"#).unwrap();
        assert_eq!(code.expires_at, 1000);
        let people: Vec<SharePerson> = super::super::parse_response(
            br#"[{"id":"id","email":"owner@example.test","created_at":1}]"#,
        )
        .unwrap();
        assert_eq!(people[0].email.as_deref(), Some("owner@example.test"));
        let page: WatchPage =
            super::super::parse_response(br#"{"changes":[],"cursor":0,"has_more":false}"#).unwrap();
        assert_eq!(page.batch().cursor, 0);
        assert!(outcome(Outcome { ok: true }).is_ok());
        assert!(outcome(Outcome { ok: false }).is_err());
        let error =
            super::super::parse_response::<ShareCode>(br#"{"code":"SECRET","token":"JWT"}"#)
                .err()
                .unwrap()
                .to_string();
        assert!(!error.contains("SECRET") && !error.contains("JWT"));
    }
}
