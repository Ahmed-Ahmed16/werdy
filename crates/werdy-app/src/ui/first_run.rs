//! First run steps, from ready sets to the summary, and the shared starter set picker.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use std::collections::BTreeSet;
use werdy_store::{DeedName, LocationChoice, PrayerMethod, Settings};

use super::context::{use_actions, use_i18n};
use crate::account::runtime::{AccountHandle, AccountView};
use crate::location::LocationView;
use crate::state::{AppState, EditorError, Screen};
use crate::{editor_data, location, platform};

fn fajr_clock(minutes: u16) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

/// Returns the opposite language code for the first run quick language switch.
fn toggled_language_code(current: crate::i18n::Language) -> &'static str {
    match current {
        crate::i18n::Language::Arabic => "en",
        crate::i18n::Language::English => "ar",
    }
}

fn place_summary(i18n: &super::context::I18n, settings: &Settings) -> Option<String> {
    let place = settings.location.as_ref()?;
    let city = place.city_key.as_ref().map_or_else(
        || i18n.t("location-current"),
        |key| i18n.t(&format!("city-{key}")),
    );
    match platform::fajr_today(settings) {
        Ok(Some(minutes)) => Some(i18n.t_with(
            "location-fajr",
            &[
                ("city", FluentValue::from(city)),
                ("time", FluentValue::from(i18n.num(fajr_clock(minutes)))),
            ],
        )),
        _ => Some(i18n.t_with(
            "location-fajr-unknown",
            &[("city", FluentValue::from(city))],
        )),
    }
}

#[component]
fn StepIndicator(step: usize) -> Element {
    let i18n = use_i18n();
    let total = if use_context::<AccountHandle>().0.enabled {
        5
    } else {
        4
    };
    rsx! {
        div { class: "first-run-progress",
            span { class: "first-run-step-label", {i18n.t_with("first-run-step", &[("step", FluentValue::from(step)), ("total", FluentValue::from(total))])} }
            div { class: "first-run-dots", aria_hidden: "true",
                for dot in 1..=total { span { class: if dot <= step { "first-run-dot current" } else { "first-run-dot" } } }
            }
        }
    }
}

#[component]
pub fn SetsStep() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let watcher_step = use_context::<AccountHandle>().0.enabled;
    let mut error = use_signal(|| false);
    let chosen = state.read().data.setup.chosen_sets.clone();
    let Ok(catalog) = editor_data::catalog() else {
        return rsx! { p { class: "editor-error", role: "alert", {i18n.t("sets-data-error")} } };
    };
    let next_language = toggled_language_code(i18n.language);
    let levels = catalog.level_sets();

    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                div { class: "first-run-topbar",
                    span { class: "rail-brand", {i18n.t("app-name")} }
                    button {
                        r#type: "button",
                        class: "first-run-lang-switch",
                        aria_label: i18n.t("first-run-lang-toggle-label"),
                        onclick: move |_| actions.change(move |state| state.set_language(next_language)),
                        {i18n.t("first-run-lang-toggle")}
                    }
                }
                StepIndicator { step: 1 }
                h1 { {i18n.t("first-run-sets-title")} }
                p { {i18n.t("first-run-sets-help")} }
            }
            if error() { p { class: "editor-error", role: "alert", {i18n.t("sets-add-error")} } }
            div { class: "set-grid",
                for set in catalog.sets.iter().filter(|set| set.level.is_none()) {
                    FirstRunSetCard {
                        key: "{set.key}",
                        set_key: set.key.clone(),
                        name: i18n.t(&set.name),
                        count: set.deeds.len(),
                        text: catalog.deeds_in(set).iter().map(|deed| i18n.t(&deed.name)).collect::<Vec<_>>().join(&i18n.t("sets-separator")),
                        active: chosen.contains(&set.key),
                        error,
                    }
                }
            }
            // Academy students pick their level here too, apart from the
            // ready sets so nobody else has to read about levels (#496).
            if !levels.is_empty() {
                h2 { class: "first-run-levels-title", {i18n.t("first-run-levels-title")} }
                p { class: "first-run-levels-help", {i18n.t("first-run-levels-help")} }
                div { class: "set-grid",
                    for set in levels {
                        FirstRunSetCard {
                            key: "{set.key}",
                            set_key: set.key.clone(),
                            name: i18n.t(&set.name),
                            count: set.deeds.len(),
                            text: set.level.as_ref().map(|level| i18n.t(&level.summary)).unwrap_or_default(),
                            active: chosen.contains(&set.key),
                            error,
                        }
                    }
                }
            }
            footer { class: "first-run-footer",
                button { r#type: "button", class: "primary-button", onclick: move |_| actions.change(|state| state.continue_first_run_sets()), {i18n.t("first-run-next")} }
                if watcher_step {
                    div { class: "first-run-secondary-links",
                        button { r#type: "button", class: "ghost-link", onclick: move |_| {
                            if actions.change_deed(|state| state.watch_only_first_run()).is_err() { error.set(true); }
                        }, {i18n.t("first-run-watch-only")} }
                    }
                }
            }
        }
    }
}

