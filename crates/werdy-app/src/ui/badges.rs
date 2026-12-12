//! Badges in werdy's arch (mihrab) medallion: the vault on the Streak and
//! badges page, the three recent badges on the Reports card, and the earn
//! moment (0068). The art is werdy's own.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{BADGES, Badge, BadgeIcon, BadgeKind, WerdyDay};

use super::context::{I18n, use_i18n};
use crate::state::{AppState, Screen};

/// The outer arch of the medallion, in a 100 by 100 box.
const ARCH: &str = "M14 94V46C14 25 30 11 50 4C70 11 86 25 86 46V94Z";
/// The inner arch, the medallion's face.
const ARCH_FACE: &str = "M25 86V48C25 33 35 22 50 16C65 22 75 33 75 48V86Z";
/// Sparks in the earn moment, each flying out at its own angle.
const SPARKS: usize = 14;

/// The icon's strokes, drawn in a 24 by 24 box.
fn icon_paths(icon: BadgeIcon) -> &'static [&'static str] {
    match icon {
        BadgeIcon::Sprout => &[
            "M12 21v-9",
            "M12 12c0-4 3-7 8-7 0 4-3 7-8 7z",
            "M12 14c0-3-2.5-5.5-7-5.5 0 3 2.5 5.5 7 5.5z",
        ],
        BadgeIcon::Star => {
            &["M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z"]
        }
        BadgeIcon::Moon => &["M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5z"],
        BadgeIcon::Mountain => &["M2 20l7-12 4 6 3-4 6 10z", "M7.5 12.5l1.5-1.5 1.5 1.5"],
        BadgeIcon::Crown => &["M3 8l4 4 5-7 5 7 4-4-2 11H5z"],
        BadgeIcon::Lantern => &[
            "M9 3h6M12 3v2M8 7h8l1 2v8l-1 2H8l-1-2V9z",
            "M10 21h4M12 10v6",
        ],
        BadgeIcon::Mosque => &[
            "M4 21V12a8 8 0 0 1 16 0v9z",
            "M12 4V2M9 21v-5a3 3 0 0 1 6 0v5",
        ],
        BadgeIcon::Sunrise => &[
            "M3 18h18M6 18a6 6 0 0 1 12 0",
            "M12 4v4M4.9 9.9l2 2M19.1 9.9l-2 2M8 22h8",
        ],
    }
}

const LOCK: &[&str] = &["M5 11h14v10H5z", "M8 11V7a4 4 0 0 1 8 0v4"];

fn kind_by_id(id: &str) -> Option<&'static BadgeKind> {
    BADGES.iter().find(|kind| kind.id == id)
}

/// Id of an earned medal's button in the vault, so focus can come back to it.
fn tile_button_id(id: &str) -> String {
    format!("badge-open-{id}")
}

/// Fluent key for a badge's name.
pub(crate) fn name_key(kind: &BadgeKind) -> String {
    format!("badge-{}-name", kind.id)
}

/// Fluent key for what earns a badge.
pub(crate) fn line_key(kind: &BadgeKind) -> String {
    format!("badge-{}-line", kind.id)
}

/// Earned badges, newest first. Badges earned on the same day keep table order.
pub(crate) fn recent(badges: &[Badge], count: usize) -> Vec<Badge> {
    let mut earned: Vec<Badge> = badges
        .iter()
        .filter(|badge| badge.earned())
        .copied()
        .collect();
    earned.sort_by_key(|badge| std::cmp::Reverse(badge.earned_on));
    earned.truncate(count);
    earned
}

fn earned_on_text(i18n: &I18n, day: WerdyDay) -> String {
    let (_, month, number) = day.date_parts();
    let date = i18n.t_with(
        "reports-history-day",
        &[
            ("day", FluentValue::from(i18n.num(number))),
            (
                "month",
                FluentValue::from(i18n.t(&format!("month-{month}"))),
            ),
        ],
    );
    i18n.t_with("badge-earned-on", &[("date", FluentValue::from(date))])
}

/// Each badge's colour token in tokens.css, by badge id. Colour is a look,
/// so it lives here and not in werdy-core's badge table (#443).
const BADGE_COLOURS: [(&str, &str); 8] = [
    ("record-3", "badge-green"),
    ("record-7", "badge-amber"),
    ("record-30", "badge-sky"),
    ("record-100", "badge-violet"),
    ("record-365", "badge-gold"),
    ("ramadan", "badge-plum"),
    ("jamaah-five-7", "badge-teal"),
    ("jamaah-fajr-40", "badge-coral"),
];

