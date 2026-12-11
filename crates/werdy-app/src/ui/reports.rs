//! Reports screen. Core supplies every score and due day.

use std::collections::BTreeSet;
use std::rc::Rc;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{
    Band, DayDot, DeedId, DeedRank, GridStep, MarkSplit, Period, PrayerDay, Report, ReportLead,
    Score, ScoreBands, SeriesEntry, SlotDeed, SlotKey, SunnahSource, WerdyDay, before_logging,
    categories_weakest_first, deed_split, first_marked_day, grid_layout, habit_scores,
    nothing_logged, percent_change, pooled_score, prayer_column_scores, prayer_grid, prayer_split,
    ranked_deeds, report_lead, sunnah_score,
};
use werdy_store::DeedName;

use super::context::{I18n, use_actions, use_i18n};
use super::icons::{CheckIcon, ChevronBack, ChevronForward, CrossIcon, HalfIcon, LineIcon, line};
use super::logged_on_time::LoggedOnTime;
use super::prayer_icon::PrayerIcon;
use crate::starter::{fard_prayer_sources, habit_sources, sunnah_other_sources, sunnah_sources};
use crate::state::{AppState, Screen};

const PERIODS: [(Period, &str); 5] = [
    (Period::ThreeDays, "reports-three-days"),
    (Period::Week, "reports-week"),
    (Period::Month, "reports-month"),
    (Period::SixMonths, "reports-six-months"),
    (Period::Year, "reports-year"),
];

/// Deeds in each of the weakest and strongest lists.
const RANKED_DEEDS: usize = 3;

/// Full report, computed before any score is shown.
#[component]
pub fn ReportsScreen() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let streak_shown = state.read().streak_shown();
    let (report, period, steps_back, prayer_ids, first_marked) = {
        let state = state.read();
        (
            state.report(),
            state.report_period,
            state.report_steps_back,
            Rc::new(prayer_deeds(&state.data)),
            first_marked_day(state.data.marks.keys().map(|(_, day)| *day)),
        )
    };

    rsx! {
        section { class: "reports",
            ReportHeader { period, steps_back, range: report.as_ref().ok().and_then(|report|
                report.days.first().copied().zip(report.days.last().copied())) }
            if streak_shown { super::streak::StreakCard {} }
            match report {
                Ok(report) if report.overall.due == 0 => rsx! {
                    section { class: "report-surface report-empty",
                        p { {i18n.t("reports-empty")} }
                        TodayLink {}
                    }
                },
                Ok(report) => {
                    let prayers_first = prayer_ids.iter().any(|id| report.per_deed_days.contains_key(id) || report.not_due.contains(id));
                    let report = Rc::new(report);
                    let fresh = nothing_logged(&report.days, first_marked);
                    rsx! {
                        nav { class: "report-contents", aria_label: i18n.t("reports-contents"),
                            if prayers_first {
                                ReportJump { target: "report-prayer-section", label: "reports-prayer-section", icon: line::MOON }
                            }
                            ReportJump { target: "report-overview", label: "reports-overview", icon: line::CHART }
                            ReportJump { target: "report-deed-section", label: "reports-deeds", icon: line::CHECKLIST }
                        }
                        if prayers_first {
                            section { class: "report-surface report-prayers-first", id: "report-prayer-section", tabindex: "-1", aria_label: i18n.t("reports-prayer-section"),
                                PrayersBlock { report: Rc::clone(&report), first_marked }
                                SunnahBlock { report: Rc::clone(&report), fresh }
                            }
                        }
                        div { class: "report-layout",
                            section { class: "report-surface", id: "report-overview", tabindex: "-1", aria_label: i18n.t("reports-overview"),
                                Headline { report: Rc::clone(&report), steps_back, fresh }
                                DaysBlock { report: Rc::clone(&report), show_today: steps_back == 0 }
                                LoggedOnTime { report: Rc::clone(&report) }
                            }
                            section { class: "report-surface", id: "report-deed-section", tabindex: "-1", aria_label: i18n.t("reports-deeds"),
                                RestTiles { report: Rc::clone(&report), first_marked, skip: prayer_ids }
                                if !fresh { RankedBlock { report: Rc::clone(&report) } }
                                if !fresh { SlotBlock { key: "{period:?}-{steps_back}", report: Rc::clone(&report) } }
                                if !fresh { HabitBlock { key: "habit-{period:?}-{steps_back}", report: Rc::clone(&report) } }
                                CategorySplit { report: Rc::clone(&report) }
                                NotDue { report }
                            }
                        }
                    }
                },
                Err(_) => rsx! { p { class: "status-banner", role: "alert", {i18n.t("reports-error")} } },
            }
        }
    }
}

/// Move keyboard focus with the scroll, keeping the browser Back button
/// available for leaving the app or returning from Settings.
#[component]
fn ReportJump(target: &'static str, label: &'static str, icon: &'static str) -> Element {
    let i18n = use_i18n();
    rsx! {
        button { aria_controls: target, onclick: move |_| {
            let _ = document::eval(&format!(
                "const section = document.getElementById('{target}'); section?.focus({{preventScroll:true}}); section?.scrollIntoView({{block:'start'}})"
            ));
        },
            LineIcon { path: icon }
            {i18n.t(label)}
        }
    }
}

#[component]
fn ReportHeader(period: Period, steps_back: usize, range: Option<(WerdyDay, WerdyDay)>) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let range = range.map(|(first, last)| range_text(&i18n, first, last));

    rsx! {
        header { class: "report-header",
            h1 { class: "day-title", {i18n.t("reports-title")} }
            div { class: "period-chips", role: "group", aria_label: i18n.t("reports-periods"),
                for (choice, key) in PERIODS {
                    button { key: "{key}", class: "period-chip", aria_pressed: period == choice,
                        onclick: move |_| actions.view(|state| state.select_report_period(choice)),
                        {i18n.t(key)}
                    }
                }
            }
            div { class: "period-nav",
                button { class: "icon-button", aria_label: i18n.t("reports-previous"),
                    onclick: move |_| actions.view(AppState::show_previous_period), ChevronBack {}
                }
                div { class: "period-dates",
                    if let Some(range) = range { span { "{range}" } }
                    if steps_back == 0 { small { {i18n.t("reports-until-yesterday")} } }
                }
                button { class: "icon-button", aria_label: i18n.t("reports-next"), disabled: steps_back == 0,
                    onclick: move |_| actions.view(AppState::show_next_period), ChevronForward {}
                }
            }
        }
    }
}

fn range_text(i18n: &I18n, first: WerdyDay, last: WerdyDay) -> String {
    let (start_year, start_month, start_day) = first.date_parts();
    let (end_year, end_month, end_day) = last.date_parts();
    i18n.t_with(
        "reports-range",
        &[
            ("startDay", FluentValue::from(start_day)),
            (
                "startMonth",
                FluentValue::from(i18n.t(&format!("month-{start_month}"))),
            ),
            ("startYear", FluentValue::from(i18n.num(start_year))),
            ("endDay", FluentValue::from(end_day)),
            (
                "endMonth",
                FluentValue::from(i18n.t(&format!("month-{end_month}"))),
            ),
            ("endYear", FluentValue::from(i18n.num(end_year))),
        ],
    )
}

/// The period's percent, its change from the previous period, and today.
#[component]
fn Headline(report: Rc<Report>, steps_back: usize, fresh: bool) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let today_counts = (steps_back == 0).then(|| state.read().summary_today());
    let lead = match report_lead(&report) {
        ReportLead::MostMissed(id) => i18n.t_with(
            "reports-lead-missed",
            &[(
                "deed",
                FluentValue::from(deed_name(&state.read(), &i18n, id)),
            )],
        ),
        ReportLead::AllDone => i18n.t("reports-lead-all-done"),
        ReportLead::Empty => i18n.t("reports-empty"),
    };
    let due = i18n.t_with(
        "reports-score-due",
        &[("due", FluentValue::from(report.overall.due))],
    );
    let change =
        (!fresh).then(|| change_line(&i18n, &report.overall, state.read().previous_report_score()));

    rsx! {
        section { class: "report-block report-headline",
            div { class: "report-score-line",
                if fresh {
                    strong { class: "report-score-fresh", {i18n.t("reports-nothing-logged")} }
                } else if let Some(percent) = report.overall.percent {
                    strong { class: "report-score", "data-band": band_name(Some(report.bands.band(percent))),
                        {percent_text(&i18n, percent)}
                    }
                }
                span { class: "report-muted", "{due}" }
            }
            if let Some((trend, change)) = change {
                p { class: "report-change", "data-trend": trend,
                    if let Some(sign) = trend_sign(trend) { span { aria_hidden: "true", "{sign} " } }
                    "{change}"
                }
                p { class: "report-lead", "{lead}" }
            } else {
                p { class: "report-muted", {i18n.t("reports-nothing-logged-hint")} }
            }
            if let Some(today_counts) = today_counts {
                div { class: "report-today-line",
                    span { {i18n.t("reports-today")} }
                    span { {i18n.t_with("reports-today-counts", &[
                        ("done", FluentValue::from(today_counts.done)),
                        ("partial", FluentValue::from(today_counts.partial)),
                        ("open", FluentValue::from(today_counts.open)),
                        ("missed", FluentValue::from(today_counts.missed)),
                    ])} }
                    TodayLink {}
                }
            }
        }
    }
}

/// Trend name and text for the change from the previous period.
fn change_line(
    i18n: &I18n,
    current: &Score,
    previous: Result<Score, werdy_core::Error>,
) -> (&'static str, String) {
    let Ok(previous) = previous else {
        return ("none", i18n.t("reports-previous-unavailable"));
    };
    let (Some(before), Some(points)) = (previous.percent, percent_change(current, &previous))
    else {
        return ("none", i18n.t("reports-previous-empty"));
    };
    let (trend, key) = match points.signum() {
        1 => ("up", "reports-change-up"),
        -1 => ("down", "reports-change-down"),
        _ => ("same", "reports-change-same"),
    };
    let text = i18n.t_with(
        key,
        &[
            ("points", FluentValue::from(points.unsigned_abs())),
            ("percent", FluentValue::from(before)),
        ],
    );
    (trend, text)
}

fn trend_sign(trend: &str) -> Option<&'static str> {
    match trend {
        "up" => Some("▲"),
        "down" => Some("▼"),
        _ => None,
    }
}

#[component]
fn TodayLink() -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    rsx! {
        button { class: "report-link", onclick: move |_| actions.view(|state| { state.show_today(); state.show_screen(Screen::Sheet); }),
            {i18n.t("reports-open-today")}
        }
    }
}