/// One set on the first run sets step: its name, how many deeds, what is in
/// it, and a button that adds or removes it at once.
#[component]
fn FirstRunSetCard(
    set_key: String,
    name: String,
    count: usize,
    text: String,
    active: bool,
    error: Signal<bool>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let mut error = error;
    rsx! {
        article { class: if active { "set-card selected first-run-set-card" } else { "set-card first-run-set-card" },
            div { class: "set-copy",
                h2 { "{name}" }
                p { class: "set-count", {i18n.t_with("first-run-set-count", &[("count", FluentValue::from(count))])} }
                p { "{text}" }
            }
            button { class: "set-toggle", aria_label: i18n.t_with(if active { "sets-remove-named" } else { "sets-add-named" }, &[("set", FluentValue::from(name.clone()))]), aria_pressed: "{active}", onclick: move |_| {
                let key = set_key.clone();
                error.set(actions.change_deed(|state| state.toggle_first_run_set(&key)).is_err());
            }, {i18n.t(if active { "sets-remove" } else { "sets-add" })} }
        }
    }
}

#[component]
pub fn OwnDeedsStep() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut name = use_signal(String::new);
    let mut slot = use_signal(|| "any_time".to_owned());
    let mut error = use_signal(|| None::<EditorError>);
    let Ok(catalog) = editor_data::catalog() else {
        return rsx! { p { class: "editor-error", role: "alert", {i18n.t("sets-data-error")} } };
    };
    let own = state
        .read()
        .data
        .setup
        .first_run
        .own_deed_ids
        .iter()
        .filter_map(|id| {
            let app = state.read();
            let name = match app.deed_name(*id)? {
                DeedName::Text(text) => text.clone(),
                DeedName::Key(key) => i18n.t(key),
            };
            Some((*id, name))
        })
        .collect::<Vec<_>>();

    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                span { class: "rail-brand", {i18n.t("app-name")} }
                StepIndicator { step: 2 }
                h1 { {i18n.t("first-run-own-title")} }
                p { {i18n.t("first-run-own-help")} }
            }
            div { class: "first-run-card",
                label { r#for: "first-run-own-name", {i18n.t("first-run-own-name")} }
                input { id: "first-run-own-name", class: "editor-input", value: "{name}", placeholder: i18n.t("first-run-own-placeholder"), oninput: move |event| name.set(event.value()) }
                div {
                    span { {i18n.t("first-run-own-slot")} }
                    div { class: "first-run-slot-chips",
                        for choice in &catalog.slots {
                            { let key = choice.clone(); let selected = slot() == key; rsx! {
                                button { class: "choice-chip", aria_pressed: "{selected}", onclick: move |_| slot.set(key.clone()), {i18n.t(&format!("slot-{choice}"))} }
                            } }
                        }
                    }
                }
                button { class: "secondary-button", disabled: name().trim().is_empty(), onclick: move |_| {
                    match actions.change_deed(|state| state.add_first_run_deed(&name(), &slot())) {
                        Ok(Some(_)) => { name.set(String::new()); error.set(None); }
                        Ok(None) => {}
                        Err(problem) => error.set(Some(problem)),
                    }
                }, {i18n.t("first-run-own-add")} }
                if let Some(problem) = error() { p { class: "editor-error", role: "alert", {i18n.t(match problem { EditorError::NameTooLong => "editor-error-name-too-long", _ => "editor-error-rule-change" })} } }
            }
            if !own.is_empty() {
                ul { class: "first-run-own-list",
                    for (id, deed_name) in own {
                        li { key: "{id:?}",
                            span { "{deed_name}" }
                            button { r#type: "button", class: "ghost-link", aria_label: i18n.t_with("first-run-own-remove", &[("name", FluentValue::from(deed_name.clone()))]), onclick: move |_| {
                                if let Err(problem) = actions.change_deed(|state| state.remove_first_run_deed(id)) { error.set(Some(problem)); }
                            }, {i18n.t("sets-remove")} }
                        }
                    }
                }
            }
            footer { class: "first-run-footer",
                button { r#type: "button", class: "primary-button", onclick: move |_| {
                    match actions.change_deed(|state| state.finish_first_run_own_deeds(&name(), &slot())) {
                        Ok(()) => { name.set(String::new()); error.set(None); }
                        Err(problem) => error.set(Some(problem)),
                    }
                }, {i18n.t("first-run-next")} }
                div { class: "first-run-secondary-links",
                    if state.read().data.setup.first_run.own_deed_ids.is_empty() {
                        button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.continue_first_run_own_deeds()), {i18n.t("first-run-skip")} }
                    }
                    button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.back_first_run_own_deeds()), {i18n.t("first-run-back")} }
                }
            }
        }
    }
}

