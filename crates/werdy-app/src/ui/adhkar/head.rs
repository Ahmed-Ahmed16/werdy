//! The top of the screen: close, the list and its progress, tashkil, the two
//! text sizes, and a row of tabs, one for each group and one for the hundreds.

use dioxus::prelude::*;

use super::{ReaderProp, of, part_count, part_name};
use crate::adhkar::{self, LAST_TEXT_STEP};
use crate::ui::context::{use_actions, use_i18n};
use crate::ui::icons::{LineIcon, line};

/// Scrolls the row of tabs, and only that row, to show the pressed tab.
const PRESSED_INTO_VIEW: &str = "const row = document.querySelector('.adhkar-parts');\
     const tab = row?.querySelector('[aria-pressed=\"true\"]');\
     if (row && tab) {\
       const a = row.getBoundingClientRect(), b = tab.getBoundingClientRect();\
       if (b.left < a.left) row.scrollLeft -= a.left - b.left + 16;\
       else if (b.right > a.right) row.scrollLeft += b.right - a.right + 16;\
     }";

#[component]
pub(super) fn Head(reader: ReaderProp) -> Element {
    let ReaderProp(reader) = reader;
    let i18n = use_i18n();
    let actions = use_actions();
    let data = reader.data;
    let progress = reader.progress();
    let order = reader.order();
    let (read, total) = progress.read_and_total(&order);
    let (tashkil, step) = {
        let reading = reader.reading.read();
        (reading.tashkil(data), reading.text_step(data))
    };
    let here = reader.here();
    let parts = adhkar::parts(&data.hundreds, reader.list);
    // The pressed tab stays in view when the part on screen changes.
    let mut mounted = use_signal(|| false);
    use_effect(move || {
        let _ = reader.here();
        if mounted() {
            document::eval(PRESSED_INTO_VIEW);
        }
    });
    let tashkil_key = if tashkil {
        "adhkar-tashkil-on"
    } else {
        "adhkar-tashkil"
    };

    rsx! {
        header { class: "adhkar-head",
            button {
                r#type: "button",
                class: "adhkar-tool",
                aria_label: i18n.t("adhkar-close"),
                title: i18n.t("adhkar-close"),
                onclick: move |_| reader.close(actions),
                LineIcon { path: line::CLOSE }
            }
            div { class: "adhkar-heading",
                h1 { {i18n.t(&reader.list.name_key())} }
                p { {of(&i18n, read, total)} }
            }
            button {
                r#type: "button",
                class: "adhkar-tool adhkar-tashkil",
                aria_pressed: if tashkil { "true" } else { "false" },
                aria_label: i18n.t("adhkar-tashkil-label"),
                title: i18n.t("adhkar-tashkil-label"),
                onclick: move |_| reader.set_tashkil(!tashkil),
                {i18n.t(tashkil_key)}
            }
            button {
                r#type: "button",
                class: "adhkar-tool",
                dir: "ltr",
                aria_label: i18n.t("adhkar-smaller"),
                title: i18n.t("adhkar-smaller"),
                disabled: step == 0,
                onclick: move |_| reader.set_text_step(step.saturating_sub(1)),
                "A−"
            }
            button {
                r#type: "button",
                class: "adhkar-tool",
                dir: "ltr",
                aria_label: i18n.t("adhkar-bigger"),
                title: i18n.t("adhkar-bigger"),
                disabled: step == LAST_TEXT_STEP,
                onclick: move |_| reader.set_text_step(step + 1),
                "A+"
            }
        }
        // One row that scrolls sideways when the tabs do not fit.
        div {
            class: "adhkar-parts",
            role: "group",
            aria_label: i18n.t("adhkar-parts"),
            onmounted: move |_| mounted.set(true),
            for part in parts {
                {
                    let (read, total) = part_count(data, reader.list, &progress, part);
                    rsx! {
                        button {
                            r#type: "button",
                            class: "adhkar-part",
                            aria_pressed: if part == here { "true" } else { "false" },
                            onclick: move |_| reader.show_part(part),
                            span { {part_name(&i18n, data, reader.list, part)} }
                            " "
                            small { {of(&i18n, read, total)} }
                        }
                    }
                }
            }
        }
    }
}
