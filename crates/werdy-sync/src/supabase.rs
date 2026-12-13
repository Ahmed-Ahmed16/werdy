//! PostgREST RPC transport. Credentials stay in memory and are never formatted
//! into errors. Token refresh is the caller's job.

use std::time::Duration;

use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderValue};
use reqwest::{Client, Request, StatusCode, Url};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use werdy_core::DayBoundary;

use crate::reasons::{InputError, Refusal, ReplyError};
use crate::{Accepted, Backend, Batch, Pending, SyncError, invalid, rows};

pub(crate) mod auth;
mod cohort;
pub(crate) mod sharing;
pub(crate) mod warnings;

/// Client for the sync and sharing RPCs in `supabase/migrations`.
/// Uses only a public publishable key and the owner's current access token.
/// No Debug or Serialize implementation can expose these credentials.
pub struct SupabaseBackend {
    client: Client,
    rpc_url: Url,
    publishable_key: HeaderValue,
    authorization: HeaderValue,
}

#[derive(Serialize)]
struct PushRequest<'a> {
    batch: &'a [Pending],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PushReceipt {
    changes: Vec<Accepted>,
    cursor: u64,
}

#[derive(Serialize)]
struct PullRequest {
    after_cursor: u64,
}

/// Rows asked for in each page of the owner's own stream. The server allows
/// up to 1000 (`werdy_sync_pull_page`, issue #449).
const PULL_PAGE: u16 = 1_000;

#[derive(Serialize)]
struct PullPageRequest {
    after_cursor: u64,
    page_limit: u16,
}

/// One page of the owner's own stream.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PullPage {
    changes: Vec<crate::BatchRow>,
    cursor: u64,
    has_more: bool,
}

/// Whether a paged pull failed only because the database has no paged call
/// yet: migrations and the app deploy apart, and PostgREST answers 404 for a
/// function it does not know. Then `pull` reads the whole stream the old way.
/// Any other result stands.
fn needs_full_pull(paged: &Result<Batch, SyncError>) -> bool {
    matches!(paged, Err(SyncError::Http(404)))
}

/// Joins the pages of the stream after `cursor` into one batch, the shape
/// the engine reads. `fetch` reads the page after a cursor. A page must stay
/// within `limit`, never move the cursor back, and, when more follow, hold
/// rows and move the cursor on, so the loop always ends. The engine still
/// checks the joined stream is complete and in order.
async fn join_pages<F, Fut>(cursor: u64, limit: u16, mut fetch: F) -> Result<Batch, SyncError>
where
    F: FnMut(u64) -> Fut,
    Fut: std::future::Future<Output = Result<PullPage, SyncError>>,
{
    let mut batch = Batch {
        changes: Vec::new(),
        cursor,
    };
    loop {
        let page = fetch(batch.cursor).await?;
        let stalled = page.changes.is_empty() || page.cursor <= batch.cursor;
        if page.changes.len() > usize::from(limit)
            || page.cursor < batch.cursor
            || (page.has_more && stalled)
        {
            return Err(invalid(ReplyError::SyncPage));
        }
        batch.changes.extend(page.changes);
        batch.cursor = page.cursor;
        if !page.has_more {
            return Ok(batch);
        }
    }
}

#[derive(Serialize)]
struct TimeRequest {}

#[derive(Serialize)]
struct BoundaryReplacement<'a> {
    boundaries: &'a [DayBoundary],
    upload_order: u64,
}

#[derive(Deserialize)]
pub struct DayBoundaryUpload {
    pub length: u16,
    pub upload_order: u64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PushSubscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Serialize)]
struct PushReplace<'a, T> {
    subscription: &'a PushSubscription,
    reminders: &'a [T],
}

#[derive(Serialize)]
struct PushForget<'a> {
    endpoint: &'a str,
}

const DELETE_ACCOUNT: &str = "werdy_account_delete";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deleted {
    ok: bool,
}

fn deleted(reply: Deleted) -> Result<(), SyncError> {
    if reply.ok {
        Ok(())
    } else {
        Err(invalid(Refusal::AccountDelete))
    }
}

