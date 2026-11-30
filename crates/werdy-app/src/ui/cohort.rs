//! Support screens (decision 0053): the cohort dashboard, one student, the
//! add deed sheet, and the Support card in settings. They show what
//! `crate::cohort` returns and send taps back to the `CohortSource`; they
//! hold no scoring.

use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{
    CategoryKey, DeedId, DeedRule, FlagState, PrayerPeriod, Schedule, SlotKey, Weekday, WerdyDay,
};
use werdy_store::DeedName;

use super::context::{I18n, use_i18n};
use super::icons::{CheckIcon, CrossIcon, HalfIcon};
use crate::cohort::{
    CalendarDay, CohortInfo, CohortSource, CohortSummary, DeedRow, DeedScope, MarkKind, NewDeed,
    PrayerBlock, StudentInfo, StudentRow, Tone, cohort_summary, dashboard_rows, deed_rows,
    month_calendar, prayer_block,
};
use crate::{account::runtime::AccountView, state::AppState};

/// The cohort source, shared by every Support screen. A change bumps the
/// version so the screens read again.
#[derive(Clone)]
pub struct CohortHandle {
    source: Rc<RefCell<dyn CohortSource>>,
    version: Signal<u32>,
    account_status: Option<Signal<AccountView>>,
    pub(super) live: Option<Rc<RefCell<crate::cohort::live::LiveCohorts>>>,
}

impl CohortHandle {
    pub fn new(source: impl CohortSource + 'static, version: Signal<u32>) -> Self {
        Self {
            source: Rc::new(RefCell::new(source)),
            version,
            account_status: None,
            live: None,
        }
    }

    pub fn real(version: Signal<u32>, account_status: Signal<AccountView>) -> Self {
        let live = Rc::new(RefCell::new(crate::cohort::live::LiveCohorts::default()));
        Self {
            source: live.clone(),
            live: Some(live),
            version,
            account_status: Some(account_status),
        }
    }

    pub(super) fn notify(&self) {
        let mut version = self.version;
        let next = version.peek().wrapping_add(1);
        version.set(next);
    }

    pub(super) fn subscribe(&self) {
        let _ = self.version.read();
    }

    fn can_show_cohorts(&self) -> bool {
        self.account_status.is_none_or(|status| {
            self.live
                .as_ref()
                .is_some_and(|live| live.borrow().is_current(status.read().generation))
        })
    }

    pub(super) fn current_live(&self) -> Option<&Rc<RefCell<crate::cohort::live::LiveCohorts>>> {
        self.live.as_ref().filter(|_| self.can_show_cohorts())
    }

    pub fn cohorts(&self) -> Vec<CohortInfo> {
        let _ = self.version.read();
        if !self.can_show_cohorts() {
            return Vec::new();
        }
        self.source.borrow().cohorts()
    }

    pub fn students(&self, cohort: &str) -> Vec<StudentInfo> {
        let _ = self.version.read();
        if !self.can_show_cohorts() {
            return Vec::new();
        }
        self.source.borrow().students(cohort)
    }

    fn roster_size(&self, cohort: &str) -> usize {
        self.current_live().map_or_else(
            || self.students(cohort).len(),
            |live| live.borrow().snapshot.roster(cohort).len(),
        )
    }

    fn unavailable_students(&self, cohort: &str) -> Vec<(String, String)> {
        self.current_live().map_or_else(Vec::new, |live| {
            live.borrow()
                .snapshot
                .unavailable_students(cohort)
                .map(|student| {
                    (
                        student.id.clone(),
                        student.email.clone().unwrap_or_else(|| student.id.clone()),
                    )
                })
                .collect()
        })
    }

    /// Whether the signed in person follows a cohort, so the Support tab shows.
    pub fn has_support(&self) -> bool {
        !self.cohorts().is_empty()
    }

    pub fn locked_deeds(&self, own: &werdy_store::OwnerData) -> BTreeSet<DeedId> {
        let _ = self.version.read();
        self.source.borrow().locked_deeds(own)
    }

    pub fn my_cohort(&self) -> Option<String> {
        let _ = self.version.read();
        if !self.can_show_cohorts() {
            return None;
        }
        self.source.borrow().my_cohort()
    }

    fn change<T>(
        &self,
        change: impl FnOnce(&mut dyn CohortSource) -> Result<T, crate::cohort::CohortError>,
    ) -> Result<T, crate::cohort::CohortError> {
        if !self.can_show_cohorts() {
            return Err(crate::cohort::CohortError::Unavailable);
        }
        let result = change(&mut *self.source.borrow_mut());
        if result.is_err()
            && let Some(live) = &self.live
        {
            live.borrow_mut().error = Some("support-error");
        }
        self.notify();
        if let Some(live) = &self.live {
            let pending = live.borrow().pending.clone();
            if let Some(request) = pending.filter(|_| result.is_ok()) {
                super::cohort_live::run(self.clone(), request);
            }
        }
        result
    }
}

