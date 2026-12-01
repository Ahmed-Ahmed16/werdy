use super::context::use_i18n;
use super::icons::{LineIcon, line};
use crate::account::{
    runtime::{AccountHandle, AccountView, view},
    signin,
};
use crate::state::AppState;
use dioxus::prelude::*;
use fluent_bundle::FluentValue;

/// The line under the Account row on the Settings home.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountSummary {
    Email(String),
    Key(&'static str),
}

/// Who is signed in, or that nobody is. The demo has no accounts, so its row
/// keeps the general line.
pub fn account_summary(enabled: bool, signed_in: bool, email: Option<&str>) -> AccountSummary {
    match (enabled, signed_in, email) {
        (false, ..) => AccountSummary::Key("settings-account-summary"),
        (true, false, _) => AccountSummary::Key("settings-account-signed-out"),
        (true, true, Some(email)) => AccountSummary::Email(email.to_owned()),
        (true, true, None) => AccountSummary::Key("account-email-unknown"),
    }
}

/// The Account page: who is signed in and the last sync, then the session
/// rows (Sync now, Sign out), and Delete account apart at the bottom.
#[component]
pub fn AccountSection() -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let mut status = use_context::<Signal<AccountView>>();
    let state = use_context::<Signal<AppState>>();
    let mut local_error = use_signal(|| false);
    let mut confirm_delete = use_signal(|| false);
    let sharing = try_use_context::<Signal<super::sharing::Sharing>>();
    if !handle.0.enabled {
        return rsx! {};
    }
    let account = status.read();
    let last_sync = account
        .last_sync
        .and_then(crate::account::runtime::display_time);
    let email = account
        .email
        .clone()
        .unwrap_or_else(|| i18n.t("account-email-unknown"));
    let signout_store = handle.0.clone();
    let sync_store = handle.0.clone();
    let delete_store = handle.0.clone();
    let (deleting, delete_error) = sharing
        .map(|sharing| (sharing.read().deleting, sharing.read().delete_error))
        .unwrap_or_default();
    if !account.signed_in {
        return rsx! {
            section { class: "settings-card", aria_label: i18n.t("account-title"),
                p { class: "settings-help", {i18n.t("account-purpose")} }
                SignInButton {}
                if account.busy { p { role: "status", {i18n.t("account-signing-in")} } }
                if let Some(error) = account.error { p { role: "status", {i18n.t(error)} } }
                if *local_error.read() { p { role: "alert", {i18n.t("account-storage-error")} } }
            }
        };
    }
    rsx! {
        section { class: "settings-card account-profile", aria_label: i18n.t("account-title"),
            // A letter only from a real email, not from the fallback text.
            span { class: "account-avatar", aria_hidden: "true",
                if let Some(address) = account.email.as_deref() { {super::support::initial(address)} }
            }
            strong { dir: "auto", "{email}" }
            if let Some(error) = account.error {
                p { role: "status", class: "settings-help", {i18n.t(error)} }
            } else if let Some(time) = last_sync {
                p { role: "status", class: "settings-help account-synced", {i18n.t_with("account-last-sync", &[("time", FluentValue::from(time))])} }
            } else {
                p { role: "status", class: "settings-help", {i18n.t("account-waiting")} }
            }
        }
        div { class: "settings-group",
            h2 { class: "settings-group-title", {i18n.t("account-session")} }
            div { class: "settings-list",
                button { class: "settings-link", disabled: account.busy, onclick: move |_| sync_store.sync_now(),
                    span { class: "settings-link-icon", LineIcon { path: line::SYNC } }
                    span { class: "settings-link-copy",
                        strong { if account.busy { {i18n.t("account-syncing")} } else { {i18n.t("account-sync-now")} } }
                    }
                }
                button { class: "settings-link", onclick: move |_| {
                    #[cfg(target_arch = "wasm32")]
                    {
                        let store = signout_store.clone();
                        spawn(async move {
                            let cleanup = crate::platform::web_reminders::forget_on_sign_out(&store);
                            let timeout = gloo_timers::future::TimeoutFuture::new(10_000);
                            futures_util::pin_mut!(cleanup, timeout);
                            match futures_util::future::select(cleanup, timeout).await {
                                futures_util::future::Either::Left((Err(error), _)) => {
                                    warn!("Push reminder removal failed: {error}");
                                }
                                futures_util::future::Either::Right(_) => {
                                    warn!("Push reminder removal timed out after 10 seconds");
                                }
                                futures_util::future::Either::Left((Ok(()), _)) => {}
                            }
                            let records = state.read().data.clone();
                            let signed_out = store.sign_out(&records).is_ok();
                            let next = view(&store);
                            let signed_in = next.signed_in;
                            status.set(next);
                            local_error.set(!signed_out);
                            if let (false, Some(mut sharing)) = (signed_in, sharing) {
                                sharing.set(super::sharing::Sharing::default());
                            }
                        });
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                    let records = state.read().data.clone();
                    let signed_out = signout_store.sign_out(&records).is_ok();
                    let next = view(&signout_store);
                    let signed_in = next.signed_in;
                    status.set(next);
                    local_error.set(!signed_out);
                    // Drop the old account's codes and watchers now, not at the next poll.
                    if let (false, Some(mut sharing)) = (signed_in, sharing) {
                        sharing.set(super::sharing::Sharing::default());
                    }
                    }
                },
                    span { class: "settings-link-icon", LineIcon { path: line::SIGN_OUT } }
                    span { class: "settings-link-copy",
                        strong { {i18n.t("account-signout")} }
                        span { class: "settings-help", {i18n.t("account-signout-summary")} }
                    }
                }
            }
        }
        if let Some(sharing) = sharing {
            div { class: "settings-group account-danger",
                h2 { class: "settings-group-title", {i18n.t("account-danger")} }
                div { class: "settings-list",
                    button { class: "settings-link danger-link", disabled: deleting, onclick: move |_| confirm_delete.set(true),
                        span { class: "settings-link-icon", LineIcon { path: line::TRASH } }
                        span { class: "settings-link-copy",
                            strong { {i18n.t("account-delete")} }
                            span { class: "settings-help", {i18n.t("account-delete-summary")} }
                        }
                    }
                }
                if confirm_delete() {
                    div { class: "confirm-box", role: "alertdialog", aria_label: i18n.t("account-delete-confirm"),
                        p { {i18n.t("account-delete-confirm")} }
                        button { class: "danger-button", disabled: deleting, onclick: move |_| {
                            confirm_delete.set(false);
                            super::sharing::delete_account(sharing, state, delete_store.clone(), status);
                        }, {i18n.t("account-delete-yes")} }
                        button { class: "secondary-button", onclick: move |_| confirm_delete.set(false), {i18n.t("editor-cancel")} }
                    }
                }
                if deleting { p { role: "status", {i18n.t("account-deleting")} } }
                if let Some(error) = delete_error { p { role: "alert", {i18n.t(error)} } }
            }
        }
        if *local_error.read() { p { role: "alert", {i18n.t("account-storage-error")} } }
    }
}

