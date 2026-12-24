//! The question "what had you already memorised". Its answer is the one
//! "memorised before" log: no day, and no deed changes.

use std::ops::Range;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Direction, HalfAyahs, MemorisedPick};
use werdy_data::quran::{BeforeWay, Quran};

use super::super::context::{use_actions, use_i18n};
use super::super::icons::{CheckIcon, HalfIcon};
use super::super::summary::StatusBanner;
use super::{default_direction, surah_name};
use crate::i18n::amount_value;
use crate::state::{Answered, AppState};
use crate::{platform, quran};

const DIALOG: &str = "quran-question";

/// The choices for a saved answer.
fn saved_pick(saved: Option<&HalfAyahs>) -> MemorisedPick {
    quran::data().map_or_else(MemorisedPick::default, |data| {
        let saved = saved.cloned().unwrap_or_default();
        MemorisedPick::from_saved(&data.mushaf, saved, default_direction(data))
    })
}

/// The ways to answer in the order of the data: a run from an end of the
/// mushaf, or `None` for a pick of one's own.
fn ways(data: &Quran) -> Vec<Option<Direction>> {
    let mut ways = Vec::new();
    for way in &data.page.before_ways {
        match way {
            BeforeWay::Ends => {
                ways.extend(data.page.directions.iter().map(|choice| Some(choice.order)));
            }
            BeforeWay::Juz | BeforeWay::Surahs if !ways.contains(&None) => ways.push(None),
            BeforeWay::Juz | BeforeWay::Surahs => {}
        }
    }
    ways
}

/// The key of a way in the locale files.
fn way_key(data: &Quran, way: Option<Direction>) -> &str {
    let mut choices = data.page.directions.iter();
    choices
        .find(|choice| Some(choice.order) == way)
        .map_or("choose", |choice| choice.key.as_str())
}

/// `first` is the question as the page asks it by itself, which can be
/// skipped. Opened again, it can be cancelled. Closing it says which end a
/// saved answer runs from, when it is one run.
#[component]
pub fn BeforeQuestion(first: bool, on_close: EventHandler<Option<Direction>>) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    // The answer the question shows. Saving never writes over a newer one.
    let mut opened_with = use_signal(|| state.peek().memorised_before().cloned());
    let mut pick = use_signal(|| saved_pick(opened_with.peek().as_ref()));
    let mut changed = use_signal(|| false);
    use_effect(|| platform::show_modal(DIALOG));
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let held = pick.read().held(&data.mushaf);
    let way = pick.read().way();
    let close = move |answered| {
        platform::close_modal(DIALOG);
        on_close.call(answered);
    };
    let save = {
        let held = held.clone();
        move |_| {
            let held = held.clone();
            let end = way.filter(|_| !held.is_empty());
            // Stays so when today's date cannot be read and nothing runs.
            let mut answered = Answered::default();
            actions.change_with_store(|app, store| {
                answered = app.save_memorised_before(store, opened_with.peek().as_ref(), held);
            });
            match answered {
                Answered::Saved => close(end),
                Answered::Changed => {
                    let newer = state.peek().memorised_before().cloned();
                    pick.set(saved_pick(newer.as_ref()));
                    opened_with.set(newer);
                    changed.set(true);
                }
                // The status line says why, and the choices stay.
                Answered::NotSaved => {}
            }
        }
    };

    rsx! {
        dialog {
            id: DIALOG,
            class: "quran-question",
            aria_labelledby: "quran-question-title",
            "data-reminder-draft": "true",
            // Closing saves nothing, so the page asks again next time.
            oncancel: move |event| {
                event.prevent_default();
                close(None);
            },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    close(None);
                }
            },
            h2 { id: "quran-question-title", {i18n.t("quran-before-title")} }
            p { class: "quran-why", {i18n.t("quran-before-why")} }
            div {
                class: "quran-choices",
                role: "radiogroup",
                aria_labelledby: "quran-question-title",
                for one in ways(data) {
                    label { key: "{way_key(data, one)}",
                        input {
                            r#type: "radio",
                            name: "quran-before-way",
                            checked: way == one,
                            onchange: move |_| pick.write().set_way(one),
                        }
                        {i18n.t(&format!("quran-before-way-{}", way_key(data, one)))}
                    }
                }
            }
            // Only the chosen way shows its fields, and only they are saved.
            if let Some(direction) = way {
                RunField {
                    key: "{way_key(data, way)}",
                    direction,
                    label: i18n.t("quran-before-reached"),
                    pick,
                }
            } else {
                for shown in &data.page.before_ways {
                    match shown {
                        BeforeWay::Ends => rsx! {},
                        BeforeWay::Juz => rsx! { JuzPicks { pick } },
                        BeforeWay::Surahs => rsx! { SurahPicks { pick } },
                    }
                }
            }
            div { class: "quran-question-foot",
                StatusBanner {}
                if changed() {
                    p { class: "status-banner", role: "alert", {i18n.t("quran-before-changed")} }
                }
                p { role: "status",
                    {i18n.t_with("quran-before-total", &[("pages", amount_value(data.mushaf.log_amount(&held)))])}
                }
                div { class: "quran-question-actions",
                    button {
                        r#type: "button",
                        class: "primary-button",
                        // Nothing chosen is what Skip says.
                        disabled: first && held.is_empty(),
                        onclick: save,
                        {i18n.t("quran-before-save")}
                    }
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        onclick: move |_| {
                            if first {
                                actions.change_with_store(|app, store| app.skip_memorised_before(store));
                            }
                            close(None);
                        },
                        {i18n.t(if first { "quran-before-skip" } else { "quran-before-cancel" })}
                    }
                }
            }
        }
    }
}

