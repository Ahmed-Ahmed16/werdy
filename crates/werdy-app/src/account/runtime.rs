use super::{AccountStore, Checkpoint, config, storage_error};
use crate::state::{AppState, SaveStatus};
use dioxus::prelude::*;
use std::{rc::Rc, time::Duration};
use werdy_store::{OwnerData, StoreError};
use werdy_sync::{Session, SupabaseAuth, SupabaseBackend, SyncError};

#[derive(Clone)]
pub struct AccountHandle(pub Rc<AccountStore>);

#[derive(Clone, Default, PartialEq)]
pub struct AccountView {
    pub generation: Option<u64>,
    pub email: Option<String>,
    pub signed_in: bool,
    pub last_sync: Option<u64>,
    pub error: Option<&'static str>,
    pub busy: bool,
    pub signing_out: bool,
    pub flag_warnings: Option<werdy_sync::FlagWarnings>,
}

pub fn view(store: &AccountStore) -> AccountView {
    let account = store.account.borrow();
    AccountView {
        generation: account.session.as_ref().map(|_| account.generation),
        email: account
            .session
            .as_ref()
            .and_then(|session| session.email.clone()),
        signed_in: account.session.is_some(),
        last_sync: account
            .checkpoint
            .as_ref()
            .and_then(|saved| saved.last_sync),
        error: account.error,
        signing_out: account.signing_out,
        busy: account.signing_in || account.schedule.running,
        flag_warnings: account.flag_warnings.clone(),
    }
}

pub fn use_background(mut state: Signal<AppState>) {
    let handle = use_context::<AccountHandle>();
    #[cfg(target_arch = "wasm32")]
    use_hook({
        let store = handle.0.clone();
        move || crate::platform::web_reminders::register(store)
    });
    let probe_store = handle.0.clone();
    let mut listener = use_hook(|| document::eval(include_str!("watch-sync.js")));
    use_drop(move || {
        let _ = listener.send("stop");
    });
    use_future(move || {
        let store = probe_store.clone();
        async move {
            while listener.recv::<()>().await.is_ok() {
                probe_remote_head(&store).await;
                if listener.send("ready").is_err() {
                    break;
                }
            }
        }
    });
    let initial = handle.0.clone();
    let mut status = use_signal(|| view(&initial));
    use_context_provider(|| status);
    use_future(move || {
        let store = handle.0.clone();
        async move {
            loop {
                let ready = {
                    let mut account = store.account.borrow_mut();
                    account.session.is_some()
                        && !account.sharing_busy
                        && account.schedule.start(elapsed_ms())
                };
                let flight = if ready { claim(&store).await } else { None };
                if let Some((_, checkpoint, generation)) = flight {
                    let store = store.clone();
                    let active = store.clone();
                    let task = spawn(async move {
                        let outcome = attempt(&store, checkpoint, generation).await;
                        if store.account.borrow().generation != generation {
                            store.release_flight();
                            return;
                        }
                        let success = match outcome {
                            Ok(outcome) => {
                                let mut state = state.write();
                                let saved =
                                    finish_attempt(&store, &mut state, &outcome, generation);
                                match saved {
                                    Ok(Some(records)) => {
                                        if matches!(outcome, Attempt::Collision(_)) {
                                            if state.owner_changed(store.as_ref()) {
                                                state.reload_from(store.as_ref());
                                            } else {
                                                state.accept_sync(records);
                                            }
                                            store.account.borrow_mut().error =
                                                Some(error_key(&SyncError::OperationReused));
                                            false
                                        } else {
                                            apply_successful_sync(&mut state, records, &store);
                                            true
                                        }
                                    }
                                    Ok(None) => false,
                                    Err(_) => {
                                        store.account.borrow_mut().error =
                                            Some("account-storage-error");
                                        false
                                    }
                                }
                            }
                            Err(error) => {
                                store.account.borrow_mut().error = Some(error_key(&error));
                                false
                            }
                        };
                        let mut account = store.account.borrow_mut();
                        if account.generation == generation {
                            if success {
                                account.error = None;
                            }
                            account.schedule.finish(elapsed_ms(), success);
                        }
                        drop(account);
                        store.release_flight();
                    });
                    *active.active_task.borrow_mut() = Some(task);
                }
                renew(&store).await;
                if state.peek().owner_changed(store.as_ref()) {
                    state.write().reload_from(store.as_ref());
                }
                let next = view(&store);
                if *status.peek() != next {
                    status.set(next);
                }
                sleep(Duration::from_secs(1)).await;
            }
        }
    });
}