#[cfg(target_arch = "wasm32")]
#[component]
fn GoogleButton() -> Element {
    let handle = use_context::<AccountHandle>();
    rsx! { div { id: "werdy-google-signin", onmounted: move |_| {
        let store = handle.0.clone(); spawn(async move { signin::begin(store).await; });
    } } }
}

#[cfg(target_arch = "wasm32")]
#[component]
pub fn SignInButton() -> Element {
    let i18n = use_i18n();
    let status = use_context::<Signal<AccountView>>();
    let mut attempt = use_signal(|| 0_u64);
    rsx! {
        GoogleButton {key:"{attempt}"}
        if status.read().error.is_some() && !status.read().busy {
            button {class:"secondary-button",onclick:move |_| {
                let next=attempt().wrapping_add(1); attempt.set(next);
            },{i18n.t("account-signin")} }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[component]
pub fn SignInButton() -> Element {
    let i18n = use_i18n();
    let handle = use_context::<AccountHandle>();
    let status = use_context::<Signal<AccountView>>();
    rsx! { button {class:"secondary-button",disabled:status.read().busy,onclick:move |_| {
        let store=handle.0.clone(); spawn(async move {signin::begin(store).await;});
    },{i18n.t("account-signin")} } }
}

#[cfg(test)]
mod tests {
    use super::{AccountSummary, account_summary};
    use crate::account::runtime::{AccountHandle, AccountView};
    use dioxus::prelude::*;
    use std::rc::Rc;

    #[component]
    fn Harness(language: String) -> Element {
        use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
        let memory = Rc::new(werdy_store::MemoryStore::default());
        let state = use_signal(|| {
            let mut app = crate::state::AppState::start(
                memory.as_ref(),
                werdy_core::WerdyDay::new(2026, 12, 1).unwrap_or_else(|_| unreachable!()),
                vec![],
            );
            app.data.settings.language = language.clone();
            app
        });
        use_context_provider(|| state);
        let account = Rc::new(crate::account::AccountStore::open(
            Rc::new(werdy_store::MemoryStore::default()),
            Rc::new(crate::account::storage::MemoryVault::default()),
            true,
        ));
        use_context_provider(|| AccountHandle(account));
        use_context_provider(|| {
            Signal::new(AccountView {
                signed_in: true,
                email: Some("name@example.com".into()),
                last_sync: Some(0),
                ..AccountView::default()
            })
        });
        use_context_provider(|| Signal::new(super::super::sharing::Sharing::default()));
        rsx! { super::AccountSection {} }
    }

    fn render(language: &str) -> String {
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                language: language.to_owned(),
            },
        );
        dom.rebuild_in_place();
        // Fluent wraps arguments in isolation marks; they do not show.
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    /// Signed in: who, the last sync, the session rows, and Delete apart in
    /// the danger zone.
    #[test]
    fn the_account_page_shows_session_rows_and_a_danger_zone() {
        let html = render("en");
        for text in [
            "name@example.com",
            "Last sync: 1970-01-01 00:00 UTC",
            "Session",
            "Sync now",
            "Sign out",
            "Danger zone",
            "Delete my account",
        ] {
            assert!(html.contains(text), "{text} missing:\n{html}");
        }
        let session = html.find("Session").unwrap_or_default();
        let danger = html.find("Danger zone").unwrap_or_default();
        assert!(session < danger, "Delete must come last:\n{html}");
    }

    /// Prints the page for a visual check. Run on demand:
    /// `cargo test -p werdy-app render_account_for_review -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn render_account_for_review() {
        for language in ["ar", "en"] {
            println!(
                "=====ACCOUNT {language}=====\n{}\n=====END=====",
                render(language)
            );
        }
    }

    #[test]
    fn the_account_row_says_who_is_signed_in_or_that_nobody_is() {
        assert_eq!(
            account_summary(true, true, Some("a@b.test")),
            AccountSummary::Email("a@b.test".into())
        );
        assert_eq!(
            account_summary(true, true, None),
            AccountSummary::Key("account-email-unknown")
        );
        assert_eq!(
            account_summary(true, false, None),
            AccountSummary::Key("settings-account-signed-out")
        );
        // The demo has no accounts: the row keeps its general line.
        assert_eq!(
            account_summary(false, false, None),
            AccountSummary::Key("settings-account-summary")
        );
    }
}
