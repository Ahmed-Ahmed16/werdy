//! The streak chip on today's sheet, the Reports card and the Streak and
//! badges page (0068).

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DayFill, Streak, StreakDay};

use super::context::{I18n, use_actions, use_i18n};
use super::icons::{ChevronBack, ChevronForward};
use super::summary::short_weekday_key;
use crate::state::{AppState, Screen};

/// Circumference of a ring of radius 44, the page's hero ring.
const HERO_RING: f64 = 276.46;
/// Circumference of a ring of radius 16, the chip's ring.
const CHIP_RING: f64 = 100.53;

/// Share of the way from an empty day to the 80% line, from 0 to 1.
fn toward_line(fill: DayFill) -> f64 {
    let percent = f64::from(fill.percent().unwrap_or(0));
    (percent / 80.0).clamp(0.0, 1.0)
}

/// Due deeds still to fill before today counts.
pub(crate) fn deeds_left(fill: DayFill) -> usize {
    fill.due
        .saturating_mul(4)
        .div_ceil(5)
        .saturating_sub(fill.filled)
}

/// A flame, filled with the palette's flame colours.
#[component]
pub fn FlameIcon(size: u32) -> Element {
    rsx! {
        svg { class: "flame-icon", width: "{size}", height: "{size}", view_box: "0 0 24 24", "aria-hidden": "true",
            path {
                class: "flame-outer",
                d: "M12 2.5c.6 3.1 3.2 4.9 4.6 7.4 1.6 2.9 1.5 6.3-.6 8.5a6.2 6.2 0 0 1-9.1-.2c-2-2.3-2.1-5.6-.5-8.1.6 1.4 1.6 2.3 2.8 2.6-.6-3.7.5-7.4 2.8-10.2z",
            }
            path {
                class: "flame-inner",
                d: "M12.3 11.2c1.5 1.7 2.6 3.2 2.2 5.1a2.6 2.6 0 0 1-5 .3c-.3-1.3.3-2.5 1.2-3.3.2.7.6 1.1 1.1 1.2-.2-1.2 0-2.3.5-3.3z",
            }
        }
    }
}

/// The streak chip beside the note button, on today only.
#[component]
pub fn StreakChip() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let streak = state.read().streak();
    let offset = CHIP_RING * (1.0 - toward_line(streak.today));
    let label = i18n.t_with(
        "streak-chip-label",
        &[
            ("days", FluentValue::from(streak.current)),
            (
                "percent",
                FluentValue::from(streak.today.percent().unwrap_or(0)),
            ),
        ],
    );
    let ring_class = if streak.today_counts {
        "streak-ring-fill counts"
    } else {
        "streak-ring-fill"
    };

    rsx! {
        button {
            id: "streak-open",
            r#type: "button",
            class: "streak-chip",
            aria_label: "{label}",
            title: "{label}",
            onclick: move |_| actions.view(|app| app.show_screen(Screen::Streak)),
            span { class: "streak-chip-ring",
                svg { view_box: "0 0 40 40", "aria-hidden": "true",
                    circle { class: "streak-ring-track", cx: "20", cy: "20", r: "16" }
                    circle {
                        class: "{ring_class}",
                        cx: "20", cy: "20", r: "16",
                        stroke_dasharray: "{CHIP_RING}",
                        stroke_dashoffset: "{offset}",
                    }
                }
                FlameIcon { size: 18 }
            }
            span { class: "streak-chip-count", {i18n.num(streak.current)} }
        }
    }
}

/// The Reports card: the streak and the best streak, opening the page.
/// Watchers see it too, read only.
#[component]
pub fn StreakCard() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let streak = state.read().streak();
    let days = i18n.t_with(
        "streak-card-days",
        &[("days", FluentValue::from(streak.current))],
    );
    let best = i18n.t_with(
        best_key(super::sharing::read_only()),
        &[("days", FluentValue::from(streak.best))],
    );

    rsx! {
        button {
            id: "streak-card",
            r#type: "button",
            class: "report-surface streak-card",
            onclick: move |_| actions.view(|app| app.show_screen(Screen::Streak)),
            span { class: "streak-card-flame", FlameIcon { size: 26 } }
            span { class: "streak-card-text",
                span { class: "streak-card-title", {i18n.t("streak-title")} }
                span { class: "streak-card-days", "{days}" }
                span { class: "streak-card-best", "{best}" }
            }
            span { class: "streak-card-go", "aria-hidden": "true", ChevronForward {} }
        }
    }
}