#[component]
pub fn SummaryStep() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let watcher_step = use_context::<AccountHandle>().0.enabled;
    let state = use_context::<Signal<AppState>>();
    let Ok(catalog) = editor_data::catalog() else {
        return rsx! { p { class: "editor-error", role: "alert", {i18n.t("sets-data-error")} } };
    };
    let Ok(rows) = state.read().first_run_summary_rows() else {
        return rsx! { p { class: "editor-error", role: "alert", {i18n.t("sets-data-error")} } };
    };
    let total = rows.iter().map(|row| row.1).sum::<usize>();
    let import_next = state.read().first_run_import_follows();
    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                span { class: "rail-brand", {i18n.t("app-name")} }
                StepIndicator { step: if watcher_step { 5 } else { 4 } }
                h1 { {i18n.t("first-run-summary-title")} }
                p { {i18n.t("first-run-summary-help")} }
            }
            div { class: "first-run-card",
                for (key, count) in rows {
                    div { class: "first-run-summary-row", key: "{key}",
                        span { {if key == "first-run-own-row" { i18n.t(&key) } else { catalog.set(&key).map_or_else(|| key.clone(), |set| i18n.t(&set.name)) }} }
                        strong { {i18n.num(count)} }
                    }
                }
                div { class: "first-run-summary-row total",
                    strong { {i18n.t("first-run-total")} }
                    strong { {i18n.num(total)} }
                }
            }
            footer { class: "first-run-footer",
                button { r#type: "button", class: "primary-button", onclick: move |_| actions.change(|state| state.finish_first_run_with_import()), {i18n.t(if import_next { "first-run-next" } else { "first-run-summary-open" })} }
                div { class: "first-run-secondary-links",
                    button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.back_first_run_summary(watcher_step)), {i18n.t("first-run-back")} }
                }
            }
        }
    }
}

