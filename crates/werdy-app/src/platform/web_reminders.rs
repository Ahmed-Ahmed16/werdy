use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use dioxus::{
    document::{self, Eval},
    prelude::{spawn, warn},
};
use serde::Deserialize;
use werdy_core::WerdyDay;
use werdy_store::OwnerData;
use werdy_sync::{PushSubscription, SupabaseAuth, SupabaseBackend};

use crate::{
    account::{AccountStore, config, runtime},
    i18n::Texts,
    reminders,
};

const ENABLED_KEY: &str = "werdy.push.enabled";
const WARNINGS_KEY: &str = "werdy.push.flag-warnings";
const CARD_DISMISSED_KEY: &str = "werdy.push.card-dismissed";

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
pub struct BrowserStatus {
    pub supported: bool,
    pub ios: bool,
    pub standalone: bool,
    pub permission: Permission,
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Permission {
    Granted,
    Denied,
    #[default]
    Default,
}

#[derive(Default)]
struct Queue {
    store: Weak<AccountStore>,
    pending: Option<OwnerData>,
    running: bool,
    sent: reminders::SentBatch,
}

/// Another path changed what the server holds for this subscription.
fn forget_sent_batch() {
    QUEUE.with_borrow_mut(|queue| queue.sent.forget());
}

thread_local! { static QUEUE: RefCell<Queue> = RefCell::new(Queue::default()); }

pub fn register(store: Rc<AccountStore>) {
    QUEUE.with_borrow_mut(|queue| queue.store = Rc::downgrade(&store));
}

pub fn enabled() -> bool {
    push_enabled(ENABLED_KEY)
}

pub fn card_dismissed() -> bool {
    push_enabled(CARD_DISMISSED_KEY)
}

pub fn dismiss_card() -> Result<(), String> {
    set_push_enabled(CARD_DISMISSED_KEY, true)
}

pub fn flag_push_enabled() -> bool {
    push_enabled(WARNINGS_KEY)
}

fn push_enabled(key: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(key).ok().flatten())
        .is_some_and(|value| value == "true")
}

fn set_enabled(value: bool) -> Result<(), String> {
    set_push_enabled(ENABLED_KEY, value)
}

fn set_push_enabled(key: &str, value: bool) -> Result<(), String> {
    let storage = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .ok_or_else(|| "browser storage unavailable".to_owned())?;
    storage
        .set_item(key, if value { "true" } else { "false" })
        .map_err(|_| "browser storage unavailable".to_owned())
}

fn browser(operation: &str) -> Eval {
    document::eval(&format!(
        "const operation={}; const key={};\n{}",
        crate::ui::js_string(operation),
        crate::ui::js_string(config::VAPID_PUBLIC_KEY),
        include_str!("push.js")
    ))
}

pub async fn status() -> BrowserStatus {
    browser("status")
        .join::<BrowserStatus>()
        .await
        .unwrap_or_default()
}

/// Created in the tap handler so browser permission starts with user activation.
pub fn subscribe_from_tap() -> Eval {
    browser("subscribe")
}

pub async fn finish_subscribe(
    store: &AccountStore,
    generation: u64,
    owner: &OwnerData,
    request: Eval,
) -> Result<bool, String> {
    forget_sent_batch();
    let uploaded: RefCell<Option<(SupabaseBackend, PushSubscription)>> = RefCell::new(None);
    let result = super::subscribe_and_upload(
        || async move {
            request
                .join::<Option<PushSubscription>>()
                .await
                .map_err(|_| "push subscription failed".to_owned())
        },
        |subscription| {
            let uploaded = &uploaded;
            async move {
                if !super::push_upload_allowed(super::data_mode()) {
                    return Err("push upload disabled in demo mode".to_owned());
                }
                let plan = plan(owner)?;
                let batch = reminders::web_batch(owner, &plan, &Texts::load(), |date, minute| {
                    super::local_time::epoch_with_lookup(date, minute, offset_at)
                })?;
                let (backend, current_generation) = backend(store).await?;
                if current_generation != generation {
                    return Err("account changed".to_owned());
                }
                backend
                    .push_replace(&subscription, &batch)
                    .await
                    .map_err(|error| error.to_string())?;
                // A sign out that started while the upload was pending has
                // already cleared the enabled flag. Do not let this finish undo it.
                let account_moved = {
                    let account = store.account.borrow();
                    account.generation != generation || account.signing_out
                };
                if account_moved {
                    let _ = backend.push_forget(&subscription.endpoint).await;
                    return Err("account changed".to_owned());
                }
                *uploaded.borrow_mut() = Some((backend, subscription));
                Ok(())
            }
        },
        || set_enabled(true),
    )
    .await;
    if result.is_err()
        && let Some((backend, subscription)) = uploaded.into_inner()
    {
        let _ = if flag_push_enabled() {
            backend.push_stop_reminders(&subscription.endpoint).await
        } else {
            backend.push_forget(&subscription.endpoint).await
        };
    }
    result
}

