//! The plan: where the person memorises from, and the pages of each day. It
//! sets the targets of two deeds.

use dioxus::prelude::*;
use werdy_core::{Amount, Direction};
use werdy_data::quran::Choice;

use super::super::context::{I18n, use_actions, use_i18n};
use super::super::summary::StatusBanner;
use super::dialog::Dialog;
use super::pages_text;
use crate::state::{AppState, Job, PlanView, parse_typed_count};
use crate::{platform, quran};

const DIALOG: &str = "quran-plan";
/// The value of an option that stands for no amount or a typed one.
const NONE: &str = "none";
const TYPED: &str = "typed";

/// The amounts offered, with the saved one added when it is not among them.
fn offered(choices: &[Choice], saved: Option<Amount>) -> Vec<Choice> {
    let mut choices = choices.to_vec();
    if let Some(saved) = saved.map(Choice::Pages)
        && !choices.contains(&saved)
    {
        choices.push(saved);
    }
    choices
}

fn option_value(choice: Choice) -> String {
    match choice {
        Choice::None => NONE.into(),
        Choice::Typed => TYPED.into(),
        Choice::Pages(amount) => amount.to_string(),
    }
}

fn option_text(i18n: &I18n, choice: Choice) -> String {
    match choice {
        Choice::None => i18n.t("quran-plan-new-none"),
        Choice::Typed => i18n.t("quran-plan-typed"),
        Choice::Pages(amount) => pages_text(i18n, amount),
    }
}

/// The amount a select and its typed field stand for. The outer `None` is
/// something that is not an amount.
fn chosen(value: &str, typed: &str, places: u8) -> Option<Option<Amount>> {
    let text = match value {
        NONE => return Some(None),
        TYPED => typed,
        value => value,
    };
    let amount = parse_typed_count(text.trim(), places)?;
    (amount > Amount::ZERO).then_some(Some(amount))
}

#[component]
pub fn PlanDialog(
    first: bool,
    /// The end the question was just answered with.
    #[props(default)]
    answered: Option<Direction>,
    on_close: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let saved = use_hook(|| state.peek().quran_plan_view());
    let mut direction = use_signal(|| {
        let mut choices = quran::data()
            .into_iter()
            .flat_map(|data| &data.page.directions);
        let answered = choices.find(|choice| Some(choice.order) == answered);
        answered.map_or_else(|| saved.direction.clone(), |choice| choice.key.clone())
    });
    let mut new = use_signal(|| {
        saved
            .new
            .map_or_else(|| NONE.to_owned(), |amount| amount.to_string())
    });
    let mut revise = use_signal(|| saved.revise.to_string());
    let mut typed = use_signal(String::new);
    let mut failed = use_signal(|| None::<&'static str>);
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let locked = |job| {
        let app = state.read();
        app.quran_deed(job)
            .is_some_and(|id| app.data.cohort_locked_deeds.contains(&id))
    };
    let (new_locked, revise_locked) = (locked(Job::Memorise), locked(Job::Revise));
    let close = move || {
        platform::close_modal(DIALOG);
        on_close.call(());
    };
    let opened = saved.clone();
    let save = move |_| {
        let places = state.peek().places(&data.page.page_unit);
        let new = chosen(&new.peek(), "", places);
        let revise = chosen(&revise.peek(), &typed.peek(), places);
        let (Some(new), Some(Some(revise))) = (new, revise) else {
            failed.set(Some("quran-plan-invalid"));
            return;
        };
        let plan = PlanView {
            direction: direction.peek().clone(),
            new,
            revise,
        };
        let mut done = false;
        actions.change_with_store(|app, store| {
            done = app.save_quran_plan(store, &opened, &plan);
        });
        if done {
            close();
        } else {
            failed.set(Some("quran-plan-failed"));
        }
    };

    rsx! {
        Dialog { id: DIALOG, title: i18n.t("quran-plan-title"), on_close,
            p { class: "quran-why", {i18n.t("quran-plan-why")} }
            fieldset { class: "quran-field quran-choices",
                legend { {i18n.t("quran-plan-direction")} }
                for choice in &data.page.directions {
                    label { key: "{choice.key}",
                        input {
                            r#type: "radio",
                            name: "quran-direction",
                            checked: direction() == choice.key,
                            onchange: {
                                let key = choice.key.clone();
                                move |_| direction.set(key.clone())
                            },
                        }
                        {i18n.t(&format!("quran-direction-{}", choice.key))}
                    }
                }
            }
            label { class: "quran-field",
                {i18n.t("quran-plan-new")}
                select {
                    disabled: new_locked,
                    onchange: move |event| new.set(event.value()),
                    for choice in offered(&data.page.new_amounts, saved.new) {
                        option {
                            key: "{option_value(choice)}",
                            value: option_value(choice),
                            selected: new() == option_value(choice),
                            {option_text(&i18n, choice)}
                        }
                    }
                }
                if new_locked {
                    small { {i18n.t("quran-plan-locked")} }
                }
            }
            label { class: "quran-field",
                {i18n.t("quran-plan-revise")}
                select {
                    disabled: revise_locked,
                    onchange: move |event| revise.set(event.value()),
                    for choice in offered(&data.page.revise_amounts, Some(saved.revise)) {
                        option {
                            key: "{option_value(choice)}",
                            value: option_value(choice),
                            selected: revise() == option_value(choice),
                            {option_text(&i18n, choice)}
                        }
                    }
                }
                if revise_locked {
                    small { {i18n.t("quran-plan-locked")} }
                }
            }
            if revise() == TYPED {
                label { class: "quran-field",
                    {i18n.t("quran-plan-typed-label")}
                    input {
                        class: "quran-search",
                        inputmode: "decimal",
                        autocomplete: "off",
                        value: "{typed}",
                        oninput: move |event| typed.set(event.value()),
                    }
                }
            }
            div { class: "quran-question-foot",
                StatusBanner {}
                if let Some(key) = failed() {
                    p { class: "status-banner", role: "alert", {i18n.t(key)} }
                }
                div { class: "quran-question-actions",
                    button {
                        r#type: "button",
                        class: "primary-button",
                        onclick: save,
                        {i18n.t("quran-before-save")}
                    }
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        onclick: move |_| close(),
                        {i18n.t(if first { "quran-before-skip" } else { "quran-before-cancel" })}
                    }
                }
            }
        }
    }
}