/// A coloured bar per day for short periods, a bar per month for long ones.
/// The numbers sit in each bar's label and in the list under the legend.
#[component]
fn DaysBlock(report: Rc<Report>, show_today: bool) -> Element {
    let i18n = use_i18n();
    let by_day = report
        .series
        .iter()
        .all(|entry| matches!(entry, SeriesEntry::Day { .. }));
    let signs = by_day && !report.noted_days.is_empty();
    rsx! {
        section { class: "report-block",
            h2 { class: "report-block-title", {i18n.t("reports-series")} }
            if by_day {
                DayBars { report: Rc::clone(&report), show_today }
            } else {
                Series { entries: report.series.clone(), noted_days: report.noted_days.clone(), late_noted_days: report.late_noted_days.clone(), show_today: false }
            }
            BandLegend { report: Rc::clone(&report), signs }
            details { class: "report-numbers",
                summary { {i18n.t("reports-show-numbers")} }
                ul {
                    for (index, entry) in report.series.iter().enumerate() {
                        li { key: "{index}", {entry_label(&i18n, entry, &report.noted_days, &report.late_noted_days)} }
                    }
                }
            }
        }
    }
}

/// Selected prayer cell in the daily prayer grid.
#[derive(Clone, Debug, Eq, PartialEq)]
struct SelectedPrayerCell {
    slot: String,
    day: WerdyDay,
}

/// Content rendered inside the compact inline day strip of a report card.
#[derive(Clone, Debug, Eq, PartialEq)]
struct InlineDayStripContent {
    day: WerdyDay,
    date_label: String,
    score_text: Option<String>,
    band: Option<Band>,
    detail: String,
    prayer_status: Option<String>,
    prayer_kind: Option<&'static str>,
    open_label: String,
}

/// Toggles a selected day bar. Tapping the already selected day clears it.
fn toggle_day_selection(current: Option<WerdyDay>, tapped: WerdyDay) -> Option<WerdyDay> {
    if current == Some(tapped) {
        None
    } else {
        Some(tapped)
    }
}

/// Toggles a selected prayer cell. Tapping the same prayer and day clears it;
/// tapping another prayer or day moves selection there.
fn toggle_prayer_selection(
    current: Option<SelectedPrayerCell>,
    slot: &str,
    day: WerdyDay,
) -> Option<SelectedPrayerCell> {
    if current
        .as_ref()
        .is_some_and(|selected| selected.day == day && selected.slot == slot)
    {
        None
    } else {
        Some(SelectedPrayerCell {
            slot: slot.to_owned(),
            day,
        })
    }
}

fn day_in_bounds(
    day: WerdyDay,
    first: Option<WerdyDay>,
    last: Option<WerdyDay>,
    today: Option<WerdyDay>,
) -> bool {
    let in_period = first
        .zip(last)
        .is_some_and(|(start, end)| day >= start && day <= end);
    in_period || today == Some(day)
}

/// Keeps a selected day only while it stays inside the active report period.
fn retain_selected_day(
    selected: Option<WerdyDay>,
    days: &[WerdyDay],
    today: Option<WerdyDay>,
) -> Option<WerdyDay> {
    selected.filter(|day| days.contains(day) || today == Some(*day))
}

/// Keeps a selected prayer cell only while the grid shows single days and
/// both the day and prayer remain in the active report.
fn retain_selected_prayer(
    selected: Option<&SelectedPrayerCell>,
    by_day: bool,
    days: &[WerdyDay],
    slots: &[String],
) -> Option<SelectedPrayerCell> {
    if !by_day {
        return None;
    }
    selected
        .filter(|choice| {
            days.contains(&choice.day) && slots.iter().any(|slot| slot == &choice.slot)
        })
        .cloned()
}

/// Finds one day's score and band from the report series.
fn day_entry(report: &Report, day: WerdyDay) -> Option<(Score, Option<Band>)> {
    report.series.iter().find_map(|entry| match entry {
        SeriesEntry::Day {
            day: entry_day,
            score,
            band,
        } if *entry_day == day => Some((*score, *band)),
        _ => None,
    })
}

fn find_prayer_cell<'a>(
    day_rows: &'a [(String, Vec<PrayerDay>)],
    selected: &SelectedPrayerCell,
) -> Option<&'a PrayerDay> {
    day_rows
        .iter()
        .find(|(slot, _)| slot == &selected.slot)
        .and_then(|(_, cells)| cells.iter().find(|cell| cell.day == selected.day))
}

/// Navigates to the chosen day on the Sheet, clamped so viewing never passes today.
fn jump_to_day(state: &mut AppState, day: WerdyDay) {
    state.select_day(day);
    state.show_screen(Screen::Sheet);
}

fn append_detail(i18n: &I18n, base: String, extra: &str) -> String {
    if base.is_empty() {
        extra.to_owned()
    } else {
        detail_label(i18n, &base, extra)
    }
}

/// Builds the inline day strip content for a tapped bar in the daily chart.
fn day_bar_strip(
    i18n: &I18n,
    state: &AppState,
    report: &Report,
    day: WerdyDay,
    show_today: bool,
) -> Option<InlineDayStripContent> {
    if show_today && day == state.today {
        let counts = state.summary_today();
        let counts_text = i18n.t_with(
            "reports-today-counts",
            &[
                ("done", FluentValue::from(counts.done)),
                ("partial", FluentValue::from(counts.partial)),
                ("open", FluentValue::from(counts.open)),
                ("missed", FluentValue::from(counts.missed)),
            ],
        );
        let detail = detail_label(i18n, &i18n.t("reports-today"), &counts_text);
        return Some(InlineDayStripContent {
            day,
            date_label: i18n.t("reports-today-short"),
            score_text: None,
            band: None,
            detail,
            prayer_status: None,
            prayer_kind: None,
            open_label: i18n.t("reports-open-today"),
        });
    }
    let (score, band) = day_entry(report, day)?;
    let score_text = score
        .percent
        .map_or_else(|| i18n.t("reports-no-score"), |pct| percent_text(i18n, pct));
    let mut detail = if score.percent.is_some() {
        i18n.t_with(
            "reports-score-due",
            &[("due", FluentValue::from(score.due))],
        )
    } else {
        String::new()
    };
    if report.noted_days.contains(&day) {
        detail = append_detail(i18n, detail, &i18n.t("reports-note"));
    }
    if report.late_noted_days.contains(&day) {
        detail = append_detail(i18n, detail, &i18n.t("mark-added-later"));
    }
    Some(InlineDayStripContent {
        day,
        date_label: short_date(i18n, day),
        score_text: Some(score_text),
        band,
        detail,
        prayer_status: None,
        prayer_kind: None,
        open_label: i18n.t("reports-open-day"),
    })
}

/// Builds the inline day strip content for a tapped cell in the prayer grid.
fn prayer_cell_strip(
    i18n: &I18n,
    report: &Report,
    slot: &str,
    cell: &PrayerDay,
    first_marked: Option<WerdyDay>,
) -> InlineDayStripContent {
    let before = cell.unmarked && before_logging(cell.day, first_marked);
    let (kind, status_key) = prayer_dot_style(cell.dot, cell.unmarked, cell.congregation, before);
    let prayer_name = i18n.t(&format!("slot-{slot}"));
    let prayer_status = i18n.t_with(
        "reports-prayer-status",
        &[
            ("prayer", FluentValue::from(prayer_name)),
            ("status", FluentValue::from(i18n.t(status_key))),
        ],
    );
    let (score_text, band) = match day_entry(report, cell.day) {
        Some((score, band)) => (
            Some(
                score
                    .percent
                    .map_or_else(|| i18n.t("reports-no-score"), |pct| percent_text(i18n, pct)),
            ),
            band,
        ),
        None => (None, None),
    };
    let mut detail = String::new();
    if cell.noted || report.noted_days.contains(&cell.day) {
        detail = append_detail(i18n, detail, &i18n.t("reports-note"));
    }
    if cell.added_later || report.late_noted_days.contains(&cell.day) {
        detail = append_detail(i18n, detail, &i18n.t("mark-added-later"));
    }
    InlineDayStripContent {
        day: cell.day,
        date_label: short_date(i18n, cell.day),
        score_text,
        band,
        detail,
        prayer_status: Some(prayer_status),
        prayer_kind: Some(kind),
        open_label: i18n.t("reports-open-day"),
    }
}

#[component]
fn InlineDayStrip(content: InlineDayStripContent, on_close: EventHandler) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let day = content.day;
    rsx! {
        div {
            class: "report-day-strip",
            role: "region",
            aria_label: i18n.t("reports-day-strip-label"),
            div { class: "report-day-strip-info",
                div { class: "report-day-strip-head",
                    strong { class: "report-day-strip-date", "{content.date_label}" }
                    if let Some(score_text) = content.score_text {
                        span {
                            class: "report-day-strip-score",
                            "data-band": band_name(content.band),
                            "{score_text}"
                        }
                    }
                }
                if let Some(prayer_status) = content.prayer_status {
                    span {
                        class: "report-day-strip-prayer",
                        "data-kind": content.prayer_kind.unwrap_or("none"),
                        "{prayer_status}"
                    }
                }
                if !content.detail.is_empty() {
                    span { class: "report-day-strip-detail report-muted", "{content.detail}" }
                }
            }
            div { class: "report-day-strip-actions",
                button {
                    r#type: "button",
                    class: "report-day-strip-jump",
                    onclick: move |_| actions.view(move |state| jump_to_day(state, day)),
                    "{content.open_label}"
                }
                button {
                    r#type: "button",
                    class: "icon-button report-day-strip-close",
                    aria_label: i18n.t("reports-close-day"),
                    onclick: move |_| on_close.call(()),
                    CrossIcon {}
                }
            }
        }
    }
}

