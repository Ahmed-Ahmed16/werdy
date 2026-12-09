use std::{future::Future, rc::Rc};

use super::icons::{LineIcon, line};
use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use crate::account::{
    AccountStore,
    runtime::{AccountHandle, AccountView, accept_flag_warnings},
    sharing::{Reply, Request, execute},
};

use super::{context::use_i18n, sharing};

fn update(store: Rc<AccountStore>, request: Request) -> impl Future<Output = bool> {
    let generation = store.account.borrow().generation;
    async move {
        if !sharing::wait_for_sync(&store, generation).await {
            return false;
        }
        store.account.borrow_mut().sharing_busy = true;
        let _flight = sharing::Flight(store.clone(), generation);
        if let Ok(Reply::Flags(warnings)) = execute(&store, &request, generation).await {
            accept_flag_warnings(&store, generation, warnings);
            return true;
        }
        false
    }
}

fn submit(
    mut busy: Signal<bool>,
    mut failed: Signal<bool>,
    action: impl Future<Output = bool> + 'static,
) {
    busy.set(true);
    // Finish the account request even if its screen closes.
    dioxus::dioxus_core::spawn_forever(async move {
        let had_error = !action.await;
        if let Ok(mut failed) = failed.try_write() {
            *failed = had_error;
        }
        if let Ok(mut busy) = busy.try_write() {
            *busy = false;
        }
    });
}

#[component]
pub fn FlagWarningBanner() -> Element {
    let i18n = use_i18n();
    let account = use_context::<AccountHandle>();
    let status = use_context::<Signal<AccountView>>();
    let busy = use_signal(|| false);
    let failed = use_signal(|| false);
    let Some(warning) = status
        .read()
        .flag_warnings
        .as_ref()
        .and_then(|inbox| inbox.warnings.first())
        .cloned()
    else {
        return rsx! {};
    };
    let message = match (warning.mine, warning.email) {
        (true, _) => i18n.t("flag-warning-student"),
        (false, Some(email)) => i18n.t_with(
            "flag-warning-watcher-name",
            &[("name", FluentValue::from(email))],
        ),
        (false, None) => i18n.t("flag-warning-watcher"),
    };
    rsx! {
        div { class: "flag-warning", role: "alert",
            span { "{message}" }
            button {
                class: "secondary-button",
                disabled: busy(),
                onclick: move |_| {
                    let store = account.0.clone();
                    let id = warning.id.clone();
                    submit(busy, failed, update(store, Request::DismissFlag(id)));
                },
                {i18n.t("flag-warning-dismiss")}
            }
            if failed() { p { {i18n.t("flag-warning-error")} } }
        }
    }
}

