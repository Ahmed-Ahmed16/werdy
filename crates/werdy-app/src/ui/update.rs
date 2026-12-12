//! Web app updates and cache reset: listens for waiting service workers,
//! shows a non blocking reload toast, and lets the owner clear old cached
//! files from Settings without touching local records.

#[cfg(target_arch = "wasm32")]
use dioxus::prelude::*;

#[cfg(target_arch = "wasm32")]
use super::context::use_i18n;
#[cfg(target_arch = "wasm32")]
use super::icons::{CrossIcon, LineIcon, line};

/// What the browser reports when the update controller initializes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Deserialize)]
pub struct UpdateSupport {
    pub supported: bool,
    pub ready: bool,
}

/// User facing status shown in Settings after checking or resetting cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UpdateFeedback {
    #[default]
    Idle,
    Checking,
    Resetting,
    Installing,
    UpToDate,
    Ready,
    Offline,
    Error,
}

pub fn feedback_from_reply(reply: &str) -> UpdateFeedback {
    match reply {
        "ready" => UpdateFeedback::Ready,
        "installing" => UpdateFeedback::Installing,
        "up-to-date" => UpdateFeedback::UpToDate,
        "offline" => UpdateFeedback::Offline,
        "reloading" => UpdateFeedback::Resetting,
        "unsupported" => UpdateFeedback::Idle,
        _ => UpdateFeedback::Error,
    }
}

pub fn feedback_key(feedback: UpdateFeedback) -> Option<&'static str> {
    match feedback {
        UpdateFeedback::Idle => None,
        UpdateFeedback::Checking => Some("update-checking"),
        UpdateFeedback::Resetting => Some("update-resetting"),
        UpdateFeedback::Installing => Some("update-installing"),
        UpdateFeedback::UpToDate => Some("update-up-to-date"),
        UpdateFeedback::Ready => Some("update-ready-summary"),
        UpdateFeedback::Offline => Some("update-offline"),
        UpdateFeedback::Error => Some("update-error"),
    }
}

pub fn is_busy(feedback: UpdateFeedback) -> bool {
    matches!(
        feedback,
        UpdateFeedback::Checking | UpdateFeedback::Resetting
    )
}

pub fn should_show_toast(ready: bool, dismissed: bool) -> bool {
    ready && !dismissed
}

/// Defines `window.werdySwUpdate` once, with the first call, so later
/// operations send one short call, not the whole script (#442).
const SW_UPDATE_HELPER: &str = concat!(
    "window.werdySwUpdate = async (operation) => {\n",
    include_str!("../platform/sw_update.js"),
    "\n};"
);

fn eval_script(operation: &str) -> String {
    format!(
        "return await window.werdySwUpdate({});",
        serde_json::to_string(operation).unwrap_or_else(|_| "\"\"".into())
    )
}

/// The first call: it loads the helper, then asks it to start.
fn init_script() -> String {
    format!("{SW_UPDATE_HELPER}\n{}", eval_script("init"))
}

#[cfg(target_arch = "wasm32")]
async fn init_controller() -> UpdateSupport {
    dioxus::document::eval(&init_script())
        .join::<UpdateSupport>()
        .await
        .unwrap_or_default()
}

#[cfg(target_arch = "wasm32")]
async fn run_operation(operation: &str) -> String {
    dioxus::document::eval(&eval_script(operation))
        .join::<String>()
        .await
        .unwrap_or_else(|_| "error".into())
}

#[cfg(target_arch = "wasm32")]
async fn apply_waiting() -> bool {
    dioxus::document::eval(&eval_script("apply"))
        .join::<bool>()
        .await
        .unwrap_or(false)
}

/// Shared update state provided at the root shell for both the toast and Settings.
#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy, PartialEq)]
pub struct UpdateState {
    support: Signal<UpdateSupport>,
    dismissed: Signal<bool>,
    feedback: Signal<UpdateFeedback>,
}

#[cfg(target_arch = "wasm32")]
impl UpdateState {
    fn check(mut self) {
        if is_busy((self.feedback)()) {
            return;
        }
        self.feedback.set(UpdateFeedback::Checking);
        spawn(async move {
            let reply = run_operation("check").await;
            let next = feedback_from_reply(&reply);
            if next == UpdateFeedback::Ready {
                let mut current = (self.support)();
                current.ready = true;
                self.support.set(current);
                self.dismissed.set(false);
            }
            self.feedback.set(next);
        });
    }