/// Which Support screen and sheet are open.
#[derive(Clone, Debug, PartialEq)]
pub struct SupportUi {
    cohort: usize,
    period: PrayerPeriod,
    student: Option<String>,
    adding: Option<DeedScope>,
}

impl Default for SupportUi {
    fn default() -> Self {
        Self {
            cohort: 0,
            period: PrayerPeriod::Yesterday,
            student: None,
            adding: None,
        }
    }
}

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

fn percent_text(i18n: &I18n, percent: Option<u8>) -> String {
    percent.map_or_else(
        || i18n.t("support-no-score"),
        |value| i18n.t_with("reports-percent", &[("percent", FluentValue::from(value))]),
    )
}

fn deed_name(i18n: &I18n, name: &DeedName) -> String {
    match name {
        DeedName::Key(key) => i18n.t(key),
        DeedName::Text(text) => text.clone(),
    }
}

#[component]
fn PrayerIcon(slot: String, tone: &'static str, size: &'static str) -> Element {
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

fn period_keys(period: PrayerPeriod) -> (&'static str, &'static str) {
    match period {
        PrayerPeriod::Yesterday => ("support-period-yesterday", "support-caption-yesterday"),
        PrayerPeriod::ThreeDays => ("support-period-three-days", "support-caption-three-days"),
        PrayerPeriod::Week => ("support-period-week", "support-caption-week"),
        PrayerPeriod::Month => ("support-period-month", "support-caption-month"),
    }
}

const PERIODS: [PrayerPeriod; 4] = [
    PrayerPeriod::Yesterday,
    PrayerPeriod::ThreeDays,
    PrayerPeriod::Week,
    PrayerPeriod::Month,
];

/// The prayers card, first on the dashboard and on a student's page: a switch
/// of period, a percent and a row of day squares per prayer, then the sunnah.
#[component]
fn PrayersCard(block: PrayerBlock, cohort: bool) -> Element {
    let i18n = use_i18n();
    let mut ui = use_context::<Signal<SupportUi>>();
    let period = ui.read().period;
    let (_, caption_key) = period_keys(period);
    let caption = i18n.t(caption_key);
    let caption = if cohort {
        i18n.t_with(
            "support-caption-cohort",
            &[("caption", FluentValue::from(caption))],
        )
    } else {
        caption
    };
    let days = match period {
        PrayerPeriod::Yesterday => 1,
        PrayerPeriod::ThreeDays => 3,
        PrayerPeriod::Week => 7,
        PrayerPeriod::Month => 30,
    };
    rsx! {
        section { class: "cohort-card cohort-prayers", aria_labelledby: "support-prayers-title",
            h2 { id: "support-prayers-title", class: "cohort-card-title", {i18n.t("support-prayers")} }
            div { class: "cohort-switch", role: "tablist", aria_label: i18n.t("support-periods"),
                for choice in PERIODS {
                    button {
                        key: "{period_keys(choice).0}",
                        role: "tab",
                        aria_selected: choice == period,
                        onclick: move |_| ui.write().period = choice,
                        {i18n.t(period_keys(choice).0)}
                    }
                }
            }
            p { class: "cohort-caption", "{caption}" }
            div { class: "cohort-lines",
                for line in block.lines {
                    {let name = i18n.t(&format!("slot-{}", line.slot.0));
                    let tone = Tone::of(line.percent);
                    let percent = percent_text(&i18n, line.percent);
                    let label = i18n.t_with(
                        "support-prayer-percent",
                        &[("prayer", FluentValue::from(name)), ("percent", FluentValue::from(percent.clone()))],
                    );
                    rsx! {
                        div { class: "cohort-line", key: "{line.slot.0}",
                            PrayerIcon { slot: line.slot.0.clone(), tone: tone.name(), size: "large" }
                            div { class: "cohort-cells", role: "img", aria_label: label, style: "--cells: {days}",
                                for (index, cell) in line.cells.iter().enumerate() {
                                    span { key: "{index}", class: "cohort-cell", "data-tone": Tone::of(*cell).name() }
                                }
                            }
                            strong { class: "cohort-percent", "data-tone": tone.name(), "{percent}" }
                        }
                    }}
                }
            }
            ul { class: "cohort-legend",
                for (tone, key) in [
                    (Tone::Good, "support-legend-good"),
                    (Tone::Mid, "support-legend-mid"),
                    (Tone::Low, "support-legend-low"),
                    (Tone::Empty, "support-legend-empty"),
                ] {
                    li { key: "{key}",
                        span { class: "cohort-cell cohort-swatch", "data-tone": tone.name(), aria_hidden: "true" }
                        {i18n.t(key)}
                    }
                }
            }
            div { class: "cohort-sunnah",
                span { class: "cohort-sunnah-name", {i18n.t("support-sunnah")} }
                strong { class: "cohort-percent", "data-tone": Tone::of(block.sunnah).name(),
                    {percent_text(&i18n, block.sunnah)}
                }
            }
        }
    }
}

fn blocks_for(
    students: &[&StudentInfo],
    period: PrayerPeriod,
    today: WerdyDay,
) -> Option<PrayerBlock> {
    let records: Vec<_> = students.iter().map(|student| &student.records).collect();
    prayer_block(&records, period, today).ok()
}

#[component]
fn SummaryTiles(summary: CohortSummary) -> Element {
    let i18n = use_i18n();
    let attention_tone = if summary.needs_attention > 0 {
        Tone::Low
    } else {
        Tone::Empty
    };
    let logged_tone = if summary.students > 0 && summary.logged_yesterday == summary.students {
        Tone::Good
    } else {
        Tone::Empty
    };
    let tiles = [
        (
            "support-summary-students",
            i18n.num(summary.students),
            Tone::Empty,
        ),
        (
            "support-summary-average",
            percent_text(&i18n, summary.weekly_average),
            Tone::of(summary.weekly_average),
        ),
        (
            "support-summary-attention",
            i18n.num(summary.needs_attention),
            attention_tone,
        ),
        (
            "support-summary-logged",
            i18n.num(summary.logged_yesterday),
            logged_tone,
        ),
    ];
    rsx! {
        ul { class: "cohort-summary", aria_label: i18n.t("support-summary-label"),
            for (key, amount, tone) in tiles {
                li { key: "{key}",
                    strong { "data-tone": tone.name(), "{amount}" }
                    span { class: "cohort-caption", {i18n.t(key)} }
                }
            }
        }
    }
}

fn weekly_status(tone: Tone) -> &'static str {
    match tone {
        Tone::Good => "support-status-good",
        Tone::Mid => "support-status-mid",
        Tone::Low => "support-status-low",
        Tone::Empty => "support-no-score",
    }
}