impl SupabaseBackend {
    /// Accepts an HTTPS project origin. HTTP is allowed only for loopback tests.
    /// Credentials, paths, queries and fragments in the base URL are rejected.
    pub fn new(
        base_url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<Self, SyncError> {
        let mut rpc_url = Url::parse(base_url).map_err(|_| invalid(ReplyError::SupabaseUrl))?;
        let loopback = matches!(
            rpc_url.host_str(),
            Some("localhost" | "127.0.0.1" | "[::1]")
        );
        if !(rpc_url.scheme() == "https" || rpc_url.scheme() == "http" && loopback)
            || rpc_url.host_str().is_none()
            || !rpc_url.username().is_empty()
            || rpc_url.password().is_some()
            || !matches!(rpc_url.path(), "" | "/")
            || rpc_url.query().is_some()
            || rpc_url.fragment().is_some()
        {
            return Err(invalid(ReplyError::InsecureUrl));
        }
        if !publishable_key.starts_with("sb_publishable_") || publishable_key.len() > 1_024 {
            return Err(invalid(ReplyError::NotPublishableKey));
        }
        rpc_url.set_path("/rest/v1/rpc/");
        let builder = Client::builder();
        // Native redirects could forward the apikey header to another host.
        // Browser fetch controls redirects itself. The caller must supply the
        // trusted project origin directly.
        #[cfg(not(target_arch = "wasm32"))]
        let builder = builder.redirect(reqwest::redirect::Policy::none());
        Ok(Self {
            client: builder.build().map_err(|_| transport_error())?,
            rpc_url,
            publishable_key: secret_header(publishable_key)?,
            authorization: authorization(access_token)?,
        })
    }

    /// Replaces the JWT after refresh. Invalid input leaves the old token intact.
    pub fn set_access_token(&mut self, access_token: &str) -> Result<(), SyncError> {
        self.authorization = authorization(access_token)?;
        Ok(())
    }

    /// Reads only the signed in owner's stream position. An owner without
    /// a stream has no changes yet. Row level security also limits this read.
    pub async fn remote_head(&self, owner: &str) -> Result<u64, SyncError> {
        #[derive(Deserialize)]
        struct Head {
            last_sequence: u64,
        }

        let url = self
            .rpc_url
            .join("../werdy_sync_heads")
            .map_err(|_| invalid(ReplyError::SyncUrl))?;
        let request = self
            .client
            .get(url)
            .query(&[
                ("select", "last_sequence"),
                ("owner", &format!("eq.{owner}")),
            ])
            .header("apikey", self.publishable_key.clone())
            .header(AUTHORIZATION, self.authorization.clone())
            .timeout(Duration::from_secs(10));
        #[cfg(target_arch = "wasm32")]
        let request = request.fetch_cache_no_store();
        let response = request.send().await.map_err(|_| transport_error())?;
        check_status(response.status())?;
        let rows: Vec<Head> =
            parse_response(&response.bytes().await.map_err(|_| transport_error())?)?;
        Ok(rows.first().map_or(0, |row| row.last_sequence))
    }

    /// Deletes the caller's server copy, shares and account. Records on the
    /// device are the caller's to keep.
    pub async fn delete_account(&self) -> Result<(), SyncError> {
        deleted(self.rpc(DELETE_ACCOUNT, &TimeRequest {}).await?)
    }

    /// Reserves the upload order before calculating the window on the device.
    pub async fn begin_day_boundary_upload(&self) -> Result<DayBoundaryUpload, SyncError> {
        self.rpc("werdy_day_boundary_begin", &TimeRequest {}).await
    }

    /// Replaces the signed in owner's UTC day boundaries.
    pub async fn replace_day_boundaries(
        &self,
        boundaries: &[DayBoundary],
        upload_order: u64,
    ) -> Result<(), SyncError> {
        self.rpc_void(
            "werdy_day_boundaries_replace_ordered",
            &BoundaryReplacement {
                boundaries,
                upload_order,
            },
        )
        .await
    }

    pub async fn push_replace<T: Serialize + Sync>(
        &self,
        subscription: &PushSubscription,
        reminders: &[T],
    ) -> Result<(), SyncError> {
        self.rpc_void(
            "werdy_push_replace",
            &PushReplace {
                subscription,
                reminders,
            },
        )
        .await
    }

    pub async fn push_forget(&self, endpoint: &str) -> Result<(), SyncError> {
        self.rpc_void("werdy_push_forget", &PushForget { endpoint })
            .await
    }

    fn request(&self, function: &str, arguments: &impl Serialize) -> Result<Request, SyncError> {
        let url = self
            .rpc_url
            .join(function)
            .map_err(|_| invalid(ReplyError::RpcPath))?;
        let builder = self
            .client
            .post(url)
            .header("apikey", self.publishable_key.clone())
            .header(AUTHORIZATION, self.authorization.clone())
            .header(ACCEPT, "application/json")
            .timeout(Duration::from_secs(30))
            .json(arguments);
        builder.build().map_err(|_| transport_error())
    }

    async fn rpc<T: DeserializeOwned>(
        &self,
        function: &str,
        arguments: &(impl Serialize + Sync),
    ) -> Result<T, SyncError> {
        let response = self
            .client
            .execute(self.request(function, arguments)?)
            .await
            .map_err(|_| transport_error())?;
        let status = response.status();
        let body = response.bytes().await.map_err(|_| transport_error())?;
        check_rpc_status(function, status, &body)?;
        parse_response(&body)
    }

    async fn rpc_void(
        &self,
        function: &str,
        arguments: &(impl Serialize + Sync),
    ) -> Result<(), SyncError> {
        let response = self
            .client
            .execute(self.request(function, arguments)?)
            .await
            .map_err(|_| transport_error())?;
        check_status(response.status())
    }
}

impl Backend for SupabaseBackend {
    async fn push(&mut self, changes: &[Pending]) -> Result<Batch, SyncError> {
        if changes.len() > 1_024 {
            return Err(invalid(InputError::BatchTooLarge));
        }
        for pending in changes {
            rows::validate_pending(pending)?;
        }
        let receipt: PushReceipt = self
            .rpc("werdy_sync_push", &PushRequest { batch: changes })
            .await?;
        Ok(Batch::new(receipt.changes, receipt.cursor))
    }