#[component]
fn DayBars(report: Rc<Report>, show_today: bool) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut selected = use_signal(|| None::<WerdyDay>);
    let today = state.read().today;
    let today_in_range = show_today.then_some(today);
    let first_day = report.days.first().copied();
    let last_day = report.days.last().copied();
    use_effect(use_reactive(
        (&first_day, &last_day, &today_in_range),
        move |(first, last, today_opt)| {
            let stale = selected
                .peek()
                .is_some_and(|current| !day_in_bounds(current, first, last, today_opt));
            if stale {
                selected.set(None);
            }
        },
    ));
    let active = retain_selected_day(selected(), &report.days, today_in_range);
    let strip =
        active.and_then(|day| day_bar_strip(&i18n, &state.read(), &report, day, show_today));
    let first = report.days.first().map(|day| short_date(&i18n, *day));
    let last = if show_today {
        Some(i18n.t("reports-today-short"))
    } else {
        report.days.last().map(|day| short_date(&i18n, *day))
    };
    rsx! {
        div { class: "report-bars", role: "group", aria_label: i18n.t("reports-series"),
            for (index, entry) in report.series.iter().enumerate() {
                if let SeriesEntry::Day { day, score, band } = entry {
                    {let bar_day = *day;
                    let is_selected = active == Some(bar_day);
                    let label = entry_label(&i18n, entry, &report.noted_days, &report.late_noted_days);
                    rsx! {
                        button {
                            key: "{index}",
                            r#type: "button",
                            class: "report-day-bar",
                            "data-sign": report.noted_days.contains(day),
                            "data-selected": if is_selected { "true" } else { "false" },
                            aria_pressed: if is_selected { "true" } else { "false" },
                            aria_label: label.clone(),
                            title: label,
                            onclick: move |_| selected.set(toggle_day_selection(active, bar_day)),
                            if let Some(percent) = score.percent {
                                span { class: "report-day-fill", "data-band": band_name(*band), style: "block-size: {percent}%" }
                            }
                        }
                    }}
                }
            }
            if show_today {
                {let is_selected = active == Some(today);
                rsx! {
                    button {
                        r#type: "button",
                        class: "report-day-bar report-today-bar",
                        "data-selected": if is_selected { "true" } else { "false" },
                        aria_pressed: if is_selected { "true" } else { "false" },
                        aria_label: i18n.t("reports-today"),
                        title: i18n.t("reports-today"),
                        onclick: move |_| selected.set(toggle_day_selection(active, today)),
                    }
                }}
            }
        }
        div { class: "report-axis", aria_hidden: "true",
            if let Some(first) = first { span { "{first}" } }
            if let Some(last) = last { span { "{last}" } }
        }
        if let Some(content) = strip {
            InlineDayStrip {
                content,
                on_close: move |()| selected.set(None),
            }
        }
    }
}

#[component]
fn BandLegend(report: Rc<Report>, signs: bool) -> Element {
    let i18n = use_i18n();
    let bands = report.bands;
    rsx! {
        ul { class: "report-legend",
            li { span { class: "report-swatch", "data-band": "good" } {i18n.t_with("reports-legend-good", &[("percent", FluentValue::from(bands.good))])} }
            li { span { class: "report-swatch", "data-band": "mid" } {i18n.t_with("reports-legend-mid", &[("low", FluentValue::from(bands.mid)), ("high", FluentValue::from(bands.good))])} }
            li { span { class: "report-swatch", "data-band": "low" } {i18n.t_with("reports-legend-low", &[("percent", FluentValue::from(bands.mid))])} }
            if signs { li { span { class: "report-swatch report-sign-swatch" } {i18n.t("reports-note")} } }
        }
    }
}

fn entry_label(
    i18n: &I18n,
    entry: &SeriesEntry,
    noted_days: &BTreeSet<WerdyDay>,
    late_noted_days: &BTreeSet<WerdyDay>,
) -> String {
    let mut label = series_label(i18n, entry);
    if entry_is_noted(entry, noted_days) {
        label = detail_label(i18n, &label, &i18n.t("reports-note"));
    }
    if entry_is_noted(entry, late_noted_days) {
        label = detail_label(i18n, &label, &i18n.t("mark-added-later"));
    }
    label
}

fn short_date(i18n: &I18n, day: WerdyDay) -> String {
    let (_, month, number) = day.date_parts();
    i18n.t_with(
        "reports-history-day",
        &[
            ("day", FluentValue::from(i18n.num(number))),
            (
                "month",
                FluentValue::from(i18n.t(&format!("month-{month}"))),
            ),
        ],
    )
}

#[component]
pub(super) fn Series(
    entries: Vec<SeriesEntry>,
    noted_days: BTreeSet<WerdyDay>,
    late_noted_days: BTreeSet<WerdyDay>,
    show_today: bool,
) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let today_noted = {
        let state = state.read();
        state.note_signs(state.today).present
    };
    let today_label = if today_noted {
        detail_label(&i18n, &i18n.t("reports-today"), &i18n.t("note-sign"))
    } else {
        i18n.t("reports-today")
    };
    let long = entries
        .first()
        .is_some_and(|entry| matches!(entry, SeriesEntry::Month { .. }));
    rsx! {
        div { class: if long { "report-series report-months" } else { "report-series report-days" },
            h2 { class: "sr-only", {i18n.t("reports-series")} }
            for (index, entry) in entries.into_iter().enumerate() {
                SeriesCell { key: "{index}", noted: entry_is_noted(&entry, &noted_days), late_note: entry_is_noted(&entry, &late_noted_days), entry }
            }
            if show_today {
                div { class: "report-day-cell report-today-cell", role: "img", aria_label: today_label,
                    span { class: "report-today-label", {i18n.t("reports-today")} }
                    span { class: "report-today-compact", {i18n.t("reports-today-short")} }
                    if today_noted { small { aria_label: i18n.t("note-sign"), {i18n.t("reports-note-sign")} } }
                }
            }
        }
    }
}

fn entry_is_noted(entry: &SeriesEntry, noted_days: &BTreeSet<WerdyDay>) -> bool {
    match entry {
        SeriesEntry::Day { day, .. } => noted_days.contains(day),
        SeriesEntry::Month { year, month, .. } => noted_days
            .iter()
            .any(|day| day.year_month() == (*year, *month)),
    }
}

#[component]
fn SeriesCell(entry: SeriesEntry, noted: bool, late_note: bool) -> Element {
    let i18n = use_i18n();
    let mut label = series_label(&i18n, &entry);
    if noted {
        label = detail_label(&i18n, &label, &i18n.t("reports-note"));
    }
    if late_note {
        label = detail_label(&i18n, &label, &i18n.t("mark-added-later"));
    }
    match entry {
        SeriesEntry::Day { day, score, band } => {
            let (_, _, number) = day.date_parts();
            rsx! {
                div { class: "report-day-cell", "data-band": band_name(band), role: "img", aria_label: label,
                    span { {i18n.num(number)} }
                    span { class: "report-cell-symbol",
                        match band {
                            Some(Band::Good) => rsx! { CheckIcon {} },
                            Some(Band::Mid) => rsx! { HalfIcon {} },
                            Some(Band::Low) => rsx! { CrossIcon {} },
                            None => rsx! {},
                        }
                    }
                    if noted { small { title: i18n.t("reports-note"), {i18n.t("reports-note-sign")} } }
                    if late_note { small { title: i18n.t("mark-added-later"), {i18n.t("reports-late-sign")} } }
                    if let Some(percent) = score.percent { small { class: "report-score-detail", {percent_text(&i18n, percent)} } }
                    if score.percent.is_some() { small { class: "report-score-detail", {i18n.t_with("reports-cell-due", &[("due", FluentValue::from(score.due))])} } }
                }
            }
        }
        SeriesEntry::Month {
            year: _,
            month,
            score,
            band,
        } => {
            let mut name = i18n.t(&format!("month-{month}"));
            if noted {
                name.push_str(&i18n.t("reports-note-sign"));
            }
            if late_note {
                name.push_str(&i18n.t("reports-late-sign"));
            }
            let detail = if score.percent.is_some() {
                i18n.t_with("reports-cell-due", &[("due", FluentValue::from(score.due))])
            } else {
                String::new()
            };
            rsx! {
                div { role: "img", aria_label: label,
                    MeterRow { label: name, percent: score.percent, band, detail }
                }
            }
        }
    }
}

/// A name and its percent on one line, the bar under them, then a detail line.
/// Long names wrap instead of squeezing the bar.
#[component]
fn MeterRow(
    label: String,
    percent: Option<u8>,
    band: Option<Band>,
    detail: String,
    children: Element,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        span { class: "report-meter-row",
            span { class: "report-row-head",
                span { class: "report-row-name", "{label}" }
                {children}
                if let Some(percent) = percent {
                    strong { {percent_text(&i18n, percent)} }
                } else {
                    span { class: "report-muted", {i18n.t("reports-no-score")} }
                }
            }
            span { class: "report-bar-track",
                if let Some(percent) = percent {
                    span { class: "report-bar", "data-band": band_name(band), style: "inline-size: {percent}%" }
                }
            }
            if !detail.is_empty() { small { class: "report-muted", "{detail}" } }
        }
    }
}

fn series_label(i18n: &I18n, entry: &SeriesEntry) -> String {
    let (scored_key, empty_key, date_key, date_value, month, score) = match entry {
        SeriesEntry::Day { day, score, .. } => {
            let (_, month, number) = day.date_parts();
            (
                "reports-day-value",
                "reports-day-no-due",
                "day",
                number.to_string(),
                month,
                score,
            )
        }
        SeriesEntry::Month {
            year, month, score, ..
        } => (
            "reports-month-value",
            "reports-month-no-due",
            "year",
            year.to_string(),
            *month,
            score,
        ),
    };
    let mut args = vec![
        (
            "month",
            FluentValue::from(i18n.t(&format!("month-{month}"))),
        ),
        (date_key, FluentValue::from(i18n.num(date_value))),
    ];
    if let Some(percent) = score.percent {
        args.push(("percent", FluentValue::from(percent)));
        args.push(("due", FluentValue::from(score.due)));
        i18n.t_with(scored_key, &args)
    } else {
        i18n.t_with(empty_key, &args)
    }
}

fn percent_text(i18n: &I18n, percent: u8) -> String {
    i18n.t_with(
        "reports-percent",
        &[("percent", FluentValue::from(percent))],
    )
}

fn detail_label(i18n: &I18n, base: &str, detail: &str) -> String {
    i18n.t_with(
        "reports-detail-label",
        &[
            ("base", FluentValue::from(base.to_owned())),
            ("detail", FluentValue::from(detail.to_owned())),
        ],
    )
}

fn band_name(band: Option<Band>) -> &'static str {
    match band {
        Some(Band::Good) => "good",
        Some(Band::Mid) => "mid",
        Some(Band::Low) => "low",
        None => "none",
    }
}

/// The weakest deeds, then the strongest, each with a bar.
#[component]
fn RankedBlock(report: Rc<Report>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let ranked = ranked_deeds(&report, RANKED_DEEDS);
    let due_days = |rank: &DeedRank| {
        i18n.t_with(
            "reports-deed-due",
            &[("due", FluentValue::from(rank.score.due))],
        )
    };
    let not_done = |rank: &DeedRank| {
        report
            .missed
            .iter()
            .find(|missed| missed.deed_id == rank.deed_id)
            .map_or_else(
                || due_days(rank),
                |missed| {
                    i18n.t_with(
                        "reports-missed-days",
                        &[("days", FluentValue::from(missed.days_not_done))],
                    )
                },
            )
    };
    rsx! {
        section { class: "report-block",
            h2 { class: "report-block-title", {i18n.t("reports-ranked")} }
            h3 { class: "report-list-title", {i18n.t("reports-weakest")} }
            if ranked.weakest.is_empty() { p { class: "report-muted", {i18n.t("reports-none-weak")} } }
            for rank in ranked.weakest.iter() {
                MeterRow { key: "{rank.deed_id.0}",
                    label: deed_name(&state.read(), &i18n, rank.deed_id),
                    percent: rank.score.percent,
                    band: rank.score.percent.map(|percent| report.bands.band(percent)),
                    detail: not_done(rank),
                }
            }
            if !ranked.strongest.is_empty() {
                h3 { class: "report-list-title", {i18n.t("reports-strongest")} }
                for rank in ranked.strongest.iter() {
                    MeterRow { key: "{rank.deed_id.0}",
                        label: deed_name(&state.read(), &i18n, rank.deed_id),
                        percent: rank.score.percent,
                        band: rank.score.percent.map(|percent| report.bands.band(percent)),
                        detail: due_days(rank),
                    }
                }
            }
        }
    }
}

