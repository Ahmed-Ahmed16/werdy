use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use super::{
    context::{I18n, use_actions, use_i18n},
    icons::{LineIcon, line},
    reminders::WebReminderDevice,
    sharing,
};
use crate::{
    account::{
        config,
        runtime::{AccountHandle, AccountView},
    },
    platform::{self, web_reminders},
    reminder_card::{CardAction, CardContext, CardNeeds, card_needs},
    state::{AppState, Screen, SettingsPage},
};

fn card_help(i18n: &I18n, needs: CardNeeds) -> String {
    let missing: Vec<_> = [
        (needs.sign_in, "reminders-sheet-need-account"),
        (needs.location, "reminders-sheet-need-location"),
        (needs.home_screen, "reminders-sheet-need-home"),
    ]
    .into_iter()
    .filter(|(missing, _)| *missing)
    .map(|(_, key)| i18n.t(key))
    .collect();
    if missing.is_empty() {
        i18n.t("reminders-sheet-help")
    } else {
        let needs = crate::i18n::join_localized_list(&missing, |key| i18n.t(key));
        i18n.t_with(
            "reminders-sheet-needs",
            &[("needs", FluentValue::from(needs))],
        )
    }
}

#[component]
pub(super) fn ReminderCard(is_today: bool, welcome: bool) -> Element {
    let i18n = use_i18n();
    let mode = use_context::<platform::DataMode>();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let account = use_context::<Signal<AccountView>>();
    let handle = use_context::<AccountHandle>();
    let device = use_context::<WebReminderDevice>();
    let mut failed = use_signal(|| false);
    let banner = try_use_context::<super::install::Banner>();
    let Some(status) = (device.browser)() else {
        return rsx! {};
    };
    let needs = {
        let app = state.read();
        card_needs(CardContext {
            is_today,
            demo: mode == platform::DataMode::Demo,
            read_only: sharing::read_only(),
            vapid_configured: !config::VAPID_PUBLIC_KEY.is_empty(),
            enabled: (device.enabled)(),
            dismissed: (device.dismissed)(),
            first_run_complete: app.data.setup.first_run_complete,
            welcome,
            supported: status.supported,
            permission_denied: status.permission == web_reminders::Permission::Denied,
            needs_home_screen: status.ios && !status.standalone,
            signed_in: account.read().signed_in,
            saved_location: app.data.settings.location.is_some(),
            install_offered: banner.is_some_and(|banner| banner.showing()),
        })
    };
    let Some(needs) = needs else {
        return rsx! {};
    };
    let action = needs.action();
    rsx! {
        section { class: "settings-card reminder-card", aria_labelledby: "reminder-card-title",
            h2 { id: "reminder-card-title", class: "slot-title card-title",
                LineIcon { path: line::BELL }
                {i18n.t("reminders-sheet-title")}
            }
            p { class: "settings-help", {card_help(&i18n, needs)} }
            if action == Some(CardAction::Enable) {
                p { class: "settings-help", {i18n.t("reminders-push-privacy")} }
            }
            div { class: "reminder-card-actions",
                if let Some(action) = action {
                    button {
                        r#type: "button",
                        class: "primary-button",
                        disabled: (device.busy)(),
                        onclick: move |_| match action {
                            CardAction::SignIn => actions.view(|app| app.show_screen(Screen::SettingsPage(SettingsPage::Account))),
                            CardAction::SaveLocation => actions.view(|app| app.show_screen(Screen::FirstRunLocation)),
                            CardAction::Enable => {
                                failed.set(false);
                                device.enable_from_tap(state, &handle, move |result| {
                                    if let Ok(mut failed) = failed.try_write() {
                                        *failed = !matches!(result, Ok(true));
                                    }
                                });
                            }
                        },
                        {i18n.t(match action {
                            CardAction::SignIn => "reminders-sheet-sign-in",
                            CardAction::SaveLocation => "reminders-sheet-save-location",
                            CardAction::Enable => "reminders-sheet-enable",
                        })}
                    }
                }
                button {
                    r#type: "button",
                    class: "notice-dismiss",
                    aria_label: i18n.t("reminders-sheet-dismiss-label"),
                    onclick: move |_| {
                        if let Err(error) = device.dismiss() {
                            warn!("Could not save reminder card dismissal: {error}");
                            failed.set(true);
                        }
                    },
                    {i18n.t("reminders-sheet-dismiss")}
                }
            }
            if failed() { p { role: "alert", {i18n.t("reminders-device-error")} } }
        }
    }
}
