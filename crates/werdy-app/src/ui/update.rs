//! Web app updates and cache reset: listens for waiting service workers,
//! shows a non blocking reload toast, and lets the owner clear old cached
//! files from Settings without touching local records.

#[cfg(any(target_arch = "wasm32", test))]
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
        super::js_string(operation)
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
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Clone, Copy, PartialEq)]
pub struct UpdateState {
    support: Signal<UpdateSupport>,
    dismissed: Signal<bool>,
    feedback: Signal<UpdateFeedback>,
}

/// Each operation runs as a root task, not a task of the card that asked for
/// it. The busy state lives at the root, so a task dropped with the card
/// would leave Settings on "Checking" with its buttons off until a reload
/// (#550).
#[cfg(any(target_arch = "wasm32", test))]
impl UpdateState {
    fn run_check(mut self, reply: impl std::future::Future<Output = String> + 'static) {
        if is_busy(*self.feedback.peek()) {
            return;
        }
        self.feedback.set(UpdateFeedback::Checking);
        dioxus::dioxus_core::spawn_forever(async move {
            let next = feedback_from_reply(&reply.await);
            if next == UpdateFeedback::Ready {
                let mut current = *self.support.peek();
                current.ready = true;
                self.support.set(current);
                self.dismissed.set(false);
            }
            self.feedback.set(next);
        });
    }

    fn run_apply(mut self, applied: impl std::future::Future<Output = bool> + 'static) {
        if is_busy(*self.feedback.peek()) {
            return;
        }
        self.feedback.set(UpdateFeedback::Resetting);
        dioxus::dioxus_core::spawn_forever(async move {
            if !applied.await {
                self.feedback.set(UpdateFeedback::Error);
            }
        });
    }

    fn run_reset(mut self, reply: impl std::future::Future<Output = String> + 'static) {
        if is_busy(*self.feedback.peek()) {
            return;
        }
        self.feedback.set(UpdateFeedback::Resetting);
        dioxus::dioxus_core::spawn_forever(async move {
            self.feedback.set(feedback_from_reply(&reply.await));
        });
    }
}

#[cfg(target_arch = "wasm32")]
impl UpdateState {
    fn check(self) {
        self.run_check(run_operation("check"));
    }

    fn apply(self) {
        self.run_apply(apply_waiting());
    }

    fn reset_cache(self) {
        self.run_reset(run_operation("reset"));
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

// Native only: the test drives the tasks with a tokio clock.
#[cfg(all(test, not(target_arch = "wasm32")))]
mod leaving_tests {
    use std::cell::Cell;
    use std::time::Duration;

    use dioxus::core::NoOpMutations;

    use super::*;

    thread_local! {
        static HELD: Cell<Option<(UpdateState, Signal<bool>)>> = const { Cell::new(None) };
        static OPERATION: Cell<&'static str> = const { Cell::new("check") };
    }

    async fn answer<T>(value: T) -> T {
        tokio::time::sleep(Duration::from_millis(5)).await;
        value
    }

    /// Stands in for the Settings card: it starts an operation when it opens.
    #[component]
    fn Card() -> Element {
        let update = use_context::<UpdateState>();
        use_hook(move || match OPERATION.get() {
            "check" => update.run_check(answer("ready".to_owned())),
            "reset" => update.run_reset(answer("up-to-date".to_owned())),
            _ => update.run_apply(answer(false)),
        });
        rsx! {}
    }

    #[component]
    fn Root() -> Element {
        let support = use_signal(UpdateSupport::default);
        let dismissed = use_signal(|| true);
        let feedback = use_signal(|| UpdateFeedback::Idle);
        let update = use_context_provider(|| UpdateState {
            support,
            dismissed,
            feedback,
        });
        let open = use_signal(|| true);
        HELD.set(Some((update, open)));
        // Read here, like the toast does, so an answer wakes the test.
        let status = feedback();
        rsx! {
            p { "{status:?}" }
            if open() {
                Card {}
            }
        }
    }

    /// Opens the card, starts `operation`, closes the card before it
    /// answers, and returns the state once the answer is in.
    #[allow(clippy::unwrap_used)]
    fn left_halfway(operation: &'static str) -> (UpdateFeedback, UpdateSupport, bool) {
        OPERATION.set(operation);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut dom = VirtualDom::new(Root);
            dom.rebuild_in_place();
            let (update, mut open) = HELD.get().unwrap();
            let feedback = |dom: &VirtualDom| dom.in_runtime(|| *update.feedback.peek());
            assert!(is_busy(feedback(&dom)), "{operation}");

            dom.in_runtime(|| open.set(false));
            dom.render_immediate(&mut NoOpMutations);

            let finished = tokio::time::timeout(Duration::from_secs(2), async {
                while is_busy(feedback(&dom)) {
                    dom.wait_for_work().await;
                    dom.render_immediate(&mut NoOpMutations);
                }
            })
            .await;
            assert!(finished.is_ok(), "{operation} still {:?}", feedback(&dom));
            dom.in_runtime(|| {
                (
                    *update.feedback.peek(),
                    *update.support.peek(),
                    *update.dismissed.peek(),
                )
            })
        })
    }

    #[test]
    fn a_check_left_halfway_still_finishes() {
        let (feedback, support, dismissed) = left_halfway("check");
        assert_eq!(feedback, UpdateFeedback::Ready);
        assert!(support.ready && !dismissed, "the reload toast shows again");
    }

    #[test]
    fn a_reset_or_reload_left_halfway_still_finishes() {
        assert_eq!(left_halfway("reset").0, UpdateFeedback::UpToDate);
        assert_eq!(left_halfway("apply").0, UpdateFeedback::Error);
    }
}