/// The five prayers, first on the page (decisions 0049 and 0053, #244).
///
/// One card: a grid with a prayer per row over the whole period, then a bar
/// per prayer splitting the period into done, partial, alone and missed. Up
/// to a month each column is a day; six months get a column per week and a
/// year a column per month, coloured by that prayer's score there. Each day
/// uses the first congregation deed due that day, else the on time deed.
/// Unmarked prayers and recorded X marks draw differently (#192); an X on a
/// congregation day means prayed alone. Days before the owner's first mark
/// are not logged yet, not missed (0050). Hidden when the owner has no prayer
/// deed of either kind.
#[component]
fn PrayersBlock(report: Rc<Report>, first_marked: Option<WerdyDay>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut selected = use_signal(|| None::<SelectedPrayerCell>);
    let layout_for_effect = grid_layout(&report.days);
    let by_day_for_effect = layout_for_effect.step == GridStep::Day;
    let first_day = report.days.first().copied();
    let last_day = report.days.last().copied();
    use_effect(use_reactive(
        (&by_day_for_effect, &first_day, &last_day),
        move |(daily, first, last)| {
            let stale = selected
                .peek()
                .as_ref()
                .is_some_and(|choice| !(daily && day_in_bounds(choice.day, first, last, None)));
            if stale {
                selected.set(None);
            }
        },
    ));
    let prayers = fard_prayer_sources(&state.read().data);
    let Ok(grid) = prayer_grid(&report, &prayers, &report.days) else {
        return rsx! {};
    };
    if grid.is_empty() {
        return rsx! {};
    }
    let scores: Vec<_> = grid.iter().map(|row| row.score).collect();
    let Ok(total) = pooled_score(&scores) else {
        return rsx! {};
    };
    let fresh = nothing_logged(&report.days, first_marked);
    let splits: Vec<MarkSplit> = grid
        .iter()
        .map(|row| prayer_split(row, first_marked))
        .collect();
    let missed = splits
        .iter()
        .map(|split| split.missed)
        .fold(0, usize::saturating_add);
    let layout = layout_for_effect;
    let by_day = by_day_for_effect;
    let column_days: Vec<Vec<WerdyDay>> = layout
        .columns
        .iter()
        .map(|column| column.days.clone())
        .collect();
    let share_rows: Vec<(String, Vec<ShareCell>)> = if by_day {
        Vec::new()
    } else {
        let Ok(rows) = prayer_column_scores(&report, &prayers, &column_days) else {
            return rsx! {};
        };
        rows.into_iter()
            .map(|row| {
                let cells = row
                    .scores
                    .iter()
                    .zip(&column_days)
                    .map(|(score, days)| {
                        share_cell(&i18n, *score, report.bands, days, first_marked)
                    })
                    .collect();
                (row.prayer.0, cells)
            })
            .collect()
    };
    let day_rows: Vec<(String, Vec<PrayerDay>)> = if by_day {
        grid.iter()
            .map(|row| (row.prayer.0.clone(), row.days.clone()))
            .collect()
    } else {
        Vec::new()
    };
    let slots: Vec<String> = day_rows.iter().map(|(slot, _)| slot.clone()).collect();
    let active = retain_selected_prayer(selected.read().as_ref(), by_day, &report.days, &slots);
    let strip = active.as_ref().and_then(|choice| {
        find_prayer_cell(&day_rows, choice)
            .map(|cell| prayer_cell_strip(&i18n, &report, &choice.slot, cell, first_marked))
    });
    let cells = || grid.iter().flat_map(|row| row.days.iter());
    let congregation = cells().any(|cell| cell.congregation);
    let before = cells().any(|cell| cell.unmarked && before_logging(cell.day, first_marked));
    let unmarked = cells().any(|cell| cell.unmarked && !before_logging(cell.day, first_marked));
    let range = report
        .days
        .first()
        .zip(report.days.last())
        .map(|(first, last)| range_text(&i18n, *first, *last));
    let caption = match layout.step {
        GridStep::Day => "reports-prayers-by-day",
        GridStep::Week => "reports-prayers-by-week",
        GridStep::Month => "reports-prayers-by-month",
    };
    let columns = layout.columns.len();
    let density = grid_density(columns);
    let rail_size = if density == "dense" { "small" } else { "large" };
    rsx! {
        section { class: "report-block report-lead-block", aria_labelledby: "reports-prayers-title",
            ScoreHeading { id: "reports-prayers-title", title: i18n.t("reports-prayers"), percent: total.percent, bands: report.bands, fresh }
            if missed > 0 {
                p { class: "report-prayer-total",
                    {i18n.t_with("reports-prayers-missed-total", &[("count", FluentValue::from(missed))])}
                }
            }
            div { class: "report-prayer-grid", "data-density": density, style: "--days: {columns}",
                span { class: "report-grid-corner", aria_hidden: "true" }
                for (index, column) in layout.columns.iter().enumerate() {
                    span { key: "date-{index}", class: "report-grid-date", aria_hidden: "true",
                        if let Some(label) = column.label { {i18n.num(label)} }
                    }
                }
                for (slot, cells) in day_rows {
                    GridRail { key: "rail-{slot}", slot: slot.clone(), size: rail_size }
                    for cell in cells {
                        {let slot_for_tap = slot.clone();
                        let active_for_tap = active.clone();
                        let is_selected = active
                            .as_ref()
                            .is_some_and(|choice| choice.slot == slot && choice.day == cell.day);
                        rsx! {
                            PrayerDot {
                                key: "{slot}-{cell.day:?}",
                                cell,
                                before: cell.unmarked && before_logging(cell.day, first_marked),
                                selected: is_selected,
                                on_select: move |day| {
                                    selected.set(toggle_prayer_selection(
                                        active_for_tap.clone(),
                                        &slot_for_tap,
                                        day,
                                    ));
                                },
                            }
                        }}
                    }
                }
                for (slot, cells) in share_rows {
                    GridRail { key: "rail-{slot}", slot: slot.clone(), size: rail_size }
                    for (index, cell) in cells.into_iter().enumerate() {
                        span { key: "{slot}-{index}", class: "report-dot", role: "img", "data-kind": cell.kind,
                            aria_label: cell.label.clone(), title: cell.label
                        }
                    }
                }
            }
            if let Some(content) = strip {
                InlineDayStrip {
                    content,
                    on_close: move |()| selected.set(None),
                }
            }
            if let Some(range) = range {
                p { class: "report-muted", {i18n.t_with(caption, &[("range", FluentValue::from(range))])} }
            }
            if by_day {
                PrayerLegend { congregation, before, unmarked }
            } else {
                ShareLegend { bands: report.bands, before }
            }
            for (row, split) in grid.iter().zip(splits) {
                PrayerSplitRow { key: "{row.prayer.0}", slot: row.prayer.0.clone(), percent: if fresh { None } else { row.score.percent }, bands: report.bands, split }
            }
        }
    }
}

/// Columns past this count draw small, tight cells without icons.
const ROOMY_COLUMNS_MAX: usize = 10;

/// How tightly the prayer grid packs its cells: `roomy` with icons up to ten
/// columns, else `dense`, small tight cells that fit a month on a phone.
fn grid_density(columns: usize) -> &'static str {
    if columns <= ROOMY_COLUMNS_MAX {
        "roomy"
    } else {
        "dense"
    }
}

/// A week or month cell of the prayer grid.
struct ShareCell {
    kind: &'static str,
    label: String,
}

/// How a week or month cell draws: `none` when the prayer was never due
/// there, `before` when every day in it comes before the owner's first mark,
/// else the band of the prayer's score there.
fn share_kind(
    score: Score,
    bands: ScoreBands,
    days: &[WerdyDay],
    first_marked: Option<WerdyDay>,
) -> &'static str {
    match score.percent {
        None => "none",
        Some(_) if days.iter().all(|day| before_logging(*day, first_marked)) => "before",
        Some(percent) => band_name(Some(bands.band(percent))),
    }
}

fn share_cell(
    i18n: &I18n,
    score: Score,
    bands: ScoreBands,
    days: &[WerdyDay],
    first_marked: Option<WerdyDay>,
) -> ShareCell {
    let kind = share_kind(score, bands, days, first_marked);
    let date = days
        .first()
        .zip(days.last())
        .map_or_else(String::new, |(first, last)| range_text(i18n, *first, *last));
    let mark = match (kind, score.percent) {
        ("before", _) => i18n.t("reports-history-before"),
        (_, Some(percent)) => percent_text(i18n, percent),
        (_, None) => i18n.t("reports-history-not-due"),
    };
    ShareCell {
        kind,
        label: i18n.t_with(
            "reports-history-label",
            &[
                ("date", FluentValue::from(date)),
                ("mark", FluentValue::from(mark)),
            ],
        ),
    }
}

/// The prayer's icon at the start of a grid row, with its name for screen
/// readers.
#[component]
fn GridRail(slot: String, size: &'static str) -> Element {
    let i18n = use_i18n();
    rsx! {
        span { class: "report-grid-rail",
            PrayerIcon { slot: slot.clone(), tone: "none", size }
            span { class: "sr-only", {i18n.t(&format!("slot-{slot}"))} }
        }
    }
}

/// What a week or month cell's colour means, then the score bands.
#[component]
fn ShareLegend(bands: ScoreBands, before: bool) -> Element {
    let i18n = use_i18n();
    rsx! {
        p { class: "report-muted", {i18n.t("reports-prayers-share-cell")} }
        ul { class: "report-legend report-prayer-legend",
            li { span { class: "report-dot", "data-kind": "good", aria_hidden: "true" } {i18n.t_with("reports-legend-good", &[("percent", FluentValue::from(bands.good))])} }
            li { span { class: "report-dot", "data-kind": "mid", aria_hidden: "true" } {i18n.t_with("reports-legend-mid", &[("low", FluentValue::from(bands.mid)), ("high", FluentValue::from(bands.good))])} }
            li { span { class: "report-dot", "data-kind": "low", aria_hidden: "true" } {i18n.t_with("reports-legend-low", &[("percent", FluentValue::from(bands.mid))])} }
            if before {
                li { span { class: "report-dot", "data-kind": "before", aria_hidden: "true" } {i18n.t("reports-history-before")} }
            }
            li { span { class: "report-dot", "data-kind": "none", aria_hidden: "true" } {i18n.t("reports-history-not-due")} }
        }
    }
}