/// The Streak and badges page.
#[component]
pub fn StreakScreen() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    if !state.read().streak_shown() {
        return rsx! {
            section { class: "streak-screen",
                header { class: "settings-page-header",
                    button {
                        class: "icon-button",
                        aria_label: i18n.t("streak-back"),
                        title: i18n.t("streak-back"),
                        onclick: move |_| actions.view(|app| app.show_screen(app.streak_parent)),
                        ChevronBack {}
                    }
                    h1 { class: "day-title settings-page-title", {i18n.t("streak-title")} }
                }
                p { class: "streak-line", role: "status",
                    {i18n.t(if super::sharing::read_only() { "streak-watch-off" } else { "streak-off" })}
                }
            }
        };
    }
    // A watcher sees the numbers; the lines that speak to the owner stay out.
    let read_only = super::sharing::read_only();
    let streak = state.read().streak();
    let offset = HERO_RING * (1.0 - toward_line(streak.today));
    let ring_class = if streak.today_counts {
        "streak-ring-fill counts"
    } else {
        "streak-ring-fill"
    };
    let status = status_line(&i18n, &streak);
    let fill_line = i18n.t_with(
        if read_only {
            "streak-watch-fill"
        } else {
            "streak-today-fill"
        },
        &[(
            "percent",
            FluentValue::from(streak.today.percent().unwrap_or(0)),
        )],
    );
    let best = i18n.t_with(
        best_key(read_only),
        &[("days", FluentValue::from(streak.best))],
    );
    let unit = i18n.t_with(
        "streak-days-unit",
        &[("days", FluentValue::from(streak.current))],
    );
    let grace = format!(
        "{} {}",
        i18n.t("streak-grace-note"),
        i18n.t(if streak.grace_free {
            "streak-grace-free"
        } else {
            "streak-grace-used"
        })
    );
    let days = last_days(&i18n, &streak);

    rsx! {
        section { class: "streak-screen",
            header { class: "settings-page-header",
                button {
                    class: "icon-button",
                    aria_label: i18n.t("streak-back"),
                    title: i18n.t("streak-back"),
                    onclick: move |_| actions.view(|app| app.show_screen(app.streak_parent)),
                    ChevronBack {}
                }
                h1 { class: "day-title settings-page-title", {i18n.t("streak-title")} }
            }
            div { class: "streak-hero",
                div { class: "streak-hero-ring",
                    svg { view_box: "0 0 104 104", "aria-hidden": "true",
                        circle { class: "streak-ring-track", cx: "52", cy: "52", r: "44" }
                        circle {
                            class: "{ring_class}",
                            cx: "52", cy: "52", r: "44",
                            stroke_dasharray: "{HERO_RING}",
                            stroke_dashoffset: "{offset}",
                        }
                    }
                    div { class: "streak-hero-in",
                        FlameIcon { size: 26 }
                        span { class: "streak-hero-number", {i18n.num(streak.current)} }
                        span { class: "streak-hero-unit", "{unit}" }
                    }
                }
                div { class: "streak-hero-text",
                    if !read_only {
                        p { class: "streak-status", role: "status", "{status}" }
                    }
                    if streak.today.due > 0 {
                        p { class: "streak-line", "{fill_line}" }
                    }
                    p { class: "streak-line", "{best}" }
                }
            }
            if !days.is_empty() {
                h2 { class: "streak-section-title", {i18n.t("streak-last-days")} }
                ol { class: "streak-week",
                    for (weekday, kind, label) in days {
                        li { class: "streak-day {kind}", aria_label: "{weekday}: {label}", title: "{label}",
                            span { class: "streak-day-name", "aria-hidden": "true", "{weekday}" }
                            span { class: "streak-day-dot", "aria-hidden": "true" }
                        }
                    }
                }
            }
            if !read_only {
                p { class: "streak-grace", "{grace}" }
            }
        }
    }
}