pub async fn finish_flag_subscribe(
    store: &AccountStore,
    generation: u64,
    request: Eval,
) -> Result<bool, String> {
    let Some(subscription) = request
        .join::<Option<PushSubscription>>()
        .await
        .map_err(|_| "warning push subscription failed".to_owned())?
    else {
        return Ok(false);
    };
    let (backend, current_generation) = backend(store).await?;
    if current_generation != generation {
        return Err("account changed".to_owned());
    }
    backend
        .flag_push_subscribe(&subscription)
        .await
        .map_err(|error| error.to_string())?;
    if store.account.borrow().generation != generation {
        backend
            .push_forget(&subscription.endpoint)
            .await
            .map_err(|error| error.to_string())?;
        return Err("account changed".to_owned());
    }
    set_push_enabled(WARNINGS_KEY, true)?;
    Ok(true)
}

pub async fn refresh_flag_push(
    store: &AccountStore,
    backend: &SupabaseBackend,
    generation: u64,
) -> Result<(), String> {
    if !flag_push_enabled() {
        return Ok(());
    }
    let subscription = current().await?;
    if store.account.borrow().generation != generation {
        return Ok(());
    }
    let Some(subscription) = subscription else {
        return set_push_enabled(WARNINGS_KEY, false);
    };
    let registered = backend
        .flag_push_registered(&subscription.endpoint)
        .await
        .map_err(|error| error.to_string())?;
    if !registered && store.account.borrow().generation == generation {
        if !enabled() {
            browser("unsubscribe")
                .join::<bool>()
                .await
                .map_err(|_| "expired warning subscription could not be removed".to_owned())?;
        }
        if store.account.borrow().generation == generation {
            set_push_enabled(WARNINGS_KEY, false)?;
        }
    }
    Ok(())
}

async fn current() -> Result<Option<PushSubscription>, String> {
    browser("current")
        .join::<Option<PushSubscription>>()
        .await
        .map_err(|_| "push subscription lookup failed".to_owned())
}

async fn recover() -> Result<Option<PushSubscription>, String> {
    browser("resubscribe")
        .join::<Option<PushSubscription>>()
        .await
        .map_err(|_| "push subscription recovery failed".to_owned())
}

pub async fn forget(store: &AccountStore) -> Result<(), String> {
    forget_with_intent(store, super::ForgetIntent::Settings).await
}

pub async fn forget_on_sign_out(store: &AccountStore) -> Result<(), String> {
    forget_with_intent(store, super::ForgetIntent::SignOut).await
}

pub async fn forget_after_account_delete(store: &AccountStore) -> Result<(), String> {
    forget_with_intent(store, super::ForgetIntent::AccountDeleted).await
}

async fn forget_with_intent(
    store: &AccountStore,
    intent: super::ForgetIntent,
) -> Result<(), String> {
    forget_sent_batch();
    if matches!(
        intent,
        super::ForgetIntent::SignOut | super::ForgetIntent::AccountDeleted
    ) {
        set_enabled(false)?;
        set_push_enabled(WARNINGS_KEY, false)?;
    }
    if config::VAPID_PUBLIC_KEY.is_empty() || !status().await.supported {
        return Ok(());
    }
    let was_enabled = enabled();
    if matches!(intent, super::ForgetIntent::Settings) {
        set_enabled(false)?;
    }
    let mut unsubscribed = false;
    let result = async {
        if let Some(subscription) = current().await? {
            if matches!(intent, super::ForgetIntent::Settings) && flag_push_enabled() {
                let (backend, _) = backend(store).await?;
                return backend
                    .push_stop_reminders(&subscription.endpoint)
                    .await
                    .map_err(|error| error.to_string());
            }
            super::unsubscribe_then_forget(
                intent,
                async {
                    browser("unsubscribe")
                        .join::<bool>()
                        .await
                        .map_err(|_| "push unsubscribe failed".to_owned())?;
                    unsubscribed = true;
                    Ok(())
                },
                || async {
                    let (backend, _) = backend(store).await?;
                    backend
                        .push_forget(&subscription.endpoint)
                        .await
                        .map_err(|error| error.to_string())
                },
            )
            .await?;
        }
        Ok(())
    }
    .await;
    if result.is_err() && super::restore_push_flag_after_failure(intent, unsubscribed) {
        let _ = set_enabled(was_enabled);
    }
    result
}