#[component]
pub fn WatcherStep() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let account = use_context::<Signal<AccountView>>().read().clone();
    let mut yes = use_signal(|| false);
    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                span { class: "rail-brand", {i18n.t("app-name")} }
                StepIndicator { step: 4 }
                h1 { {i18n.t("first-run-watcher-title")} }
                p { {i18n.t("first-run-watcher-help")} }
            }
            if yes() {
                section { class: "first-run-card",
                    if account.signed_in {
                        super::sharing::WatchRequestForm { standalone: true }
                        p { class: "settings-help", {i18n.t("quran-sharing-note")} }
                    } else {
                        p { {i18n.t("sharing-signin")} }
                        super::account::SignInButton {}
                        if account.busy { p { role: "status", {i18n.t("account-signing-in")} } }
                        if let Some(error) = account.error { p { role: "status", {i18n.t(error)} } }
                    }
                }
            }
            footer { class: "first-run-footer",
                if !yes() {
                    button { r#type: "button", class: "primary-button", onclick: move |_| yes.set(true), {i18n.t("first-run-watcher-yes")} }
                } else if account.signed_in {
                    button { r#type: "button", class: "primary-button", onclick: move |_| actions.change(|state| state.continue_first_run_watcher()), {i18n.t("first-run-next")} }
                }
                div { class: "first-run-secondary-links",
                    button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.continue_first_run_watcher()), {i18n.t("first-run-watcher-not-now")} }
                    button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.back_first_run_watcher()), {i18n.t("first-run-back")} }
                }
            }
        }
    }
}

