//! The ways in from Today: the card, with one line for each list and under it
//! a smaller line for the hundreds when the list has them, and the name of an
//! adhkar deed on its row.

use dioxus::prelude::*;
use werdy_core::DeedId;

use super::{AdhkarHandle, AdhkarUi, of, part_count, part_name};
use crate::adhkar::{self, Part};
use crate::state::{AppState, Screen};
use crate::ui::context::{Actions, use_actions, use_i18n};
use crate::ui::icons::ChevronForward;
use crate::ui::sharing::read_only;

/// Opens the screen on one list, from the control with id `opener`.
fn open(mut ui: Signal<AdhkarUi>, actions: Actions, list: &str, opener: &str, at_hundreds: bool) {
    ui.set(AdhkarUi::open_list(list, opener.to_owned(), at_hundreds));
    actions.view(|app| app.show_screen(Screen::Adhkar));
}

/// Back from the screen, the focus returns to the control that opened it.
fn focus_back(mut ui: Signal<AdhkarUi>, id: String) -> impl FnMut(MountedEvent) {
    move |event: MountedEvent| {
        if ui.peek().opener.as_deref() == Some(id.as_str()) {
            ui.write().opener = None;
            spawn(async move {
                let _ = event.set_focus(true).await;
            });
        }
    }
}

/// The list the name of this deed's row opens: a starter deed for the adhkar,
/// on the owner's own sheet, today.
pub fn list_opened_from(app: &AppState, deed: DeedId) -> Option<&'static str> {
    if !app.is_today() || read_only() {
        return None;
    }
    let key = app.data.setup.starter_keys.get(&deed)?;
    adhkar::data()?
        .lists
        .iter()
        .find(|list| list.deeds.contains(key))
        .map(|list| list.key.as_str())
}

fn link_id(deed: DeedId) -> String {
    format!("adhkar-open-{}", deed.0)
}

/// A folded section hides the name that opened a list, so opening the section
/// later must not move the focus to it.
pub fn forget_hidden_opener(mut ui: Signal<AdhkarUi>, mut hidden: impl Iterator<Item = DeedId>) {
    let opener = ui.peek().opener.clone();
    if opener.is_some_and(|opener| hidden.any(|deed| opener == link_id(deed))) {
        ui.write().opener = None;
    }
}

/// The name of an adhkar deed on its row, as the way into its list.
#[component]
pub fn DeedLink(deed_id: DeedId, name: String, list: &'static str) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let ui = use_context::<Signal<AdhkarUi>>();
    let id = link_id(deed_id);
    let opener = id.clone();

    rsx! {
        button {
            r#type: "button",
            class: "adhkar-open",
            id: "{id}",
            onmounted: focus_back(ui, id.clone()),
            onclick: move |_| open(ui, actions, list, &opener, false),
            span { class: "deed-name", id: "deed-name-{deed_id.0}", "{name}" }
            ChevronForward {}
            span { class: "sr-only", {i18n.t("adhkar-open")} }
        }
    }
}

/// Shown on today only, and never on followed records: the counts are on
/// this phone.
#[component]
pub fn AdhkarCard() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let ui = use_context::<Signal<AdhkarUi>>();
    let phone = use_context::<AdhkarHandle>();
    let (is_today, today) = {
        let state = state.read();
        (state.is_today(), state.today)
    };
    if !is_today || read_only() {
        return rsx! {};
    }
    let Some(data) = adhkar::data() else {
        return rsx! {};
    };
    let record = phone.0.load(today);

    rsx! {
        section { class: "adhkar-card", aria_label: i18n.t("adhkar-title"),
            for list in &data.lists {
                {
                    let progress = record.lists.get(&list.key).cloned().unwrap_or_default();
                    let (read, total) = progress.read_and_total(&adhkar::in_order(&data.hundreds, list));
                    let (extra_read, extra_total) = part_count(data, list, &progress, Part::Hundreds);
                    let percent = read * 100 / total.max(1);
                    let word = if read == total {
                        "adhkar-finished-list"
                    } else if progress.can_undo() {
                        "adhkar-continue"
                    } else {
                        "adhkar-start"
                    };
                    let line = format!("adhkar-card-{}", list.key);
                    let extra = format!("adhkar-card-{}-hundreds", list.key);
                    let (line_key, extra_key) = (list.key.clone(), list.key.clone());
                    let (line_opener, extra_opener) = (line.clone(), extra.clone());
                    rsx! {
                        div { class: "adhkar-card-list",
                            button {
                                r#type: "button",
                                class: "adhkar-card-line",
                                id: "{line}",
                                onmounted: focus_back(ui, line.clone()),
                                onclick: move |_| open(ui, actions, &line_key, &line_opener, false),
                                span { class: "adhkar-card-name", {i18n.t(&list.name_key())} }
                                small { {of(&i18n, read, total)} }
                                span { class: "adhkar-card-bar", aria_hidden: "true",
                                    span { style: "width:{percent}%" }
                                }
                                span { class: "adhkar-card-word",
                                    {i18n.t(word)}
                                    ChevronForward {}
                                }
                            }
                            if list.hundreds {
                            button {
                                r#type: "button",
                                class: "adhkar-card-extra",
                                id: "{extra}",
                                onmounted: focus_back(ui, extra.clone()),
                                onclick: move |_| open(ui, actions, &extra_key, &extra_opener, true),
                                span { {part_name(&i18n, list, Part::Hundreds)} }
                                small { {of(&i18n, extra_read, extra_total)} }
                                ChevronForward {}
                            }
                            }
                        }
                    }
                }
            }
        }
    }
}
