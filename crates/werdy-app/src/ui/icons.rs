//! Mark shapes, so colour is never the only signal. All use `currentColor`.

use dioxus::prelude::*;

/// Check mark for Done.
#[component]
pub fn CheckIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                d: "M5 12.5l4.5 4.5L19 7.5",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.6",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}

/// Two checks, one behind the other, for going above and beyond: a dhikr
/// said more times than its target. Drawn in the gold of `.beyond`, so any
/// screen can reuse it for the same reward.
#[component]
pub fn BeyondCheck() -> Element {
    rsx! {
        svg { class: "icon beyond-check", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                d: "M2.5 12.5l4.5 4.5L16.5 7.5",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.4",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
            path {
                d: "M11 16.2l0.8 0.8L21.5 7.5",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.4",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}

/// Half filled circle for Partial.
#[component]
pub fn HalfIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            circle {
                cx: "12",
                cy: "12",
                r: "7.5",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.2",
            }
            path { d: "M12 4.5a7.5 7.5 0 0 0 0 15z", fill: "currentColor" }
        }
    }
}

/// Cross for Missed.
#[component]
pub fn CrossIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                d: "M7 7l10 10M17 7L7 17",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.6",
                stroke_linecap: "round",
            }
        }
    }
}

/// Chevron that points back in reading order. CSS mirrors it in right to left.
#[component]
pub fn ChevronBack() -> Element {
    rsx! {
        svg { class: "icon chevron", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                d: "M15 5l-7 7 7 7",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.4",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}

/// Chevron that points forward in reading order. CSS mirrors it in right to left.
#[component]
pub fn ChevronForward() -> Element {
    rsx! {
        svg { class: "icon chevron", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                d: "M9 5l7 7-7 7",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.4",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}

/// Down chevron on a slot heading. It turns to point along the line when the
/// slot is folded.
#[component]
pub fn FoldChevron() -> Element {
    rsx! {
        svg { class: "icon fold-chevron", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                d: "M7 10l5 5 5-5",
                fill: "none",
                stroke: "currentColor",
                stroke_width: "2.4",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}

/// A page with lines, for notes.
#[component]
pub fn NoteIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path { d: "M5 4h10l4 4v12H5z", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linejoin: "round" }
            path { d: "M9 12h6M9 16h4", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round" }
        }
    }
}

/// Pencil, for editing.
#[component]
pub fn PencilIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path { d: "M4 20h4L19 9l-4-4L4 16z", fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linejoin: "round" }
        }
    }
}

/// Plus, for adding.
#[component]
pub fn PlusIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path { d: "M12 5v14M5 12h14", fill: "none", stroke: "currentColor", stroke_width: "2.2", stroke_linecap: "round" }
        }
    }
}

/// Circle with an i, for hints.
#[component]
pub fn InfoIcon() -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            circle { cx: "12", cy: "12", r: "9", fill: "none", stroke: "currentColor", stroke_width: "2" }
            path { d: "M12 11v5M12 8v.5", fill: "none", stroke: "currentColor", stroke_width: "2", stroke_linecap: "round" }
        }
    }
}

// GitHub mark from Octicons, copyright GitHub, Inc., used only to link to GitHub.
#[component]
pub fn GitHubMark() -> Element {
    rsx! {
        svg { class: "project-github-mark", view_box: "0 0 16 16", "aria-hidden": "true",
            path { fill: "currentColor", d: "M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.013 8.013 0 0 0 16 8c0-4.42-3.58-8-8-8z" }
        }
    }
}