#[component]
pub fn LocationStep() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let Ok(cities) = location::cities() else {
        return rsx! { p { class: "editor-error", role: "alert", {i18n.t("location-data-error")} } };
    };
    let countries: BTreeSet<_> = cities.iter().map(|city| city.country.clone()).collect();
    let mut state = use_context::<Signal<AppState>>();
    let selected = state.read().data.settings.location.clone();
    let first_run = !state.read().data.setup.first_run_complete;
    let view = location::first_run_location_view(
        state.read().data.setup.first_run.location_choice,
        state.read().location_request.is_finding(),
        selected.as_ref().map(|place| place.city_key.is_none()),
    );
    let automatic = cfg!(target_arch = "wasm32");
    let manual_picker =
        !automatic || !first_run || matches!(view, LocationView::Manual | LocationView::Fallback);
    let city_key = selected
        .as_ref()
        .and_then(|place| place.city_key.as_deref());
    let prayer_method = state.read().data.settings.prayer_method;
    let watcher_step = use_context::<AccountHandle>().0.enabled;
    let confirmation = place_summary(&i18n, &state.read().data.settings);

    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                span { class: "rail-brand", {i18n.t("app-name")} }
                if first_run { StepIndicator { step: 3 } }
                h1 { {i18n.t(if first_run { "first-run-title" } else { "location-manage-title" })} }
                p { {i18n.t(if first_run { "first-run-intro" } else { "location-manage-intro" })} }
            }
            section { class: "first-run-card",
                h2 { {i18n.t("first-run-location-title")} }
                p { {i18n.t("first-run-location-help")} }
                if automatic && first_run && view == LocationView::Choose {
                    p { {i18n.t("first-run-location-choice")} }
                }
                if automatic {
                    button { class: "secondary-button", disabled: state.read().location_request.is_finding(), onclick: move |_| {
                        if first_run {
                            actions.change(|state| state.choose_first_run_location(LocationChoice::Automatic));
                        }
                        let Some(request_id) = state.write().location_request.start() else { return; };
                        platform::request_location(
                            move |place| {
                                if !state.read().location_request.is_current(request_id) { return; }
                                if actions.change_deed(|state| state.accept_location(request_id, place)).is_err() {
                                    actions.view(|state| { state.location_request.fail_to_save(request_id); });
                                }
                            },
                            move || {
                                if !state.read().location_request.is_current(request_id) { return; }
                                if first_run {
                                    actions.change(|state| state.choose_first_run_location(LocationChoice::Fallback));
                                } else {
                                    actions.view(|state| { state.location_request.fail(request_id); });
                                }
                            },
                        );
                    }, {i18n.t(if first_run { "first-run-location-auto" } else { "location-use-current" })} }
                }
                if first_run && !manual_picker {
                    button { class: "secondary-button", onclick: move |_| actions.change(|state| state.choose_first_run_location(LocationChoice::Manual)), {i18n.t("first-run-location-manual")} }
                }
                if first_run && view == LocationView::Fallback {
                    p { role: "status", {i18n.t("first-run-location-fallback")} }
                }
                if view == LocationView::Finding || (!first_run && state.read().location_request.is_finding()) { p { role: "status", {i18n.t("location-finding")} } }
                if manual_picker {
                    label { r#for: "city-choice", {i18n.t("location-choose-city")} }
                    select { id: "city-choice", class: "editor-input", value: city_key.unwrap_or_default(),
                        onchange: move |event| {
                            if let Some(city) = location::cities().ok().and_then(|cities| cities.into_iter().find(|city| city.key == event.value()))
                                && let Some(place) = city.location() {
                                actions.view(|state| state.location_request.cancel());
                                if actions.change_deed(|state| state.set_location(place)).is_err() {
                                    actions.view(|state| state.location_request.save_error());
                                }
                            }
                        },
                        option { value: "", disabled: true, selected: city_key.is_none(), {i18n.t("location-choose-placeholder")} }
                        for city in cities { option { key: "{city.key}", value: "{city.key}", selected: city_key == Some(city.key.as_str()), {i18n.t(&format!("city-{}", city.key))} } }
                    }
                }
                if let Some(confirmation) = confirmation { p { class: "location-confirmation", "{confirmation}" } }
                if let Some(place) = selected.as_ref().filter(|place| !first_run && place.city_key.is_none()) {
                    label { r#for: "gps-country", {i18n.t("location-country")} }
                    select { id: "gps-country", class: "editor-input", value: place.country.clone().unwrap_or_default(),
                        onchange: move |event| {
                            let country = event.value();
                            actions.view(|state| state.location_request.cancel());
                            if actions.change_deed(|state| {
                                let mut place = state.data.settings.location.clone().ok_or(crate::state::EditorError::RuleChange)?;
                                place.country = (!country.is_empty()).then_some(country);
                                state.set_location(place)
                            }).is_err() { actions.view(|state| state.location_request.save_error()); }
                        },
                        option { value: "", selected: place.country.is_none(), {i18n.t("location-country-unknown")} }
                        for country in countries { option { key: "{country}", value: "{country}", selected: place.country.as_ref() == Some(&country), {i18n.t(&format!("country-{country}"))} } }
                    }
                }
                if let Some(key) = state.read().location_request.error_key() { p { class: "editor-error", role: "alert", {i18n.t(key)} } }
                if selected.is_some() {
                    label { r#for: "prayer-method", {i18n.t("location-method")} }
                    select { id: "prayer-method", class: "editor-input", value: match prayer_method { PrayerMethod::EgyptianGeneralAuthority => "egyptian_general_authority", PrayerMethod::MuslimWorldLeague => "muslim_world_league", PrayerMethod::UmmAlQura => "umm_al_qura" },
                        onchange: move |event| {
                            let method = match event.value().as_str() { "egyptian_general_authority" => PrayerMethod::EgyptianGeneralAuthority, "umm_al_qura" => PrayerMethod::UmmAlQura, _ => PrayerMethod::MuslimWorldLeague };
                            actions.change(|state| state.set_prayer_method(method));
                        },
                        option { value: "egyptian_general_authority", selected: prayer_method == PrayerMethod::EgyptianGeneralAuthority, {i18n.t("method-egyptian")} }
                        option { value: "muslim_world_league", selected: prayer_method == PrayerMethod::MuslimWorldLeague, {i18n.t("method-mwl")} }
                        option { value: "umm_al_qura", selected: prayer_method == PrayerMethod::UmmAlQura, {i18n.t("method-umm-al-qura")} }
                    }
                }
            }
            footer { class: "first-run-footer",
                if first_run {
                    button { r#type: "button", class: "primary-button", onclick: move |_| actions.change(|state| state.continue_first_run_location(watcher_step)), {i18n.t("first-run-next")} }
                    div { class: "first-run-secondary-links",
                        button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.skip_first_run_location(watcher_step)), {i18n.t("location-skip")} }
                        button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.back_first_run_location()), {i18n.t("first-run-back")} }
                    }
                } else {
                    button { r#type: "button", class: "primary-button", onclick: move |_| actions.view(|state| state.show_screen(state.location_return)), {i18n.t(if matches!(state.read().location_return, Screen::Settings | Screen::SettingsPage(_)) { "settings-back-location" } else { "location-back-deeds" })} }
                    div { class: "first-run-secondary-links",
                        button { r#type: "button", class: "ghost-link", onclick: move |_| { actions.view(|state| state.location_request.cancel()); actions.change(|state| { state.clear_location(); state.show_screen(state.location_return); }); }, {i18n.t("location-remove")} }
                    }
                }
            }
        }
    }
}