/// The best streak line speaks to the owner; a watcher reads it plainly.
fn best_key(read_only: bool) -> &'static str {
    if read_only {
        "streak-watch-best"
    } else {
        "streak-best"
    }
}

/// Which status line the page shows for today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    /// No deed is due today, so today neither counts nor breaks the streak.
    NothingDue,
    Counts,
    /// The streak broke after a run, and today has no mark yet.
    FreshStart,
    Start,
    Left,
}

fn status(streak: &Streak) -> Status {
    if streak.today.due == 0 {
        Status::NothingDue
    } else if streak.today_counts {
        Status::Counts
    } else if streak.today.filled == 0 && streak.current == 0 && streak.best > 0 {
        Status::FreshStart
    } else if streak.today.filled == 0 {
        Status::Start
    } else {
        Status::Left
    }
}

fn status_line(i18n: &I18n, streak: &Streak) -> String {
    match status(streak) {
        Status::NothingDue => i18n.t("streak-today-none"),
        Status::Counts => i18n.t_with(
            "streak-today-counts",
            &[("days", FluentValue::from(streak.current))],
        ),
        Status::FreshStart => i18n.t("streak-fresh-start"),
        Status::Start => i18n.t("streak-today-start"),
        Status::Left => i18n.t_with(
            "streak-today-left",
            &[("left", FluentValue::from(deeds_left(streak.today)))],
        ),
    }
}

fn last_days(i18n: &I18n, streak: &Streak) -> Vec<(String, &'static str, String)> {
    streak
        .last_days
        .iter()
        .map(|(day, kind)| {
            let (class, key) = match kind {
                StreakDay::Counted => ("counted", "streak-day-counted"),
                StreakDay::Grace => ("grace", "streak-day-grace"),
                StreakDay::Missed => ("missed", "streak-day-missed"),
                StreakDay::Skipped => ("skipped", "streak-day-skipped"),
            };
            (i18n.t(short_weekday_key(day.weekday())), class, i18n.t(key))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use werdy_core::{DayFill, Streak};

    use super::{Status, best_key, deeds_left, status};

    fn streak_with(current: usize, best: usize, filled: usize, due: usize) -> Streak {
        let today = DayFill { filled, due };
        Streak {
            current,
            best,
            today,
            today_counts: today.counts(),
            grace_free: true,
            last_days: Vec::new(),
        }
    }

    #[test]
    fn a_watcher_reads_the_best_streak_plainly() {
        assert_eq!(best_key(false), "streak-best");
        assert_eq!(best_key(true), "streak-watch-best");
    }

    #[test]
    fn the_status_line_fits_the_day() {
        assert_eq!(status(&streak_with(4, 9, 0, 0)), Status::NothingDue);
        assert_eq!(status(&streak_with(5, 9, 8, 10)), Status::Counts);
        assert_eq!(status(&streak_with(0, 9, 0, 10)), Status::FreshStart);
        assert_eq!(status(&streak_with(0, 0, 0, 10)), Status::Start);
        assert_eq!(status(&streak_with(4, 9, 0, 10)), Status::Start);
        assert_eq!(status(&streak_with(0, 9, 3, 10)), Status::Left);
    }

    #[test]
    fn deeds_left_reaches_the_eighty_percent_line() {
        assert_eq!(deeds_left(DayFill { filled: 0, due: 10 }), 8);
        assert_eq!(deeds_left(DayFill { filled: 7, due: 10 }), 1);
        assert_eq!(deeds_left(DayFill { filled: 8, due: 10 }), 0);
        // 80% of 7 is 5.6, so 6 deeds are needed.
        assert_eq!(deeds_left(DayFill { filled: 5, due: 7 }), 1);
        assert_eq!(deeds_left(DayFill { filled: 0, due: 0 }), 0);
    }
}