/// A stalled probe must never hold the sync lease or delay a local edit.
async fn probe_remote_head(store: &AccountStore) {
    let generation = store.account.borrow().probe_generation();
    let Some(generation) = generation else { return };
    let Ok(session) = store.current_session(generation) else {
        return;
    };
    let Ok(backend) = SupabaseBackend::new(
        config::SUPABASE_URL,
        config::SUPABASE_KEY,
        &session.access_token,
    ) else {
        return;
    };
    match backend.remote_head(&session.user_id).await {
        Ok(cursor) => store
            .account
            .borrow_mut()
            .observed_remote_head(generation, cursor),
        Err(SyncError::Http(401)) => {
            let mut account = store.account.borrow_mut();
            if account.probe_generation() == Some(generation) {
                account.schedule.sync_now();
            }
        }
        Err(_) => {}
    }
}

/// Another copy of the app on this device may be syncing; this copy then
/// tries again later instead of pushing the same queue at the same time.
/// The lease is read and written under the cross tab lock, so two copies
/// that check in the same instant cannot both take it.
async fn claim(store: &Rc<AccountStore>) -> Option<super::Flight> {
    let claimed = store
        .locked(|store| store.claim_flight(crate::platform::change_time()))
        .await;
    let mut account = store.account.borrow_mut();
    match claimed {
        Some(Ok(Some(flight))) => return Some(flight),
        Some(Ok(None)) | None => {}
        Some(Err(_)) => account.error = Some("account-storage-error"),
    }
    if account.session.is_some() {
        account.schedule.finish(elapsed_ms(), false);
    }
    None
}

/// Keeps this copy's lease ahead of the clock while its sync runs.
async fn renew(store: &Rc<AccountStore>) {
    if !store.account.borrow().schedule.is_running() {
        return;
    }
    let renewed = store
        .locked(|store| store.renew_lease(crate::platform::change_time()))
        .await;
    if !matches!(renewed, Some(Ok(()))) {
        warn!("Sync lease renewal failed; it runs out by itself");
    }
}

pub(super) fn apply_successful_sync(
    state: &mut AppState,
    records: OwnerData,
    store: &AccountStore,
) {
    let held_deed_ids = store
        .account
        .borrow()
        .checkpoint
        .as_ref()
        .map(|checkpoint| checkpoint.engine.held_deed_ids())
        .unwrap_or_default();
    state.accept_successful_sync(records, store, &held_deed_ids);
}

pub(super) enum Attempt {
    Synced(Box<Checkpoint>),
    Collision(Box<werdy_sync::Collision>),
}

pub(super) fn finish_attempt(
    store: &AccountStore,
    state: &mut AppState,
    outcome: &Attempt,
    generation: u64,
) -> Result<Option<OwnerData>, StoreError> {
    if state.has_unsaved_changes() {
        {
            let mut account = store.account.borrow_mut();
            store.reread_session(&mut account)?;
            if account.generation != generation || account.session.is_none() {
                return Ok(None);
            }
        }
        state.save_to(store);
        if state.save_status != SaveStatus::Saved {
            return Err(storage_error());
        }
    }
    match outcome {
        Attempt::Synced(completed) => {
            store.complete(completed, generation, crate::platform::change_time())
        }
        Attempt::Collision(collision) => store.recover_collision(collision, generation),
    }
}