    fn apply(mut self) {
        if is_busy((self.feedback)()) {
            return;
        }
        self.feedback.set(UpdateFeedback::Resetting);
        spawn(async move {
            if !apply_waiting().await {
                self.feedback.set(UpdateFeedback::Error);
            }
        });
    }

    fn reset_cache(mut self) {
        if is_busy((self.feedback)()) {
            return;
        }
        self.feedback.set(UpdateFeedback::Resetting);
        spawn(async move {
            let reply = run_operation("reset").await;
            self.feedback.set(feedback_from_reply(&reply));
        });
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn use_update_provider() {
    let mut support = use_signal(UpdateSupport::default);
    let mut dismissed = use_signal(|| false);
    let mut feedback = use_signal(|| UpdateFeedback::Idle);
    use_context_provider(|| UpdateState {
        support,
        dismissed,
        feedback,
    });
    use_future(move || async move {
        let initial = init_controller().await;
        support.set(initial);
        if initial.ready {
            feedback.set(UpdateFeedback::Ready);
        }
        if !initial.supported {
            return;
        }
        // "wait" returns at once when an update became ready before this
        // listener attached, and clears that flag, so the loop cannot spin.
        // Later events cover a check or another tab applying an update.
        loop {
            if dioxus::document::eval(&eval_script("wait")).await.is_err() {
                break;
            }
            let mut next = support();
            next.ready = true;
            support.set(next);
            dismissed.set(false);
            feedback.set(UpdateFeedback::Ready);
        }
    });
}

/// Non blocking bottom toast shown once a newer web release is ready to activate.
#[cfg(target_arch = "wasm32")]
#[component]
pub(super) fn UpdateToast() -> Element {
    let Some(mut update) = try_use_context::<UpdateState>() else {
        return rsx! {};
    };
    let current = (update.support)();
    if !should_show_toast(current.ready, (update.dismissed)()) {
        return rsx! {};
    }
    let i18n = use_i18n();
    let busy = is_busy((update.feedback)());

    rsx! {
        aside {
            id: "update-toast",
            class: "note-prompt-toast update-toast",
            role: "status",
            aria_live: "polite",
            aria_labelledby: "update-toast-title",
            dir: i18n.language.dir(),
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    update.dismissed.set(true);
                }
            },
            div { class: "note-prompt-head",
                div { class: "note-prompt-summary",
                    p { id: "update-toast-title", class: "note-prompt-title",
                        LineIcon { path: line::SYNC }
                        {i18n.t("update-ready-title")}
                    }
                    p { class: "note-prompt-meta", {i18n.t("update-ready-summary")} }
                }
                button {
                    r#type: "button",
                    class: "icon-button note-prompt-dismiss",
                    aria_label: i18n.t("update-dismiss"),
                    title: i18n.t("update-dismiss"),
                    onclick: move |_| update.dismissed.set(true),
                    CrossIcon {}
                }
            }
            div { class: "note-prompt-actions",
                button {
                    r#type: "button",
                    class: "primary-button",
                    disabled: busy,
                    onclick: move |_| update.apply(),
                    {i18n.t("update-reload-button")}
                }
            }
        }
    }
}