/// The inline style that gives a medal its badge colour, or nothing for a
/// badge with no colour here.
fn badge_style(kind: &werdy_core::BadgeKind) -> String {
    BADGE_COLOURS
        .iter()
        .find(|(id, _)| *id == kind.id)
        .map(|(_, token)| format!("--badge: var(--{token})"))
        .unwrap_or_default()
}

/// One medallion. `place` keeps gradient ids apart when a badge shows twice.
#[component]
pub fn BadgeMedal(id: &'static str, earned: bool, place: &'static str) -> Element {
    let Some(kind) = kind_by_id(id) else {
        return rsx! {};
    };
    let uid = format!("medal-{place}-{id}");
    let state_class = if earned {
        "badge-medal earned"
    } else {
        "badge-medal locked"
    };
    // Only an earned medal takes its colour. An inline --badge would beat the
    // locked rule in app.css and draw a locked medal in full colour.
    let colour = if earned {
        badge_style(kind)
    } else {
        String::new()
    };
    let paths = if earned { icon_paths(kind.icon) } else { LOCK };
    rsx! {
        svg {
            class: "{state_class}",
            style: "{colour}",
            view_box: "0 0 100 100",
            "aria-hidden": "true",
            defs {
                linearGradient { id: "{uid}-rim", x1: "0", y1: "0", x2: "0", y2: "1",
                    stop { class: "medal-rim-light", offset: "0" }
                    stop { class: "medal-rim-mid", offset: "0.5" }
                    stop { class: "medal-rim-deep", offset: "1" }
                }
                radialGradient { id: "{uid}-face", cx: "50%", cy: "30%", r: "80%",
                    stop { class: "medal-face-top", offset: "0" }
                    stop { class: "medal-face-bottom", offset: "1" }
                }
                clipPath { id: "{uid}-clip", path { d: ARCH } }
            }
            path { d: ARCH, fill: "url(#{uid}-rim)" }
            path { class: "medal-face", d: ARCH_FACE, fill: "url(#{uid}-face)" }
            path { class: "medal-base", d: "M30 94h40" }
            if earned {
                circle { class: "medal-gleam", cx: "50", cy: "26", r: "3" }
                g { clip_path: "url(#{uid}-clip)",
                    rect { class: "medal-shine", x: "30", y: "-20", width: "14", height: "140" }
                }
            }
            g { class: "medal-icon", transform: "translate(36 41) scale(1.17)",
                for d in paths.iter() {
                    path { d: "{d}" }
                }
            }
        }
    }
}

/// The badge vault on the Streak and badges page: every badge, or only the
/// earned ones, with progress toward each.
#[component]
pub fn BadgeVault() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut only_earned = use_signal(|| false);
    let BadgeReplay(mut replay) = use_context::<BadgeReplay>();
    let badges = state.read().badges();
    let earned_count = badges.iter().filter(|badge| badge.earned()).count();
    let shown: Vec<Badge> = badges
        .iter()
        .filter(|badge| !only_earned() || badge.earned())
        .copied()
        .collect();
    let count = i18n.t_with(
        "badges-earned-count",
        &[
            ("earned", FluentValue::from(earned_count)),
            ("total", FluentValue::from(badges.len())),
        ],
    );

    rsx! {
        section { class: "badge-vault", aria_labelledby: "badges-title",
            div { class: "badge-vault-head",
                h2 { id: "badges-title", class: "streak-section-title", {i18n.t("badges-title")} }
                span { class: "badge-vault-count", "{count}" }
            }
            div { class: "badge-filter",
                button {
                    class: "choice-chip",
                    r#type: "button",
                    aria_pressed: "{!only_earned()}",
                    onclick: move |_| only_earned.set(false),
                    {i18n.t("badges-all")}
                }
                button {
                    class: "choice-chip",
                    r#type: "button",
                    aria_pressed: "{only_earned()}",
                    onclick: move |_| only_earned.set(true),
                    {i18n.t("badges-earned")}
                }
            }
            if shown.is_empty() {
                p { class: "streak-line", {i18n.t("badges-none-earned")} }
            } else {
                ul { class: "badge-grid",
                    for badge in shown {
                        BadgeTile { key: "{badge.kind.id}", badge, on_open: move |id| replay.set(Some(id)) }
                    }
                }
            }
        }
    }
}

