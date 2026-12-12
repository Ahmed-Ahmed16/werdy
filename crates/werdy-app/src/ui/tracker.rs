//! The printable tracker (issue 172).
//!
//! Reports shows a "Printable tracker" button for a period of up to a month.
//! It opens a grid of every deed on the sheet in that period, custom deeds
//! included, by day, with each mark filled in. The Print button hands the page
//! to the phone or browser, whose print dialog also saves a PDF. Arabic text
//! and right to left layout come from the browser, so the app builds no PDF
//! itself. The print styles hide everything but the grid.

use dioxus::prelude::*;
use werdy_core::{TrackerCell, WerdyDay, tracker_days, tracker_grid};

use super::context::use_i18n;
use super::reports::model::{deed_name, range_text};
use super::summary::short_weekday_key;
use crate::state::AppState;

/// Whether this build can open a print dialog: the browser can, and the
/// tests render as the browser does.
const PRINT_AVAILABLE: bool = cfg!(any(test, target_arch = "wasm32"));

/// The tracker for the days the report shows, `first` to `last`.
#[component]
pub fn PrintTracker(
    first: WerdyDay,
    last: WerdyDay,
    /// Opens the grid at once. Reports starts it closed.
    #[props(default)]
    start_open: bool,
) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut open = use_signal(|| start_open);
    // A year or six months is too wide for a page: the button is not offered.
    // Android's webview has no print dialog, so the Android app does not
    // offer it either (a follow up issue asks for its print service).
    let Ok(days) = tracker_days(first, last) else {
        return rsx! {};
    };
    if !PRINT_AVAILABLE {
        return rsx! {};
    }
    if !open() {
        return rsx! {
            section { class: "report-surface print-tracker-entry",
                button { class: "secondary-button", r#type: "button",
                    onclick: move |_| open.set(true),
                    {i18n.t("tracker-open")}
                }
                p { class: "settings-help", {i18n.t("tracker-help")} }
            }
        };
    }
    let app = state.read();
    let grid = tracker_grid(
        &app.data.records(),
        &days,
        &crate::starter::slot_order(),
        app.today,
    );
    let range = range_text(&i18n, first, last);
    let rows: Vec<(String, Vec<TrackerCell>)> = grid
        .rows
        .into_iter()
        .map(|row| (deed_name(&app, &i18n, row.deed_id), row.cells))
        .collect();
    let heads: Vec<(String, String)> = days
        .iter()
        .map(|day| {
            (
                i18n.num(day.date_parts().2),
                i18n.t(short_weekday_key(day.weekday())),
            )
        })
        .collect();

    rsx! {
        section { class: "report-surface print-tracker", aria_labelledby: "tracker-title",
            div { class: "print-tracker-tools",
                button { class: "primary-button", r#type: "button",
                    onclick: move |_| {
                        let _ = document::eval("window.print()");
                    },
                    {i18n.t("tracker-print")}
                }
                button { class: "secondary-button", r#type: "button",
                    onclick: move |_| open.set(false),
                    {i18n.t("tracker-close")}
                }
            }
            h2 { class: "report-block-title", id: "tracker-title", {i18n.t("tracker-title")} }
            p { class: "print-tracker-range", "{range}" }
            if rows.is_empty() {
                p { {i18n.t("tracker-empty")} }
            } else {
                div { class: "print-tracker-scroll",
                    table { class: "print-tracker-grid",
                        thead {
                            tr {
                                th { scope: "col", class: "print-tracker-deed", {i18n.t("tracker-deed")} }
                                for (number, weekday) in heads {
                                    th { scope: "col",
                                        span { class: "print-tracker-weekday", "{weekday}" }
                                        span { "{number}" }
                                    }
                                }
                            }
                        }
                        tbody {
                            for (name, cells) in rows {
                                tr {
                                    th { scope: "row", class: "print-tracker-deed", "{name}" }
                                    for cell in cells {
                                        td { class: cell_class(cell), aria_label: i18n.t(cell_label(cell)),
                                            {cell_glyph(cell)}
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                p { class: "print-tracker-legend",
                    {i18n.t("tracker-legend")}
                }
            }
        }
    }
}

fn cell_class(cell: TrackerCell) -> &'static str {
    match cell {
        TrackerCell::NotOnSheet => "tracker-off",
        TrackerCell::Open => "tracker-open",
        TrackerCell::Done => "tracker-done",
        TrackerCell::Partial => "tracker-partial",
        TrackerCell::Missed => "tracker-missed",
        TrackerCell::Excused => "tracker-excused",
    }
}

fn cell_label(cell: TrackerCell) -> &'static str {
    match cell {
        TrackerCell::NotOnSheet => "tracker-cell-off",
        TrackerCell::Open => "tracker-cell-open",
        TrackerCell::Done => "tracker-cell-done",
        TrackerCell::Partial => "tracker-cell-partial",
        TrackerCell::Missed => "tracker-cell-missed",
        TrackerCell::Excused => "tracker-cell-excused",
    }
}

/// Glyphs print in black and white, so a mark never depends on colour.
fn cell_glyph(cell: TrackerCell) -> &'static str {
    match cell {
        TrackerCell::NotOnSheet | TrackerCell::Open => "",
        TrackerCell::Done => "\u{2713}",
        TrackerCell::Partial => "\u{00BD}",
        TrackerCell::Missed => "\u{2717}",
        TrackerCell::Excused => "\u{25CB}",
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use werdy_core::{Mark, MarkEntry, WerdyDay};
    use werdy_store::{MemoryStore, Store};

    use super::*;
    use crate::ui::context::Actions;

    #[allow(clippy::unwrap_used)]
    fn rendered(open: bool, language: &'static str, first: WerdyDay, last: WerdyDay) -> String {
        #[component]
        fn Harness(open: bool, language: &'static str, first: WerdyDay, last: WerdyDay) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 12, 12).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = language.to_owned();
                app.toggle_set("five_prayers").unwrap();
                let first_deed = app.data.deeds[0].id;
                let day = WerdyDay::new(2026, 12, 12).unwrap();
                app.data
                    .marks
                    .insert((first_deed, day), MarkEntry::new(Mark::Done, day));
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            rsx! { PrintTracker { first, last, start_open: open } }
        }
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                open,
                language,
                first,
                last,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_closed_tracker_offers_the_button_only_up_to_a_month() {
        let first = WerdyDay::new(2026, 12, 6).unwrap();
        let week = rendered(false, "en", first, WerdyDay::new(2026, 12, 12).unwrap());
        assert!(week.contains("Printable tracker"));
        assert!(!week.contains("<table"));
        let year = rendered(
            false,
            "en",
            WerdyDay::new(2025, 12, 13).unwrap(),
            WerdyDay::new(2026, 12, 12).unwrap(),
        );
        assert!(!year.contains("Printable tracker"));
    }

    #[test]
    fn glyphs_and_labels_cover_every_cell() {
        for cell in [
            TrackerCell::NotOnSheet,
            TrackerCell::Open,
            TrackerCell::Done,
            TrackerCell::Partial,
            TrackerCell::Missed,
            TrackerCell::Excused,
        ] {
            assert!(cell_class(cell).starts_with("tracker-"));
            assert!(cell_label(cell).starts_with("tracker-cell-"));
        }
        assert_eq!(cell_glyph(TrackerCell::Done), "\u{2713}");
        assert_eq!(cell_glyph(TrackerCell::Open), "");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn an_open_tracker_draws_every_deed_by_day_with_its_marks() {
        let first = WerdyDay::new(2026, 12, 6).unwrap();
        let last = WerdyDay::new(2026, 12, 12).unwrap();
        let html = rendered(true, "en", first, last);
        assert!(html.contains("<table"));
        assert!(html.contains("Print"));
        // Seven days across: 6 December 2026 is a Sunday.
        assert_eq!(html.matches("print-tracker-weekday").count(), 7);
        assert!(html.contains(">Sun<"));
        // The marked day shows its glyph and a spoken label. Today is 12
        // December, so the other prayers that day are still open.
        assert_eq!(html.matches("class=\"tracker-done\"").count(), 1);
        assert!(html.contains("class=\"tracker-open\""));
        // The deeds were added today, so earlier days are not counted.
        assert!(html.contains("class=\"tracker-off\""));
        assert!(html.contains("\u{2713}"));
        assert!(html.contains("aria-label=\"Done\""));
        // A deed name from the five prayers set is a row heading.
        assert!(html.contains("scope=\"row\""));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_tracker_reads_in_arabic_too() {
        let first = WerdyDay::new(2026, 12, 6).unwrap();
        let last = WerdyDay::new(2026, 12, 12).unwrap();
        let html = rendered(true, "ar", first, last);
        assert!(html.contains("<table"));
        assert!(!html.contains("tracker-title<"), "a missing Arabic text");
        assert!(!html.contains(">tracker-"), "a missing Arabic text");
        assert!(!html.contains("\"tracker-cell-"), "a missing Arabic label");
    }
}