/// Web only Settings card for checking updates and resetting cached app files.
#[cfg(target_arch = "wasm32")]
#[component]
pub(super) fn UpdateSection() -> Element {
    let Some(update) = try_use_context::<UpdateState>() else {
        return rsx! {};
    };
    let current = (update.support)();
    if !current.supported {
        return rsx! {};
    }
    let i18n = use_i18n();
    let status = (update.feedback)();
    let busy = is_busy(status);
    let is_alert = matches!(status, UpdateFeedback::Offline | UpdateFeedback::Error);

    rsx! {
        section { class: "settings-card", aria_label: i18n.t("update-title"),
            h2 { class: "card-title", LineIcon { path: line::SYNC } {i18n.t("update-title")} }
            p { class: "settings-help", {i18n.t("update-purpose")} }
            if let Some(key) = feedback_key(status) {
                p {
                    class: if is_alert { "editor-error" } else { "settings-help" },
                    role: if is_alert { "alert" } else { "status" },
                    {i18n.t(key)}
                }
            }
            div { class: "update-actions",
                if current.ready {
                    button {
                        r#type: "button",
                        class: "primary-button",
                        disabled: busy,
                        onclick: move |_| update.apply(),
                        {i18n.t("update-reload-button")}
                    }
                } else {
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        disabled: busy,
                        onclick: move |_| update.check(),
                        {i18n.t("update-check-button")}
                    }
                }
                button {
                    r#type: "button",
                    class: "secondary-button",
                    disabled: busy,
                    onclick: move |_| update.reset_cache(),
                    {i18n.t("update-reset-button")}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, Texts};

    #[test]
    fn the_first_call_loads_the_helper_and_later_calls_only_name_the_operation() {
        // tests/sw-update.test.mjs wraps the script the same way.
        assert!(SW_UPDATE_HELPER.starts_with("window.werdySwUpdate = async (operation) => {\n"));
        assert!(SW_UPDATE_HELPER.ends_with(&format!(
            "{}\n}};",
            include_str!("../platform/sw_update.js")
        )));
        assert_eq!(
            eval_script("check"),
            r#"return await window.werdySwUpdate("check");"#
        );
        assert_eq!(
            eval_script("a\"b"),
            r#"return await window.werdySwUpdate("a\"b");"#
        );
        assert!(init_script().starts_with(SW_UPDATE_HELPER));
        assert!(init_script().ends_with(r#"return await window.werdySwUpdate("init");"#));
    }

    #[test]
    fn reply_strings_map_to_expected_feedback() {
        assert_eq!(feedback_from_reply("ready"), UpdateFeedback::Ready);
        assert_eq!(feedback_from_reply("up-to-date"), UpdateFeedback::UpToDate);
        assert_eq!(feedback_from_reply("offline"), UpdateFeedback::Offline);
        assert_eq!(
            feedback_from_reply("installing"),
            UpdateFeedback::Installing
        );
        assert_eq!(feedback_from_reply("reloading"), UpdateFeedback::Resetting);
        assert_eq!(feedback_from_reply("unsupported"), UpdateFeedback::Idle);
        assert_eq!(feedback_from_reply("error"), UpdateFeedback::Error);
        assert_eq!(feedback_from_reply("unexpected"), UpdateFeedback::Error);
    }

    #[test]
    fn busy_and_toast_rules_match_state() {
        let parsed: UpdateSupport =
            serde_json::from_str(r#"{"supported":true,"ready":true}"#).expect("valid JSON");
        assert_eq!(
            parsed,
            UpdateSupport {
                supported: true,
                ready: true,
            }
        );
        assert!(is_busy(UpdateFeedback::Checking));
        assert!(is_busy(UpdateFeedback::Resetting));
        assert!(!is_busy(UpdateFeedback::Idle));
        assert!(!is_busy(UpdateFeedback::Ready));
        assert!(!is_busy(UpdateFeedback::Offline));
        assert!(!is_busy(UpdateFeedback::Installing));
        assert!(should_show_toast(parsed.ready, false));
        assert!(!should_show_toast(parsed.ready, true));
        assert!(!should_show_toast(false, false));
    }

    #[test]
    fn every_update_copy_key_exists_in_both_languages() {
        let texts = Texts::load();
        let keys = [
            "update-title",
            "update-purpose",
            "update-ready-title",
            "update-ready-summary",
            "update-reload-button",
            "update-check-button",
            "update-reset-button",
            "update-checking",
            "update-resetting",
            "update-up-to-date",
            "update-installing",
            "update-offline",
            "update-error",
            "update-dismiss",
        ];
        for key in keys {
            for language in [Language::Arabic, Language::English] {
                assert_ne!(
                    texts.get(language, key, &[]),
                    key,
                    "{key} missing in {language:?}"
                );
            }
        }
        for feedback in [
            UpdateFeedback::Checking,
            UpdateFeedback::Resetting,
            UpdateFeedback::UpToDate,
            UpdateFeedback::Ready,
            UpdateFeedback::Installing,
            UpdateFeedback::Offline,
            UpdateFeedback::Error,
        ] {
            assert!(feedback_key(feedback).is_some());
        }
        assert_eq!(feedback_key(UpdateFeedback::Idle), None);
    }
}