#[component]
fn BadgeTile(badge: Badge, on_open: EventHandler<&'static str>) -> Element {
    let i18n = use_i18n();
    let kind = badge.kind;
    let name = i18n.t(&name_key(kind));
    let line = i18n.t(&line_key(kind));
    let status = match badge.earned_on {
        Some(day) => earned_on_text(&i18n, day),
        None => i18n.t_with(
            "badge-progress",
            &[
                ("have", FluentValue::from(badge.have)),
                ("need", FluentValue::from(badge.need)),
            ],
        ),
    };
    let width = badge
        .have
        .min(badge.need)
        .saturating_mul(100)
        .checked_div(badge.need)
        .unwrap_or(0);
    let label = format!("{name}. {line}. {status}");
    rsx! {
        li { class: "badge-tile",
            if badge.earned() {
                button {
                    r#type: "button",
                    id: tile_button_id(kind.id),
                    class: "badge-tile-body",
                    aria_label: "{label}",
                    onclick: move |_| on_open.call(kind.id),
                    BadgeMedal { id: kind.id, earned: true, place: "vault" }
                    span { class: "badge-tile-name", "{name}" }
                    span { class: "badge-tile-status", "{status}" }
                }
            } else {
                div { class: "badge-tile-body", aria_label: "{label}", role: "img",
                    BadgeMedal { id: kind.id, earned: false, place: "vault" }
                    span { class: "badge-tile-name", "{name}" }
                    span { class: "badge-tile-line", "{line}" }
                    span { class: "badge-progress", "aria-hidden": "true",
                        span { class: "badge-progress-fill", style: "width: {width}%" }
                    }
                    span { class: "badge-tile-status", "{status}" }
                }
            }
        }
    }
}

/// The three newest badges, on the Reports card.
#[component]
pub fn RecentBadges() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let latest = recent(&state.read().badges(), 3);
    if latest.is_empty() {
        return rsx! {};
    }
    rsx! {
        span { class: "recent-badges", aria_label: i18n.t("badges-recent"), role: "img",
            for badge in latest {
                span { key: "{badge.kind.id}", class: "recent-badge", title: i18n.t(&name_key(badge.kind)),
                    BadgeMedal { id: badge.kind.id, earned: true, place: "card" }
                }
            }
        }
    }
}

