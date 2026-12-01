//! Sharing requests use the account token, but never the owner's sync engine.
//! Account deletion uses the same authenticated request path.
use super::{AccountStore, config, runtime};
use werdy_sync::{
    SentWatchRequest, ShareCode, SharePerson, SupabaseAuth, SupabaseBackend, SyncError,
    WatchDirection, WatchRequest, WatchView,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WatchAccess {
    ReadOnly,
    Cohort,
}

pub enum Request {
    Cohort(crate::cohort::live::Request),
    Lists,
    // Keep the action name specified for this request.
    #[allow(clippy::enum_variant_names)]
    SendWatchRequest(String, WatchDirection, WatchAccess),
    Accept(String, WatchAccess),
    Decline(String),
    Cancel(String),
    Create,
    Redeem(String),
    /// The caller's personal code, made on first use.
    MyCode,
    /// A new personal code; the old one stops working.
    RenewCode,
    /// Ask the owner of a code to let the caller follow them in this role,
    /// with the caller's cohort for a student or co mentor.
    FollowByCode(String, werdy_sync::LinkRole, Option<String>),
    /// Accept a request. The role and cohort only count for an email invite
    /// to follow the sender; a request that carries a role keeps its own.
    Answer(String, Option<werdy_sync::LinkRole>, Option<String>),
    Revoke(String),
    Leave(String),
    Read(String, Box<WatchView>),
    DeleteAccount,
    FlagPreference(bool),
    DismissFlag(String),
    #[cfg(target_os = "android")]
    RegisterPhone,
}
pub enum Reply {
    Cohort(super::cohort::Reply),
    Lists(
        Vec<SharePerson>,
        Vec<SharePerson>,
        Vec<WatchRequest>,
        Vec<SentWatchRequest>,
    ),
    Code(ShareCode),
    MyCode(werdy_sync::PersonalCode),
    Changed,
    View(Box<WatchView>),
    Flags(werdy_sync::FlagWarnings),
    #[cfg(target_os = "android")]
    DeviceToken(String),
}

pub async fn execute(
    store: &AccountStore,
    request: &Request,
    generation: u64,
) -> Result<Reply, SyncError> {
    let mut session = store.current_session(generation)?;
    let auth = SupabaseAuth::new(config::SUPABASE_URL, config::SUPABASE_KEY)?;
    if session.needs_refresh(crate::platform::change_time() / 1000, false) {
        session = auth
            .refresh(&session, crate::platform::change_time() / 1000)
            .await?;
        runtime::save_refresh(store, &session, generation)?;
    }
    let mut backend = SupabaseBackend::new(
        config::SUPABASE_URL,
        config::SUPABASE_KEY,
        &session.access_token,
    )?;
    let result = perform(&backend, request).await;
    if !matches!(result, Err(SyncError::Http(401))) {
        return result;
    }
    session = auth
        .refresh(&session, crate::platform::change_time() / 1000)
        .await?;
    runtime::save_refresh(store, &session, generation)?;
    backend.set_access_token(&session.access_token)?;
    perform(&backend, request).await
}

async fn perform(backend: &SupabaseBackend, request: &Request) -> Result<Reply, SyncError> {
    match request {
        Request::Cohort(request) => Ok(Reply::Cohort(
            super::cohort::perform(backend, request).await?,
        )),
        Request::Lists => Ok(Reply::Lists(
            backend.list_watchers().await?,
            backend.list_watched().await?,
            backend.incoming_watch_requests_with_consent().await?,
            backend.outgoing_watch_requests().await?,
        )),
        Request::SendWatchRequest(email, direction, access) => {
            match access {
                WatchAccess::ReadOnly => backend.send_watch_request(email, *direction).await?,
                WatchAccess::Cohort => backend.send_cohort_watch_request(email, *direction).await?,
            }
            Ok(Reply::Changed)
        }
        Request::Accept(id, access) => {
            match access {
                WatchAccess::ReadOnly => backend.accept_watch_request(id).await?,
                WatchAccess::Cohort => backend.accept_cohort_watch_request(id).await?,
            }
            Ok(Reply::Changed)
        }
        Request::Decline(id) => {
            backend.decline_watch_request(id).await?;
            Ok(Reply::Changed)
        }
        Request::Cancel(id) => {
            backend.cancel_watch_request(id).await?;
            Ok(Reply::Changed)
        }
        Request::Create => Ok(Reply::Code(backend.create_share_code().await?)),
        Request::MyCode => Ok(Reply::MyCode(backend.my_code().await?)),
        Request::RenewCode => Ok(Reply::MyCode(backend.renew_code().await?)),
        Request::FollowByCode(code, role, cohort) => {
            backend
                .request_by_code(code, *role, cohort.as_deref())
                .await?;
            Ok(Reply::Changed)
        }
        Request::Answer(id, role, cohort) => {
            backend.answer_request(id, *role, cohort.as_deref()).await?;
            Ok(Reply::Changed)
        }
        Request::Redeem(code) => {
            backend.redeem_share_code(code).await?;
            Ok(Reply::Changed)
        }
        Request::Revoke(id) => {
            backend.revoke_watcher(id).await?;
            Ok(Reply::Changed)
        }
        Request::Leave(id) => {
            backend.leave_share(id).await?;
            Ok(Reply::Changed)
        }
        Request::Read(id, view) => {
            let mut view = view.clone();
            // Pages keep incomplete deeds deferred. The UI is updated only after
            // the bounded stream is complete, and every page checks the share.
            loop {
                let page = backend.watch_pull(id, view.cursor(), 500).await?;
                let more = page.has_more;
                view.apply(page.batch())?;
                if !more {
                    break;
                }
            }
            Ok(Reply::View(view))
        }
        Request::DeleteAccount => {
            backend.delete_account().await?;
            Ok(Reply::Changed)
        }
        Request::FlagPreference(enabled) => {
            Ok(Reply::Flags(backend.set_flag_warnings(*enabled).await?))
        }
        Request::DismissFlag(id) => Ok(Reply::Flags(backend.dismiss_flag_warning(id).await?)),
        #[cfg(target_os = "android")]
        Request::RegisterPhone => Ok(Reply::DeviceToken(backend.flag_device_register().await?)),
    }
}
