//! The panel of a finished list: what today's sheet holds for it, and one
//! button that marks what is open.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use super::{PANEL_ID, ReaderProp};
use crate::state::{Offered, Screen, Tap, is_on};
use crate::ui::context::{I18n, use_actions, use_i18n};
use crate::ui::icons::CheckIcon;
use crate::ui::reports::model::deed_name;

/// The word for the mark of a row.
fn mark_word(i18n: &I18n, row: &Offered) -> String {
    i18n.t(match row.mark {
        None => "adhkar-unmarked",
        Some(_) if row.is_done() => "mark-done",
        mark if is_on(mark, Tap::Missed) => "mark-missed",
        Some(_) => "mark-partial",
    })
}

#[component]
pub(super) fn FinishedPanel(reader: ReaderProp) -> Element {
    let ReaderProp(reader) = reader;
    let i18n = use_i18n();
    let actions = use_actions();
    let state = reader.state.read();
    let offer = state.adhkar_offer(reader.list);
    let open = offer.iter().filter(|row| !row.is_done()).count();
    let name = |row: &Offered| deed_name(&state, &i18n, row.deed);
    let named =
        |key: &str, row: &Offered| i18n.t_with(key, &[("deed", FluentValue::from(name(row)))]);
    let marked_here = reader.marked_here.read();
    // Both starter copies of a deed share a name, so one sentence covers them.
    let mut sentences: Vec<String> = offer
        .iter()
        .map(|row| {
            let said = if marked_here.contains(&row.deed) {
                "adhkar-marked"
            } else {
                "adhkar-already"
            };
            named(said, row)
        })
        .collect();
    sentences.dedup();

    rsx! {
        div { class: "adhkar-finished", id: PANEL_ID, tabindex: "-1",
            span { class: "adhkar-seal", aria_hidden: "true", CheckIcon {} }
            h2 {
                {
                    let list = i18n.t(&reader.list.name_key());
                    i18n.t_with("adhkar-finished", &[("name", FluentValue::from(list))])
                }
            }
            if open == 0 {
                for sentence in sentences {
                    p { key: "{sentence}", "{sentence}" }
                }
            } else if let [row] = offer.as_slice() {
                if row.mark.is_some() {
                    p {
                        {
                            i18n.t_with(
                                "adhkar-current",
                                &[
                                    ("deed", FluentValue::from(name(row))),
                                    ("mark", FluentValue::from(mark_word(&i18n, row))),
                                ],
                            )
                        }
                    }
                }
                button {
                    r#type: "button",
                    class: "primary-button",
                    onclick: move |_| reader.mark_deeds(actions),
                    if row.mark.is_some() {
                        {i18n.t("adhkar-change")}
                    } else {
                        {named("adhkar-mark", row)}
                    }
                }
            } else {
                button {
                    r#type: "button",
                    class: "primary-button",
                    onclick: move |_| reader.mark_deeds(actions),
                    {i18n.t_with("adhkar-mark-many", &[("count", FluentValue::from(open))])}
                }
                ul { class: "adhkar-offered",
                    for row in &offer {
                        li { key: "{row.deed.0}",
                            span { {name(row)} }
                            span { {mark_word(&i18n, row)} }
                        }
                    }
                }
            }
            button {
                r#type: "button",
                class: "secondary-button",
                onclick: move |_| actions.view(|app| app.show_screen(Screen::Sheet)),
                {i18n.t("adhkar-back")}
            }
        }
    }
}