#[component]
fn DashboardStudent(row: StudentRow) -> Element {
    let i18n = use_i18n();
    let mut ui = use_context::<Signal<SupportUi>>();
    let tone = Tone::of(row.week.percent);
    let prayers = percent_text(&i18n, row.prayers);
    let sunnah = percent_text(&i18n, row.sunnah);
    let percent = percent_text(&i18n, row.week.percent);
    let days = under_logged_text(&i18n, &row);
    let flagged = row.flag == FlagState::Flagged;
    rsx! {
        button {
            class: "cohort-student",
            onclick: move |_| ui.write().student = Some(row.id.clone()),
            span { class: "cohort-student-main",
                span { class: "cohort-student-name", "{row.name}" }
                span { class: "cohort-student-prayers",
                    for (slot, tone) in row.yesterday.iter() {
                        PrayerIcon { key: "{slot.0}", slot: slot.0.clone(), tone: tone.name(), size: "small" }
                    }
                }
                span { class: "cohort-caption cohort-student-prayer-scores",
                    span { {i18n.t_with("support-row-prayers", &[("percent", FluentValue::from(prayers))])} }
                    span { {i18n.t_with("support-row-sunnah", &[("percent", FluentValue::from(sunnah))])} }
                }
            }
            span { class: "cohort-student-score",
                strong { class: "cohort-percent", "data-tone": tone.name(), "{percent}" }
                small { class: "cohort-caption", {i18n.t(weekly_status(tone))} }
                if flagged { strong { class: "cohort-flag", {i18n.t("support-flagged")} } }
                small { class: "cohort-caption", "{days}" }
            }
        }
    }
}

fn under_logged_text(i18n: &I18n, row: &StudentRow) -> String {
    if row.flag == FlagState::Unknown {
        return i18n.t("support-flag-unknown");
    }
    let key = if row.run_may_continue {
        "support-under-logged-at-least"
    } else {
        "support-under-logged-days"
    };
    i18n.t_with(key, &[("count", FluentValue::from(row.under_logged_days))])
}