#[component]
pub fn WerdyLogo() -> Element {
    rsx! {
        svg {
            class: "project-werdy-logo",
            view_box: "0 0 108 108",
            "data-palette": "green",
            "aria-hidden": "true",
            rect { width: "108", height: "108", rx: "24", fill: "var(--primary)" }
            g { fill: "var(--on-primary)",
                circle { cx: "54", cy: "32", r: "4" }
                circle { cx: "67", cy: "36", r: "4" }
                circle { cx: "75", cy: "47", r: "4" }
                circle { cx: "75", cy: "61", r: "4" }
                circle { cx: "67", cy: "72", r: "4" }
                circle { cx: "54", cy: "76", r: "4" }
                circle { cx: "41", cy: "72", r: "4" }
                circle { cx: "33", cy: "61", r: "4" }
                circle { cx: "33", cy: "47", r: "4" }
                circle { cx: "41", cy: "36", r: "4" }
            }
            polyline {
                points: "45,54 52,61 64,47",
                fill: "none",
                stroke: "var(--on-primary)",
                stroke_width: "4",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}

/// A thin line icon drawn from one SVG path. The paths below are the shared
/// set; a screen may pass its own.
#[component]
pub fn LineIcon(path: &'static str) -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path { d: path, fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

/// Paths for [`LineIcon`], drawn on a 24 by 24 grid.
pub mod line {
    pub const STAR: &str = "M12 3l2.8 5.7 6.2.9-4.5 4.4 1.1 6.2-5.6-3-5.6 3 1.1-6.2L3 9.6l6.2-.9z";
    pub const BOOK: &str =
        "M12 6c-2-1.5-5-2-8-1.5v13c3-.5 6 0 8 1.5c2-1.5 5-2 8-1.5v-13c-3-.5-6 0-8 1.5zM12 6v13";
    pub const SHEET: &str = "M13 21H6V3h8l4 4v4M14 3v4h4M8 10h6M8 14h4M15 21l1-3 4-4 2 2-4 4z";
    pub const CHART: &str = "M4 20h16M7 16v-5M12 16V6M17 16V9";
    pub const CHECKLIST: &str =
        "M4 6l1.5 1.5L8 5M4 12l1.5 1.5L8 11M4 18l1.5 1.5L8 17M11 6h9M11 12h9M11 18h9";
    pub const GEAR: &str = "M12 15a3 3 0 1 0 0-6a3 3 0 0 0 0 6M12 18a6 6 0 1 0 0-12a6 6 0 0 0 0 12M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M5.6 18.4l2.2-2.2M16.2 7.8l2.2-2.2";
    pub const PEOPLE: &str = "M3 19c0-3 3-5 6-5s6 2 6 5M9 11a3 3 0 1 0 0-6a3 3 0 0 0 0 6M17 11a2.5 2.5 0 1 0 0-5M15 15c3 0 6 1.5 6 4";
    pub const PERSON: &str =
        "M12 11.5a3.5 3.5 0 1 0 0-7a3.5 3.5 0 0 0 0 7M5 20c0-3.5 3-6 7-6s7 2.5 7 6";
    pub const INFO: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M12 11v6M12 7.5v.5";
    pub const BELL: &str = "M6 16v-5a6 6 0 0 1 12 0v5l1.5 2h-15zM10 20.5a2 2 0 0 0 4 0";
    pub const FLAG: &str = "M5 21V4M5 4h11l-2 4 2 4H5";
    pub const DOWNLOAD: &str = "M12 4v11M7 10l5 5 5-5M5 20h14";
    pub const SYNC: &str = "M20 12a8 8 0 0 1-14 5.3M4 12a8 8 0 0 1 14-5.3M18 3v4h-4M6 21v-4h4";
    pub const SIGN_OUT: &str = "M10 4H5v16h5M14 8l-4 4 4 4M10 12h10";
    pub const TRASH: &str = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6";
    pub const CLOSE: &str = "M6 6l12 12M18 6L6 18";
    /// Takes a step back. Mirror it in right to left.
    pub const UNDO: &str = "M9 6L4 11l5 5M4 11h10.5a5.5 5.5 0 0 1 0 11H11";
    pub const GLOBE: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18";
    pub const DIGITS: &str = "M5 9h14M5 15h14M10 3L8 21M16 3l-2 18";
    pub const MOON: &str = "M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z";
    pub const CALENDAR: &str = "M4 6h16v14H4zM4 10h16M9 3v4M15 3v4";
    pub const IMPORT: &str = "M4 4h10l4 4v4M14 4v4h4M4 4v16h7M17 14v7M14 18l3 3 3-3";
    pub const PIN: &str = "M12 21s-7-6.2-7-12a7 7 0 0 1 14 0c0 5.8-7 12-7 12zM12 11.5a2.5 2.5 0 1 0 0-5a2.5 2.5 0 0 0 0 5";
}
