//! Today card with counts, compact 7 day phone ribbon, and save status banner.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Band, SeriesEntry, TodaySummary, Weekday, WerdyDay};

use super::context::{I18n, use_actions, use_i18n};
use super::header::weekday_key;
use super::reports::Series;
use crate::state::{AppState, SaveStatus, Screen};

/// One line for the day on screen: counts, a thin bar and, on a finished day,
/// the score.
#[component]
pub fn TodayCard() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let (summary, score, is_today, note_late) = {
        let state = state.read();
        let notes = state.note_signs(state.viewing);
        (
            state.summary(),
            state.viewing_score(),
            state.is_today(),
            notes.late,
        )
    };
    let title_key = if is_today {
        "summary-title-today"
    } else {
        "summary-title-past"
    };
    let (line_key, last) = if is_today {
        ("summary-line-today", summary.open)
    } else {
        ("summary-line-past", summary.missed)
    };
    let line = i18n.t_with(
        line_key,
        &[
            ("done", FluentValue::from(summary.done)),
            ("partial", FluentValue::from(summary.partial)),
            ("last", FluentValue::from(last)),
        ],
    );
    let [done, partial, missed] = bar_shares(&summary);

    rsx! {
        aside { class: "today-card",
            div { class: "today-line",
                h2 { class: "today-title", {i18n.t(title_key)} }
                p { class: "today-counts", "{line}" }
                if note_late { span { class: "late-sign", aria_label: i18n.t("mark-added-later"), {i18n.t("mark-added-later")} } }
                match score {
                    Ok(Some(score)) => rsx! {
                        if let Some(percent) = score.percent {
                            p { class: "today-score", {i18n.t_with("summary-score", &[("percent", FluentValue::from(percent))])} }
                        }
                    },
                    Err(_) => rsx! { p { class: "editor-error", role: "alert", {i18n.t("summary-score-error")} } },
                    Ok(None) => rsx! {},
                }
            }
            div { class: "today-bar", "aria-hidden": "true",
                span { "data-kind": "done", style: "inline-size: {done}%" }
                span { "data-kind": "partial", style: "inline-size: {partial}%" }
                span { "data-kind": "missed", style: "inline-size: {missed}%" }
            }
            WeekRibbon {}
            if is_today {
                p { class: "sr-only", {i18n.t("summary-in-progress")} }
            }
        }
    }
}

/// Visual score band for one day in the compact 7 day phone ribbon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RibbonBand {
    Done,
    Partial,
    Missed,
    Open,
}

impl RibbonBand {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Done => "done",
            Self::Partial => "partial",
            Self::Missed => "missed",
            Self::Open => "open",
        }
    }
}

/// One tappable day cell in the compact 7 day phone ribbon.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RibbonDay {
    pub day: WerdyDay,
    pub day_number: u8,
    pub weekday: Weekday,
    pub band: RibbonBand,
    pub percent: Option<u8>,
    pub is_today: bool,
    pub is_selected: bool,
}

/// Builds up to 7 cells for the phone mini ribbon: the last 6 finished days
/// from the weekly report series followed by today (always open until finished).
pub fn ribbon_days(series: &[SeriesEntry], today: WerdyDay, viewing: WerdyDay) -> Vec<RibbonDay> {
    let finished: Vec<_> = series
        .iter()
        .filter_map(|entry| match *entry {
            SeriesEntry::Day { day, score, band } => Some((day, score.percent, band)),
            SeriesEntry::Month { .. } => None,
        })
        .collect();
    let start = finished.len().saturating_sub(6);
    let mut days: Vec<RibbonDay> = finished[start..]
        .iter()
        .map(|&(day, percent, band)| {
            let (_, _, day_number) = day.date_parts();
            RibbonDay {
                day,
                day_number,
                weekday: day.weekday(),
                band: match band {
                    Some(Band::Good) => RibbonBand::Done,
                    Some(Band::Mid) => RibbonBand::Partial,
                    Some(Band::Low) => RibbonBand::Missed,
                    None => RibbonBand::Open,
                },
                percent,
                is_today: false,
                is_selected: day == viewing,
            }
        })
        .collect();
    let (_, _, today_number) = today.date_parts();
    days.push(RibbonDay {
        day: today,
        day_number: today_number,
        weekday: today.weekday(),
        band: RibbonBand::Open,
        percent: None,
        is_today: true,
        is_selected: today == viewing,
    });
    days
}

pub(super) fn short_weekday_key(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "weekday-short-monday",
        Weekday::Tuesday => "weekday-short-tuesday",
        Weekday::Wednesday => "weekday-short-wednesday",
        Weekday::Thursday => "weekday-short-thursday",
        Weekday::Friday => "weekday-short-friday",
        Weekday::Saturday => "weekday-short-saturday",
        Weekday::Sunday => "weekday-short-sunday",
    }
}