/// Every juz, to choose one at a time.
#[component]
fn JuzPicks(pick: Signal<MemorisedPick>) -> Element {
    let i18n = use_i18n();
    let Some(data) = quran::data() else {
        return rsx! {};
    };

    rsx! {
        fieldset { class: "quran-field",
            legend { {i18n.t("quran-before-juz")} }
            div { class: "quran-juz-picks",
                for number in 1..=data.mushaf.juz_count() {
                    if let Some(span) = data.mushaf.juz(number) {
                        Toggle {
                            key: "{number}",
                            class: "quran-pick",
                            text: i18n.num(number),
                            label: i18n.t_with("quran-juz-grid-pick", &[("number", FluentValue::from(number))]),
                            span,
                            pick,
                        }
                    }
                }
            }
        }
    }
}

/// Every surah whose name holds what was typed.
#[component]
fn SurahPicks(pick: Signal<MemorisedPick>) -> Element {
    let i18n = use_i18n();
    let mut query = use_signal(String::new);
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let found: Vec<(u32, Range<u32>)> = (1..)
        .zip(&data.surahs)
        .filter(|(_, surah)| quran::names_surah(surah, &query.read()))
        .filter_map(|(number, _)| Some((number, data.mushaf.surah(number)?)))
        .collect();
    let none_found = found.is_empty();

    rsx! {
        fieldset { class: "quran-field",
            legend { {i18n.t("quran-before-surahs")} }
            input {
                r#type: "search",
                class: "quran-search",
                aria_label: i18n.t("quran-before-search"),
                placeholder: i18n.t("quran-before-search"),
                autocomplete: "off",
                value: "{query}",
                oninput: move |event| query.set(event.value()),
            }
            div { class: "quran-surahs",
                for (number , span) in found {
                    Toggle {
                        key: "{number}",
                        class: "quran-surah",
                        text: surah_name(&i18n, data, number),
                        span,
                        pick,
                    }
                }
            }
            if none_found {
                p { role: "status", {i18n.t("quran-before-no-match")} }
            }
        }
    }
}

/// The surah a run from one end of the mushaf reaches to.
#[component]
fn RunField(direction: Direction, label: String, mut pick: Signal<MemorisedPick>) -> Element {
    let i18n = use_i18n();
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let chosen = pick.read().run(direction);
    let mut surahs: Vec<u32> = (1..=data.mushaf.surah_count()).collect();
    // The list starts where the run starts.
    if direction == Direction::FromEnd {
        surahs.reverse();
    }

    rsx! {
        label { class: "quran-field",
            span { "{label}" }
            select {
                onchange: move |event| pick.write().set_run(direction, event.value().parse().ok()),
                option { value: "", selected: chosen.is_none(), {i18n.t("quran-run-none")} }
                for number in surahs {
                    option {
                        key: "{number}",
                        value: "{number}",
                        selected: chosen == Some(number),
                        {surah_name(&i18n, data, number)}
                    }
                }
            }
        }
    }
}

/// A juz or a surah, chosen or not. It shows as mixed when only part of it is.
#[component]
fn Toggle(
    class: &'static str,
    text: String,
    #[props(default)] label: Option<String>,
    span: Range<u32>,
    mut pick: Signal<MemorisedPick>,
) -> Element {
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let held: HalfAyahs = pick.read().held(&data.mushaf);
    let pressed = if held.covers(&span) {
        "true"
    } else if held.within(&span).is_empty() {
        "false"
    } else {
        "mixed"
    };

    rsx! {
        button {
            r#type: "button",
            class,
            aria_pressed: pressed,
            aria_label: label,
            onclick: move |_| pick.write().toggle(&span),
            span { "{text}" }
            span { class: "quran-pick-mark",
                if pressed == "true" {
                    CheckIcon {}
                } else if pressed == "mixed" {
                    HalfIcon {}
                }
            }
        }
    }
}