#[component]
pub fn FlagWarningSettings() -> Element {
    let i18n = use_i18n();
    let account = use_context::<AccountHandle>();
    let status = use_context::<Signal<AccountView>>();
    let busy = use_signal(|| false);
    let failed = use_signal(|| false);
    let Some(enabled) = status
        .read()
        .flag_warnings
        .as_ref()
        .filter(|inbox| inbox.available)
        .map(|inbox| inbox.enabled)
    else {
        return rsx! {};
    };
    rsx! {
        section { class: "settings-card",
            h2 { class: "cohort-card-title card-title", LineIcon { path: line::FLAG } {i18n.t("flag-warning-settings")} }
            label { class: "reminder-switch",
                input {
                    role: "switch",
                    r#type: "checkbox",
                    checked: enabled,
                    disabled: busy(),
                    onchange: move |event| {
                        let store = account.0.clone();
                        let desired = event.checked();
                        submit(busy, failed, update(store, Request::FlagPreference(desired)));
                    }
                }
                span { {i18n.t("flag-warning-toggle")} }
            }
            if failed() { p { role: "alert", {i18n.t("flag-warning-error")} } }
            BrowserFlagPush { enabled }
            PhoneFlagPush { enabled }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::{Cell, RefCell},
        future::poll_fn,
        task::{Poll, Waker},
    };

    use super::*;

    #[test]
    fn a_warning_request_finishes_after_leaving_settings() {
        thread_local! {
            static LEFT: Cell<bool> = const { Cell::new(false) };
            static SAVED: Cell<bool> = const { Cell::new(false) };
            static WAITING: RefCell<Option<Waker>> = const { RefCell::new(None) };
        }

        fn app() -> Element {
            if dioxus::dioxus_core::generation() == 0 {
                rsx! { Preference {} }
            } else {
                rsx! {}
            }
        }

        #[component]
        fn Preference() -> Element {
            let busy = use_signal(|| false);
            let failed = use_signal(|| false);
            use_hook(|| {
                submit(
                    busy,
                    failed,
                    poll_fn(|context| {
                        if LEFT.get() {
                            SAVED.set(true);
                            Poll::Ready(true)
                        } else {
                            WAITING
                                .with_borrow_mut(|waiter| *waiter = Some(context.waker().clone()));
                            Poll::Pending
                        }
                    }),
                );
            });
            use_drop(|| {
                LEFT.set(true);
                if let Some(waker) = WAITING.take() {
                    waker.wake();
                }
            });
            rsx! { input { disabled: busy() } }
        }

        let mut dom = VirtualDom::new(app);
        dom.rebuild_in_place();
        dom.render_immediate_to_vec();
        assert!(WAITING.with_borrow(Option::is_some));
        assert!(!SAVED.get());
        dom.mark_dirty(ScopeId::APP);
        dom.render_immediate_to_vec();
        assert!(LEFT.get());
        dom.render_immediate_to_vec();
        assert!(SAVED.get());
    }
}

#[component]
fn BrowserFlagPush(enabled: bool) -> Element {
    #[cfg(target_arch = "wasm32")]
    {
        use crate::platform::web_reminders;
        let i18n = use_i18n();
        let account = use_context::<AccountHandle>();
        let status = use_context::<Signal<AccountView>>();
        let _ = status.read();
        let subscribed = web_reminders::flag_push_enabled();
        let mut busy = use_signal(|| false);
        let mut failure = use_signal(|| false);
        let browser = use_resource(|| async { web_reminders::status().await });
        if crate::account::config::VAPID_PUBLIC_KEY.is_empty() {
            return rsx! {};
        }
        let Some(browser_status) = *browser.read() else {
            return rsx! {};
        };
        if browser_status.ios && !browser_status.standalone {
            return rsx! {
                p { class: "settings-help", role: "status", {i18n.t("reminders-push-iphone")} }
            };
        }
        if !browser_status.supported {
            return rsx! {};
        }
        rsx! {
            if subscribed { p { class: "settings-help", {i18n.t("flag-warning-browser-on")} } }
            button {
                class: "secondary-button",
                disabled: !enabled || busy(),
                onclick: move |_| {
                    let store = account.0.clone();
                    let generation = store.account.borrow().generation;
                    let request = web_reminders::subscribe_from_tap();
                    busy.set(true);
                    spawn(async move {
                        let success =
                            web_reminders::finish_flag_subscribe(&store, generation, request).await == Ok(true);
                        failure.set(!success);
                        busy.set(false);
                    });
                },
                {i18n.t(if subscribed { "flag-warning-browser-refresh" } else { "flag-warning-browser-enable" })}
            }
            if failure() { p { role: "alert", {i18n.t("flag-warning-browser-error")} } }
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = enabled;
        rsx! {}
    }
}

/// Android: a background check posts warnings while the app is closed. The
/// permission sheet opens only when the person taps to turn it on.
#[component]
fn PhoneFlagPush(enabled: bool) -> Element {
    #[cfg(target_os = "android")]
    {
        use crate::platform;
        let i18n = use_i18n();
        let account = use_context::<AccountHandle>();
        let mut phone = use_signal(|| None::<crate::phone_warnings::PhoneStatus>);
        let mut busy = use_signal(|| false);
        let mut failure = use_signal(|| false);
        use_future(move || async move {
            loop {
                match platform::phone_warnings_status() {
                    Ok(status) => phone.set(Some(status)),
                    Err(error) => warn!("Could not read phone warning status: {error}"),
                }
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        });
        let Some(status) = phone() else {
            return rsx! {};
        };
        rsx! {
            if status.enabled {
                p { class: "settings-help", {i18n.t("flag-phone-on")} }
                if !status.allowed {
                    button { class: "primary-button", onclick: move |_| platform::request_reminder_permission(), {i18n.t("flag-phone-allow")} }
                    p { class: "settings-help", {i18n.t("flag-phone-permission-help")} }
                }
                button {
                    class: "secondary-button",
                    disabled: busy(),
                    onclick: move |_| {
                        let stopped = platform::disable_phone_warnings();
                        if let Err(error) = &stopped {
                            warn!("Phone warnings could not stop: {error}");
                        }
                        failure.set(stopped.is_err());
                        if let Ok(next) = platform::phone_warnings_status() {
                            phone.set(Some(next));
                        }
                    },
                    {i18n.t("flag-phone-disable")}
                }
            } else {
                button {
                    class: "secondary-button",
                    disabled: !enabled || busy(),
                    onclick: move |_| {
                        if !status.allowed {
                            platform::request_reminder_permission();
                        }
                        let store = account.0.clone();
                        busy.set(true);
                        spawn(async move {
                            let started = register_phone(&store).await;
                            if let Err(error) = &started {
                                warn!("Phone warnings could not start: {error}");
                            }
                            failure.set(started.is_err());
                            if let Ok(next) = platform::phone_warnings_status() {
                                phone.set(Some(next));
                            }
                            busy.set(false);
                        });
                    },
                    {i18n.t("flag-phone-enable")}
                }
            }
            if failure() { p { role: "alert", {i18n.t("flag-phone-error")} } }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = enabled;
        rsx! {}
    }
}

/// Asks the server for a device token and hands it to the phone job. A sign
/// out while the request runs leaves the job off.
#[cfg(target_os = "android")]
async fn register_phone(store: &Rc<AccountStore>) -> Result<(), String> {
    let generation = store.account.borrow().generation;
    if !sharing::wait_for_sync(store, generation).await {
        return Err("account changed".into());
    }
    store.account.borrow_mut().sharing_busy = true;
    let _flight = sharing::Flight(store.clone(), generation);
    let reply = execute(store, &Request::RegisterPhone, generation)
        .await
        .map_err(|error| error.to_string())?;
    let Reply::DeviceToken(token) = reply else {
        return Err("unexpected reply".into());
    };
    if store.account.borrow().generation != generation {
        return Err("account changed".into());
    }
    crate::platform::enable_phone_warnings(&token)
}