    async fn pull(&mut self, cursor: u64) -> Result<Batch, SyncError> {
        let this = &*self;
        let paged = join_pages(cursor, PULL_PAGE, |after_cursor| async move {
            let request = PullPageRequest {
                after_cursor,
                page_limit: PULL_PAGE,
            };
            this.rpc("werdy_sync_pull_page", &request).await
        })
        .await;
        if !needs_full_pull(&paged) {
            return paged;
        }
        self.rpc(
            "werdy_sync_pull",
            &PullRequest {
                after_cursor: cursor,
            },
        )
        .await
    }

    async fn server_time(&mut self) -> Result<u64, SyncError> {
        self.rpc("werdy_sync_server_time", &TimeRequest {}).await
    }
}

fn secret_header(secret: &str) -> Result<HeaderValue, SyncError> {
    let mut header =
        HeaderValue::from_str(secret).map_err(|_| invalid(ReplyError::CredentialHeader))?;
    header.set_sensitive(true);
    Ok(header)
}

fn authorization(token: &str) -> Result<HeaderValue, SyncError> {
    if token.is_empty()
        || token.len() > 16_384
        || token.bytes().any(|byte| byte.is_ascii_whitespace())
    {
        return Err(invalid(ReplyError::AccessToken));
    }
    secret_header(&format!("Bearer {token}"))
}

fn transport_error() -> SyncError {
    SyncError::Backend("Supabase transport failed".to_owned())
}

fn check_status(status: StatusCode) -> Result<(), SyncError> {
    if !status.is_success() {
        return Err(SyncError::Http(status.as_u16()));
    }
    Ok(())
}

fn check_rpc_status(function: &str, status: StatusCode, body: &[u8]) -> Result<(), SyncError> {
    #[derive(Deserialize)]
    struct RpcError {
        code: Option<String>,
        message: String,
    }
    if matches!(status, StatusCode::BAD_REQUEST | StatusCode::FORBIDDEN)
        && let Ok(error) = serde_json::from_slice::<RpcError>(body)
    {
        match (
            status,
            function,
            error.code.as_deref(),
            error.message.as_str(),
        ) {
            (StatusCode::FORBIDDEN, "werdy_sync_push", _, "deed is locked by a cohort watcher") => {
                return Err(SyncError::Locked);
            }
            (
                StatusCode::FORBIDDEN,
                "werdy_request_answer" | "werdy_code_request",
                Some("42501"),
                "cohort access denied",
            ) => return Err(SyncError::CohortAccessDenied),
            (
                StatusCode::BAD_REQUEST,
                "werdy_request_answer",
                Some("22023"),
                "student already belongs to a cohort",
            ) => return Err(SyncError::StudentAlreadyInCohort),
            (
                StatusCode::BAD_REQUEST,
                "werdy_request_send" | "werdy_code_request",
                Some("P0001"),
                "watch request limit reached",
            ) => return Err(SyncError::WatchRequestLimit),
            (
                StatusCode::BAD_REQUEST,
                "werdy_sync_push",
                Some("22023"),
                "operation id reused for different change",
            ) => return Err(SyncError::OperationReused),
            _ => {}
        }
    }
    check_status(status)
}

fn parse_response<T: DeserializeOwned>(body: &[u8]) -> Result<T, SyncError> {
    serde_json::from_slice(body).map_err(|_| invalid(ReplyError::RpcResponse))
}

#[cfg(test)]
mod tests;
