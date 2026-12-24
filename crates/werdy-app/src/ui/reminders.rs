//! Reminder controls. Saving follows the same path as other settings.
use super::context::{use_actions, use_i18n};
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
use super::icons::{LineIcon, line};
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
use crate::platform;
#[cfg(target_os = "android")]
use crate::state::EditorDraft;
#[cfg(target_arch = "wasm32")]
use crate::{
    account::runtime::{AccountHandle, AccountView},
    platform::web_reminders,
};
use crate::{
    reminders::{parse_time, time_value},
    state::AppState,
};
use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Prayer, SlotKey};
use werdy_store::{PrayerDelay, SlotReminder};

const PRAYER_DELAY_CHOICES: [u8; 7] = [0, 5, 10, 15, 20, 30, 45];

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
const RESUME_WATCH_SCRIPT: &str = r#"
    const notify = () => {
        if (document.visibilityState !== "hidden") dioxus.send(true);
    };
    window.addEventListener("focus", notify);
    document.addEventListener("visibilitychange", notify);
    try {
        await dioxus.recv();
    } finally {
        window.removeEventListener("focus", notify);
        document.removeEventListener("visibilitychange", notify);
    }
"#;

#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn use_window_resume(on_resume: impl FnMut() + 'static) {
    use std::{cell::RefCell, rc::Rc};

    let mut listener = use_hook(|| dioxus::document::eval(RESUME_WATCH_SCRIPT));
    let on_resume = use_hook(|| Rc::new(RefCell::new(on_resume)));
    use_drop(move || {
        let _ = listener.send(());
    });
    use_future(move || {
        let on_resume = on_resume.clone();
        async move {
            while listener.recv::<bool>().await.is_ok() {
                (on_resume.borrow_mut())();
            }
        }
    });
}

#[component]
#[cfg(any(target_os = "android", target_arch = "wasm32"))]
fn SoundAndDndCard(bypass_dnd: Option<bool>, exact_alarms: Option<bool>, ios: bool) -> Element {
    let i18n = use_i18n();
    match bypass_dnd {
        Some(bypass) => rsx! {
            section { class: "settings-card",
                h2 { class: "slot-title card-title", LineIcon { path: line::MOON } {i18n.t("reminders-sound-dnd-title")} }
                p { class: "settings-help", {i18n.t("reminders-sound-dnd-android-help")} }
                p { class: "reminder-status", role: "status",
                    {i18n.t(if bypass { "reminders-dnd-status-on" } else { "reminders-dnd-status-off" })}
                }
                button {
                    class: "secondary-button",
                    onclick: move |_| platform::open_reminder_channel_settings(),
                    {i18n.t("reminders-channel-settings")}
                }
                if exact_alarms == Some(false) {
                    div { class: "reminder-subsection",
                        strong { {i18n.t("reminders-exact-alarms-title")} }
                        p { class: "settings-help", {i18n.t("reminders-exact-alarms-help")} }
                        button {
                            class: "secondary-button",
                            onclick: move |_| platform::open_exact_alarm_settings(),
                            {i18n.t("reminders-exact-alarms-action")}
                        }
                    }
                }
            }
        },
        None => {
            #[cfg(not(target_os = "android"))]
            {
                let help_key = if ios {
                    "reminders-sound-dnd-ios-help"
                } else {
                    "reminders-sound-dnd-web-help"
                };
                rsx! {
                    section { class: "settings-card",
                        h2 { class: "slot-title card-title", LineIcon { path: line::MOON } {i18n.t("reminders-sound-dnd-title")} }
                        p { class: "settings-help", {i18n.t(help_key)} }
                    }
                }
            }
            #[cfg(target_os = "android")]
            {
                let _ = ios;
                rsx! {}
            }
        }
    }
}