fn ribbon_day_label(i18n: &I18n, item: &RibbonDay) -> String {
    let weekday = i18n.t(weekday_key(item.weekday));
    let day = i18n.num(item.day_number);
    if item.is_today {
        return i18n.t_with(
            "week-ribbon-today",
            &[
                ("weekday", FluentValue::from(weekday)),
                ("day", FluentValue::from(day)),
            ],
        );
    }
    if let Some(percent) = item.percent {
        i18n.t_with(
            "week-ribbon-day-score",
            &[
                ("weekday", FluentValue::from(weekday)),
                ("day", FluentValue::from(day)),
                ("percent", FluentValue::from(percent)),
            ],
        )
    } else {
        i18n.t_with(
            "week-ribbon-day-open",
            &[
                ("weekday", FluentValue::from(weekday)),
                ("day", FluentValue::from(day)),
            ],
        )
    }
}

/// Compact tappable 7 day mini ribbon shown on phones inside the today card.
/// On wide screens CSS hides it because WeekCard appears right below.
#[component]
pub fn WeekRibbon() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let (report, today, viewing) = {
        let app = state.read();
        (app.recent_week(), app.today, app.viewing)
    };
    let Ok(report) = report else {
        return rsx! {};
    };
    let days = ribbon_days(&report.series, today, viewing);

    rsx! {
        nav {
            class: "week-ribbon-mobile",
            aria_label: i18n.t("summary-last-week"),
            for item in days {
                {
                    let target_day = item.day;
                    let label = ribbon_day_label(&i18n, &item);
                    let short_day = i18n.t(short_weekday_key(item.weekday));
                    let num = i18n.num(item.day_number);
                    rsx! {
                        button {
                            key: "{target_day:?}",
                            r#type: "button",
                            class: if item.is_selected { "week-ribbon-day active" } else { "week-ribbon-day" },
                            "data-band": item.band.as_str(),
                            "data-today": if item.is_today { "true" } else { "false" },
                            aria_current: if item.is_selected { "date" } else { "false" },
                            aria_label: label.clone(),
                            title: label,
                            onclick: move |_| actions.view(move |app| app.select_day(target_day)),
                            span { class: "week-ribbon-weekday", "{short_day}" }
                            span { class: "week-ribbon-num", "{num}" }
                            span { class: "week-ribbon-dot", aria_hidden: "true" }
                        }
                    }
                }
            }
        }
    }
}

/// Done, partial and missed as percents of all due deeds, for the bar. The
/// rest of the bar is open deeds.
fn bar_shares(summary: &TodaySummary) -> [f64; 3] {
    let total = summary.done + summary.partial + summary.open + summary.missed;
    if total == 0 {
        return [0.0; 3];
    }
    let share = |count: usize| count as f64 * 100.0 / total as f64;
    [
        share(summary.done),
        share(summary.partial),
        share(summary.missed),
    ]
}

/// Finished days from the latest week, using the same scored cells as reports.
#[component]
pub fn WeekCard() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let report = state.read().recent_week();

    rsx! {
        section { class: "week-card report-card",
            h2 { class: "card-title", {i18n.t("summary-last-week")} }
            match report {
                Ok(report) => rsx! {
                    if let Some(percent) = report.overall.percent {
                        p { class: "card-note", {i18n.t_with("reports-percent", &[("percent", FluentValue::from(percent))])} }
                    }
                    Series {
                        entries: report.series.clone(),
                        noted_days: report.noted_days.clone(),
                        late_noted_days: report.late_noted_days.clone(),
                        show_today: true,
                    }
                },
                Err(_) => rsx! { p { class: "editor-error", role: "alert", {i18n.t("reports-error")} } },
            }
            button { class: "report-link", onclick: move |_| actions.view(|state| state.show_screen(Screen::Reports)),
                {i18n.t("summary-open-reports")}
            }
        }
    }
}

/// Shows a short line when saving failed or saved data could not be read.
#[component]
pub fn StatusBanner() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let key = match state.read().save_status {
        SaveStatus::Saved => return rsx! {},
        SaveStatus::SaveFailed => "store-save-failed",
        SaveStatus::LoadFailed => "store-load-failed",
        SaveStatus::DateFailed => "app-date-failed",
    };

    rsx! {
        p { class: "status-banner", role: "alert", {i18n.t(key)} }
    }
}

