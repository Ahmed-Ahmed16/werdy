//! The icon of each prayer time, shared by the Support screens and the
//! student's own Reports, so both name a prayer the same way.

use dioxus::prelude::*;

fn slot_icon(slot: &str) -> &'static str {
    match slot {
        "fajr" => "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z",
        "dhuhr" => {
            "M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19"
        }
        "asr" => "M12 7a4 4 0 1 0 0 8a4 4 0 1 0 0-8M4 19h16M12 2.5v1M4.5 6l.7.7M19.5 6l-.7.7",
        "maghrib" => "M5 15a7 7 0 0 1 14 0M3 15h18M7 18.5h10",
        _ => "M17 15.5A7 7 0 1 1 8.5 5a5.5 5.5 0 0 0 8.5 10.5zM18.5 3v4M16.5 5h4",
    }
}

/// A prayer's icon. `tone` colours it by its score band and `size` is
/// `small` or `large`; both are read by the stylesheet.
#[component]
pub fn PrayerIcon(slot: String, tone: &'static str, size: &'static str) -> Element {
    rsx! {
        svg {
            class: "cohort-prayer-icon",
            "data-tone": tone,
            "data-size": size,
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.8",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": "true",
            path { d: slot_icon(&slot) }
        }
    }
}