async fn attempt(
    store: &AccountStore,
    mut checkpoint: Checkpoint,
    generation: u64,
) -> Result<Attempt, SyncError> {
    let mut session = store.current_session(generation)?;
    let auth = SupabaseAuth::new(config::SUPABASE_URL, config::SUPABASE_KEY)?;
    if session.needs_refresh(crate::platform::change_time() / 1000, false) {
        session = auth
            .refresh(&session, crate::platform::change_time() / 1000)
            .await?;
        save_refresh(store, &session, generation)?;
    }
    let mut backend = SupabaseBackend::new(
        config::SUPABASE_URL,
        config::SUPABASE_KEY,
        &session.access_token,
    )?;
    let mut records = werdy_store::from_json(&checkpoint.records)
        .map_err(|_| SyncError::Invalid("invalid sync checkpoint".into()))?;
    let mut synced = checkpoint
        .engine
        .sync(&mut backend, &mut records, crate::platform::change_time)
        .await;
    if matches!(synced, Err(SyncError::Http(401))) {
        session = auth
            .refresh(&session, crate::platform::change_time() / 1000)
            .await?;
        save_refresh(store, &session, generation)?;
        backend.set_access_token(&session.access_token)?;
        synced = checkpoint
            .engine
            .sync(&mut backend, &mut records, crate::platform::change_time)
            .await;
    }
    if let Err(SyncError::Collision(collision)) = synced {
        return Ok(Attempt::Collision(collision));
    }
    let offset = synced?;
    for error in checkpoint.engine.local_only_errors() {
        warn!("Sync keeps a legacy row local: {error}");
    }
    if offset.milliseconds.abs() > 120_000 {
        warn!("Sync clock offset is {} ms", offset.milliseconds);
    }
    if let Err(error) = upload_day_boundaries(&backend, &records.settings).await {
        // A failed plan waits for the next sync while saved records still sync.
        warn!("Day boundary upload failed: {error}");
    }
    match backend.flag_warnings().await {
        Ok(warnings) => accept_flag_warnings(store, generation, warnings),
        Err(SyncError::Http(404)) => {}
        Err(error) => warn!("Flag warnings could not be read: {error}"),
    }
    #[cfg(target_arch = "wasm32")]
    if let Err(error) =
        crate::platform::web_reminders::refresh_flag_push(store, &backend, generation).await
    {
        warn!("Flag push registration could not refresh: {error}");
    }
    checkpoint.records = werdy_store::to_json(&records)
        .map_err(|_| SyncError::Invalid("invalid synced records".into()))?;
    Ok(Attempt::Synced(Box::new(checkpoint)))
}

pub fn accept_flag_warnings(
    store: &AccountStore,
    generation: u64,
    warnings: werdy_sync::FlagWarnings,
) {
    let mut account = store.account.borrow_mut();
    if account.generation == generation && account.session.is_some() {
        account.flag_warnings = Some(warnings);
    }
}

async fn upload_day_boundaries(
    backend: &SupabaseBackend,
    settings: &werdy_store::Settings,
) -> Result<(), SyncError> {
    let upload = backend.begin_day_boundary_upload().await?;
    let boundaries = crate::platform::day_boundaries(settings, upload.length)
        .map_err(|error| SyncError::Invalid(error.to_string()))?;
    backend
        .replace_day_boundaries(&boundaries, upload.upload_order)
        .await
}

pub(crate) fn save_refresh(
    store: &AccountStore,
    session: &Session,
    generation: u64,
) -> Result<(), SyncError> {
    let mut account = store.account.borrow_mut();
    if account.generation != generation
        || !account
            .session
            .as_ref()
            .is_some_and(|current| current.user_id == session.user_id)
    {
        return Err(SyncError::Invalid("account changed".into()));
    }
    // Keep a rotated refresh token in memory even if saving it fails.
    account.session = Some(session.clone());
    account.session_write_pending = true;
    drop(account);
    store.current_session(generation).map(|_| ())
}

pub fn error_key(error: &SyncError) -> &'static str {
    match error {
        SyncError::Http(400 | 401 | 403) => "account-session-error",
        _ => "account-sync-error",
    }
}

pub fn elapsed_ms() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.performance())
            .map_or(0, |clock| clock.now() as u64)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
        u64::try_from(
            START
                .get_or_init(std::time::Instant::now)
                .elapsed()
                .as_millis(),
        )
        .unwrap_or(u64::MAX)
    }
}

pub async fn sleep(duration: Duration) {
    #[cfg(target_arch = "wasm32")]
    gloo_timers::future::TimeoutFuture::new(duration.as_millis().min(u128::from(u32::MAX)) as u32)
        .await;
    #[cfg(not(target_arch = "wasm32"))]
    tokio::time::sleep(duration).await;
}

pub fn display_time(milliseconds: u64) -> Option<String> {
    let seconds = milliseconds / 1000;
    let day = werdy_core::WerdyDay::from_unix_days(i64::try_from(seconds / 86400).ok()?).ok()?;
    let (year, month, date) = day.date_parts();
    Some(format!(
        "{year:04}-{month:02}-{date:02} {:02}:{:02} UTC",
        seconds / 3600 % 24,
        seconds / 60 % 60
    ))
}
