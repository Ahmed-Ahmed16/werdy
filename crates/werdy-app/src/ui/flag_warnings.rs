use std::rc::Rc;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use crate::account::{
    AccountStore,
    runtime::{AccountHandle, AccountView, accept_flag_warnings},
    sharing::{Reply, Request, execute},
};

use super::{context::use_i18n, sharing};

async fn update(store: Rc<AccountStore>, request: Request) -> bool {
    let generation = store.account.borrow().generation;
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

#[component]
pub fn FlagWarningBanner() -> Element {
    let i18n = use_i18n();
    let account = use_context::<AccountHandle>();
    let status = use_context::<Signal<AccountView>>();
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| false);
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
                    busy.set(true);
                    spawn(async move {
                        failed.set(!update(store, Request::DismissFlag(id)).await);
                        busy.set(false);
                    });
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
    let mut busy = use_signal(|| false);
    let mut failed = use_signal(|| false);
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
            h2 { class: "cohort-card-title", {i18n.t("flag-warning-settings")} }
            label { class: "settings-choice",
                input {
                    r#type: "checkbox",
                    checked: enabled,
                    disabled: busy(),
                    onchange: move |event| {
                        let store = account.0.clone();
                        let desired = event.checked();
                        busy.set(true);
                        spawn(async move {
                            failed.set(!update(store, Request::FlagPreference(desired)).await);
                            busy.set(false);
                        });
                    }
                }
                {i18n.t("flag-warning-toggle")}
            }
            if failed() { p { role: "alert", {i18n.t("flag-warning-error")} } }
            BrowserFlagPush { enabled }
        }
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
        if !browser
            .read()
            .as_ref()
            .is_some_and(|status| status.supported)
            || crate::account::config::VAPID_PUBLIC_KEY.is_empty()
        {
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
