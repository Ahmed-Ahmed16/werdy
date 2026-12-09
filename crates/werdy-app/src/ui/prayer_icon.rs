//! The icon of each prayer time, shared by the Support screens and the
//! student's own Reports, so both name a prayer the same way.

use dioxus::prelude::*;

pub(super) fn place_icon(slot: &str) -> &'static str {
    match slot {
        "fajr" => "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z",
        "dhuhr" | "jumuah" => {
            "M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8M12 2v2M12 20v2M2 12h2M20 12h2M5 5l1.5 1.5M17.5 17.5L19 19M19 5l-1.5 1.5M6.5 17.5L5 19"
        }
        "asr" => "M12 7a4 4 0 1 0 0 8a4 4 0 1 0 0-8M4 19h16M12 2.5v1M4.5 6l.7.7M19.5 6l-.7.7",
        "maghrib" => "M5 15a7 7 0 0 1 14 0M3 15h18M7 18.5h10",
        "isha" | "night" => "M17 15.5A7 7 0 1 1 8.5 5a5.5 5.5 0 0 0 8.5 10.5zM18.5 3v4M16.5 5h4",
        "morning" => "M4 16h16M7 16a5 5 0 1 1 10 0M12 3v4M4 8l3 2M20 8l-3 2M7 20h10",
        "quran" | "knowledge" => "M12 6C9 4 6 4 3 5v14c3-1 6-1 9 1 3-2 6-2 9-1V5c-3-1-6-1-9 1v14",
        "heart_and_character" => "M12 20 4.7 13a5 5 0 0 1 7.3-7 5 5 0 0 1 7.3 7z",
        "self_review" => super::icons::line::CHECKLIST,
        "dua" | "situational_adhkar" => {
            "M3 17h4l4-3h4a2 2 0 0 1 0 4h-3m3 0 4-3a2 2 0 0 1 2 3l-5 4H7l-4-1M12 3v4M7 5l2 2M17 5l-2 2"
        }
        _ => "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M12 7v5l3 2",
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
            path { d: place_icon(&slot) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::place_icon;

    #[test]
    fn jumuah_uses_the_dhuhr_icon() {
        assert_eq!(place_icon("jumuah"), place_icon("dhuhr"));
    }
}