/// The badge whose moment is open again from the vault. The shell owns it,
/// so a replay and a new award never open together; the watched view keeps
/// its own, so a watched medal never opens over the watcher's app.
#[derive(Clone, Copy)]
pub struct BadgeReplay(pub Signal<Option<&'static str>>);

/// Closes a replay when the page leaves Streak, as after Back or an account
/// switch. Called where the replay lives, which stays on the page even when
/// a note dialog takes the moment's place.
pub fn use_replay_closes_off_streak(replay: Signal<Option<&'static str>>, state: Signal<AppState>) {
    let mut replay = replay;
    use_effect(move || {
        if replay().is_some() && state.read().screen != Screen::Streak {
            replay.set(None);
        }
    });
}

/// A badge opened again from the vault, shown only on the Streak page.
#[component]
pub fn ReplayMoment() -> Element {
    let BadgeReplay(mut replay) = use_context::<BadgeReplay>();
    let state = use_context::<Signal<AppState>>();
    let on_streak = state.read().screen == Screen::Streak;
    let Some(id) = replay().filter(|_| on_streak) else {
        return rsx! {};
    };
    rsx! {
        BadgeMoment {
            key: "replay-{id}",
            id,
            fresh: false,
            on_close: move |_| {
                replay.set(None);
                // Back to the medal that opened it, for keyboard users.
                crate::platform::focus_element(&tile_button_id(id));
            },
        }
    }
}

/// The id of the moment's modal dialog.
const MOMENT_ID: &str = "badge-moment-shade";

/// Where focus goes when the control that opened a moment has left the page.
pub const FOCUS_FALLBACK: &str = "main-content";

/// The earn moment: rays, sparks and a glow, none of it under
/// `prefers-reduced-motion`. `fresh` is a badge just earned; otherwise the
/// owner opened an earned badge from the vault. A native modal dialog, so
/// the page behind takes no clicks or keys while it is open, and focus goes
/// back where it was when it closes.
#[component]
pub fn BadgeMoment(id: &'static str, fresh: bool, on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    use_hook(crate::platform::remember_focus);
    use_effect(|| crate::platform::show_modal(MOMENT_ID));
    // Gone without a close, as when the records change under it: drop the
    // remembered control so a later moment never focuses a stale one.
    use_drop(crate::platform::forget_focus);
    // Escape can reach both the key handler and the dialog's cancel event,
    // so the moment closes once.
    let closed = use_signal(|| false);
    let close = move || {
        let mut closed = closed;
        if *closed.peek() {
            return;
        }
        closed.set(true);
        crate::platform::close_modal(MOMENT_ID);
        crate::platform::restore_focus(FOCUS_FALLBACK);
        on_close.call(());
    };
    let Some(kind) = kind_by_id(id) else {
        return rsx! {};
    };
    let name = i18n.t(&name_key(kind));
    let line = i18n.t(&line_key(kind));
    let colour = badge_style(kind);
    let sparks: Vec<String> = (0..SPARKS).map(spark_style).collect();
    rsx! {
        dialog {
            id: MOMENT_ID,
            class: "badge-moment-shade",
            aria_labelledby: "badge-moment-name",
            // A tap on the shade around the panel closes it.
            onclick: move |_| close(),
            // Escape closes a modal dialog even before a key reaches the
            // panel; this keeps the app's open state in step.
            oncancel: move |event| {
                event.prevent_default();
                close();
            },
            div {
                id: "badge-moment",
                class: "badge-moment",
                style: "{colour}",
                onclick: move |event| event.stop_propagation(),
                onkeydown: move |event| {
                    // The moment handles its keys, not the screen behind it.
                    event.stop_propagation();
                    if event.key() == Key::Escape {
                        event.prevent_default();
                        close();
                    } else if event.key() == Key::Tab {
                        // The close button is the only control, so Tab
                        // keeps focus on it rather than the page behind.
                        event.prevent_default();
                    }
                },
                div { class: "badge-burst",
                    span { class: "badge-rays", "aria-hidden": "true" }
                    for (index, style) in sparks.into_iter().enumerate() {
                        i { key: "{index}", class: "badge-spark", style: "{style}", "aria-hidden": "true" }
                    }
                    BadgeMedal { id, earned: true, place: "moment" }
                }
                if fresh {
                    p { class: "badge-moment-kicker", {i18n.t("badge-moment-title")} }
                }
                h2 { id: "badge-moment-name", class: "badge-moment-name", "{name}" }
                p { class: "badge-moment-line", "{line}" }
                button {
                    r#type: "button",
                    class: "primary-button",
                    // autofocus does nothing on an element added after load.
                    onmounted: move |event| async move {
                        let _ = event.set_focus(true).await;
                    },
                    onclick: move |_| close(),
                    {i18n.t(if fresh { "badge-moment-close" } else { "badge-moment-done" })}
                }
            }
        }
    }
}

/// Where one spark flies to, and when it leaves.
fn spark_style(index: usize) -> String {
    let count = u32::try_from(SPARKS).unwrap_or(1);
    let step = u32::try_from(index).unwrap_or(0);
    let angle = f64::from(step) / f64::from(count) * std::f64::consts::TAU;
    let reach = 95.0 + f64::from(step % 3) * 18.0;
    let delay = 0.3 + f64::from(step % 4) * 0.06;
    format!(
        "--x: {:.0}px; --y: {:.0}px; animation-delay: {delay:.2}s",
        angle.cos() * reach,
        angle.sin() * reach
    )
}

#[cfg(test)]
mod tests {
    use werdy_core::{BADGES, Badge, WerdyDay};

    use super::{icon_paths, line_key, name_key, recent, spark_style};

    fn earned(index: usize, day: Option<WerdyDay>) -> Badge {
        Badge {
            kind: &BADGES[index],
            have: 1,
            need: 1,
            earned_on: day,
        }
    }

    #[test]
    fn every_badge_has_a_colour_token_that_tokens_css_defines() {
        let tokens = include_str!("../../assets/tokens.css");
        for kind in &werdy_core::BADGES {
            let (_, token) = super::BADGE_COLOURS
                .iter()
                .find(|(id, _)| *id == kind.id)
                .unwrap_or_else(|| panic!("no colour for badge {}", kind.id));
            assert!(tokens.contains(&format!("--{token}:")), "{token} missing");
            assert_eq!(super::badge_style(kind), format!("--badge: var(--{token})"));
        }
        assert_eq!(super::BADGE_COLOURS.len(), werdy_core::BADGES.len());
    }

    #[test]
    fn every_badge_has_its_name_and_line_in_both_languages() {
        let texts = crate::i18n::Texts::load();
        for kind in &BADGES {
            for language in [
                crate::i18n::Language::Arabic,
                crate::i18n::Language::English,
            ] {
                for key in [name_key(kind), line_key(kind)] {
                    let text = texts.get(language, &key, &[]);
                    assert_ne!(text, key, "{key} is missing");
                    assert!(!text.is_empty());
                }
            }
            assert!(!icon_paths(kind.icon).is_empty());
        }
    }

    #[test]
    fn recent_badges_are_the_newest_three_earned() -> Result<(), werdy_core::Error> {
        let day = |number| WerdyDay::new(2026, 12, number);
        let list = vec![
            earned(0, Some(day(1)?)),
            earned(1, Some(day(7)?)),
            earned(2, None),
            earned(5, Some(day(3)?)),
            earned(6, Some(day(9)?)),
        ];
        let ids: Vec<_> = recent(&list, 3).iter().map(|badge| badge.kind.id).collect();
        assert_eq!(ids, ["jamaah-five-7", "record-7", "ramadan"]);
        Ok(())
    }

    /// Renders a replay of record-3 with the app on `screen`.
    #[allow(clippy::unwrap_used)]
    fn rendered_replay(screen: crate::state::Screen) -> String {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_store::MemoryStore;

        use crate::state::AppState;

        #[component]
        fn Harness(screen: crate::state::Screen) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 11, 20).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = "en".to_owned();
                app.screen = screen;
                app
            });
            use_context_provider(|| state);
            let replay = use_signal(|| Some("record-3"));
            use_context_provider(|| super::BadgeReplay(replay));
            rsx! { super::ReplayMoment {} }
        }
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { screen });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn a_replay_is_a_modal_dialog_only_on_the_streak_page() {
        let html = rendered_replay(crate::state::Screen::Streak);
        assert!(html.contains("<dialog"), "{html}");
        assert!(html.contains("badge-moment-shade"), "{html}");
        assert!(
            html.contains("aria-labelledby=\"badge-moment-name\""),
            "{html}"
        );
        assert_eq!(html.matches("<button").count(), 1, "one control: {html}");

        let html = rendered_replay(crate::state::Screen::Sheet);
        assert!(!html.contains("<dialog"), "{html}");
    }

    #[allow(clippy::unwrap_used)]
    fn rendered_vault() -> String {
        use std::rc::Rc;

        use dioxus::prelude::*;
        use werdy_core::{Mark, MarkEntry};
        use werdy_store::{MemoryStore, Store};

        use crate::state::AppState;
        use crate::ui::context::Actions;

        #[component]
        fn Harness() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let today = WerdyDay::new(2026, 11, 20).unwrap();
                let first = WerdyDay::new(2026, 11, 18).unwrap();
                let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
                app.data.settings.language = "en".to_owned();
                app.toggle_set("five_prayers").unwrap();
                for deed in &mut app.data.deeds {
                    let rule = deed.rule_on(today).cloned().unwrap();
                    *deed = werdy_core::Deed::new(deed.id, first, rule);
                }
                let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
                let mut on = first;
                while on <= today {
                    for id in &ids {
                        app.data
                            .marks
                            .insert((*id, on), MarkEntry::new(Mark::Done, on));
                    }
                    on = on.next().unwrap();
                }
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            use_context_provider(|| crate::ui::badges::BadgeReplay(Signal::new(None)));
            rsx! {
                super::BadgeVault {}
                super::RecentBadges {}
            }
        }
        let mut dom = VirtualDom::new(Harness);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn the_vault_shows_every_badge_with_progress_and_the_card_the_newest() {
        let html = rendered_vault();
        assert!(html.contains("1 of 8 earned"), "{html}");
        assert_eq!(html.matches("class=\"badge-tile\"").count(), 8);
        assert!(html.contains("Steady step"));
        assert!(html.contains("Earned on 20 November"));
        assert!(
            html.contains("3 of 7"),
            "the 7 day badge shows the best streak"
        );
        assert!(html.contains("badge-medal earned"));
        assert!(html.contains("badge-medal locked"));
        // A locked medal sets no colour of its own, so the locked grey wins.
        assert!(html.contains("class=\"badge-medal earned\" style=\"--badge"));
        assert!(
            !html.contains("class=\"badge-medal locked\" style=\"--badge"),
            "{html}"
        );
        assert!(html.contains("aria-label=\"Your newest badges\""));
    }

    #[test]
    fn sparks_fly_out_in_a_circle() {
        assert_eq!(
            spark_style(0),
            "--x: 95px; --y: 0px; animation-delay: 0.30s"
        );
        assert!(spark_style(7).starts_with("--x: -"));
    }
}