/// The Support tab: the cohort switch, the prayers card, then the students.
#[component]
pub fn SupportScreen() -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let mut ui = use_context::<Signal<SupportUi>>();
    let state = use_context::<Signal<AppState>>();
    let today = state.read().today;
    if !handle.can_show_cohorts() {
        return rsx! {};
    }
    let cohorts = handle.cohorts();
    if let Some(id) = ui.read().student.clone() {
        return rsx! { StudentScreen { id } };
    }
    let Some(cohort) = cohorts.get(ui.read().cohort).or(cohorts.first()).cloned() else {
        return rsx! { super::cohort_live::LiveStatus {} };
    };
    let students = handle.students(&cohort.id);
    let unavailable = handle.unavailable_students(&cohort.id);
    let block = if unavailable.is_empty() {
        let refs: Vec<_> = students.iter().collect();
        blocks_for(&refs, ui.read().period, today)
    } else {
        None
    };
    let live = handle.current_live().map(|live| live.borrow());
    let flag_context = live
        .as_ref()
        .and_then(|live| live.snapshot.flag_context.as_ref());
    let rows = dashboard_rows(&students, today, flag_context);
    let summary = if unavailable.is_empty() && rows.len() == students.len() {
        cohort_summary(&rows).ok()
    } else {
        None
    };
    let selected = cohorts
        .iter()
        .position(|candidate| candidate.id == cohort.id)
        .unwrap_or(0);
    rsx! {
        div { class: "cohort-screen",
            header { class: "cohort-header",
                h1 { class: "cohort-title", {i18n.t("support-title")} }
                super::cohort_live::InviteButton { cohort: cohort.id.clone() }
                div { class: "cohort-switch", role: "tablist", aria_label: i18n.t("support-cohorts-label"),
                    for (index, option) in cohorts.iter().enumerate() {
                        button {
                            key: "{option.id}",
                            role: "tab",
                            aria_selected: index == selected,
                            onclick: move |_| ui.write().cohort = index,
                            {i18n.t_with("support-cohort-tab", &[
                                ("name", FluentValue::from(option.name.clone())),
                                ("count", FluentValue::from(i18n.num(handle.roster_size(&option.id)))),
                            ])}
                        }
                    }
                }
            }
            super::cohort_live::LiveStatus {}
            if let Some(block) = block { PrayersCard { block, cohort: true } }
            if let Some(summary) = summary { SummaryTiles { summary } }
            section { class: "cohort-students", aria_labelledby: "support-students-title",
                div { class: "cohort-students-head",
                    h2 { id: "support-students-title", class: "cohort-card-title", {i18n.t("support-students")} }
                    span { class: "cohort-caption", {i18n.t("support-students-hint")} }
                }
                if rows.is_empty() && unavailable.is_empty() {
                    p { class: "cohort-caption", {i18n.t("support-no-students")} }
                }
                if !unavailable.is_empty() {
                    p { class: "cohort-caption", role: "status", {i18n.t("support-students-incomplete")} }
                    for (id, name) in unavailable {
                        div { key: "{id}", class: "cohort-student",
                            span { class: "cohort-student-name", "{name}" }
                            small { class: "cohort-caption", {i18n.t("support-student-unavailable")} }
                        }
                    }
                }
                for row in rows {
                    DashboardStudent { key: "{row.id}", row }
                }
            }
            super::cohort_live::AssignStudent { key: "{cohort.id}", cohort: cohort.id.clone() }
            button {
                class: "cohort-fab",
                onclick: move |_| ui.write().adding = Some(DeedScope::Cohort(cohort.id.clone())),
                {i18n.t("support-add-cohort")}
            }
            if let Some(scope) = ui.read().adding.clone() { AddDeedSheet { scope, students: students.clone() } }
        }
    }
}

fn weekday_short_key(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Saturday => "support-wd-saturday",
        Weekday::Sunday => "support-wd-sunday",
        Weekday::Monday => "support-wd-monday",
        Weekday::Tuesday => "support-wd-tuesday",
        Weekday::Wednesday => "support-wd-wednesday",
        Weekday::Thursday => "support-wd-thursday",
        Weekday::Friday => "support-wd-friday",
    }
}

#[component]
fn MonthCalendar(days: Vec<CalendarDay>, average: Option<u8>) -> Element {
    let i18n = use_i18n();
    let lead = days.first().map_or(0, |first| {
        crate::i18n::WEEKDAY_ORDER
            .iter()
            .position(|weekday| *weekday == first.day.weekday())
            .unwrap_or(0)
    });
    rsx! {
        section { class: "cohort-card",
            div { class: "cohort-month-head",
                h2 { class: "cohort-card-title", {i18n.t("support-month")} }
                span { class: "cohort-caption", {i18n.t("support-month-average")} " "
                    strong { class: "cohort-percent", "data-tone": Tone::of(average).name(), {percent_text(&i18n, average)} }
                }
            }
            div { class: "cohort-weekdays", aria_hidden: "true",
                for weekday in crate::i18n::WEEKDAY_ORDER {
                    span { key: "{weekday_short_key(weekday)}", {i18n.t(weekday_short_key(weekday))} }
                }
            }
            div { class: "cohort-calendar", role: "list", aria_label: i18n.t("support-calendar-label"),
                for index in 0..lead { span { key: "lead-{index}", aria_hidden: "true" } }
                for day in days {
                    {let (_, _, number) = day.day.date_parts();
                    let percent = percent_text(&i18n, day.percent);
                    let label = i18n.t_with("support-day-label", &[
                        ("day", FluentValue::from(i18n.num(number))),
                        ("percent", FluentValue::from(if day.percent.is_some() { percent.clone() } else { i18n.t("support-no-score") })),
                    ]);
                    rsx! {
                        span { key: "{day.day:?}", class: "cohort-day", role: "listitem", aria_label: label,
                            "data-tone": Tone::of(day.percent).name(), "data-noted": day.noted,
                            b { {i18n.num(number)} }
                            small { "{percent}" }
                        }
                    }}
                }
            }
        }
    }
}

