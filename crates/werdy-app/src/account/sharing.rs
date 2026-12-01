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

/// A request in either list. Only the role matters here.
trait CarriesRole {
    fn role(&self) -> Option<werdy_sync::LinkRole>;
}
impl CarriesRole for WatchRequest {
    fn role(&self) -> Option<werdy_sync::LinkRole> {
        self.role
    }
}
impl CarriesRole for SentWatchRequest {
    fn role(&self) -> Option<werdy_sync::LinkRole> {
        self.role
    }
}

/// Keeps the requests made by email. The old request cards only know those:
/// a request that carries a role (made with a personal code) would read as a
/// plain "wants to watch you" there. The Support tab shows those instead.
fn email_requests_only<T: CarriesRole>(requests: Vec<T>) -> Vec<T> {
    requests
        .into_iter()
        .filter(|request| request.role().is_none())
        .collect()
}

async fn perform(backend: &SupabaseBackend, request: &Request) -> Result<Reply, SyncError> {
    match request {
        Request::Cohort(request) => Ok(Reply::Cohort(
            super::cohort::perform(backend, request).await?,
        )),
        Request::Lists => Ok(Reply::Lists(
            backend.list_watchers().await?,
            backend.list_watched().await?,
            email_requests_only(backend.incoming_watch_requests_with_consent().await?),
            email_requests_only(backend.outgoing_watch_requests().await?),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, role: Option<werdy_sync::LinkRole>) -> WatchRequest {
        WatchRequest {
            id: id.into(),
            email: None,
            direction: WatchDirection::WatchThem,
            created_at: 1,
            cohort_consent: false,
            role,
            cohort_id: None,
            cohort_name: None,
        }
    }

    /// The old request cards only know email requests. A request that carries
    /// a role (made with a personal code) would read as "wants to watch you"
    /// there, so those cards never see it; the Support tab shows it.
    #[test]
    fn old_request_cards_only_get_email_requests() {
        let kept = email_requests_only(vec![
            request("email", None),
            request("view", Some(werdy_sync::LinkRole::View)),
            request("co", Some(werdy_sync::LinkRole::CoMentor)),
        ]);
        let ids: Vec<&str> = kept.iter().map(|request| request.id.as_str()).collect();
        assert_eq!(ids, ["email"]);
    }
}