/// One prayer over the whole period: its percent, how many were missed, and
/// a bar split into done, partial, alone, missed and not logged yet.
#[component]
fn PrayerSplitRow(
    slot: String,
    percent: Option<u8>,
    bands: ScoreBands,
    split: MarkSplit,
) -> Element {
    let i18n = use_i18n();
    let Some(shares) = split.shares() else {
        return rsx! {};
    };
    let parts = [
        ("done", "reports-split-done", shares.done, true),
        ("partial", "reports-split-partial", shares.partial, true),
        (
            "alone",
            "reports-split-alone",
            shares.alone,
            split.alone > 0,
        ),
        ("missed", "reports-split-missed", shares.missed, true),
        (
            "before",
            "reports-split-not-logged",
            shares.not_logged,
            split.not_logged > 0,
        ),
    ];
    let tone = band_name(percent.map(|percent| bands.band(percent)));
    rsx! {
        div { class: "report-split-row",
            div { class: "report-row-head",
                span { class: "report-row-name report-prayer-name",
                    PrayerIcon { slot: slot.clone(), tone, size: "large" }
                    {i18n.t(&format!("slot-{slot}"))}
                }
                if split.missed > 0 {
                    span { class: "report-prayer-missed",
                        {i18n.t_with("reports-prayer-missed", &[("count", FluentValue::from(split.missed))])}
                    }
                } else if split.not_logged < split.due() {
                    span { class: "report-muted", {i18n.t("reports-prayer-none-missed")} }
                }
                if let Some(percent) = percent {
                    strong { {percent_text(&i18n, percent)} }
                }
            }
            div { class: "report-split-bar", aria_hidden: "true",
                for (kind, _, share, _) in parts {
                    if share > 0 {
                        span { key: "{kind}", "data-kind": kind, style: "inline-size: {share}%" }
                    }
                }
            }
            ul { class: "report-split-legend",
                for (kind, key, share, show) in parts {
                    if show {
                        li { key: "{kind}",
                            span { class: "report-split-swatch", "data-kind": kind, aria_hidden: "true" }
                            {i18n.t_with("reports-split-part", &[
                                ("part", FluentValue::from(i18n.t(key))),
                                ("percent", FluentValue::from(percent_text(&i18n, share))),
                            ])}
                        }
                    }
                }
            }
        }
    }
}

/// The sunnah under the prayers (#244): the sunnah score of decision 0053,
/// which is the rawatib, then the rawatib and each other sunnah prayer the
/// owner has, such as witr and duha. Hidden when the owner has none.
#[component]
fn SunnahBlock(report: Rc<Report>, fresh: bool) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let (rawatib, others) = {
        let state = state.read();
        (
            sunnah_sources(&state.data),
            sunnah_other_sources(&state.data),
        )
    };
    let (names, other_sources): (Vec<String>, Vec<SunnahSource>) = others.into_iter().unzip();
    let (Ok(rawatib), Ok(others)) = (
        sunnah_score(&report, &rawatib, &report.days),
        sunnah_score(&report, &other_sources, &report.days),
    ) else {
        return rsx! {};
    };
    let mut lines = Vec::new();
    if !rawatib.per_prayer.is_empty() {
        lines.push((
            "rawatib".to_owned(),
            i18n.t("reports-sunnah"),
            rawatib.total,
        ));
    }
    for (key, score) in others.per_prayer {
        let name = other_sources
            .iter()
            .position(|source| source.prayer == key)
            .and_then(|index| names.get(index))
            .map_or_else(String::new, |name| i18n.t(name));
        lines.push((key.0, name, score));
    }
    if lines.is_empty() {
        return rsx! {};
    }
    let heading = if rawatib.per_prayer.is_empty() {
        None
    } else {
        rawatib.total.percent
    };
    rsx! {
        section { class: "report-block report-lead-block", aria_labelledby: "reports-sunnah-title",
            ScoreHeading { id: "reports-sunnah-title", title: i18n.t("reports-sunnah-title"), percent: heading, bands: report.bands, fresh }
            if !fresh {
                for (key, label, score) in lines {
                    MeterRow { key: "{key}",
                        label,
                        percent: score.percent,
                        band: score.percent.map(|percent| report.bands.band(percent)),
                        detail: if score.percent.is_some() {
                            i18n.t_with("reports-score-due", &[("due", FluentValue::from(score.due))])
                        } else {
                            String::new()
                        },
                    }
                }
            }
        }
    }
}

fn prayer_deeds(data: &werdy_store::OwnerData) -> BTreeSet<DeedId> {
    let prayers = fard_prayer_sources(data)
        .into_iter()
        .flat_map(|source| source.on_time.into_iter().chain(source.congregation));
    let sunnah = sunnah_sources(data)
        .into_iter()
        .chain(
            sunnah_other_sources(data)
                .into_iter()
                .map(|(_, source)| source),
        )
        .flat_map(|source| source.deeds);
    prayers.chain(sunnah).collect()
}

/// Every deed other than the prayers and the sunnah, split into done,
/// partial and missed, as three tiles that share out the logged days. Days
/// before the first mark are counted apart under the tiles.
#[component]
fn RestTiles(
    report: Rc<Report>,
    first_marked: Option<WerdyDay>,
    skip: Rc<BTreeSet<DeedId>>,
) -> Element {
    let i18n = use_i18n();
    let split = deed_split(&report, &skip, first_marked);
    if split.due() == 0 {
        return rsx! {};
    }
    // The tiles share out the logged days; days before the first mark are
    // only counted, under the tiles.
    let shares = split.logged_shares().unwrap_or_default();
    let tiles = [
        ("done", "reports-split-done", shares.done, split.done),
        (
            "partial",
            "reports-split-partial",
            shares.partial,
            split.partial,
        ),
        (
            "missed",
            "reports-split-missed",
            shares.missed,
            split.missed,
        ),
    ];
    rsx! {
        section { class: "report-block", aria_labelledby: "reports-rest-title",
            h2 { id: "reports-rest-title", class: "report-block-title", {i18n.t("reports-rest")} }
            div { class: "report-tiles",
                for (kind, key, share, count) in tiles {
                    div { key: "{kind}", class: "report-tile",
                        span { class: "report-tile-label",
                            span { class: "report-split-swatch", "data-kind": kind, aria_hidden: "true" }
                            {i18n.t(key)}
                        }
                        strong { class: "report-tile-value", {percent_text(&i18n, share)} }
                        span { class: "report-muted", {i18n.t_with("reports-times", &[("count", FluentValue::from(count))])} }
                    }
                }
            }
            if split.not_logged > 0 {
                p { class: "report-muted",
                    {i18n.t_with("reports-not-logged-count", &[("count", FluentValue::from(split.not_logged))])}
                }
            }
        }
    }
}

/// A block title with its score at the other end, coloured by band. Before
/// the first mark it says nothing is marked yet instead of a red zero.
#[component]
fn ScoreHeading(
    id: &'static str,
    title: String,
    percent: Option<u8>,
    bands: ScoreBands,
    fresh: bool,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        div { class: "report-score-heading",
            h2 { id, class: "report-block-title", "{title}" }
            if fresh {
                span { class: "report-muted", {i18n.t("reports-nothing-logged")} }
            } else if let Some(percent) = percent {
                strong { class: "report-lead-score", "data-band": band_name(Some(bands.band(percent))),
                    {percent_text(&i18n, percent)}
                }
            } else {
                span { class: "report-muted", {i18n.t("reports-no-score")} }
            }
        }
    }
}

fn prayer_dot_style(
    dot: DayDot,
    unmarked: bool,
    congregation: bool,
    before: bool,
) -> (&'static str, &'static str) {
    match dot {
        DayDot::Done if congregation => ("done", "reports-prayer-first"),
        DayDot::Done => ("done", "reports-history-done"),
        DayDot::Partial if congregation => ("partial", "reports-prayer-later"),
        DayDot::Partial => ("partial", "reports-history-partial"),
        DayDot::Missed if unmarked && before => ("before", "reports-history-before"),
        DayDot::Missed if unmarked => ("unmarked", "reports-history-unmarked"),
        DayDot::Missed if congregation => ("missed", "reports-prayer-alone"),
        DayDot::Missed => ("missed", "reports-history-missed"),
        DayDot::NotDue => ("none", "reports-history-not-due"),
    }
}

fn prayer_dot_glyph(dot: DayDot, unmarked: bool) -> Element {
    match dot {
        DayDot::Done => rsx! { CheckIcon {} },
        DayDot::Partial => rsx! { HalfIcon {} },
        DayDot::Missed if !unmarked => rsx! { CrossIcon {} },
        DayDot::Missed | DayDot::NotDue => rsx! {},
    }
}

#[component]
fn PrayerLegend(congregation: bool, before: bool, unmarked: bool) -> Element {
    let i18n = use_i18n();
    let mut samples = vec![
        (DayDot::Done, false, false),
        (DayDot::Partial, false, false),
        (DayDot::Missed, false, false),
    ];
    if unmarked {
        samples.push((DayDot::Missed, true, false));
    }
    if before {
        samples.push((DayDot::Missed, true, true));
    }
    samples.push((DayDot::NotDue, false, false));
    rsx! {
        ul { class: "report-legend report-prayer-legend",
            for (dot, unmarked, before) in samples {
                {let (kind, key) = prayer_dot_style(dot, unmarked, congregation, before);
                rsx! {
                    li { key: "{kind}",
                        span { class: "report-dot", "data-kind": kind, aria_hidden: "true",
                            {prayer_dot_glyph(dot, unmarked)}
                        }
                        {i18n.t(key)}
                    }
                }}
            }
            li {
                span { class: "report-dot", "data-kind": "none", "data-sign": "true", aria_hidden: "true" }
                {i18n.t("reports-legend-sign")}
            }
        }
    }
}

#[component]
fn PrayerDot(
    cell: PrayerDay,
    before: bool,
    selected: bool,
    on_select: EventHandler<WerdyDay>,
) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let (kind, key) = prayer_dot_style(cell.dot, cell.unmarked, cell.congregation, before);
    let mut label = i18n.t_with(
        "reports-history-label",
        &[
            ("date", FluentValue::from(short_date(&i18n, cell.day))),
            ("mark", FluentValue::from(i18n.t(key))),
        ],
    );
    if let Some(deed_id) = cell.deed_id {
        label = detail_label(&i18n, &label, &deed_name(&state.read(), &i18n, deed_id));
    }
    if cell.noted {
        label = detail_label(&i18n, &label, &i18n.t("reports-note"));
    }
    if cell.added_later {
        label = detail_label(&i18n, &label, &i18n.t("mark-added-later"));
    }
    let day = cell.day;
    rsx! {
        button {
            r#type: "button",
            class: "report-dot report-dot-button",
            "data-kind": kind,
            "data-sign": cell.noted || cell.added_later,
            "data-selected": if selected { "true" } else { "false" },
            aria_pressed: if selected { "true" } else { "false" },
            aria_label: label.clone(),
            title: label,
            onclick: move |_| on_select.call(day),
            {prayer_dot_glyph(cell.dot, cell.unmarked)}
        }
    }
}