/// One student: prayers first, the month, then the deeds with their marks.
/// Marks are read only. Support edits and archives deeds, and never hard
/// deletes (decision 0053).
#[component]
fn StudentScreen(id: String) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let mut ui = use_context::<Signal<SupportUi>>();
    let mut records_open = use_signal(|| false);
    let state = use_context::<Signal<AppState>>();
    let today = state.read().today;
    let cohorts = handle.cohorts();
    let student = cohorts
        .iter()
        .flat_map(|cohort| handle.students(&cohort.id))
        .find(|student| student.id == id);
    let Some(student) = student else {
        return rsx! {
            div { class: "cohort-screen",
                button { class: "secondary-button",
                    onclick: move |_| ui.write().student = None,
                    {i18n.t("support-back")}
                }
                p { class: "cohort-caption", {i18n.t("support-student-unavailable")} }
                super::cohort_live::LiveStatus {}
            }
        };
    };
    let cohort_name = cohorts
        .iter()
        .find(|cohort| cohort.id == student.cohort)
        .map(|cohort| cohort.name.clone())
        .unwrap_or_default();
    let block = blocks_for(&[&student], ui.read().period, today);
    let calendar = month_calendar(&student.records, today).ok();
    let yesterday = today.previous().unwrap_or(today);
    let rows = deed_rows(&student, yesterday);
    let first_name = student.name.clone();
    let scope = DeedScope::Student(student.id.clone());
    rsx! {
        div { class: "cohort-screen",
            header { class: "cohort-student-head",
                button { class: "icon-button", aria_label: i18n.t("support-back"),
                    onclick: move |_| ui.write().student = None,
                    GlyphIcon { path: "M9 6l6 6-6 6" }
                }
                div {
                    h1 { class: "cohort-title", "{student.name}" }
                    span { class: "cohort-caption", "{cohort_name}" }
                }
            }
            super::cohort_live::LiveStatus {}
            if let Some(block) = block { PrayersCard { block, cohort: false } }
            if let Some((days, average)) = calendar { MonthCalendar { days, average } }
            button {
                class: "secondary-button",
                aria_expanded: records_open(),
                onclick: move |_| records_open.toggle(),
                {i18n.t("support-student-records")}
            }
            if records_open() {
                super::sharing::ReadOnlyRecords {
                    records: student.records.clone(),
                    today,
                    language: i18n.language.code().to_owned(),
                }
            }
            section { class: "cohort-deeds", aria_labelledby: "support-deeds-title",
                div { class: "cohort-students-head",
                    h2 { id: "support-deeds-title", class: "cohort-card-title", {i18n.t("support-deeds-yesterday")} }
                    span { class: "cohort-caption", {i18n.t("support-marks-note")} }
                }
                if rows.is_empty() { p { class: "cohort-caption", {i18n.t("support-deeds-empty")} } }
                div { class: "cohort-deed-list",
                    for row in rows {
                        DeedItem { key: "{row.id.0}", student: student.id.clone(), row }
                    }
                }
            }
            super::cohort_live::StudentNotes {
                key: "{student.id}",
                student: student.id.clone(),
                today,
            }
            button { class: "secondary-button cohort-add-one",
                onclick: move |_| ui.write().adding = Some(scope.clone()),
                {i18n.t_with("support-add-student", &[("name", FluentValue::from(first_name))])}
            }
            if let Some(scope) = ui.read().adding.clone() { AddDeedSheet { scope, students: vec![student.clone()] } }
        }
    }
}

fn mark_label_key(mark: MarkKind) -> &'static str {
    match mark {
        MarkKind::Done => "mark-done",
        MarkKind::Partial => "mark-partial",
        MarkKind::Missed => "mark-missed",
        MarkKind::Open => "support-mark-open",
    }
}

