//! One grid of juz or pages. It is a single tab stop, and the arrow keys move
//! inside it.

use dioxus::prelude::*;

use super::super::context::use_i18n;
use crate::quran::{grid_step, step_for};
use crate::{platform, ui::js_string};

/// One cell, ready to draw.
#[derive(Clone, PartialEq)]
pub struct GridCell {
    pub number: u32,
    /// What a screen reader says.
    pub label: String,
    /// "all", "part" or "none".
    pub state: &'static str,
    /// How long ago it was seen, as a band. None for a cell with nothing
    /// memorised.
    pub band: Option<usize>,
    pub pips: usize,
    /// How much of it is memorised, out of a hundred.
    pub fill: u64,
}

/// The cells are buttons when `on_pick` is given. With `open`, they are
/// toggles and that one is pressed.
#[component]
pub fn Grid(
    id: &'static str,
    label: String,
    class: &'static str,
    cells: Vec<GridCell>,
    #[props(default)] open: Option<u32>,
    #[props(!optional, default)] on_pick: Option<EventHandler<u32>>,
    /// The element that says what a tap does, for cells that are buttons.
    #[props(default)]
    described_by: Option<&'static str>,
) -> Element {
    let i18n = use_i18n();
    let opened = cells.iter().position(|cell| Some(cell.number) == open);
    let mut current = use_signal(|| opened.unwrap_or(0));
    let right_to_left = i18n.language.dir() == "rtl";
    let numbers: Vec<u32> = cells.iter().map(|cell| cell.number).collect();
    let stop = current().min(cells.len().saturating_sub(1));

    let onkeydown = move |event: KeyboardEvent| {
        let Some(step) = step_for(&event.key(), right_to_left) else {
            return;
        };
        event.prevent_default();
        let numbers = numbers.clone();
        spawn(async move {
            // The page lays the grid out, so only it knows the row length.
            let script = format!(
                "return getComputedStyle(document.getElementById({}))\
                 .gridTemplateColumns.split(' ').length;",
                js_string(id)
            );
            let columns = document::eval(&script).join::<usize>().await.unwrap_or(1);
            let next = grid_step(*current.peek(), numbers.len(), columns, step);
            if let Some(number) = numbers.get(next) {
                current.set(next);
                platform::focus_element(&format!("{id}-{number}"));
            }
        });
    };

    rsx! {
        div { id, class, role: "group", aria_label: "{label}", onkeydown,
            for (index , cell) in cells.into_iter().enumerate() {
                {
                    let number = cell.number;
                    let tabindex = if index == stop { "0" } else { "-1" };
                    let band = cell.band.map(|band| band.to_string());
                    let style = format!("--quran-fill:{}%", cell.fill.clamp(20, 80));
                    let inside = rsx! {
                        span { class: "quran-cell-number", {i18n.num(number)} }
                        span { class: "quran-pips", aria_hidden: "true",
                            for pip in 0..cell.pips {
                                i { key: "{pip}" }
                            }
                        }
                    };
                    match on_pick {
                        Some(on_pick) => rsx! {
                            button {
                                key: "{number}",
                                r#type: "button",
                                class: "quran-cell",
                                id: "{id}-{number}",
                                "data-held": cell.state,
                                "data-band": band,
                                style,
                                tabindex,
                                aria_label: "{cell.label}",
                                aria_describedby: described_by,
                                aria_pressed: open.map(|open| if open == number { "true" } else { "false" }),
                                onfocus: move |_| current.set(index),
                                onclick: move |_| {
                                    current.set(index);
                                    on_pick.call(number);
                                },
                                {inside}
                            }
                        },
                        None => rsx! {
                            span {
                                key: "{number}",
                                class: "quran-cell",
                                id: "{id}-{number}",
                                "data-held": cell.state,
                                "data-band": band,
                                style,
                                tabindex,
                                role: "img",
                                aria_label: "{cell.label}",
                                onfocus: move |_| current.set(index),
                                {inside}
                            }
                        },
                    }
                }
            }
        }
    }
}
