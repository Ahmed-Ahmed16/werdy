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
