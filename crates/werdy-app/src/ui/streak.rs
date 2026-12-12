//! The streak chip on today's sheet, the Reports card and the Streak and
//! badges page (0068).

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DayFill, Streak, StreakDay, WerdyDay};

use super::context::{I18n, use_actions, use_i18n};
use super::icons::{CheckIcon, ChevronBack, ChevronForward, CrossIcon, InfoIcon};
use super::summary::short_weekday_key;
use crate::state::{AppState, Screen};

/// Circumference of a ring of radius 44, the page's hero ring.
const HERO_RING: f64 = 276.46;
/// Circumference of a ring of radius 16, the chip's ring.
const CHIP_RING: f64 = 100.53;

/// Share of the way from an empty day to the 80% line, from 0 to 1.
fn toward_line(fill: DayFill) -> f64 {
    let percent = f64::from(fill.percent().unwrap_or(0));
    (percent / f64::from(werdy_core::STREAK_LINE_PERCENT)).clamp(0.0, 1.0)
}

/// Due deeds still to fill before today counts.
pub(crate) fn deeds_left(fill: DayFill) -> usize {
    fill.due
        .saturating_mul(4)
        .div_ceil(5)
        .saturating_sub(fill.filled)
}

thread_local! {
    static FLAME_COUNT: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A flame in the palette's primary colour: a gradient from the primary at
/// its base to a warm tip, a light core and a soft glow.
#[component]
pub fn FlameIcon(size: u32) -> Element {
    // Each flame owns its gradient: a shared id breaks when the first copy
    // sits in a part of the page that is hidden.
    let gradient = use_hook(|| {
        let number = FLAME_COUNT.with(|count| {
            let next = count.get().wrapping_add(1);
            count.set(next);
            next
        });
        format!("flame-fill-{number}")
    });
    rsx! {
        svg { class: "flame-icon", width: "{size}", height: "{size}", view_box: "0 0 24 24", "aria-hidden": "true",
            defs {
                linearGradient { id: "{gradient}", x1: "0", y1: "1", x2: "0", y2: "0",
                    stop { class: "flame-stop-base", offset: "0" }
                    stop { class: "flame-stop-tip", offset: "1" }
                }
            }
            path {
                class: "flame-outer",
                fill: "url(#{gradient})",
                d: "M12 2.5c1.3 3.4 6.2 5.6 6.2 11.2a6.2 6.2 0 0 1-12.4 0c0-2.6 1.3-4 2.6-5.2.1 2.6 1.3 3.7 2.4 3.7 0-3.7-1.3-6.6 1.2-9.7z",
            }
            path {
                class: "flame-inner",
                d: "M12 13c.6 1.6 2.6 2.4 2.6 4.4a2.6 2.6 0 0 1-5.2 0c0-1.4.9-2.4 1.6-3 .1 1 .5 1.4 1 1.4 0-1-.4-1.8 0-2.8z",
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
            super::badges::RecentBadges {}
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
    let read_only = super::sharing::read_only();
    // How the streak works shows by itself the first time an owner opens
    // the page, and again from the info button.
    let mut intro_open = use_signal(|| state.read().streak_intro_due() && !read_only);
    let header = rsx! {
        header { class: "settings-page-header",
            button {
                class: "icon-button",
                aria_label: i18n.t("streak-back"),
                title: i18n.t("streak-back"),
                onclick: move |_| actions.view(|app| app.show_screen(app.streak_parent)),
                ChevronBack {}
            }
            h1 { class: "day-title settings-page-title", {i18n.t("streak-title")} }
            button {
                id: "streak-intro-open",
                class: "icon-button streak-info",
                aria_label: i18n.t("streak-intro-open"),
                title: i18n.t("streak-intro-open"),
                onclick: move |_| intro_open.set(true),
                InfoIcon {}
            }
        }
    };
    let intro = rsx! {
        if intro_open() {
            StreakIntro {
                on_close: move |_| {
                    intro_open.set(false);
                    actions.remember(|app| app.mark_streak_intro_seen());
                    crate::platform::focus_element("streak-intro-open");
                }
            }
        }
    };
    if !state.read().streak_shown() {
        return rsx! {
            section { class: "streak-screen",
                {header}
                p { class: "streak-line", role: "status",
                    {i18n.t(if read_only { "streak-watch-off" } else { "streak-off" })}
                }
                {intro}
            }
        };
    }
    // A watcher sees the numbers; the lines that speak to the owner stay out.
    let streak = state.read().streak();
    let today = state.read().today;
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
        &[
            (
                "percent",
                FluentValue::from(streak.today.percent().unwrap_or(0)),
            ),
            ("line", FluentValue::from(werdy_core::STREAK_LINE_PERCENT)),
        ],
    );
    let best = i18n.t_with(
        best_key(read_only),
        &[("days", FluentValue::from(streak.best))],
    );
    let unit = i18n.t_with(
        "streak-days-unit",
        &[("days", FluentValue::from(streak.current))],
    );
    let grace = grace_line(&i18n, &streak);
    let week = week_cells(&i18n, &streak, today);
    let (tick_x1, tick_y1, tick_x2, tick_y2) = line_tick(52.0, 38.0, 50.0);

    rsx! {
        section { class: "streak-screen",
            {header}
            div { class: "streak-hero",
                div { class: "streak-hero-top",
                    div { class: "streak-hero-ring",
                        svg { view_box: "0 0 104 104", "aria-hidden": "true",
                            circle { class: "streak-ring-track", cx: "52", cy: "52", r: "44" }
                            circle {
                                class: "{ring_class}",
                                cx: "52", cy: "52", r: "44",
                                stroke_dasharray: "{HERO_RING}",
                                stroke_dashoffset: "{offset}",
                            }
                            line { class: "streak-ring-tick", x1: "{tick_x1}", y1: "{tick_y1}", x2: "{tick_x2}", y2: "{tick_y2}" }
                        }
                        div { class: "streak-hero-in",
                            FlameIcon { size: 30 }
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
                h2 { class: "streak-section-title", {i18n.t("streak-last-days")} }
                ol { class: "streak-week",
                    for cell in week {
                        li { class: "streak-day {cell.class}", aria_label: "{cell.weekday}: {cell.label}", title: "{cell.label}",
                            span { class: "streak-day-name", "aria-hidden": "true", "{cell.weekday}" }
                            span { class: "streak-day-dot", "aria-hidden": "true",
                                match cell.glyph {
                                    Glyph::Check => rsx! { CheckIcon {} },
                                    Glyph::Cross => rsx! { CrossIcon {} },
                                    Glyph::Empty => rsx! {},
                                }
                            }
                        }
                    }
                }
                p { class: "streak-legend", "aria-hidden": "true",
                    span { class: "streak-legend-item counted", span { class: "streak-legend-dot" } {i18n.t("streak-day-counted")} }
                    span { class: "streak-legend-item grace", span { class: "streak-legend-dot" } {i18n.t("streak-day-grace")} }
                    span { class: "streak-legend-item missed", span { class: "streak-legend-dot" } {i18n.t("streak-day-missed")} }
                    span { class: "streak-legend-item today", span { class: "streak-legend-dot" } {i18n.t("streak-day-today")} }
                }
                if !read_only {
                    p { class: "streak-grace", "{grace}" }
                }
            }
            super::badges::BadgeVault {}
            {intro}
        }
    }
}

/// The grace note, and whether this week's grace day is still free. With no
/// streak before today there is nothing for grace to keep, so only the note
/// shows: a first day that counts is not a streak that used its grace day.
fn grace_line(i18n: &I18n, streak: &Streak) -> String {
    let note = i18n.t("streak-grace-note");
    let before_today = streak
        .current
        .saturating_sub(usize::from(streak.today_counts));
    if before_today == 0 {
        return note;
    }
    let state = i18n.t(if streak.grace_free {
        "streak-grace-free"
    } else {
        "streak-grace-used"
    });
    format!("{note} {state}")
}

/// The ends of the short mark at the 80% line on a ring centred at `centre`,
/// from radius `inner` to radius `outer`. The ring's svg turns by a quarter,
/// so angle zero is the top.
fn line_tick(centre: f64, inner: f64, outer: f64) -> (f64, f64, f64, f64) {
    let angle = std::f64::consts::TAU * f64::from(werdy_core::STREAK_LINE_PERCENT) / 100.0;
    let (sin, cos) = angle.sin_cos();
    let round = |value: f64| (value * 100.0).round() / 100.0;
    (
        round(centre + inner * cos),
        round(centre + inner * sin),
        round(centre + outer * cos),
        round(centre + outer * sin),
    )
}

/// How the streak works: a short sheet shown once, and from the info button.
#[component]
fn StreakIntro(on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    rsx! {
        div { class: "support-backdrop", onclick: move |_| on_close.call(()) }
        div {
            class: "support-sheet streak-intro",
            role: "dialog",
            aria_modal: "true",
            aria_labelledby: "streak-intro-title",
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape {
                    on_close.call(());
                }
            },
            div { class: "streak-intro-flame", FlameIcon { size: 40 } }
            h2 { id: "streak-intro-title", class: "streak-intro-title", {i18n.t("streak-intro-title")} }
            ul { class: "streak-intro-points",
                for key in INTRO_POINTS {
                    li { {i18n.t_with(key, &[("line", FluentValue::from(werdy_core::STREAK_LINE_PERCENT))])} }
                }
            }
            button {
                class: "primary-button streak-intro-done",
                r#type: "button",
                onmounted: move |event| async move {
                    let _ = event.set_focus(true).await;
                },
                onclick: move |_| on_close.call(()),
                {i18n.t("streak-intro-done")}
            }
        }
    }
}

/// The intro's lines, in order.
const INTRO_POINTS: [&str; 5] = [
    "streak-intro-count",
    "streak-intro-honest",
    "streak-intro-grace",
    "streak-intro-badges",
    "streak-intro-off",
];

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

/// One cell of the last 7 days row.
#[derive(Debug, Clone, PartialEq, Eq)]
struct WeekCell {
    weekday: String,
    class: &'static str,
    label: String,
    glyph: Glyph,
}

/// What a day's dot holds: icons, since the app font has no check sign.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Glyph {
    Check,
    Cross,
    Empty,
}

/// The six finished days before today, then today. A day before the first
/// mark has no state and shows an empty circle.
fn week_cells(i18n: &I18n, streak: &Streak, today: WerdyDay) -> Vec<WeekCell> {
    let mut days = Vec::with_capacity(7);
    let mut day = today;
    for _ in 0..6 {
        match day.previous() {
            Ok(previous) => {
                day = previous;
                days.push(day);
            }
            Err(_) => break,
        }
    }
    days.reverse();
    let mut cells: Vec<WeekCell> = days
        .into_iter()
        .map(|day| {
            let kind = streak
                .last_days
                .iter()
                .find(|(seen, _)| *seen == day)
                .map(|(_, kind)| *kind);
            let (class, key, glyph) = match kind {
                Some(StreakDay::Counted) => ("counted", "streak-day-counted", Glyph::Check),
                Some(StreakDay::Grace) => ("grace", "streak-day-grace", Glyph::Empty),
                Some(StreakDay::Missed) => ("missed", "streak-day-missed", Glyph::Cross),
                Some(StreakDay::Skipped) => ("skipped", "streak-day-skipped", Glyph::Empty),
                None => ("before", "streak-day-before", Glyph::Empty),
            };
            WeekCell {
                weekday: i18n.t(short_weekday_key(day.weekday())),
                class,
                label: i18n.t(key),
                glyph,
            }
        })
        .collect();
    cells.push(WeekCell {
        weekday: i18n.t(short_weekday_key(today.weekday())),
        class: if streak.today_counts {
            "today counted"
        } else {
            "today"
        },
        label: i18n.t(if streak.today_counts {
            "streak-day-today-counts"
        } else {
            "streak-day-today"
        }),
        glyph: if streak.today_counts {
            Glyph::Check
        } else {
            Glyph::Empty
        },
    });
    cells
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::{DayFill, Streak, StreakDay, WerdyDay};
    use werdy_store::{Digits, MemoryStore, Store};

    use super::{Glyph, Status, best_key, deeds_left, line_tick, status, week_cells};
    use crate::i18n::{Language, Texts};
    use crate::state::AppState;
    use crate::ui::context::{Actions, I18n};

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

    #[allow(clippy::unwrap_used)]
    fn day(number: u8) -> WerdyDay {
        WerdyDay::new(2026, 12, number).unwrap()
    }

    fn english() -> I18n {
        I18n::for_tests(Rc::new(Texts::load()), Language::English)
    }

    /// Six finished days, then today, with a mark of each kind and a day
    /// before the first mark.
    #[test]
    fn the_week_shows_six_past_days_and_today_with_their_states() {
        let mut streak = streak_with(3, 3, 9, 10);
        streak.last_days = vec![
            (day(5), StreakDay::Counted),
            (day(6), StreakDay::Grace),
            (day(7), StreakDay::Missed),
            (day(8), StreakDay::Skipped),
            (day(9), StreakDay::Counted),
        ];
        let cells = week_cells(&english(), &streak, day(10));
        let shown: Vec<(&str, Glyph)> = cells.iter().map(|cell| (cell.class, cell.glyph)).collect();
        assert_eq!(
            shown,
            vec![
                ("before", Glyph::Empty),
                ("counted", Glyph::Check),
                ("grace", Glyph::Empty),
                ("missed", Glyph::Cross),
                ("skipped", Glyph::Empty),
                ("counted", Glyph::Check),
                ("today counted", Glyph::Check),
            ]
        );
        assert_eq!(cells[0].label, "before the first mark");
        assert_eq!(cells[6].label, "today, counted");
    }

    #[test]
    fn the_grace_line_says_used_only_when_a_streak_used_it() {
        let i18n = english();
        let mut streak = streak_with(0, 0, 0, 10);
        streak.grace_free = false;
        assert_eq!(
            super::grace_line(&i18n, &streak),
            i18n.t("streak-grace-note")
        );
        // The first day of a new streak, counted today: nothing was saved.
        streak.current = 1;
        streak.today_counts = true;
        assert_eq!(
            super::grace_line(&i18n, &streak),
            i18n.t("streak-grace-note")
        );
        streak.current = 4;
        assert!(super::grace_line(&i18n, &streak).ends_with(&i18n.t("streak-grace-used")));
        streak.grace_free = true;
        assert!(super::grace_line(&i18n, &streak).ends_with(&i18n.t("streak-grace-free")));
    }

    #[test]
    fn today_has_no_tick_until_it_counts() {
        let cells = week_cells(&english(), &streak_with(0, 0, 2, 10), day(10));
        let today = cells
            .last()
            .map(|cell| (cell.class, cell.glyph, cell.label.as_str()));
        assert_eq!(today, Some(("today", Glyph::Empty, "today")));
    }

    /// The tick sits at 80% of the way round, from the top once the ring
    /// turns a quarter back.
    #[test]
    fn the_ring_tick_marks_the_eighty_percent_line() {
        let (x1, y1, x2, y2) = line_tick(52.0, 38.0, 50.0);
        // 80% of a turn is 288 degrees: cos is about 0.309, sin about -0.951.
        assert_eq!((x1, y1), (63.74, 15.86));
        assert_eq!((x2, y2), (67.45, 4.45));
    }

    #[component]
    fn Harness(language: &'static str, intro_seen: bool) -> Element {
        use_context_provider(|| Rc::new(Texts::load()));
        let state = use_signal(|| {
            let mut app = AppState::start(&MemoryStore::default(), day(10), Vec::new());
            app.data.settings.language = language.to_owned();
            if language == "ar" {
                app.data.settings.digits = Digits::ArabicIndic;
            }
            app.data.streak_intro_seen = intro_seen;
            #[allow(clippy::unwrap_used)]
            app.toggle_set("five_prayers").unwrap();
            app
        });
        use_context_provider(|| state);
        let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
        use_context_provider(|| Actions::new(state, store));
        use_context_provider(|| crate::ui::badges::BadgeReplay(Signal::new(None)));
        rsx! { super::StreakScreen {} }
    }

    fn render(language: &'static str, intro_seen: bool) -> String {
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                language,
                intro_seen,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn the_first_visit_explains_how_the_streak_works() {
        let html = render("en", false);
        assert!(html.contains("How your streak works"), "{html}");
        assert!(html.contains("one grace day each week"), "{html}");
        assert!(html.contains("Got it"), "{html}");
        let html = render("ar", false);
        assert!(html.contains("كيف يعمل الستريك"), "{html}");
        assert!(html.contains("فهمت"), "{html}");
    }

    #[test]
    fn a_later_visit_keeps_the_explainer_behind_the_info_button() {
        let html = render("en", true);
        assert!(!html.contains("How your streak works"), "{html}");
        assert!(html.contains("streak-intro-open"), "{html}");
    }

    /// The badge vault sits on the page under the card, whether or not the
    /// explainer is open, and never inside the explainer.
    #[test]
    fn the_badge_vault_sits_on_the_page_not_in_the_explainer() {
        for intro_seen in [true, false] {
            let html = render("en", intro_seen);
            assert_eq!(html.matches("class=\"badge-grid\"").count(), 1, "{html}");
            let intro = html.find("streak-intro\"").unwrap_or(html.len());
            let vault = html.find("class=\"badge-grid\"").unwrap_or(html.len());
            assert!(vault < intro, "{html}");
        }
    }

    /// One card: ring, week of seven dots and legend; the 80% line uses the
    /// reader's digits.
    #[test]
    fn the_page_is_one_card_with_a_week_of_seven_days() {
        for language in ["en", "ar"] {
            let html = render(language, true);
            assert_eq!(html.matches("class=\"streak-hero\"").count(), 1, "{html}");
            assert_eq!(html.matches("streak-day-dot").count(), 7, "{html}");
            assert!(html.contains("streak-ring-tick"), "{html}");
            assert!(html.contains("streak-legend"), "{html}");
        }
        // With Arabic digits, the day's fill and the 80% line match.
        let arabic = render("ar", true);
        assert!(arabic.contains("٠٪، ويُحسب عند ٨٠٪"), "{arabic}");
    }

    /// The fonts have no check or cross glyph, and in Arabic a bare check
    /// reads as the digit seven. So the text names the marks by their button
    /// labels instead, on the page and in the explainer.
    #[test]
    fn the_text_names_the_marks_by_their_labels_not_symbols() {
        for language in ["en", "ar"] {
            let html = render(language, false);
            assert!(!html.contains('✗') && !html.contains('✓'), "{html}");
        }
        assert!(render("ar", false).contains("«فات» الصادقة تُحسب مثل «تم»"));
        assert!(render("en", false).contains("“Missed” counts just like “Done”"));
    }
}