#[component]
#[cfg(target_os = "android")]
pub fn ReminderSettings() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let mut device = use_signal(|| None::<(bool, bool)>);
    let bypass_dnd = use_signal(|| None::<bool>);
    let exact_alarms = use_signal(|| None::<bool>);
    let mut failed = use_signal(|| false);
    let mut switch_revision = use_signal(|| 0_u32);
    let refresh = move || {
        let mut device = device;
        let mut bypass_dnd = bypass_dnd;
        let mut exact_alarms = exact_alarms;
        match platform::reminder_device_status() {
            Ok(status) => {
                if *device.peek() != Some(status) {
                    device.set(Some(status));
                }
            }
            Err(error) => {
                dioxus::prelude::warn!("Could not read notification permission: {error}")
            }
        }
        let next_dnd = platform::reminder_bypass_dnd();
        if *bypass_dnd.peek() != next_dnd {
            bypass_dnd.set(next_dnd);
        }
        let next_exact = platform::reminder_exact_alarms();
        if *exact_alarms.peek() != next_exact {
            exact_alarms.set(next_exact);
        }
    };
    use_window_resume(refresh);
    use_future(move || async move {
        loop {
            refresh();
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    let needs_location = state.read().reminders_need_location();
    rsx! {
        section { class: "settings-card",
            h2 { class: "slot-title card-title", LineIcon { path: line::BELL } {i18n.t("reminders-device")} }
            p { class: "settings-help", {i18n.t("reminders-help")} }
            if let Some((enabled, allowed)) = device() {
                label { class: "reminder-switch",
                    input { key: "android-reminder-switch-{switch_revision()}", r#type: "checkbox", role: "switch", checked: enabled,
                        onchange: move |event| {
                            let desired = event.checked();
                            match platform::set_reminders_enabled(desired) {
                                Ok(()) => {
                                    failed.set(false);
                                    device.set(Some((desired, allowed)));
                                    if desired && !allowed { platform::request_reminder_permission(); }
                                }
                                Err(error) => {
                                    warn!("Could not change reminder setting: {error}");
                                    failed.set(true);
                                    switch_revision.set(switch_revision().wrapping_add(1));
                                }
                            }
                        }
                    }
                    span { {i18n.t("reminders-push-switch")} }
                }
            }
            if failed() { p { role: "alert", {i18n.t("reminders-device-error")} } }
            if device() == Some((true, false)) {
                button { class: "primary-button", onclick: move |_| platform::request_reminder_permission(), {i18n.t("reminders-allow")} }
                p { class: "settings-help", {i18n.t("reminders-permission-help")} }
            }
            if needs_location {
                button { class: "settings-location", onclick: move |_| actions.view(|app| app.show_screen(crate::state::Screen::FirstRunLocation)), {i18n.t("reminders-location")} }
            }
        }
        SoundAndDndCard { bypass_dnd: bypass_dnd(), exact_alarms: exact_alarms(), ios: false }
        PrayerReminderRows {}
        section { class: "settings-card",
            h2 { class: "slot-title", {i18n.t("reminders-clock-group")} }
            for slot in clock_places() {
                SlotReminderRow { key: "{slot}", slot }
            }
            p { class: "settings-help", {i18n.t("reminders-deed-help")} }
        }
    }
}

#[cfg(target_arch = "wasm32")]
#[derive(Clone, Copy)]
pub(super) struct WebReminderDevice {
    pub enabled: Signal<bool>,
    pub dismissed: Signal<bool>,
    pub busy: Signal<bool>,
    pub browser: Signal<Option<web_reminders::BrowserStatus>>,
}

#[cfg(target_arch = "wasm32")]
impl WebReminderDevice {
    fn new() -> Self {
        let enabled = web_reminders::enabled();
        let dismissed = web_reminders::card_dismissed();
        let backfill = crate::reminder_card::should_backfill_dismissal(enabled, dismissed);
        if backfill && let Err(error) = web_reminders::dismiss_card() {
            warn!("Could not save reminder card dismissal: {error}");
        }
        Self {
            enabled: Signal::new(enabled),
            dismissed: Signal::new(dismissed || backfill),
            busy: Signal::new(false),
            browser: Signal::new(None),
        }
    }

    pub(super) fn dismiss(mut self) -> Result<(), String> {
        web_reminders::dismiss_card()?;
        self.dismissed.set(true);
        Ok(())
    }

    fn refresh_enabled(mut self) {
        let enabled = web_reminders::enabled();
        if *self.enabled.peek() != enabled {
            self.enabled.set(enabled);
        }
    }

    pub(super) fn enable_from_tap(
        mut self,
        state: Signal<AppState>,
        handle: &AccountHandle,
        on_finish: impl FnOnce(Result<bool, String>) + 'static,
    ) {
        if *self.busy.peek() {
            return;
        }
        self.busy.set(true);
        let store = handle.0.clone();
        let generation = store.account.borrow().generation;
        let owner = state.read().data.clone();
        let request = web_reminders::subscribe_from_tap();
        // The subscription must finish even if the user opens another screen.
        dioxus::dioxus_core::spawn_forever(async move {
            let result = web_reminders::finish_subscribe(&store, generation, &owner, request).await;
            match &result {
                Ok(true) => {
                    self.enabled.set(true);
                    if let Err(error) = self.dismiss() {
                        warn!("Could not save reminder card dismissal: {error}");
                    }
                    if let Ok(latest) = state.try_read()
                        && latest.data != owner
                    {
                        web_reminders::enqueue(&latest.data);
                    }
                }
                Ok(false) => {}
                Err(error) => warn!("Push subscription failed: {error}"),
            }
            self.browser.set(Some(web_reminders::status().await));
            on_finish(result);
            self.busy.set(false);
        });
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn provide_web_reminder_device() {
    let mut device = use_context_provider(WebReminderDevice::new);
    let account = use_context::<Signal<AccountView>>();
    let account_generation = use_memo(move || account.read().generation);
    use_effect(move || {
        let _ = account_generation();
        device.refresh_enabled();
    });
    use_window_resume(move || {
        spawn(async move {
            let status = Some(web_reminders::status().await);
            if *device.browser.peek() != status {
                device.browser.set(status);
            }
            if !*device.busy.peek() {
                device.refresh_enabled();
            }
        });
    });
    use_future(move || async move {
        device.browser.set(Some(web_reminders::status().await));
    });
}

#[cfg(target_arch = "wasm32")]
#[component]
pub fn WebReminderSettings() -> Element {
    use crate::{account::config, platform::web_reminders::Permission};
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let account = use_context::<Signal<AccountView>>();
    let handle = use_context::<AccountHandle>();
    let actions = use_actions();
    let device = use_context::<WebReminderDevice>();
    let on = device.enabled;
    let mut busy = device.busy;
    let mut failed = use_signal(|| false);
    let mut switch_revision = use_signal(|| 0_u32);
    let saved_location = state.read().data.settings.location.is_some();
    let signed_in = account.read().signed_in;
    let status = (device.browser)();
    let available = !config::VAPID_PUBLIC_KEY.is_empty()
        && signed_in
        && (on()
            || (saved_location
                && status.is_some_and(|status| {
                    status.supported
                        && (!status.ios || status.standalone)
                        && status.permission != Permission::Denied
                })));
    rsx! {
        section { class: "settings-card",
            h2 { class: "slot-title card-title", LineIcon { path: line::BELL } {i18n.t("reminders-device")} }
            p { class: "settings-help", {i18n.t("reminders-push-privacy")} }
            if config::VAPID_PUBLIC_KEY.is_empty() {
                p { role: "status", {i18n.t("reminders-push-unavailable")} }
            } else if !signed_in {
                PushSignIn { can_sign_in: handle.0.enabled }
            } else if !saved_location {
                button { class: "settings-location", onclick: move |_| actions.view(|app| app.show_screen(crate::state::Screen::FirstRunLocation)), {i18n.t("reminders-location")} }
            } else if let Some(status) = status {
                if status.ios && !status.standalone {
                    p { role: "status", {i18n.t("reminders-push-iphone")} }
                } else if !status.supported {
                    p { role: "status", {i18n.t("reminders-push-unsupported")} }
                } else if status.permission == Permission::Denied {
                    p { role: "status", {i18n.t(if status.ios { "reminders-push-blocked-ios" } else { "reminders-push-blocked" })} }
                }
            }
            if available {
                label { class: "reminder-switch",
                    input { key: "web-reminder-switch-{switch_revision()}", r#type: "checkbox", role: "switch", checked: on(), disabled: busy(), onchange: move |event| {
                        if *busy.peek() { return; }
                        failed.set(false);
                        if event.checked() {
                            device.enable_from_tap(state, &handle, move |result| {
                                if let Ok(mut failed) = failed.try_write() { *failed = result.is_err(); }
                                if !matches!(result, Ok(true)) && let Ok(mut revision) = switch_revision.try_write() {
                                    *revision = revision.wrapping_add(1);
                                }
                            });
                        } else {
                            busy.set(true);
                            let store = handle.0.clone();
                            dioxus::dioxus_core::spawn_forever(async move {
                                if let Err(error) = web_reminders::forget(&store).await {
                                    if let Ok(mut failed) = failed.try_write() { *failed = true; }
                                    if let Ok(mut revision) = switch_revision.try_write() {
                                        *revision = revision.wrapping_add(1);
                                    }
                                    warn!("Push reminder removal failed: {error}");
                                }
                                device.refresh_enabled();
                                busy.set(false);
                            });
                        }
                    } }
                    span { {i18n.t("reminders-push-switch")} }
                }
            }
            if failed() { p { role: "alert", {i18n.t("reminders-device-error")} } }
        }
        if let Some(status) = status {
            SoundAndDndCard {
                bypass_dnd: platform::reminder_bypass_dnd(),
                exact_alarms: platform::reminder_exact_alarms(),
                ios: status.ios,
            }
        }
        PrayerReminderRows { unavailable: !signed_in }
    }
}

#[cfg(any(target_arch = "wasm32", test))]
#[component]
fn PushSignIn(can_sign_in: bool) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    rsx! {
        p { role: "status", {i18n.t("reminders-push-signed-out")} }
        if can_sign_in {
            button { r#type: "button", class: "primary-button",
                onclick: move |_| actions.view(|app| app.show_screen(crate::state::Screen::SettingsPage(crate::state::SettingsPage::Account))),
                {i18n.t("reminders-sheet-sign-in")}
            }
        }
    }
}

#[component]
pub(super) fn PrayerReminderRows(#[props(default)] unavailable: bool) -> Element {
    let i18n = use_i18n();
    rsx! {
        fieldset { class: "reminder-rows", disabled: unavailable,
            section { class: "settings-card",
                h2 { class: "slot-title", {i18n.t("reminders-prayer-group")} }
                for prayer in Prayer::ALL {
                    SlotReminderRow { key: "{prayer}", slot: prayer.key().to_owned() }
                }
                StreakReminderRow {}
            }
        }
    }
}

/// The after Isha "keep your streak" switch (#431). It shows only while the
/// streak is on, since the reminder never comes without it.
#[component]
fn StreakReminderRow() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let (shown, chosen, wait) = {
        let app = state.read();
        (
            app.streak_shown(),
            app.data.settings.reminders.streak,
            app.streak_reminder_wait(),
        )
    };
    if !shown {
        return rsx! {};
    }
    let name = i18n.t("streak-reminder-switch");
    // While a location or the Isha reminder is missing nothing is sent, so a
    // chosen reminder is grayed out and the row says what it waits for. It
    // stays pressable, so the owner can turn it off before turning Isha on.
    // Off reads Off whatever is missing; the waiting word is only for a
    // reminder the owner chose that cannot come yet.
    let waiting = if chosen { wait } else { None };
    let state_word = i18n.t(match (waiting, chosen) {
        (Some(werdy_reminders::StreakReminderWait::Location), _) => "reminders-waiting-location",
        (Some(werdy_reminders::StreakReminderWait::IshaReminder), _) => "reminders-waiting-isha",
        (None, true) => "reminders-on",
        (None, false) => "reminders-off",
    });
    let switch_class = if waiting.is_some() {
        "reminder-switch notification-toggle reminder-switch-waiting"
    } else {
        "reminder-switch notification-toggle"
    };
    rsx! {
        div { class: "notification-row streak-reminder-row",
            span { class: "streak-reminder-icon", aria_hidden: "true", super::streak::FlameIcon { size: 18 } }
            label { class: "notification-name", r#for: "reminder-switch-streak", "{name}" }
            span { id: "streak-reminder-state", class: "settings-help", "{state_word}" }
            label { class: switch_class,
                input { id: "reminder-switch-streak", aria_label: "{name}", aria_describedby: "streak-reminder-state streak-reminder-help", r#type: "checkbox", role: "switch", checked: chosen,
                    onchange: move |event| actions.change(|app| app.set_streak_reminder(event.checked()))
                }
                span { aria_hidden: "true" }
            }
        }
        p { id: "streak-reminder-help", class: "settings-help streak-reminder-help", {i18n.t_with("streak-reminder-help", &[
            ("minutes", FluentValue::from(werdy_reminders::STREAK_REMINDER_DELAY_MINUTES)),
            ("line", FluentValue::from(werdy_core::STREAK_LINE_PERCENT)),
        ])} }
    }
}

/// Clock slots and the groups from the data file (decision 0045).
#[cfg(target_os = "android")]
fn clock_places() -> Vec<String> {
    let mut places: Vec<String> = ["morning", "night", "any_time"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    if let Ok(catalog) = crate::editor_data::catalog() {
        places.extend(catalog.groups.iter().cloned());
    }
    places
}

/// The reminder a slot switch asks for once the box is `checked` or not: a
/// prayer keeps its delay, a clock slot keeps the time in its field.
fn switched_reminder(
    checked: bool,
    prayer: bool,
    delay: PrayerDelay,
    time: &str,
) -> Option<SlotReminder> {
    if !checked {
        None
    } else if prayer {
        Some(SlotReminder::Prayer {
            offset_minutes: delay,
        })
    } else {
        parse_time(time).map(SlotReminder::Clock)
    }
}

#[component]
fn SlotReminderRow(slot: String) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let slot_key = SlotKey::new(&slot);
    let name = i18n.t(&crate::starter::place_name_key(&slot));
    let rule = state
        .read()
        .data
        .settings
        .reminders
        .slots
        .get(&slot_key)
        .cloned();
    let prayer = Prayer::from_slot(&slot_key).is_some();
    let delay = match &rule {
        Some(SlotReminder::Prayer { offset_minutes }) => *offset_minutes,
        _ => PrayerDelay::default_for(&slot_key),
    };
    let delay_minutes = u8::from(delay);
    let time = match &rule {
        Some(SlotReminder::Clock(time)) => time_value(*time),
        _ => "09:00".into(),
    };
    let toggle_time = time.clone();
    let (toggle_key, delay_key, time_key) = (slot_key.clone(), slot_key.clone(), slot_key);
    rsx! {
        div { class: "notification-row",
            if prayer { super::prayer_icon::PrayerIcon { slot: slot.clone(), tone: "neutral", size: "small" } }
            label { class: "notification-name", r#for: "reminder-switch-{slot}", "{name}" }
            if rule.is_some() {
                if prayer {
                    select { aria_label: format!("{name} · {}", i18n.t("reminders-delay")), class: "editor-input", value: "{delay_minutes}", onchange: move |event| {
                        if let Ok(delay) = event.value().parse::<u8>() && let Ok(delay) = PrayerDelay::try_from(delay) {
                            actions.change(|app| app.set_slot_reminder(delay_key.clone(), Some(SlotReminder::Prayer { offset_minutes: delay })));
                        }
                    },
                        if !PRAYER_DELAY_CHOICES.contains(&delay_minutes) {
                            option { value: "{delay_minutes}", {i18n.t_with("reminders-delay-minutes", &[("minutes", FluentValue::from(i64::from(delay_minutes)))])} }
                        }
                        for minutes in PRAYER_DELAY_CHOICES {
                            option { value: "{minutes}", {i18n.t_with("reminders-delay-minutes", &[("minutes", FluentValue::from(i64::from(minutes)))])} }
                        }
                    }
                } else {
                    label { class: "editor-label", r#for: "reminder-time-{slot}", {i18n.t("reminders-time")} }
                    input { id: "reminder-time-{slot}", class: "editor-input", r#type: "time", value: "{time}", onchange: move |event| {
                        if let Some(time) = parse_time(&event.value()) {
                            actions.change(|app| app.set_slot_reminder(time_key.clone(), Some(SlotReminder::Clock(time))));
                        }
                    } }
                }
            } else {
                span { class: "settings-help", {i18n.t("reminders-off")} }
            }
            label { class: "reminder-switch notification-toggle",
                input { id: "reminder-switch-{slot}", aria_label: "{name}", r#type: "checkbox", role: "switch", checked: rule.is_some(), onchange: move |event| {
                    let reminder = switched_reminder(event.checked(), prayer, delay, &toggle_time);
                    actions.change(|app| app.set_slot_reminder(toggle_key.clone(), reminder));
                } }
                span { aria_hidden: "true" }
            }
        }
    }
}

#[component]
#[cfg(target_os = "android")]
pub fn DeedReminder(mut draft: Signal<EditorDraft>) -> Element {
    let i18n = use_i18n();
    let device = use_signal(|| None::<(bool, bool)>);
    let refresh = move || {
        let mut device = device;
        if let Ok(status) = platform::reminder_device_status()
            && *device.peek() != Some(status)
        {
            device.set(Some(status));
        }
    };
    use_window_resume(refresh);
    use_future(move || async move {
        loop {
            refresh();
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    });
    let reminder = draft.read().reminder;
    let time = reminder.map(time_value).unwrap_or_else(|| "09:00".into());
    rsx! {
        fieldset { class: "editor-field editor-card",
            legend { {i18n.t("reminders-title")} }
            label { class: "settings-choice",
                input { r#type: "checkbox", checked: reminder.is_some(), onchange: move |event| {
                    draft.write().reminder = if event.checked() { parse_time("09:00") } else { None };
                } }
                span { {i18n.t("reminders-deed")} }
            }
            if reminder.is_some() {
                label { class: "editor-label", r#for: "deed-reminder-time", {i18n.t("reminders-time")} }
                input { id: "deed-reminder-time", class: "editor-input", r#type: "time", value: "{time}", onchange: move |event| {
                    if let Some(time) = parse_time(&event.value()) { draft.write().reminder = Some(time); }
                } }
                if device() == Some((true, false)) {
                    button { class: "primary-button", r#type: "button", onclick: move |_| platform::request_reminder_permission(), {i18n.t("reminders-allow")} }
                    p { class: "settings-help", {i18n.t("reminders-permission-help")} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use werdy_core::Prayer;
    use werdy_store::{PrayerDelay, ReminderSettings, SlotReminder};

    use super::PRAYER_DELAY_CHOICES;
    use crate::i18n::{Language, Texts};

    #[test]
    fn every_default_prayer_delay_is_in_dropdown_options() {
        assert!(
            PRAYER_DELAY_CHOICES
                .windows(2)
                .all(|pair| pair[0] < pair[1])
        );
        for minutes in PRAYER_DELAY_CHOICES {
            assert!(PrayerDelay::try_from(minutes).is_ok());
        }
        assert!(PRAYER_DELAY_CHOICES.contains(&u8::from(PrayerDelay::default())));
        for slot in Prayer::ALL {
            let delay = u8::from(PrayerDelay::default_for(&slot.slot()));
            assert!(
                PRAYER_DELAY_CHOICES.contains(&delay),
                "missing default delay {delay} for {slot}"
            );
        }
        for (slot, reminder) in ReminderSettings::default().slots {
            if let SlotReminder::Prayer { offset_minutes } = reminder {
                let delay = u8::from(offset_minutes);
                assert!(
                    PRAYER_DELAY_CHOICES.contains(&delay),
                    "missing default setting delay {delay} for {}",
                    slot.0
                );
            }
        }
    }

    #[test]
    fn sound_dnd_and_exact_alarm_keys_exist_in_arabic_and_english() {
        let texts = Texts::load();
        for key in [
            "reminders-sound-dnd-title",
            "reminders-sound-dnd-android-help",
            "reminders-sound-dnd-web-help",
            "reminders-sound-dnd-ios-help",
            "reminders-push-blocked-ios",
            "reminders-dnd-status-on",
            "reminders-dnd-status-off",
            "reminders-channel-settings",
            "reminders-exact-alarms-title",
            "reminders-exact-alarms-help",
            "reminders-exact-alarms-action",
        ] {
            for language in [Language::Arabic, Language::English] {
                let value = texts.get(language, key, &[]);
                assert_ne!(value, key, "{key} missing in {language:?}");
                assert!(
                    !value.contains('—') && !value.contains('–') && !value.contains('-'),
                    "unexpected dash or hyphen in {key} ({language:?}): {value}"
                );
            }
        }
    }

    #[test]
    fn ios_reminder_copy_guides_iphone_settings_without_android_references() {
        let texts = Texts::load();
        for key in ["reminders-sound-dnd-ios-help", "reminders-push-blocked-ios"] {
            let en = texts.get(Language::English, key, &[]);
            assert!(!en.to_ascii_lowercase().contains("android"), "{key}: {en}");
            assert!(en.contains("Settings"), "{key}: {en}");

            let ar = texts.get(Language::Arabic, key, &[]);
            assert!(!ar.contains("أندرويد"), "{key}: {ar}");
            assert!(
                ar.contains("الإعدادات") || ar.contains("إعدادات"),
                "{key}: {ar}"
            );
        }
    }

    /// Signed out, a phone browser can get no reminder: the note leads to
    /// sign in, and the switches cannot be pressed.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn signed_out_reminders_offer_sign_in_and_lock_the_switches() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::WerdyDay;
        use werdy_store::{MemoryStore, Store};

        use crate::state::AppState;
        use crate::ui::context::Actions;

        #[component]
        fn Harness(signed_out: bool) -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 12, 10).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = "en".into();
                app
            });
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            rsx! {
                if signed_out {
                    super::PushSignIn { can_sign_in: true }
                }
                super::PrayerReminderRows { unavailable: signed_out }
            }
        }

        for signed_out in [true, false] {
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { signed_out });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom);
            let rows = html.split("<fieldset").nth(1).unwrap_or_default();
            let tag = rows.split('>').next().unwrap_or_default();
            assert!(!rows.is_empty(), "{html}");
            assert_eq!(tag.contains("disabled"), signed_out, "{tag}");
            assert_eq!(html.contains("Sign in to use reminders."), signed_out);
            assert_eq!(html.contains(">Sign in</button>"), signed_out);
        }
    }

    /// The Fajr reminder row in English, with a reminder chosen when `on`.
    #[allow(clippy::unwrap_used)]
    fn rendered_slot_row(on: bool) -> String {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{SlotKey, WerdyDay};
        use werdy_store::{MemoryStore, Store};

        use crate::state::AppState;
        use crate::ui::context::Actions;

        #[component]
        fn Harness(on: bool) -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 12, 10).unwrap();
                let mut app = AppState::start(store.read().as_ref(), today, Vec::new());
                app.data.settings.language = "en".to_owned();
                let reminder = on.then(|| SlotReminder::Prayer {
                    offset_minutes: PrayerDelay::default(),
                });
                app.set_slot_reminder(SlotKey::new("fajr"), reminder);
                app
            });
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            rsx! { super::SlotReminderRow { slot: "fajr" } }
        }
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { on });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    /// The reminder row keeps a native checkbox with the switch role, named by
    /// its visible label and checked only while a reminder is chosen.
    #[test]
    fn slot_reminder_switch_keeps_a_native_checkbox_named_by_its_label() {
        for on in [false, true] {
            let html = rendered_slot_row(on);
            assert!(
                html.contains(
                    r#"<label class="notification-name" for="reminder-switch-fajr">Fajr</label>"#
                ),
                "{html}"
            );
            let switch = r#"<label class="reminder-switch notification-toggle"><input id="reminder-switch-fajr" aria-label="Fajr" type="checkbox" role="switch""#;
            let checked = format!("{switch} checked=true");
            assert!(html.contains(switch), "{html}");
            assert_eq!(html.contains(&checked), on, "{html}");
        }
    }

    /// The switch turns the reminder on or off from the box's checked state.
    #[test]
    fn a_slot_switch_follows_the_checked_state_of_its_box() {
        let delay = PrayerDelay::default();
        assert_eq!(super::switched_reminder(false, true, delay, "09:00"), None);
        assert_eq!(super::switched_reminder(false, false, delay, "09:00"), None);
        assert_eq!(
            super::switched_reminder(true, true, delay, "09:00"),
            Some(SlotReminder::Prayer {
                offset_minutes: delay
            })
        );
        assert!(matches!(
            super::switched_reminder(true, false, delay, "07:30"),
            Some(SlotReminder::Clock(_))
        ));
        assert_eq!(super::switched_reminder(true, false, delay, "late"), None);
    }
}
