//! Device settings and the dated Hijri correction.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::HijriOffset;
use werdy_store::{Digits, PrayerMethod, Theme};

use super::context::{use_actions, use_i18n};
use super::icons::{ChevronForward, LineIcon, line};
use crate::i18n::Language;
use crate::state::{AppState, EditorError, Screen};

#[component]
pub fn SettingsScreen() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut error = use_signal(|| false);
    let app = state.read();
    let settings = &app.data.settings;
    let language = i18n.language;
    let digits = settings.digits;
    let theme = settings.theme;
    let offset = settings.calendar.offset_on(app.today).days();
    let city = settings.location.as_ref().map_or_else(
        || i18n.t("settings-location-unset"),
        |place| {
            place.city_key.as_ref().map_or_else(
                || i18n.t("location-current"),
                |key| {
                    if crate::location::cities()
                        .ok()
                        .is_some_and(|cities| cities.iter().any(|city| city.key == *key))
                    {
                        i18n.t(&format!("city-{key}"))
                    } else {
                        i18n.t("settings-location-unavailable")
                    }
                },
            )
        },
    );
    let method = i18n.t(match settings.prayer_method {
        PrayerMethod::EgyptianGeneralAuthority => "method-egyptian",
        PrayerMethod::MuslimWorldLeague => "method-mwl",
        PrayerMethod::UmmAlQura => "method-umm-al-qura",
    });
    let place = i18n.t_with(
        "settings-place",
        &[
            ("city", FluentValue::from(city)),
            ("method", FluentValue::from(method)),
        ],
    );

    #[cfg(target_os = "android")]
    let reminders = rsx! { super::reminders::ReminderSettings {} };
    #[cfg(target_arch = "wasm32")]
    let reminders = rsx! { super::reminders::WebReminderSettings {} };
    #[cfg(not(any(target_os = "android", target_arch = "wasm32")))]
    let reminders = rsx! {};

    #[cfg(target_arch = "wasm32")]
    let install = rsx! { super::install::InstallSection {} };
    #[cfg(not(target_arch = "wasm32"))]
    let install = rsx! {};

    rsx! {
        section { class: "settings-screen",
            header { class: "settings-header",
                h1 { class: "day-title", {i18n.t("nav-settings")} }
                if app.settings_back_to_deeds {
                    button { class: "secondary-button settings-back", onclick: move |_| actions.view(|state| state.show_screen(Screen::Deeds)), {i18n.t("settings-back")} }
                }
            }
            {install}
            {reminders}
            super::account::AccountSection {}
            super::cohort::SupportCard {}
            super::flag_warnings::FlagWarningSettings {}
            super::cohort_live::RedeemCard {}
            super::sharing::SharingSection {}
            div { class: "settings-card",
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::GLOBE } {i18n.t("settings-language")} }
                    div { class: "settings-options",
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-language", checked: language == Language::Arabic, onchange: move |_| actions.change(|state| state.set_language("ar")) }
                            span { {i18n.t("settings-arabic")} }
                        }
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-language", checked: language == Language::English, onchange: move |_| actions.change(|state| state.set_language("en")) }
                            span { {i18n.t("settings-english")} }
                        }
                    }
                }
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::DIGITS } {i18n.t("settings-digits")} }
                    div { class: "settings-options",
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-digits", checked: digits == Digits::Western, onchange: move |_| actions.change(|state| state.set_digits(Digits::Western)) }
                            span { {i18n.t("settings-western")} }
                        }
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-digits", checked: digits == Digits::ArabicIndic, onchange: move |_| actions.change(|state| state.set_digits(Digits::ArabicIndic)) }
                            span { {i18n.t("settings-arabic-indic")} }
                        }
                    }
                }
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::MOON } {i18n.t("settings-theme")} }
                    div { class: "settings-options",
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-theme", checked: theme == Theme::System, onchange: move |_| actions.change(|state| state.set_theme(Theme::System)) }
                            span { {i18n.t("settings-system")} }
                        }
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-theme", checked: theme == Theme::Light, onchange: move |_| actions.change(|state| state.set_theme(Theme::Light)) }
                            span { {i18n.t("settings-light")} }
                        }
                        label { class: "settings-choice",
                            input { r#type: "radio", name: "settings-theme", checked: theme == Theme::Dark, onchange: move |_| actions.change(|state| state.set_theme(Theme::Dark)) }
                            span { {i18n.t("settings-dark")} }
                        }
                    }
                }
                fieldset { class: "settings-row",
                    legend { LineIcon { path: line::CALENDAR } {i18n.t("settings-offset")} }
                    p { class: "settings-help", {i18n.t("settings-offset-help")} }
                    div { class: "settings-options",
                        for days in [-1_i8, 0, 1] {
                            label { class: "settings-choice", key: "{days}",
                                input { r#type: "radio", name: "settings-offset", checked: offset == days,
                                onchange: move |_| {
                                    if let Ok(value) = HijriOffset::new(days) {
                                        error.set(actions.change_deed(|state| state.set_hijri_offset(value).map_err(|_| EditorError::RuleChange)).is_err());
                                    }
                                } }
                                span { {i18n.t(match days { -1 => "settings-offset-minus", 0 => "settings-offset-zero", _ => "settings-offset-plus" })} }
                            }
                        }
                    }
                }
                if error() { p { class: "editor-error", role: "alert", {i18n.t("settings-offset-error")} } }
                button { class: "settings-location", onclick: move |_| actions.view(|state| state.show_screen(Screen::FirstRunLocation)),
                    LineIcon { path: line::PIN }
                    span { class: "settings-location-copy",
                        strong { {i18n.t("settings-city-method")} }
                        span { class: "settings-help", "{place}" }
                    }
                    ChevronForward {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Source of every section the settings screen shows.
    const SECTIONS: [(&str, &str); 7] = [
        ("settings.rs", include_str!("settings.rs")),
        ("account.rs", include_str!("account.rs")),
        ("reminders.rs", include_str!("reminders.rs")),
        ("install.rs", include_str!("install.rs")),
        ("flag_warnings.rs", include_str!("flag_warnings.rs")),
        ("cohort_live.rs", include_str!("cohort_live.rs")),
        ("sharing.rs", include_str!("sharing.rs")),
    ];

    /// Each `button` or `input` element in `source`, as its line number and
    /// its attributes: the text from the opening brace to the first event
    /// handler or text child.
    fn element_heads(source: &str) -> Vec<(usize, &str)> {
        let code = source.split("#[cfg(test)]").next().unwrap_or(source);
        let mut heads = Vec::new();
        for tag in ["button {", "input {"] {
            for (start, _) in code.match_indices(tag) {
                let rest = &code[start + tag.len()..];
                let end = ["onclick", "oninput", "onchange", "{i18n", "\n            }"]
                    .iter()
                    .filter_map(|stop| rest.find(stop))
                    .min()
                    .unwrap_or(rest.len());
                heads.push((code[..start].lines().count(), &rest[..end]));
            }
        }
        heads
    }

    /// A button or text field with no class falls back to the browser's plain
    /// look, which read as broken on the settings screen.
    #[test]
    fn every_settings_button_and_text_field_has_a_style_class() {
        let mut bare = Vec::new();
        for (file, source) in SECTIONS {
            for (line, head) in element_heads(source) {
                let choice = head.contains("\"checkbox\"") || head.contains("\"radio\"");
                if !choice && !head.contains("class") {
                    bare.push(format!("{file}:{line}"));
                }
            }
        }
        assert!(bare.is_empty(), "unstyled elements:\n{}", bare.join("\n"));
    }
}