/// Scores for all due deeds in each of the five prayer slots.
#[component]
fn SlotBlock(report: Rc<Report>) -> Element {
    let i18n = use_i18n();
    let mut selected = use_signal(|| None::<&'static str>);
    let Ok(catalog) = crate::editor_data::catalog() else {
        return rsx! {};
    };
    let slots: Vec<_> = catalog
        .fard_prayers
        .iter()
        .filter_map(|prayer| {
            report
                .by_slot
                .get(&SlotKey::new(&prayer.slot))
                .map(|slot| (prayer.slot.as_str(), slot))
        })
        .collect();
    if slots.is_empty() {
        return rsx! {};
    }
    let weakest = if slots.len() >= 2 {
        slots
            .iter()
            .filter_map(|(key, slot)| Some((*key, slot.score.percent?)))
            .filter(|&(_, percent)| percent < 100)
            .min_by_key(|&(_, percent)| percent)
            .map(|(key, _)| key)
    } else {
        None
    };
    rsx! {
        section { class: "report-block report-slots", aria_labelledby: "reports-slot-title",
            h2 { class: "report-block-title", id: "reports-slot-title", {i18n.t("reports-by-slot")} }
            for (key, slot) in slots {
                div { key: "{key}", class: "report-slot",
                    button { class: "report-slot-button", r#type: "button",
                        aria_expanded: if selected() == Some(key) { "true" } else { "false" },
                        onclick: move |_| {
                            let current = selected();
                            selected.set(toggle_slot_selection(current, key));
                        },
                        MeterRow {
                            label: i18n.t(&format!("slot-{key}")),
                            percent: slot.score.percent,
                            band: slot.score.percent.map(|percent| report.bands.band(percent)),
                            detail: i18n.t_with("reports-cell-due", &[("due", FluentValue::from(slot.score.due))]),
                            if weakest == Some(key) {
                                span { class: "report-slot-weakest", {i18n.t("reports-slot-weakest")} }
                            }
                        }
                    }
                    if selected() == Some(key) {
                        SlotDeeds { deeds: slot.deeds.clone(), bands: report.bands }
                    }
                }
            }
        }
    }
}

fn toggle_slot_selection<'a>(selected: Option<&'a str>, slot: &'a str) -> Option<&'a str> {
    (selected != Some(slot)).then_some(slot)
}

#[component]
fn SlotDeeds(deeds: Vec<SlotDeed>, bands: ScoreBands) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    rsx! {
        ul { class: "report-slot-deeds",
            for deed in deeds {
                li { key: "{deed.deed_id.0}",
                    MeterRow {
                        label: deed_name(&state.read(), &i18n, deed.deed_id),
                        percent: deed.score.percent,
                        band: deed.score.percent.map(|percent| bands.band(percent)),
                        detail: if deed.days_not_done > 0 {
                            i18n.t_with("reports-missed-days", &[("days", FluentValue::from(deed.days_not_done))])
                        } else {
                            i18n.t_with("reports-deed-due", &[("due", FluentValue::from(deed.score.due))])
                        },
                    }
                }
            }
        }
    }
}