#[cfg(test)]
mod render_counts;

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::{Band, Score, ScoreValue, SeriesEntry, TodaySummary, WerdyDay};
    use werdy_store::{MemoryStore, Store};

    use super::{RibbonBand, TodayCard, bar_shares, ribbon_days};
    use crate::state::AppState;
    use crate::ui::context::Actions;

    #[test]
    fn the_bar_splits_the_day_into_done_partial_and_missed_shares() {
        // 2 done, 1 partial, 4 open and 1 missed out of 8 due deeds.
        let summary = TodaySummary {
            done: 2,
            partial: 1,
            open: 4,
            missed: 1,
        };
        assert_eq!(bar_shares(&summary), [25.0, 12.5, 12.5]);
        let empty = TodaySummary {
            done: 0,
            partial: 0,
            open: 0,
            missed: 0,
        };
        assert_eq!(bar_shares(&empty), [0.0, 0.0, 0.0]);
    }

    fn day_entry(day: WerdyDay, percent: Option<u8>, band: Option<Band>) -> SeriesEntry {
        SeriesEntry::Day {
            day,
            score: Score {
                due: usize::from(percent.is_some()),
                earned: ScoreValue::ZERO,
                percent,
            },
            band,
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn ribbon_days_takes_six_finished_days_plus_today_with_band_mapping() {
        let today = WerdyDay::new(2026, 12, 9).unwrap();
        let viewing = WerdyDay::new(2026, 12, 6).unwrap();
        let series = vec![
            day_entry(
                WerdyDay::new(2026, 12, 2).unwrap(),
                Some(10),
                Some(Band::Low),
            ),
            day_entry(
                WerdyDay::new(2026, 12, 3).unwrap(),
                Some(90),
                Some(Band::Good),
            ),
            day_entry(
                WerdyDay::new(2026, 12, 4).unwrap(),
                Some(65),
                Some(Band::Mid),
            ),
            day_entry(
                WerdyDay::new(2026, 12, 5).unwrap(),
                Some(30),
                Some(Band::Low),
            ),
            day_entry(WerdyDay::new(2026, 12, 6).unwrap(), None, None),
            day_entry(
                WerdyDay::new(2026, 12, 7).unwrap(),
                Some(85),
                Some(Band::Good),
            ),
            day_entry(
                WerdyDay::new(2026, 12, 8).unwrap(),
                Some(50),
                Some(Band::Mid),
            ),
        ];
        let days = ribbon_days(&series, today, viewing);
        assert_eq!(days.len(), 7);
        assert_eq!(days[0].day, WerdyDay::new(2026, 12, 3).unwrap());
        assert_eq!(days[0].band, RibbonBand::Done);
        assert_eq!(days[1].band, RibbonBand::Partial);
        assert_eq!(days[2].band, RibbonBand::Missed);
        assert_eq!(days[3].band, RibbonBand::Open);
        assert!(days[3].is_selected);
        assert_eq!(days[6].day, today);
        assert!(days[6].is_today);
        assert_eq!(days[6].band, RibbonBand::Open);
        assert_eq!(days[6].percent, None);
        assert!(!days[6].is_selected);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn ribbon_days_handles_empty_series_without_panicking() {
        let today = WerdyDay::new(2026, 12, 9).unwrap();
        let days = ribbon_days(&[], today, today);
        assert_eq!(days.len(), 1);
        assert!(days[0].is_today);
        assert!(days[0].is_selected);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn today_card_renders_tappable_seven_day_mobile_ribbon_with_aria_current() {
        fn root() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let today = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| {
                let mut app = AppState::start(store.as_ref(), today, Vec::new());
                app.data.settings.language = "en".into();
                app
            });
            let store_signal = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store_signal));
            rsx! { TodayCard {} }
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("class=\"week-ribbon-mobile\""));
        assert_eq!(html.matches("week-ribbon-day").count(), 7);
        assert_eq!(html.matches("aria-current=\"date\"").count(), 1);
        assert!(html.contains("class=\"week-ribbon-day active\""));
        assert!(html.contains("data-band=\"open\""));
    }

    /// The week card keeps both today labels; CSS shows the short one on the
    /// compact card (see `style_check`).
    #[test]
    #[allow(clippy::unwrap_used)]
    fn week_card_renders_the_short_today_label_next_to_the_long_one() {
        fn root() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let today = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| {
                let mut app = AppState::start(store.as_ref(), today, Vec::new());
                app.data.settings.language = "en".into();
                app
            });
            let store_signal = use_signal(|| store);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store_signal));
            rsx! { super::WeekCard {} }
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "");
        assert!(
            html.contains(
                "<span class=\"report-today-label\">Today, in progress</span><span class=\"report-today-compact\">Today</span>"
            ),
            "{html}"
        );
    }
}