#[component]
fn DeedItem(student: String, row: DeedRow) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let app = use_context::<Signal<AppState>>();
    let mut editing = use_signal(|| None::<String>);
    let mut error = use_signal(|| None::<&'static str>);
    let name = deed_name(&i18n, &row.name);
    let mark = row.mark;
    let kind = match mark {
        MarkKind::Done => "done",
        MarkKind::Partial => "partial",
        MarkKind::Missed => "missed",
        MarkKind::Open => "open",
    };
    let id = row.id;
    let student_for_save = student.clone();
    let handle_for_save = handle.clone();
    let handle_for_archive = handle;
    rsx! {
        div { class: "cohort-deed",
            span { class: "cohort-mark", "data-kind": kind, role: "img", aria_label: i18n.t(mark_label_key(mark)),
                match mark {
                    MarkKind::Done => rsx! { CheckIcon {} },
                    MarkKind::Partial => rsx! { HalfIcon {} },
                    MarkKind::Missed => rsx! { CrossIcon {} },
                    MarkKind::Open => rsx! {},
                }
            }
            if let Some(text) = editing().filter(|_| row.by_support) {
                form { class: "cohort-edit",
                    onsubmit: move |event| {
                        event.prevent_default();
                        if text.trim().is_empty() {
                            error.set(Some("support-error-name"));
                            return;
                        }
                        let saved = handle_for_save.change(|source| source.rename_deed(&student_for_save, id, &text));
                        if saved.is_ok() {
                            editing.set(None);
                            error.set(None);
                        } else {
                            error.set(Some("support-error"));
                        }
                    },
                    label { class: "editor-label", r#for: "cohort-edit-{id.0}", {i18n.t("support-edit-name")} }
                    input { id: "cohort-edit-{id.0}", class: "editor-input", value: "{editing().unwrap_or_default()}",
                        oninput: move |event| editing.set(Some(event.value())) }
                    if let Some(key) = error() { p { role: "alert", class: "cohort-error", {i18n.t(key)} } }
                    div { class: "settings-options",
                        button { class: "primary-button", r#type: "submit", {i18n.t("support-save")} }
                        button { class: "secondary-button", r#type: "button", onclick: move |_| { editing.set(None); error.set(None); }, {i18n.t("support-cancel")} }
                    }
                }
            } else {
                span { class: "cohort-deed-name",
                    span { "{name}" }
                    if row.by_support {
                        small { class: "cohort-lock", LockIcon {} {i18n.t("support-by-support")} }
                    }
                }
                if row.by_support {
                    button { class: "icon-button", aria_label: i18n.t("support-edit"),
                        onclick: {let name = name.clone(); move |_| editing.set(Some(name.clone()))},
                        GlyphIcon { path: "M4 20h4L19 9l-4-4L4 16z" }
                    }
                    button { class: "icon-button", aria_label: i18n.t("support-archive"),
                        onclick: move |_| {
                            let today = app.read().today;
                            let student = student.clone();
                            let _ = handle_for_archive.change(|source| source.archive_deed(&student, id, today));
                        },
                        GlyphIcon { path: "M4 7h16M6 7v12h12V7M9 4h6M10 12h4" }
                    }
                }
            }
        }
    }
}

/// Add a named deed with a schedule for the cohort or one student.
#[component]
fn AddDeedSheet(scope: DeedScope, students: Vec<StudentInfo>) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let mut ui = use_context::<Signal<SupportUi>>();
    let app = use_context::<Signal<AppState>>();
    let cohorts = handle.cohorts();
    let cohort = cohorts.get(ui.read().cohort).or(cohorts.first()).cloned();
    let count = cohort
        .as_ref()
        .map_or(students.len(), |cohort| handle.roster_size(&cohort.id));
    let one_student = students.len() == 1 && matches!(scope, DeedScope::Student(_));
    let mut whole = use_signal(|| matches!(scope, DeedScope::Cohort(_)));
    let mut picked = use_signal(|| match &scope {
        DeedScope::Student(id) => id.clone(),
        DeedScope::Cohort(_) => String::new(),
    });
    let mut name = use_signal(String::new);
    let mut mon_thu = use_signal(|| false);
    let mut message = use_signal(|| None::<&'static str>);
    let target = move || {
        if whole() {
            cohort.clone().map(|cohort| DeedScope::Cohort(cohort.id))
        } else if picked().is_empty() {
            None
        } else {
            Some(DeedScope::Student(picked()))
        }
    };
    let add = {
        let handle = handle.clone();
        move |deed: NewDeed| {
            let (mut message, mut ui) = (message, ui);
            let Some(scope) = target() else {
                message.set(Some("support-add-pick-student"));
                return;
            };
            let today = app.read().today;
            let result = handle.change(|source| source.add_deed(&scope, deed, today));
            if result.is_ok() {
                ui.write().adding = None;
            } else {
                message.set(Some("support-error"));
            }
        }
    };
    let cohort_name = cohorts
        .get(ui.read().cohort)
        .map(|cohort| cohort.name.clone())
        .unwrap_or_default();
    let note = if whole() || !one_student && picked().is_empty() {
        "support-add-note-cohort"
    } else {
        "support-add-note-student"
    };
    rsx! {
        div { class: "cohort-overlay",
            section { class: "cohort-sheet", role: "dialog", aria_modal: "true", aria_labelledby: "support-add-title",
                onkeydown: move |event| { if event.key() == Key::Escape { ui.write().adding = None; } },
                div { class: "cohort-sheet-head",
                    h1 { id: "support-add-title", class: "cohort-title", {i18n.t("support-add-title")} }
                    button { class: "icon-button", aria_label: i18n.t("support-add-close"),
                        onclick: move |_| ui.write().adding = None, CrossIcon {} }
                }
                if !one_student {
                    fieldset { class: "cohort-scope",
                        legend { {i18n.t("support-add-for")} }
                        div { class: "cohort-scope-options",
                            button { r#type: "button", aria_pressed: whole(), onclick: move |_| whole.set(true),
                                span { {i18n.t_with("support-add-whole", &[("name", FluentValue::from(cohort_name.clone()))])} }
                                small { {i18n.t_with("support-student-count", &[("count", FluentValue::from(count))])} }
                            }
                            button { r#type: "button", aria_pressed: !whole(), onclick: move |_| whole.set(false),
                                span { {i18n.t("support-add-one-student")} }
                                small { {i18n.t("support-add-pick-student")} }
                            }
                        }
                        if !whole() {
                            label { class: "editor-label", r#for: "support-add-student", {i18n.t("support-add-student-label")} }
                            select { id: "support-add-student", class: "editor-input", value: "{picked}",
                                onchange: move |event| picked.set(event.value()),
                                option { value: "", {i18n.t("support-add-pick-student")} }
                                for student in students.iter() {
                                    option { key: "{student.id}", value: "{student.id}", "{student.name}" }
                                }
                            }
                        }
                    }
                }
                form { class: "cohort-custom",
                    onsubmit: move |event| {
                        event.prevent_default();
                        let text = name().trim().to_owned();
                        if text.is_empty() { message.set(Some("support-error-name")); return; }
                        let schedule = if mon_thu() {
                            Schedule::Weekdays([Weekday::Monday, Weekday::Thursday].into_iter().collect())
                        } else { Schedule::EveryDay };
                        add(NewDeed {
                            name: DeedName::Text(text),
                            rule: DeedRule { schedule, target: None, category: CategoryKey::new("other"), slot: SlotKey::new("any_time") },
                            starter_key: None,
                        });
                    },
                    label { class: "editor-label", r#for: "support-add-name", {i18n.t("support-add-name")} }
                    input { id: "support-add-name", class: "editor-input", value: "{name}",
                        oninput: move |event| name.set(event.value()) }
                    label { class: "cohort-check",
                        input { r#type: "checkbox", checked: mon_thu(), onchange: move |event| mon_thu.set(event.checked()) }
                        {i18n.t("support-add-mon-thu")}
                    }
                    button { class: "primary-button", r#type: "submit", {i18n.t("support-add-submit")} }
                }
                if let Some(key) = message() { p { role: "alert", class: "cohort-error", {i18n.t(key)} } }
                p { class: "cohort-caption cohort-note", LockIcon {} " " {i18n.t(note)} }
            }
        }
    }
}

/// Whether a Support person added this deed, so the student can not change it.
/// Never true on a sheet someone else is watching.
pub fn is_locked(deed: DeedId) -> bool {
    if super::sharing::read_only() {
        return false;
    }
    let (Some(handle), Some(state)) = (
        try_consume_context::<CohortHandle>(),
        try_consume_context::<Signal<AppState>>(),
    ) else {
        return false;
    };
    handle.locked_deeds(&state.read().data).contains(&deed)
}

/// The lock and "from Support" on a deed the student can not change.
#[component]
pub fn LockedTag() -> Element {
    let i18n = use_i18n();
    rsx! {
        span { class: "cohort-lock",
            LockIcon {}
            {i18n.t("support-locked")}
        }
    }
}

#[component]
fn LockIcon() -> Element {
    rsx! {
        svg { class: "icon cohort-lock-icon", view_box: "0 0 24 24", "aria-hidden": "true",
            rect { x: "5", y: "11", width: "14", height: "9", rx: "2", fill: "none", stroke: "currentColor", stroke_width: "2" }
            path { d: "M8 11V8a4 4 0 0 1 8 0v3", fill: "none", stroke: "currentColor", stroke_width: "2" }
        }
    }
}

#[component]
fn GlyphIcon(path: &'static str) -> Element {
    rsx! {
        svg { class: "icon", view_box: "0 0 24 24", "aria-hidden": "true",
            path { d: path, fill: "none", stroke: "currentColor", stroke_width: "1.8", stroke_linecap: "round", stroke_linejoin: "round" }
        }
    }
}

/// The Support card in settings (student side): add Support by email with the
/// existing watch request flow, and what a cohort means once accepted.
#[component]
pub fn SupportCard() -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let account = use_context::<crate::account::runtime::AccountHandle>();
    let signed_in = use_context::<Signal<crate::account::runtime::AccountView>>()
        .read()
        .signed_in;
    let cohort = handle.my_cohort();
    rsx! {
        section { class: "settings-card cohort-support-card", aria_labelledby: "support-card-title",
            div { class: "cohort-support-head",
                span { class: "cohort-support-badge", aria_hidden: "true", GlyphIcon { path: "M5 12l4 4 10-10" } }
                div {
                    h2 { id: "support-card-title", class: "cohort-title", {i18n.t("support-card-title")} }
                    span { class: "cohort-caption", {i18n.t("support-card-sub")} }
                }
            }
            if account.0.enabled && signed_in {
                strong { {i18n.t("support-card-add")} }
                super::sharing::WatchRequestForm { standalone: true }
                p { class: "cohort-caption", {i18n.t("support-card-hint")} }
            } else {
                p { class: "cohort-caption", {i18n.t("support-card-hint")} }
                p { class: "cohort-caption", {i18n.t("support-card-signin")} }
            }
            if let Some(name) = cohort {
                div { class: "cohort-support-joined",
                    h3 { class: "cohort-caption", {i18n.t("support-card-after")} }
                    strong { "{name}" }
                    span { class: "cohort-caption", {i18n.t("support-card-cohort-sub")} }
                    ul {
                        li { {i18n.t("support-card-sees")} }
                        li { {i18n.t("support-card-adds")} }
                        li { {i18n.t("support-card-marks")} }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus::dioxus_core::Mutation;
    use werdy_store::MemoryStore;

    #[test]
    #[allow(clippy::unwrap_used)]
    fn dashboard_mounts_the_row_prayer_sunnah_weekly_scores_and_flag_count() {
        fn harness() -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let mut app = AppState::start(
                    &MemoryStore::default(),
                    WerdyDay::new(2026, 11, 30).unwrap(),
                    Vec::new(),
                );
                app.data.settings.language = "en".to_owned();
                app
            });
            use_context_provider(|| state);
            let ui = use_signal(SupportUi::default);
            use_context_provider(|| ui);
            let row = crate::cohort::StudentRow {
                id: "student".into(),
                name: "A student".into(),
                yesterday: Vec::new(),
                prayers: Some(25),
                sunnah: Some(50),
                week: werdy_core::Score {
                    earned: werdy_core::ScoreValue::from_ratio(3, 1).unwrap(),
                    due: 4,
                    percent: Some(75),
                },
                logged_yesterday: false,
                flag: werdy_core::FlagState::Flagged,
                under_logged_days: 3,
                run_may_continue: false,
            };
            rsx! { DashboardStudent { row } }
        }

        let mut dom = VirtualDom::new(harness);
        let mutations = dom.rebuild_to_vec();
        let text: Vec<_> = mutations
            .edits
            .iter()
            .filter_map(|edit| match edit {
                Mutation::CreateTextNode { value, .. } => {
                    Some(value.replace(['\u{2068}', '\u{2069}'], ""))
                }
                _ => None,
            })
            .collect();
        for needle in [
            "Prayers 25%",
            "Sunnah 50%",
            "75%",
            "Flagged",
            "3 under logged days",
        ] {
            assert!(
                text.iter().any(|value| value.contains(needle)),
                "missing {needle}"
            );
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn only_support_deeds_show_mentor_edit_controls() {
        #[component]
        fn Harness(by_support: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                let mut app = AppState::start(
                    &MemoryStore::default(),
                    WerdyDay::new(2026, 11, 30).unwrap(),
                    Vec::new(),
                );
                app.data.settings.language = "en".to_owned();
                app
            });
            use_context_provider(|| state);
            let version = use_signal(|| 0_u32);
            use_context_provider(|| {
                CohortHandle::new(crate::cohort::FakeCohorts::empty(), version)
            });
            let row = DeedRow {
                id: DeedId(1),
                name: DeedName::Text("Reading".to_owned()),
                mark: MarkKind::Done,
                by_support,
                prayer: false,
            };
            rsx! { DeedItem { student: "student".to_owned(), row } }
        }

        let texts = crate::i18n::Texts::load();
        for by_support in [false, true] {
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { by_support });
            let mutations = dom.rebuild_to_vec();
            for key in ["support-edit", "support-archive"] {
                let label = texts.get(crate::i18n::Language::English, key, &[]);
                let visible = mutations.edits.iter().any(|edit| {
                    matches!(edit, Mutation::SetAttribute { name: "aria-label", value, .. }
                        if format!("{value:?}").contains(&label))
                });
                assert_eq!(visible, by_support, "{key} visibility");
            }
        }
    }
}