#[component]
fn HabitBlock(report: Rc<Report>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let mut selected = use_signal(|| None::<String>);
    let sources = habit_sources(&state.read().data);
    let Ok(habits) = habit_scores(&report, &sources, &report.days) else {
        return rsx! { p { class: "status-banner", role: "alert", {i18n.t("reports-error")} } };
    };
    if habits.is_empty() {
        return rsx! {};
    }
    let bands = report.bands;
    rsx! {
        section { class: "report-block report-habits", aria_labelledby: "reports-habit-title",
            h2 { class: "report-block-title", id: "reports-habit-title", {i18n.t("reports-by-habit")} }
            for (key, habit) in habits {
                {
                    let expanded = selected.read().as_deref() == Some(key.as_str());
                    let label = i18n.t(&habit_name_key(&key));
                    let selected_key = key.clone();
                    rsx! {
                        div { key: "{key}", class: "report-slot",
                            button { class: "report-slot-button", r#type: "button",
                                aria_expanded: if expanded { "true" } else { "false" },
                                onclick: move |_| {
                                    let next = toggle_slot_selection(selected.peek().as_deref(), &selected_key)
                                        .map(str::to_owned);
                                    selected.set(next);
                                },
                                HabitMeterRow { label, score: habit.score, bands }
                            }
                            if expanded {
                                ul { class: "report-slot-deeds",
                                    for (prayer, score) in habit.per_prayer {
                                        li { key: "{prayer.0}",
                                            HabitMeterRow { label: i18n.t(&format!("slot-{}", prayer.0)), score, bands }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn habit_name_key(key: &str) -> String {
    format!("habit-{}", key.replace('_', "-"))
}

#[component]
fn HabitMeterRow(label: String, score: Score, bands: ScoreBands) -> Element {
    let i18n = use_i18n();
    rsx! {
        MeterRow {
            label,
            percent: score.percent,
            band: score.percent.map(|percent| bands.band(percent)),
            detail: i18n.t_with("reports-cell-due", &[("due", FluentValue::from(score.due))]),
        }
    }
}

/// Category scores, weakest first. Groups replace categories once #107 lands.
#[component]
fn CategorySplit(report: Rc<Report>) -> Element {
    let i18n = use_i18n();
    rsx! {
        section { class: "report-block",
            h2 { class: "report-block-title", {i18n.t("reports-category")} }
            for (category, score) in categories_weakest_first(&report) {
                MeterRow { key: "{category.0}",
                    label: i18n.t(&format!("category-{}", category.0)),
                    percent: score.percent,
                    band: score.percent.map(|percent| report.bands.band(percent)),
                    detail: i18n.t_with("reports-category-due", &[("due", FluentValue::from(score.due))]),
                }
            }
        }
    }
}

#[component]
fn NotDue(report: Rc<Report>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    if report.not_due.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { class: "report-block report-not-due",
            h2 { class: "report-block-title", {i18n.t("reports-not-due")} }
            for id in report.not_due.iter() {
                p { key: "{id.0}", {deed_name(&state.read(), &i18n, *id)} }
            }
        }
    }
}

fn deed_name(state: &AppState, i18n: &I18n, id: DeedId) -> String {
    match state.deed_name(id) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => i18n.t("reports-unknown-deed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::context::Actions;
    use werdy_core::{Mark, MarkEntry};
    use werdy_store::{MemoryStore, Store};

    /// A sheet set up on 20 November and seen on 30 November, rendered. With
    /// `marked`, every deed is marked done on that day of November.
    fn rendered(
        sets: &'static [&'static str],
        language: &'static str,
        marked: Option<u8>,
    ) -> String {
        rendered_for(sets, language, marked, Period::Week)
    }

    /// The same sheet, with `period` chosen on the reports page.
    #[allow(clippy::unwrap_used)]
    fn rendered_for(
        sets: &'static [&'static str],
        language: &'static str,
        marked: Option<u8>,
        period: Period,
    ) -> String {
        #[component]
        fn Harness(
            sets: &'static [&'static str],
            language: &'static str,
            marked: Option<u8>,
            period: Period,
        ) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let mut app = AppState::start(
                    &MemoryStore::default(),
                    WerdyDay::new(2026, 11, 20).unwrap(),
                    Vec::new(),
                );
                app.data.settings.language = language.to_owned();
                for set in sets {
                    app.toggle_set(set).unwrap();
                }
                if let Some(number) = marked {
                    let day = WerdyDay::new(2026, 11, number).unwrap();
                    let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
                    for id in ids {
                        app.data
                            .marks
                            .insert((id, day), MarkEntry::new(Mark::Done, day));
                    }
                }
                app.today = WerdyDay::new(2026, 11, 30).unwrap();
                app.report_period = period;
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            rsx! { ReportsScreen {} }
        }

        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                sets,
                language,
                marked,
                period,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    fn rendered_reports(sets: &'static [&'static str], language: &'static str) -> String {
        rendered(sets, language, Some(24))
    }

    /// The reports page with the streak switch on or off.
    #[allow(clippy::unwrap_used)]
    fn rendered_with_streak(shown: bool) -> String {
        #[component]
        fn Harness(shown: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let mut app = AppState::start(
                    &MemoryStore::default(),
                    WerdyDay::new(2026, 11, 20).unwrap(),
                    Vec::new(),
                );
                app.data.settings.language = "en".to_owned();
                app.toggle_set("five_prayers").unwrap();
                app.data.settings.show_streak = shown;
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| Actions::new(state, store));
            rsx! { ReportsScreen {} }
        }
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { shown });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn reports_show_the_streak_card_unless_it_is_switched_off() {
        let on = rendered_with_streak(true);
        assert!(on.contains("id=\"streak-card\""));
        assert!(on.contains("0 days in a row"));
        assert!(on.contains("Your best streak: 0 days"));
        let off = rendered_with_streak(false);
        assert!(!off.contains("id=\"streak-card\""));
    }

    #[allow(clippy::unwrap_used)]
    fn in_order(html: &str, texts: &[&str]) -> bool {
        let positions: Vec<_> = texts.iter().map(|text| html.find(text).unwrap()).collect();
        positions.windows(2).all(|pair| pair[0] < pair[1])
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn reports_show_prayer_slot_scores_in_day_order_in_both_languages() {
        for (language, title, names, weakest, due, category) in [
            (
                "en",
                "Deeds by prayer time",
                ["Fajr", "Dhuhr", "Asr", "Maghrib", "Isha"],
                "Weakest",
                "7 due deeds",
                "By category",
            ),
            (
                "ar",
                "الأعمال حسب وقت الصلاة",
                ["الفجر", "الظهر", "العصر", "المغرب", "العشاء"],
                "الأضعف",
                "7 أعمال مستحقة",
                "حسب الفئة",
            ),
        ] {
            let html = rendered_reports(&["five_prayers", "quran"], language);
            assert!(in_order(&html, &[title, category]));
            let (_, block) = html.split_once(title).unwrap();
            let (block, _) = block.split_once("</section>").unwrap();
            let buttons: Vec<_> = block.split("<button ").skip(1).collect();
            assert_eq!(buttons.len(), names.len());
            for (index, (button, name)) in buttons.iter().zip(names).enumerate() {
                assert!(button.contains(&format!(">{name}<")), "{button}");
                assert!(button.contains(">14%</strong>"), "{button}");
                assert!(button.contains(due), "{button}");
                assert!(button.contains("aria-expanded=\"false\""), "{button}");
                assert_eq!(button.contains(weakest), index == 0);
            }
        }
    }

    #[test]
    fn prayer_slot_selection_opens_switches_and_closes() {
        let fajr = toggle_slot_selection(None, "fajr");
        assert_eq!(fajr, Some("fajr"));
        let dhuhr = toggle_slot_selection(fajr, "dhuhr");
        assert_eq!(dhuhr, Some("dhuhr"));
        assert_eq!(toggle_slot_selection(dhuhr, "dhuhr"), None);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn reports_show_habit_scores_in_both_languages() {
        // Friday has one Jumuah sunnah in place of two Dhuhr sunnah deeds.
        for (language, slot_title, habit_title, rows) in [
            (
                "en",
                "Deeds by prayer time",
                "Habits across the prayers",
                [
                    ("Opening takbir", "35 due deeds", 14),
                    ("Regular sunnah prayers", "34 due deeds", 15),
                    ("Dua between adhan and iqama", "35 due deeds", 14),
                ],
            ),
            (
                "ar",
                "الأعمال حسب وقت الصلاة",
                "العادات عبر الصلوات",
                [
                    ("تكبيرة الإحرام", "35 عملًا مستحقًا", 14),
                    ("السنن الرواتب", "34 عملًا مستحقًا", 15),
                    ("الدعاء بين الأذان والإقامة", "35 عملًا مستحقًا", 14),
                ],
            ),
        ] {
            let html = rendered_reports(
                &["mosque_prayer", "sunnah_prayers", "with_every_prayer"],
                language,
            );
            assert!(in_order(&html, &[slot_title, habit_title]));
            let (_, block) = html.split_once(habit_title).unwrap();
            let (block, _) = block.split_once("</section>").unwrap();
            let buttons: Vec<_> = block.split("<button ").skip(1).collect();
            assert_eq!(buttons.len(), rows.len());
            for (button, (name, due, percent)) in buttons.iter().zip(rows) {
                assert!(button.contains(&format!(">{name}<")), "{button}");
                assert!(
                    button.contains(&format!(">{percent}%</strong>")),
                    "{button}"
                );
                assert!(button.contains(due), "{button}");
                assert!(button.contains("aria-expanded=\"false\""), "{button}");
            }
        }
    }

    #[test]
    fn reports_hide_habits_without_sources_or_logging() {
        let no_sources = rendered_reports(&["five_prayers"], "en");
        assert!(!no_sources.contains("Habits across the prayers"));
        let no_logging = rendered(&["mosque_prayer"], "en", None);
        assert!(!no_logging.contains("Habits across the prayers"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn every_catalog_habit_has_a_name_in_both_languages() {
        use crate::i18n::{Language, Texts};

        let catalog = crate::editor_data::catalog().unwrap();
        let texts = Texts::load();
        for habit in &catalog.habits {
            let key = habit_name_key(&habit.key);
            for language in [Language::English, Language::Arabic] {
                assert_ne!(texts.get(language, &key, &[]), key, "{language:?}");
            }
        }
    }

    #[test]
    fn prayers_then_sunnah_come_before_every_other_block() {
        let html = rendered_reports(&["five_prayers", "sunnah_prayers", "quran"], "en");
        assert!(in_order(
            &html,
            &[
                "The five prayers",
                "Sunnah",
                "Days and months",
                "The rest of your deeds",
                "Strongest and weakest",
            ]
        ));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn the_rawatib_line_counts_due_deeds_in_both_languages() {
        for (language, name, expected) in [
            ("en", "The regular sunnah", "Out of "),
            ("ar", "السنن الرواتب", "من "),
        ] {
            let html = rendered_reports(&["sunnah_prayers"], language);
            let (_, sunnah) = html.split_once("id=\"reports-sunnah-title\"").unwrap();
            let (_, line) = sunnah.split_once(&format!(">{name}</span>")).unwrap();
            let (row, _) = line.split_once("</small>").unwrap();
            let (_, detail) = row.rsplit_once('>').unwrap();
            assert!(detail.starts_with(expected), "{language}: {detail}");
        }
    }

    #[test]
    fn sunnah_lists_the_rawatib_then_witr_and_duha() {
        let html = rendered_reports(&["sunnah_prayers", "night_prayer", "morning_evening"], "en");
        assert!(in_order(
            &html,
            &["The regular sunnah", ">Witr<", ">Duha prayer<"]
        ));
    }

    #[test]
    fn a_sheet_without_prayer_or_sunnah_deeds_shows_no_prayers_first_card() {
        let html = rendered_reports(&["quran"], "en");
        assert!(html.contains("Days and months"));
        assert!(!html.contains("report-prayers-first"));
        assert!(!html.contains("Deeds by prayer time"));
    }

    #[test]
    fn a_sheet_without_sunnah_deeds_shows_no_sunnah_block() {
        let html = rendered_reports(&["five_prayers"], "en");
        assert!(html.contains("The five prayers"));
        assert!(!html.contains("reports-sunnah-title"));
    }

    #[test]
    fn a_new_owner_sees_unmarked_days_as_not_logged_not_missed() {
        let html = rendered(&["five_prayers", "sunnah_prayers"], "ar", None);
        assert!(html.contains("data-kind=\"before\""));
        assert!(!html.contains("data-kind=\"unmarked\""));
        assert!(!html.contains("report-prayer-total"));
        assert!(!html.contains("report-lead-score"));
        assert!(!html.contains("class=\"report-score\""));
        assert!(!html.contains("الأعمال حسب وقت الصلاة"));
        assert!(html.contains("لم تُسجَّل بعد"));
    }

    #[test]
    fn after_the_first_mark_later_unmarked_days_are_missed_again() {
        let html = rendered(&["five_prayers"], "en", Some(25));
        assert!(html.contains("data-kind=\"before\""));
        assert!(html.contains("data-kind=\"unmarked\""));
        assert!(html.contains("report-prayer-total"));
        assert!(html.contains("report-lead-score"));
    }

    #[test]
    fn the_grid_has_a_date_number_per_day_column() {
        let html = rendered(&["five_prayers"], "en", Some(25));
        assert!(in_order(
            &html,
            &[
                "report-grid-date\" aria-hidden=\"true\">23<",
                "report-grid-date\" aria-hidden=\"true\">24<",
                "report-grid-date\" aria-hidden=\"true\">29<"
            ]
        ));
    }

    #[test]
    fn a_week_keeps_roomy_cells_and_a_month_or_more_packs_them_tight() {
        assert_eq!(grid_density(3), "roomy");
        assert_eq!(grid_density(7), "roomy");
        assert_eq!(grid_density(10), "roomy");
        assert_eq!(grid_density(12), "dense");
        assert_eq!(grid_density(26), "dense");
        assert_eq!(grid_density(30), "dense");
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_week_or_month_cell_takes_its_band_unless_it_is_all_before_the_first_mark() {
        let bands = ScoreBands::default();
        let days = [
            WerdyDay::new(2026, 11, 1).unwrap(),
            WerdyDay::new(2026, 11, 7).unwrap(),
        ];
        let score = |percent: Option<u8>| Score {
            earned: werdy_core::ScoreValue::ZERO,
            due: usize::from(percent.is_some()),
            percent,
        };
        let first = Some(WerdyDay::new(2026, 11, 1).unwrap());
        let later = Some(WerdyDay::new(2026, 11, 8).unwrap());
        assert_eq!(share_kind(score(Some(100)), bands, &days, first), "good");
        assert_eq!(share_kind(score(Some(0)), bands, &days, first), "low");
        assert_eq!(share_kind(score(None), bands, &days, first), "none");
        assert_eq!(share_kind(score(Some(0)), bands, &days, later), "before");
        assert_eq!(share_kind(score(Some(0)), bands, &days, None), "before");
    }

    #[test]
    fn a_month_draws_every_day_of_the_period_in_tight_cells() {
        let html = rendered_for(&["five_prayers"], "ar", Some(25), Period::Month);
        assert!(html.contains("data-density=\"dense\" style=\"--days: 30\""));
        assert_eq!(html.matches("class=\"report-grid-date\"").count(), 30);
        assert!(html.contains("كل عمود يوم، من 31 أكتوبر"), "{html}");
        assert!(!html.contains("آخر الأيام"));
    }

    #[test]
    fn six_months_draw_a_column_per_week_with_a_legend_line() {
        let html = rendered_for(&["five_prayers"], "ar", Some(25), Period::SixMonths);
        assert!(html.contains("style=\"--days: 26\""));
        assert!(html.contains("كل عمود أسبوع"));
        assert!(html.contains("لون الخانة"));
        assert!(html.contains("report-dot\" role=\"img\" data-kind=\"low\""));
        assert!(html.contains("report-dot\" role=\"img\" data-kind=\"none\""));
    }

    #[test]
    fn a_year_draws_a_column_per_month() {
        let html = rendered_for(&["five_prayers"], "en", Some(25), Period::Year);
        // 30 November 2025 to 29 November 2026: a lone day of last November, then twelve months.
        assert!(html.contains("style=\"--days: 13\""));
        assert!(html.contains("One column per month"));
    }

    #[test]
    fn rest_tiles_add_to_one_hundred_when_the_period_straddles_the_first_mark() {
        let html = rendered(&["quran"], "en", Some(29));
        let block = html
            .split("id=\"reports-rest-title\"")
            .nth(1)
            .and_then(|tail| tail.split("</section>").next())
            .unwrap_or_default();
        assert!(block.contains("Not marked yet"), "{block}");
        let total: u32 = block
            .split("report-tile-value\">")
            .skip(1)
            .filter_map(|tail| tail.split('%').next())
            .filter_map(|number| number.trim().parse::<u32>().ok())
            .sum();
        assert_eq!(total, 100, "{block}");
    }

    #[test]
    fn every_headline_percent_is_coloured_by_its_band() {
        let html = rendered(&["five_prayers", "quran"], "en", Some(25));
        assert!(html.contains("class=\"report-score\" data-band=\"low\""));
    }

    #[test]
    fn a_percent_reads_left_to_right_as_one_piece() {
        let texts = crate::i18n::Texts::load();
        let text = texts.get(
            crate::i18n::Language::Arabic,
            "reports-percent",
            &[("percent", FluentValue::from(0))],
        );
        assert!(text.starts_with('\u{2068}'), "{text:?}");
        assert!(text.ends_with('\u{2069}'), "{text:?}");
        assert!(text.trim_matches(['\u{2068}', '\u{2069}']).ends_with('%'));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn day_and_prayer_selection_toggle_and_clear_when_out_of_range() {
        let day_a = WerdyDay::new(2026, 11, 24).unwrap();
        let day_b = WerdyDay::new(2026, 11, 25).unwrap();
        let outside = WerdyDay::new(2026, 11, 10).unwrap();
        let today = WerdyDay::new(2026, 11, 30).unwrap();

        assert_eq!(toggle_day_selection(None, day_a), Some(day_a));
        assert_eq!(toggle_day_selection(Some(day_a), day_b), Some(day_b));
        assert_eq!(toggle_day_selection(Some(day_b), day_b), None);

        let days = [day_a, day_b];
        assert_eq!(retain_selected_day(Some(day_a), &days, None), Some(day_a));
        assert_eq!(retain_selected_day(Some(outside), &days, None), None);
        assert_eq!(
            retain_selected_day(Some(today), &days, Some(today)),
            Some(today)
        );
        assert_eq!(retain_selected_day(Some(today), &days, None), None);

        let fajr_a = toggle_prayer_selection(None, "fajr", day_a);
        assert_eq!(
            fajr_a,
            Some(SelectedPrayerCell {
                slot: "fajr".to_owned(),
                day: day_a,
            })
        );
        let dhuhr_a = toggle_prayer_selection(fajr_a.clone(), "dhuhr", day_a);
        assert_eq!(
            dhuhr_a,
            Some(SelectedPrayerCell {
                slot: "dhuhr".to_owned(),
                day: day_a,
            })
        );
        assert_eq!(
            toggle_prayer_selection(dhuhr_a.clone(), "dhuhr", day_a),
            None
        );

        let slots = vec!["fajr".to_owned(), "dhuhr".to_owned()];
        assert_eq!(
            retain_selected_prayer(fajr_a.as_ref(), true, &days, &slots),
            fajr_a
        );
        assert_eq!(
            retain_selected_prayer(fajr_a.as_ref(), false, &days, &slots),
            None
        );
        assert_eq!(
            retain_selected_prayer(
                Some(&SelectedPrayerCell {
                    slot: "fajr".to_owned(),
                    day: outside,
                }),
                true,
                &days,
                &slots,
            ),
            None
        );
        assert_eq!(
            retain_selected_prayer(
                Some(&SelectedPrayerCell {
                    slot: "isha".to_owned(),
                    day: day_a,
                }),
                true,
                &days,
                &slots,
            ),
            None
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn jump_to_day_selects_the_day_clamped_to_today_and_opens_the_sheet() {
        let today = WerdyDay::new(2026, 11, 30).unwrap();
        let past = WerdyDay::new(2026, 11, 24).unwrap();
        let future = WerdyDay::new(2026, 12, 2).unwrap();
        let mut app = AppState::start(&MemoryStore::default(), today, Vec::new());
        app.show_screen(Screen::Reports);

        jump_to_day(&mut app, past);
        assert_eq!(app.viewing, past);
        assert_eq!(app.screen, Screen::Sheet);

        app.show_screen(Screen::Reports);
        jump_to_day(&mut app, future);
        assert_eq!(app.viewing, today);
        assert_eq!(app.screen, Screen::Sheet);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn day_bar_and_prayer_cell_strips_format_date_score_and_status() {
        let start = WerdyDay::new(2026, 11, 20).unwrap();
        let marked_day = WerdyDay::new(2026, 11, 25).unwrap();
        let today = WerdyDay::new(2026, 11, 30).unwrap();
        let mut app = AppState::start(&MemoryStore::default(), start, Vec::new());
        app.toggle_set("five_prayers").unwrap();
        let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
        for id in ids {
            app.data
                .marks
                .insert((id, marked_day), MarkEntry::new(Mark::Done, marked_day));
        }
        app.today = today;
        app.report_period = Period::Week;
        let report = app.report().unwrap();
        let texts = Rc::new(crate::i18n::Texts::load());

        for (language, expected_open, expected_today_open) in [
            (
                crate::i18n::Language::English,
                "Open this day",
                "Open Today",
            ),
            (
                crate::i18n::Language::Arabic,
                "افتح هذا اليوم",
                "افتح اليوم",
            ),
        ] {
            let i18n = I18n::for_tests(Rc::clone(&texts), language);
            let bar = day_bar_strip(&i18n, &app, &report, marked_day, true).unwrap();
            assert_eq!(bar.day, marked_day);
            assert!(
                bar.score_text
                    .as_deref()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}'], "")
                    .contains("100%")
            );
            assert_eq!(bar.band, Some(Band::Good));
            assert_eq!(bar.open_label, expected_open);

            let today_bar = day_bar_strip(&i18n, &app, &report, today, true).unwrap();
            assert_eq!(today_bar.day, today);
            assert_eq!(today_bar.score_text, None);
            assert_eq!(today_bar.open_label, expected_today_open);

            let cell = PrayerDay {
                day: marked_day,
                dot: DayDot::Done,
                unmarked: false,
                congregation: false,
                noted: false,
                added_later: false,
                deed_id: None,
            };
            let prayer = prayer_cell_strip(&i18n, &report, "fajr", &cell, Some(marked_day));
            assert_eq!(prayer.day, marked_day);
            assert!(prayer.prayer_status.is_some());
            assert_eq!(prayer.prayer_kind, Some("done"));
            assert!(
                prayer
                    .score_text
                    .as_deref()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}'], "")
                    .contains("100%")
            );
            assert_eq!(prayer.open_label, expected_open);
        }
    }

    #[test]
    fn day_bars_and_daily_prayer_cells_render_as_tappable_buttons() {
        let week_html = rendered_for(&["five_prayers", "quran"], "en", Some(25), Period::Week);
        assert!(week_html.contains("<button type=\"button\" class=\"report-day-bar\""));
        assert!(
            week_html.contains("<button type=\"button\" class=\"report-day-bar report-today-bar\"")
        );
        assert!(
            week_html.contains("<button type=\"button\" class=\"report-dot report-dot-button\"")
        );
        assert!(week_html.contains("aria-pressed=\"false\""));

        let month_html = rendered_for(&["five_prayers"], "en", Some(25), Period::Month);
        assert!(month_html.contains("<button type=\"button\" class=\"report-day-bar\""));
        assert!(
            month_html.contains("<button type=\"button\" class=\"report-dot report-dot-button\"")
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn find_prayer_cell_returns_matching_prayer_cell_and_strip_across_prayers_and_days() {
        let start = WerdyDay::new(2026, 11, 20).unwrap();
        let day_a = WerdyDay::new(2026, 11, 24).unwrap();
        let day_b = WerdyDay::new(2026, 11, 25).unwrap();
        let today = WerdyDay::new(2026, 11, 30).unwrap();
        let mut app = AppState::start(&MemoryStore::default(), start, Vec::new());
        app.toggle_set("five_prayers").unwrap();
        let deed_for = |slot: &str| {
            app.data
                .deeds
                .iter()
                .find(|deed| deed.rule_on(day_a).is_some_and(|rule| rule.slot.0 == slot))
                .unwrap()
                .id
        };
        let fajr_id = deed_for("fajr");
        let dhuhr_id = deed_for("dhuhr");
        app.data
            .marks
            .insert((fajr_id, day_a), MarkEntry::new(Mark::Done, day_a));
        app.data.marks.insert(
            (fajr_id, day_b),
            MarkEntry::new(Mark::partial_without_target(), day_b),
        );
        app.data
            .marks
            .insert((dhuhr_id, day_a), MarkEntry::new(Mark::Missed, day_a));
        app.data
            .marks
            .insert((dhuhr_id, day_b), MarkEntry::new(Mark::Done, day_b));
        app.today = today;
        app.report_period = Period::Week;

        let report = app.report().unwrap();
        let prayers = fard_prayer_sources(&app.data);
        let grid = prayer_grid(&report, &prayers, &report.days).unwrap();
        let day_rows: Vec<(String, Vec<PrayerDay>)> = grid
            .iter()
            .map(|row| (row.prayer.0.clone(), row.days.clone()))
            .collect();
        let texts = Rc::new(crate::i18n::Texts::load());
        let i18n = I18n::for_tests(texts, crate::i18n::Language::English);
        let first_marked = Some(day_a);

        let fajr_a_choice = SelectedPrayerCell {
            slot: "fajr".to_owned(),
            day: day_a,
        };
        let fajr_a_cell = find_prayer_cell(&day_rows, &fajr_a_choice).unwrap();
        assert_eq!(fajr_a_cell.day, day_a);
        assert_eq!(fajr_a_cell.dot, DayDot::Done);
        let fajr_a_strip = prayer_cell_strip(
            &i18n,
            &report,
            &fajr_a_choice.slot,
            fajr_a_cell,
            first_marked,
        );
        assert_eq!(fajr_a_strip.prayer_kind, Some("done"));
        assert!(
            fajr_a_strip
                .prayer_status
                .as_deref()
                .unwrap()
                .contains("Fajr")
        );

        let dhuhr_a_choice = SelectedPrayerCell {
            slot: "dhuhr".to_owned(),
            day: day_a,
        };
        let dhuhr_a_cell = find_prayer_cell(&day_rows, &dhuhr_a_choice).unwrap();
        assert_eq!(dhuhr_a_cell.day, day_a);
        assert_eq!(dhuhr_a_cell.dot, DayDot::Missed);
        let dhuhr_a_strip = prayer_cell_strip(
            &i18n,
            &report,
            &dhuhr_a_choice.slot,
            dhuhr_a_cell,
            first_marked,
        );
        assert_eq!(dhuhr_a_strip.prayer_kind, Some("missed"));
        assert!(
            dhuhr_a_strip
                .prayer_status
                .as_deref()
                .unwrap()
                .contains("Dhuhr")
        );

        let fajr_b_choice = SelectedPrayerCell {
            slot: "fajr".to_owned(),
            day: day_b,
        };
        let fajr_b_cell = find_prayer_cell(&day_rows, &fajr_b_choice).unwrap();
        assert_eq!(fajr_b_cell.day, day_b);
        assert_eq!(fajr_b_cell.dot, DayDot::Partial);
        let fajr_b_strip = prayer_cell_strip(
            &i18n,
            &report,
            &fajr_b_choice.slot,
            fajr_b_cell,
            first_marked,
        );
        assert_eq!(fajr_b_strip.prayer_kind, Some("partial"));
        assert!(
            fajr_b_strip
                .prayer_status
                .as_deref()
                .unwrap()
                .contains("Fajr")
        );

        assert_eq!(
            find_prayer_cell(
                &day_rows,
                &SelectedPrayerCell {
                    slot: "unknown".to_owned(),
                    day: day_a,
                },
            ),
            None
        );
        assert_eq!(
            find_prayer_cell(
                &day_rows,
                &SelectedPrayerCell {
                    slot: "fajr".to_owned(),
                    day: start,
                },
            ),
            None
        );
    }
}