#[component]
pub fn SetPicker() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut error = use_signal(|| false);
    let app = state.read();
    let chosen = app.data.setup.chosen_sets.clone();
    let confirmation = place_summary(&i18n, &app.data.settings);
    let Ok(catalog) = editor_data::catalog() else {
        return rsx! { p { class: "editor-error", {i18n.t("sets-data-error")} } };
    };

    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                h1 { {i18n.t("sets-title")} }
                p { {i18n.t("sets-help")} }
                if let Some(confirmation) = confirmation { p { class: "location-confirmation", "{confirmation}" } }
            }
            if error() { p { class: "editor-error", role: "alert", {i18n.t("sets-add-error")} } }
            div { class: "set-grid",
                for set in &catalog.sets {
                    { let key = set.key.clone(); let active = chosen.contains(&key); let contents = catalog.deeds_in(set).iter().map(|deed| i18n.t(&deed.name)).collect::<Vec<_>>().join(&i18n.t("sets-separator")); rsx! {
                        article { class: if active { "set-card selected" } else { "set-card" }, key: "{key}",
                            div { class: "set-copy",
                                h2 { {i18n.t(&set.name)} }
                                p { "{contents}" }
                                if let Some(credit) = &set.credit { p { class: "set-credit", {i18n.t(credit)} } }
                            }
                            button { class: "set-toggle", aria_label: i18n.t_with(if active { "sets-remove-named" } else { "sets-add-named" }, &[("set", FluentValue::from(i18n.t(&set.name)))]), aria_pressed: "{active}", onclick: move |_| {
                                if actions.change_deed(|state| state.toggle_set(&key)).is_err() { error.set(true); }
                            }, {i18n.t(if active { "sets-remove" } else { "sets-add" })} }
                        }
                    } }
                }
            }
            footer { class: "first-run-footer",
                button { class: "primary-button", onclick: move |_| actions.view(|state| state.show_screen(Screen::Deeds)), {i18n.t("sets-back-deeds")} }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::{Language, Texts};
    use fluent_bundle::FluentValue;
    use werdy_store::Digits;

    #[test]
    fn set_deed_count_uses_arabic_plural_and_selected_digits() {
        let texts = Texts::load();
        for (count, expected) in [
            (1, "عمل واحد"),
            (2, "عملان"),
            (3, "٣ أعمال"),
            (11, "١١ عملًا"),
            (100, "١٠٠ عمل"),
        ] {
            let rendered = texts.get_with_digits(
                Language::Arabic,
                Digits::ArabicIndic,
                "first-run-set-count",
                &[("count", FluentValue::from(count))],
            );
            assert_eq!(rendered.replace(['\u{2068}', '\u{2069}'], ""), expected);
        }
    }

    #[test]
    fn fajr_clock_formats_local_minutes() {
        assert_eq!(super::fajr_clock(5 * 60 + 7), "05:07");
    }

    #[test]
    fn set_button_names_include_each_translated_set() {
        let texts = Texts::load();
        for language in [Language::Arabic, Language::English] {
            let prayer = texts.get(language, "set-five-prayers", &[]);
            let adhkar = texts.get(language, "set-morning-evening", &[]);
            let add_prayer = texts.get(
                language,
                "sets-add-named",
                &[("set", FluentValue::from(prayer))],
            );
            let add_adhkar = texts.get(
                language,
                "sets-add-named",
                &[("set", FluentValue::from(adhkar))],
            );
            assert_ne!(add_prayer, add_adhkar);
            assert!(add_prayer.contains(&texts.get(language, "set-five-prayers", &[])));
        }
    }

    #[test]
    fn starter_set_contents_use_spaced_language_separator() {
        let texts = Texts::load();
        for (language, separator) in [(Language::Arabic, "، "), (Language::English, ", ")] {
            assert_eq!(texts.get(language, "sets-separator", &[]), separator);
        }
    }

    #[test]
    fn first_run_language_switch_toggles_between_arabic_and_english() {
        assert_eq!(super::toggled_language_code(Language::Arabic), "en");
        assert_eq!(super::toggled_language_code(Language::English), "ar");
        let texts = Texts::load();
        assert_eq!(
            texts.get(Language::Arabic, "first-run-lang-toggle", &[]),
            "English"
        );
        assert_eq!(
            texts.get(Language::English, "first-run-lang-toggle", &[]),
            "العربية"
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn sets_step_offers_ready_sets_then_academy_levels() {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::WerdyDay;
        use werdy_store::{MemoryStore, Store};

        use crate::account::{AccountStore, runtime::AccountHandle, storage::MemoryVault};
        use crate::state::AppState;
        use crate::ui::context::Actions;

        fn root() -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let account = use_hook(|| {
                Rc::new(AccountStore::open(
                    Rc::new(MemoryStore::default()),
                    Rc::new(MemoryVault::default()),
                    true,
                ))
            });
            use_context_provider(|| AccountHandle(account.clone()));
            let store: Rc<dyn Store> = account;
            let day = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| AppState::start(store.as_ref(), day, Vec::new()));
            let store_signal = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store_signal));
            rsx! { super::SetsStep {} }
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("class=\"first-run-topbar\""));
        assert!(html.contains("class=\"first-run-lang-switch\""));
        assert!(html.contains("English"));
        assert!(html.contains("class=\"first-run-secondary-links\""));
        assert!(html.contains("class=\"ghost-link\""));
        assert!(!html.contains("text-button"));
        let texts = Texts::load();
        assert!(html.contains(&texts.get(Language::Arabic, "first-run-sets-title", &[])));
        assert!(html.contains(&texts.get(Language::Arabic, "set-quran", &[])));
        assert!(html.contains(&texts.get(Language::Arabic, "first-run-watch-only", &[])));
        // The levels come after the ready sets, under their own heading.
        let title = texts.get(Language::Arabic, "first-run-levels-title", &[]);
        let quran = texts.get(Language::Arabic, "set-quran", &[]);
        let level = texts.get(Language::Arabic, "set-level-1", &[]);
        let (title_at, quran_at, level_at) = (
            html.find(&title).unwrap(),
            html.find(&quran).unwrap(),
            html.find(&level).unwrap(),
        );
        assert!(quran_at < title_at && title_at < level_at);
        assert!(html.contains(&texts.get(Language::Arabic, "set-levels-2-3", &[])));
        assert!(html.contains(&texts.get(Language::Arabic, "set-level-advanced", &[])));
    }
}

/// The last step of setup (#504): fill past days from another app, or skip.
/// It is the same import as in Settings.
#[component]
pub fn FirstRunImportStep() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let mut imported = use_signal(|| false);
    rsx! {
        section { class: "first-run-screen",
            header { class: "first-run-header",
                span { class: "rail-brand", {i18n.t("app-name")} }
                h1 { {i18n.t("first-run-import-title")} }
                p { {i18n.t("first-run-import-help")} }
            }
            super::import::ImportSettings { on_done: move |_| imported.set(true) }
            footer { class: "first-run-footer",
                if imported() {
                    button { r#type: "button", class: "primary-button", onclick: move |_| actions.change(|state| state.leave_first_run_import()), {i18n.t("first-run-summary-open")} }
                } else {
                    div { class: "first-run-secondary-links",
                        button { r#type: "button", class: "ghost-link", onclick: move |_| actions.change(|state| state.leave_first_run_import()), {i18n.t("first-run-import-skip")} }
                    }
                }
            }
        }
    }
}