pub fn enqueue(owner: &OwnerData) {
    if !super::push_upload_allowed(super::data_mode())
        || config::VAPID_PUBLIC_KEY.is_empty()
        || !enabled()
    {
        return;
    }
    let store = QUEUE.with_borrow_mut(|queue| {
        let store = queue.store.upgrade()?;
        store.account.borrow().session.as_ref()?;
        queue.pending = Some(owner.clone());
        if queue.running {
            return None;
        }
        queue.running = true;
        Some(store)
    });
    if let Some(store) = store {
        spawn(async move {
            loop {
                let next = QUEUE.with_borrow_mut(|queue| {
                    let pending = queue.pending.take();
                    if pending.is_none() {
                        queue.running = false;
                    }
                    pending
                });
                let Some(owner) = next else { break };
                if let Err(error) = replace(&store, &owner).await {
                    warn!("Push reminder replacement failed: {error}");
                }
            }
        });
    }
}

async fn backend(store: &AccountStore) -> Result<(SupabaseBackend, u64), String> {
    let (mut session, generation) = {
        let account = store.account.borrow();
        (
            account
                .session
                .clone()
                .ok_or_else(|| "signed out".to_owned())?,
            account.generation,
        )
    };
    if session.needs_refresh(crate::platform::change_time() / 1000, false) {
        let auth = SupabaseAuth::new(config::SUPABASE_URL, config::SUPABASE_KEY)
            .map_err(|error| error.to_string())?;
        session = auth
            .refresh(&session, crate::platform::change_time() / 1000)
            .await
            .map_err(|error| error.to_string())?;
        runtime::save_refresh(store, &session, generation).map_err(|error| error.to_string())?;
    }
    if store.account.borrow().generation != generation {
        return Err("account changed".into());
    }
    let backend = SupabaseBackend::new(
        config::SUPABASE_URL,
        config::SUPABASE_KEY,
        &session.access_token,
    )
    .map_err(|error| error.to_string())?;
    Ok((backend, generation))
}

pub(super) fn offset_at(seconds: i64) -> i32 {
    let instant = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(seconds as f64 * 1000.0));
    -(instant.get_timezone_offset() as i32)
}

/// Days of reminders planned and sent at once.
const REMINDER_DAYS: u8 = 7;
/// Midnights looked up for the plan: yesterday, today, the planned days and
/// the day after them, since a reminder may fall on either side of midnight.
const MIDNIGHTS: u8 = REMINDER_DAYS + 2;

fn plan(owner: &OwnerData) -> Result<werdy_reminders::Plan, String> {
    let now = js_sys::Date::new_0();
    let date = WerdyDay::new(
        now.get_full_year() as i32,
        (now.get_month() + 1) as u8,
        now.get_date() as u8,
    )
    .map_err(|error| error.to_string())?;
    let moment =
        werdy_reminders::LocalMoment::new(date, now.get_hours() as u8, now.get_minutes() as u8)
            .map_err(|error| error.to_string())?;
    let mut midnights = std::collections::BTreeMap::new();
    let mut date = date.previous().map_err(|error| error.to_string())?;
    for _ in 0..MIDNIGHTS {
        midnights.insert(
            date,
            super::local_time::day_start_with_lookup(date, offset_at)? / 1000,
        );
        date = date.next().map_err(|error| error.to_string())?;
    }
    werdy_reminders::schedule(owner, moment, REMINDER_DAYS, |date, minute| {
        midnights.get(&date).map_or(i32::MAX, |midnight| {
            offset_at(*midnight + i64::from(minute) * 60)
        })
    })
    .map_err(|error| error.to_string())
}

async fn replace(store: &AccountStore, owner: &OwnerData) -> Result<(), String> {
    if !enabled() {
        return Ok(());
    }
    let subscription = super::resolve_or_recover_subscription(current, recover).await?;
    let plan = plan(owner)?;
    let batch = reminders::web_batch(owner, &plan, &Texts::load(), |date, minute| {
        super::local_time::epoch_with_lookup(date, minute, offset_at)
    })?;
    // Most saves, like a mark tap, leave the reminders as they were.
    let key = reminders::SentBatch::key(
        store.account.borrow().generation,
        &subscription.endpoint,
        &batch,
    );
    if QUEUE.with_borrow(|queue| queue.sent.is_sent(key)) {
        return Ok(());
    }
    let (backend, generation) = backend(store).await?;
    if !enabled() || store.account.borrow().generation != generation {
        return Ok(());
    }
    forget_sent_batch();
    backend
        .push_replace(&subscription, &batch)
        .await
        .map_err(|error| error.to_string())?;
    if enabled() && store.account.borrow().generation == generation {
        QUEUE.with_borrow_mut(|queue| queue.sent.sent(key));
    } else {
        let cleanup = if store.account.borrow().generation == generation && flag_push_enabled() {
            backend.push_stop_reminders(&subscription.endpoint).await
        } else {
            backend.push_forget(&subscription.endpoint).await
        };
        cleanup.map_err(|error| error.to_string())?;
    }
    Ok(())
}
