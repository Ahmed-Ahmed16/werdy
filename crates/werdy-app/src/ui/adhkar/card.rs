//! The card on Today: one line for each list, and under it a smaller line
//! for the hundreds.

use dioxus::prelude::*;

use super::{AdhkarHandle, AdhkarUi, of, part_count, part_name};
use crate::adhkar::{self, Part};
use crate::state::{AppState, Screen};
use crate::ui::context::{use_actions, use_i18n};
use crate::ui::icons::ChevronForward;
use crate::ui::sharing::read_only;

/// Shown on today only, and never on followed records: the counts are on
/// this phone.
#[component]
pub fn AdhkarCard() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut ui = use_context::<Signal<AdhkarUi>>();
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
    let mut open = move |list: &str, opener: String, at_hundreds: bool| {
        ui.set(AdhkarUi::open_list(list, opener, at_hundreds));
        actions.view(|app| app.show_screen(Screen::Adhkar));
    };
    // Back from the screen, the focus returns to the line that opened it.
    let restore_focus = move |id: String| {
        move |event: MountedEvent| {
            if ui.peek().opener.as_deref() == Some(id.as_str()) {
                ui.write().opener = None;
                spawn(async move {
                    let _ = event.set_focus(true).await;
                });
            }
        }
    };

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
                                onmounted: restore_focus(line.clone()),
                                onclick: move |_| open(&line_key, line_opener.clone(), false),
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
                            button {
                                r#type: "button",
                                class: "adhkar-card-extra",
                                id: "{extra}",
                                onmounted: restore_focus(extra.clone()),
                                onclick: move |_| open(&extra_key, extra_opener.clone(), true),
                                span { {part_name(&i18n, data, Part::Hundreds)} }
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
