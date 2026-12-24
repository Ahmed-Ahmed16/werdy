//! Support screens (decision 0053): the cohort dashboard, one student and
//! the add deed sheet. They show what
//! `crate::cohort` returns and send taps back to the `CohortSource`; they
//! hold no scoring.

use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Amount, DeedId, FlagState, PrayerPeriod, Weekday, WerdyDay};
use werdy_store::DeedName;

use super::context::{I18n, use_i18n};
use super::icons::{CheckIcon, CrossIcon, HalfIcon, LineIcon, line};
use super::prayer_icon::PrayerIcon;
use crate::cohort::{
    BlockMemo, CalendarDay, CohortInfo, CohortSource, CohortSummary, CustomDeedDraft,
    CustomDeedError, DeedRow, DeedScope, MarkKind, NewDeed, PrayerBlock, RowsMemo, StudentInfo,
    StudentRow, Tone, cohort_summary, dashboard_rows, deed_rows, month_calendar, prayer_block,
    students_without_rows,
};
use crate::{
    account::runtime::AccountView,
    state::{AppState, stepped_target},
};

/// The cohort source, shared by every Support screen. A change bumps the
/// version so the screens read again.
#[derive(Clone)]
pub struct CohortHandle {
    source: Rc<RefCell<dyn CohortSource>>,
    version: Signal<u32>,
    account_status: Option<Signal<AccountView>>,
    pub(super) live: Option<Rc<RefCell<crate::cohort::live::LiveCohorts>>>,
    /// The dashboard rows and the cohort prayers card, kept until the data
    /// they came from changes.
    rows: Rc<RefCell<RowsMemo>>,
    block: Rc<RefCell<BlockMemo>>,
}

impl CohortHandle {
    pub fn new(source: impl CohortSource + 'static, version: Signal<u32>) -> Self {
        Self {
            source: Rc::new(RefCell::new(source)),
            version,
            account_status: None,
            live: None,
            rows: Rc::default(),
            block: Rc::default(),
        }
    }

    pub fn real(version: Signal<u32>, account_status: Signal<AccountView>) -> Self {
        let live = Rc::new(RefCell::new(crate::cohort::live::LiveCohorts::default()));
        Self {
            source: live.clone(),
            live: Some(live),
            version,
            account_status: Some(account_status),
            rows: Rc::default(),
            block: Rc::default(),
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

    /// The demo's own day times. A live cohort has them in its snapshot.
    fn demo_flag_context(&self) -> Option<werdy_sync::CohortFlagContext> {
        self.source.borrow().demo_flag_context()
    }

    fn roster_size(&self, cohort: &str) -> usize {
        self.current_live().map_or_else(
            || {
                let _ = self.version.read();
                if self.can_show_cohorts() {
                    self.source.borrow().student_count(cohort)
                } else {
                    0
                }
            },
            |live| live.borrow().snapshot.roster(cohort).len(),
        )
    }

    /// The dashboard rows for these students. A render that changes nothing
    /// they depend on gets the kept rows and scores no one again.
    fn dashboard_rows(
        &self,
        students: &[StudentInfo],
        today: WerdyDay,
        context: Option<&werdy_sync::CohortFlagContext>,
    ) -> Rc<Vec<StudentRow>> {
        let version = *self.version.peek();
        self.rows
            .borrow_mut()
            .get(version, today, (), students, || {
                dashboard_rows(students, today, context)
            })
    }

    /// The prayers card for the whole cohort, kept like the rows.
    fn cohort_block(
        &self,
        students: &[StudentInfo],
        period: PrayerPeriod,
        today: WerdyDay,
    ) -> Option<PrayerBlock> {
        let version = *self.version.peek();
        let block = self
            .block
            .borrow_mut()
            .get(version, today, period, students, || {
                let refs: Vec<_> = students.iter().collect();
                blocks_for(&refs, period, today)
            });
        (*block).clone()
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

    /// Every student of the cohorts I support, or None while cohort data is
    /// not loaded yet (the list that depends on it should wait).
    pub fn roster_ids(&self) -> Option<Vec<String>> {
        let _ = self.version.read();
        self.loaded().then(|| self.source.borrow().roster_ids())
    }

    /// Whether a cohort request is running right now.
    pub fn busy(&self) -> bool {
        let _ = self.version.read();
        self.live.as_ref().is_some_and(|live| live.borrow().busy)
    }

    /// Whether cohort data has loaded, so labels that depend on it are real.
    pub fn loaded(&self) -> bool {
        let _ = self.version.read();
        self.can_show_cohorts() && self.source.borrow().loaded()
    }

    /// The mentors of my cohort, to label who follows me as cohort Support.
    pub fn my_cohort_mentors(&self) -> Vec<String> {
        let _ = self.version.read();
        if !self.can_show_cohorts() {
            return Vec::new();
        }
        self.source.borrow().my_cohort_mentors()
    }

    fn change<T>(
        &self,
        change: impl FnOnce(&mut dyn CohortSource) -> Result<T, crate::cohort::CohortError>,
    ) -> Result<T, crate::cohort::CohortError> {
        if !self.can_show_cohorts() {
            return Err(crate::cohort::CohortError::Unavailable);
        }
        let result = change(&mut *self.source.borrow_mut());
        if let Some(live) = &self.live {
            settle_error(&mut live.borrow_mut(), result.as_ref().err().copied());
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

/// After a local change: a failure shows the save error, and a success clears
/// an error left from an earlier failed change, so it does not stay on screen.
/// A refusal the form explains itself (an empty name, a deed the student
/// already tracks) leaves the banner as it is.
fn settle_error(
    live: &mut crate::cohort::live::LiveCohorts,
    error: Option<crate::cohort::CohortError>,
) {
    use crate::cohort::CohortError;
    match error {
        None if live.error == Some("support-error") => live.error = None,
        None | Some(CohortError::EmptyName | CohortError::AlreadyTracked) => {}
        Some(_) => live.error = Some("support-error"),
    }
}

/// Which Support screen and sheet are open.
#[derive(Clone, Debug, PartialEq)]
pub struct SupportUi {
    /// The chosen cohort's id. An id, not a place in the list: a reload may
    /// add or remove cohorts.
    pub(super) cohort: Option<String>,
    period: PrayerPeriod,
    pub(super) student: Option<String>,
    adding: Option<DeedScope>,
}

impl SupportUi {
    /// Opens the dashboard on this cohort.
    pub fn open_cohort(&mut self, id: &str) {
        *self = Self::default();
        self.cohort = Some(id.to_owned());
    }

    pub(super) fn restore_cohort(&mut self, id: &str, student: Option<String>) {
        if self.cohort.as_deref() != Some(id) {
            self.open_cohort(id);
        }
        self.student = student;
        self.adding = None;
    }

    /// The chosen cohort, or the first one when it is gone or none was chosen.
    pub fn chosen<'a>(&self, cohorts: &'a [CohortInfo]) -> Option<&'a CohortInfo> {
        cohorts
            .iter()
            .find(|cohort| Some(&cohort.id) == self.cohort.as_ref())
            .or(cohorts.first())
    }
}

impl Default for SupportUi {
    fn default() -> Self {
        Self {
            cohort: None,
            period: PrayerPeriod::Yesterday,
            student: None,
            adding: None,
        }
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

/// Clamps a prayer completion percentage to the 0 to 100 bar range.
/// Returns None when nothing was due so the track stays empty.
fn prayer_bar_percent(percent: Option<u8>) -> Option<u8> {
    percent.map(|value| value.min(100))
}

/// Visual state for one proportional prayer bar on the Yesterday view.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct YesterdayPrayerBar {
    percent: Option<u8>,
    tone: Tone,
}

impl YesterdayPrayerBar {
    fn from_percent(percent: Option<u8>) -> Self {
        let clamped = prayer_bar_percent(percent);
        Self {
            percent: clamped,
            tone: Tone::of(clamped),
        }
    }

    fn width_style(self) -> Option<String> {
        self.percent.map(|value| format!("width: {value}%"))
    }
}

/// The prayers card, first on the dashboard and on a student's page: a switch
/// of period, a proportional bar for yesterday or day squares for longer
/// periods, then the sunnah.
#[component]
fn PrayersCard(
    block: PrayerBlock,
    cohort: bool,
    #[props(default)] on_all_stats: Option<EventHandler>,
) -> Element {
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
            div { class: "cohort-students-head",
                h2 { id: "support-prayers-title", class: "cohort-card-title cohort-title-icon",
                    LineIcon { path: HOUSE_ICON }
                    {i18n.t("support-prayers")}
                }
                if let Some(open) = on_all_stats {
                    button { class: "cohort-link", r#type: "button", onclick: move |_| open.call(()),
                        {i18n.t("support-all-stats")}
                    }
                }
            }
            div { class: "cohort-switch cohort-periods", role: "tablist", aria_label: i18n.t("support-periods"),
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
                    let bar = YesterdayPrayerBar::from_percent(line.percent);
                    let tone = bar.tone;
                    let percent = percent_text(&i18n, bar.percent);
                    let label = i18n.t_with(
                        "support-prayer-percent",
                        &[("prayer", FluentValue::from(name)), ("percent", FluentValue::from(percent.clone()))],
                    );
                    rsx! {
                        div { class: "cohort-line", key: "{line.slot.0}",
                            PrayerIcon { slot: line.slot.0.clone(), tone: tone.name(), size: "large" }
                            if period == PrayerPeriod::Yesterday {
                                if let (Some(value), Some(width_style)) = (bar.percent, bar.width_style()) {
                                    div {
                                        class: "cohort-bar-track",
                                        role: "progressbar",
                                        aria_label: label,
                                        aria_valuemin: "0",
                                        aria_valuemax: "100",
                                        aria_valuenow: "{value}",
                                        "data-tone": tone.name(),
                                        span {
                                            class: "cohort-bar-fill",
                                            "data-tone": tone.name(),
                                            style: "{width_style}",
                                        }
                                    }
                                } else {
                                    div {
                                        class: "cohort-bar-track",
                                        role: "img",
                                        aria_label: label,
                                        "data-tone": tone.name(),
                                    }
                                }
                            } else {
                                div { class: "cohort-cells", role: "img", aria_label: label, style: "--cells: {days}",
                                    for (index, cell) in line.cells.iter().enumerate() {
                                        span { key: "{index}", class: "cohort-cell", "data-tone": Tone::of(*cell).name() }
                                    }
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
                span { class: "cohort-sunnah-name cohort-title-icon", "data-tone": "mid",
                    LineIcon { path: STAR_ICON }
                    {i18n.t("support-sunnah")}
                }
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
    let records: Vec<_> = students.iter().map(|student| &*student.records).collect();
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
            PEOPLE_ICON,
        ),
        (
            "support-summary-average",
            percent_text(&i18n, summary.weekly_average),
            Tone::of(summary.weekly_average),
            TREND_ICON,
        ),
        (
            "support-summary-attention",
            i18n.num(summary.needs_attention),
            attention_tone,
            FLAG_ICON,
        ),
        (
            "support-summary-logged",
            i18n.num(summary.logged_yesterday),
            logged_tone,
            CHECK_CIRCLE_ICON,
        ),
    ];
    rsx! {
        ul { class: "cohort-summary", aria_label: i18n.t("support-summary-label"),
            for (key, amount, tone, icon) in tiles {
                li { key: "{key}",
                    span { class: "cohort-tile-label",
                        span { class: "cohort-tile-icon", aria_hidden: "true", LineIcon { path: icon } }
                        span { class: "cohort-caption", {i18n.t(key)} }
                    }
                    strong { "data-tone": tone.name(), "{amount}" }
                }
            }
        }
    }
}

const PEOPLE_ICON: &str = line::PEOPLE;
const PERSON_ICON: &str = line::PERSON;
const TREND_ICON: &str = "M3 17l6-6 4 4 8-8M15 7h6v6";
const FLAG_ICON: &str = line::FLAG;
const CHECK_CIRCLE_ICON: &str = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18M8 12l3 3 5-6";
const HOUSE_ICON: &str = "M4 21V10l8-6 8 6v11M9 21v-6a3 3 0 0 1 6 0v6";
const STAR_ICON: &str = "M12 3l2.5 5.5L20 9l-4 4 1 6-5-3-5 3 1-6-4-4 5.5-.5z";
const PLUS_ICON: &str = "M12 5v14M5 12h14";
const CHEVRON_ICON: &str = "M15 6l-6 6 6 6";

fn weekly_status(tone: Tone) -> &'static str {
    match tone {
        Tone::Good => "support-status-good",
        Tone::Mid => "support-status-mid",
        Tone::Low => "support-status-low",
        Tone::Empty => "support-no-score",
    }
}

/// One student on the dashboard. A flagged student gets the red card of the
/// "needs follow up" list, with the reason on top and the last seven days.
#[component]
fn DashboardStudent(row: StudentRow, #[props(default)] week: Vec<CalendarDay>) -> Element {
    let i18n = use_i18n();
    let mut ui = use_context::<Signal<SupportUi>>();
    let tone = Tone::of(row.week.percent);
    let prayers = percent_text(&i18n, row.prayers);
    let sunnah = percent_text(&i18n, row.sunnah);
    let percent = percent_text(&i18n, row.week.percent);
    let reason = under_logged_text(&i18n, &row);
    let flagged = row.flag == FlagState::Flagged;
    let initial: String = row.name.chars().take(1).collect();
    rsx! {
        button {
            class: "cohort-student",
            "data-flagged": flagged,
            onclick: move |_| ui.write().student = Some(row.id.clone()),
            span { class: "cohort-student-top",
                if flagged { span { class: "cohort-avatar", aria_hidden: "true", "{initial}" } }
                span { class: "cohort-student-main",
                    span { class: "cohort-student-name", "{row.name}" }
                    if let Some(reason) = reason {
                        span { class: "cohort-student-reason", "{reason}" }
                    }
                }
                span { class: "cohort-student-score",
                    strong { class: "cohort-percent", "data-tone": tone.name(), "{percent}" }
                    small { class: "cohort-caption", {i18n.t(weekly_status(tone))} }
                }
                if flagged {
                    span { class: "cohort-chevron", aria_hidden: "true", LineIcon { path: CHEVRON_ICON } }
                }
            }
            span { class: "cohort-student-bottom",
                span { class: "cohort-student-prayers",
                    for (slot, tone) in row.yesterday.iter() {
                        PrayerIcon { key: "{slot.0}", slot: slot.0.clone(), tone: tone.name(), size: "small" }
                    }
                }
                if !week.is_empty() {
                    span { class: "cohort-week", role: "img", aria_label: i18n.t("support-last-week"),
                        for day in week {
                            span { key: "{day.day:?}", class: "cohort-week-day",
                                "data-tone": Tone::of(day.percent).name(), "data-noted": day.noted }
                        }
                    }
                }
            }
            span { class: "cohort-caption cohort-student-prayer-scores",
                span { {i18n.t_with("support-row-prayers", &[("percent", FluentValue::from(prayers))])} }
                span { {i18n.t_with("support-row-sunnah", &[("percent", FluentValue::from(sunnah))])} }
            }
        }
    }
}

/// Why a student may need follow up. Nothing when the day times are known
/// and no recent day is under logged, so a calm row stays calm.
fn under_logged_text(i18n: &I18n, row: &StudentRow) -> Option<String> {
    if row.flag == FlagState::Unknown {
        return Some(i18n.t("support-flag-unknown"));
    }
    if row.under_logged_days == 0 {
        return None;
    }
    let key = if row.run_may_continue {
        "support-under-logged-at-least"
    } else {
        "support-under-logged-days"
    };
    Some(i18n.t_with(key, &[("count", FluentValue::from(row.under_logged_days))]))
}

/// The last seven finished days of a student's month, oldest first.
fn last_week(records: &werdy_store::OwnerData, today: WerdyDay) -> Vec<CalendarDay> {
    month_calendar(records, today).map_or_else(
        |_| Vec::new(),
        |(days, _)| {
            let skip = days.len().saturating_sub(7);
            days.into_iter().skip(skip).collect()
        },
    )
}

/// Students whose numbers could not be worked out, by id and name. They stay
/// listed under one status line. Shows nothing when there are none.
#[component]
fn FailedStudents(students: Vec<(String, String)>) -> Element {
    let i18n = use_i18n();
    if students.is_empty() {
        return rsx! {};
    }
    rsx! {
        p { class: "cohort-caption", role: "status", {i18n.t("support-students-row-errors")} }
        for (id, name) in students {
            div { key: "{id}", class: "cohort-student",
                span { class: "cohort-student-name", "{name}" }
                small { class: "cohort-caption", {i18n.t("support-student-row-error")} }
            }
        }
    }
}

/// One cohort's dashboard (decision 0053): the cohort switch, the prayers
/// card, then the students.
#[component]
pub fn CohortDashboard() -> Element {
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
    let Some(cohort) = ui.read().chosen(&cohorts).cloned() else {
        return rsx! { super::cohort_live::LiveStatus {} };
    };
    let students = handle.students(&cohort.id);
    let unavailable = handle.unavailable_students(&cohort.id);
    let block = if unavailable.is_empty() {
        let period = ui.read().period;
        handle.cohort_block(&students, period, today)
    } else {
        None
    };
    let live = handle.current_live().map(|live| live.borrow());
    let demo_context = handle.demo_flag_context();
    let flag_context = live
        .as_ref()
        .and_then(|live| live.snapshot.flag_context.as_ref())
        .or(demo_context.as_ref());
    let rows = handle.dashboard_rows(&students, today, flag_context);
    let failed = students_without_rows(&students, &rows);
    let summary = if unavailable.is_empty() && rows.len() == students.len() {
        cohort_summary(&rows).ok()
    } else {
        None
    };
    let (flagged, others): (Vec<_>, Vec<_>) = rows
        .iter()
        .cloned()
        .partition(|row| row.flag == FlagState::Flagged);
    let flagged: Vec<_> = flagged
        .into_iter()
        .map(|row| {
            let week = students
                .iter()
                .find(|student| student.id == row.id)
                .map_or_else(Vec::new, |student| last_week(&student.records, today));
            (row, week)
        })
        .collect();
    let flagged_count = flagged.len();
    let nobody =
        others.is_empty() && flagged.is_empty() && unavailable.is_empty() && failed.is_empty();
    rsx! {
        div { class: "cohort-screen",
            header { class: "cohort-header",
                h1 { class: "cohort-title cohort-title-icon",
                    LineIcon { path: PEOPLE_ICON }
                    {i18n.t("support-title")}
                }
                div { class: "cohort-switch", role: "tablist", aria_label: i18n.t("support-cohorts-label"),
                    for option in cohorts.iter().cloned() {
                        button {
                            key: "{option.id}",
                            role: "tab",
                            aria_selected: option.id == cohort.id,
                            onclick: move |_| ui.write().cohort = Some(option.id.clone()),
                            {i18n.t_with("support-cohort-tab", &[
                                ("name", FluentValue::from(i18n.cohort_name(&option.name))),
                                ("count", FluentValue::from(i18n.num(handle.roster_size(&option.id)))),
                            ])}
                        }
                    }
                }
            }
            super::cohort_live::LiveStatus {}
            if let Some(summary) = summary { SummaryTiles { summary } }
            if let Some(block) = block { PrayersCard { block, cohort: true } }
            if !flagged.is_empty() {
                section { class: "cohort-students cohort-flagged", aria_labelledby: "support-flagged-title",
                    h2 { id: "support-flagged-title", class: "cohort-card-title cohort-title-icon", "data-tone": "low",
                        LineIcon { path: FLAG_ICON }
                        {i18n.t_with("support-flagged-title", &[("count", FluentValue::from(flagged_count))])}
                    }
                    for (row, week) in flagged {
                        DashboardStudent { key: "{row.id}", row, week }
                    }
                }
            }
            if !others.is_empty() || !unavailable.is_empty() || !failed.is_empty() || nobody {
                section { class: "cohort-students", aria_labelledby: "support-students-title",
                    div { class: "cohort-students-head",
                        h2 { id: "support-students-title", class: "cohort-card-title cohort-title-icon",
                            LineIcon { path: PERSON_ICON }
                            {i18n.t("support-students")}
                        }
                        span { class: "cohort-caption", {i18n.t("support-students-hint")} }
                    }
                    if nobody {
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
                    FailedStudents { students: failed }
                    for row in others {
                        DashboardStudent { key: "{row.id}", row }
                    }
                }
            }
            section { class: "cohort-manage", aria_labelledby: "support-manage-title",
                h2 { id: "support-manage-title", class: "cohort-card-title", {i18n.t("support-manage")} }
                super::cohort_live::AssignStudent { key: "{cohort.id}", cohort: cohort.id.clone() }
            }
            button {
                class: "cohort-fab",
                onclick: move |_| ui.write().adding = Some(DeedScope::Cohort(cohort.id.clone())),
                LineIcon { path: PLUS_ICON }
                {i18n.t("support-add-cohort")}
            }
            if let Some(scope) = ui.read().adding.clone() { AddDeedSheet { scope, students: StudentChoice::list(&students) } }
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
    let mut tab = use_signal(|| StudentTab::Sheet);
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
        .map(|cohort| i18n.cohort_name(&cohort.name))
        .unwrap_or_default();
    let block = blocks_for(&[&student], ui.read().period, today);
    let calendar = month_calendar(&student.records, today).ok();
    let yesterday = today.previous().unwrap_or(today);
    let rows = deed_rows(&student, yesterday);
    let first_name = student.name.clone();
    let scope = DeedScope::Student(student.id.clone());
    let flagged = {
        let live = handle.current_live().map(|live| live.borrow());
        let demo_context = handle.demo_flag_context();
        let context = live
            .as_ref()
            .and_then(|live| live.snapshot.flag_context.as_ref())
            .or(demo_context.as_ref());
        dashboard_rows(std::slice::from_ref(&student), today, context)
            .first()
            .is_some_and(|row| row.flag == FlagState::Flagged)
    };
    let current = tab();
    rsx! {
        div { class: "cohort-screen",
            header { class: "cohort-header",
                div { class: "cohort-student-head",
                    button { class: "icon-button", aria_label: i18n.t("support-back"),
                        onclick: move |_| ui.write().student = None,
                        LineIcon { path: "M9 6l6 6-6 6" }
                    }
                    div { class: "cohort-student-main",
                        h1 { class: "cohort-title", "{student.name}" }
                        span { class: "cohort-caption", "{cohort_name}" }
                    }
                    if flagged { span { class: "cohort-pill", {i18n.t("support-flagged")} } }
                }
                div { class: "cohort-switch", role: "tablist", aria_label: i18n.t("support-student-tabs"),
                    for (choice, key) in STUDENT_TABS {
                        button {
                            key: "{key}",
                            role: "tab",
                            aria_selected: choice == current,
                            onclick: move |_| tab.set(choice),
                            {i18n.t(key)}
                        }
                    }
                }
            }
            super::cohort_live::LiveStatus {}
            match current {
                StudentTab::Sheet => rsx! {
                    if let Some(block) = block {
                        PrayersCard { block, cohort: false, on_all_stats: move |()| tab.set(StudentTab::Reports) }
                    }
                    if let Some((days, average)) = calendar { MonthCalendar { days, average } }
                    section { class: "cohort-deeds", aria_labelledby: "support-deeds-title",
                        div { class: "cohort-students-head",
                            h2 { id: "support-deeds-title", class: "cohort-caption", {i18n.t("support-deeds-yesterday")} }
                            span { class: "cohort-caption", {i18n.t("support-marks-note")} }
                        }
                        if rows.is_empty() { p { class: "cohort-caption", {i18n.t("support-deeds-empty")} } }
                        div { class: "cohort-deed-list",
                            for row in rows {
                                DeedItem { key: "{row.id.0}", student: student.id.clone(), row }
                            }
                        }
                    }
                    button { class: "cohort-add-one",
                        onclick: move |_| ui.write().adding = Some(scope.clone()),
                        LineIcon { path: PLUS_ICON }
                        {i18n.t_with("support-add-student", &[("name", FluentValue::from(first_name))])}
                    }
                },
                StudentTab::Reports => rsx! {
                    super::sharing::ReadOnlyRecords {
                        start_on_reports: true,
                        records: (*student.records).clone(),
                        today,
                        language: i18n.language.code().to_owned(),
                    }
                },
                StudentTab::Notes => rsx! {
                    super::cohort_live::StudentNotes {
                        key: "{student.id}",
                        student: student.id.clone(),
                        today,
                    }
                },
            }
            if let Some(scope) = ui.read().adding.clone() { AddDeedSheet { scope, students: StudentChoice::list(std::slice::from_ref(&student)) } }
        }
    }
}

/// The three tabs of one student's page, as in the design.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StudentTab {
    Sheet,
    Reports,
    Notes,
}

const STUDENT_TABS: [(StudentTab, &str); 3] = [
    (StudentTab::Sheet, "support-tab-sheet"),
    (StudentTab::Reports, "support-tab-reports"),
    (StudentTab::Notes, "support-tab-notes"),
];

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
                form { class: "cohort-edit", "data-reminder-draft": "true",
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
                        LineIcon { path: "M4 20h4L19 9l-4-4L4 16z" }
                    }
                    button { class: "icon-button", aria_label: i18n.t("support-archive"),
                        onclick: move |_| {
                            let today = app.read().today;
                            let student = student.clone();
                            let _ = handle_for_archive.change(|source| source.archive_deed(&student, id, today));
                        },
                        LineIcon { path: "M4 7h16M6 7v12h12V7M9 4h6M10 12h4" }
                    }
                }
            }
        }
    }
}

/// A student the add deed sheet can pick: only the id and the name, so the
/// sheet's props never hold or compare a student's records.
#[derive(Clone, Debug, PartialEq)]
struct StudentChoice {
    id: String,
    name: String,
}

impl StudentChoice {
    fn list(students: &[StudentInfo]) -> Vec<Self> {
        students
            .iter()
            .map(|student| Self {
                id: student.id.clone(),
                name: student.name.clone(),
            })
            .collect()
    }
}

/// Add a named deed with a schedule for the cohort or one student.
#[component]
fn AddDeedSheet(scope: DeedScope, students: Vec<StudentChoice>) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let mut ui = use_context::<Signal<SupportUi>>();
    let app = use_context::<Signal<AppState>>();
    let cohorts = handle.cohorts();
    let cohort = ui.read().chosen(&cohorts).cloned();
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
    let mut custom_open = use_signal(|| false);
    let picks = use_hook(|| {
        crate::editor_data::catalog()
            .ok()
            .map(crate::cohort::support_picks)
            .unwrap_or_default()
    });
    let mut weekdays = use_signal(|| None::<BTreeSet<Weekday>>);
    let mut goal_on = use_signal(|| false);
    let mut goal_amount = use_signal(|| Amount::whole(1));
    let mut goal_unit = use_signal(|| "times".to_owned());
    // The goal as typed by hand, for a unit that takes decimals.
    let mut goal_typed = use_signal(|| None::<String>);
    let types_goal = app.read().types_target(
        goal_typed.read().as_deref(),
        goal_amount(),
        &goal_unit.read(),
    );
    let mut step_goal = move |up: bool| {
        let typed = goal_typed.take();
        goal_amount.set(stepped_target(typed.as_deref(), goal_amount(), up));
    };
    let units = use_hook(|| {
        crate::editor_data::catalog()
            .ok()
            .map(|catalog| {
                catalog
                    .units
                    .iter()
                    .map(|unit| unit.key.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    });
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
            match result {
                Ok(_) => ui.write().adding = None,
                Err(crate::cohort::CohortError::AlreadyTracked) => {
                    message.set(Some("support-add-already-tracked"));
                }
                Err(_) => message.set(Some("support-error")),
            }
        }
    };
    let cohort_name = ui
        .read()
        .chosen(&cohorts)
        .map(|cohort| i18n.cohort_name(&cohort.name))
        .unwrap_or_default();
    let note = if whole() || !one_student && picked().is_empty() {
        "support-add-note-cohort"
    } else {
        "support-add-note-student"
    };
    rsx! {
        div { class: "cohort-overlay",
            section { class: "cohort-sheet", "data-reminder-draft": "true", role: "dialog", aria_modal: "true", aria_labelledby: "support-add-title",
                onkeydown: move |event| { if event.key() == Key::Escape { ui.write().adding = None; } },
                span { class: "cohort-sheet-grip", aria_hidden: "true" }
                div { class: "cohort-sheet-head",
                    h1 { id: "support-add-title", class: "cohort-title", {i18n.t("support-add-title")} }
                    button { class: "icon-button cohort-close", aria_label: i18n.t("support-add-close"),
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
                button { class: "cohort-custom-toggle", r#type: "button",
                    aria_expanded: custom_open(),
                    aria_controls: "support-add-custom",
                    onclick: move |_| custom_open.toggle(),
                    LineIcon { path: PLUS_ICON }
                    {i18n.t("support-add-custom")}
                }
                if custom_open() {
                form { id: "support-add-custom", class: "cohort-custom",
                    onsubmit: {let add = add.clone(); move |event: FormEvent| {
                        event.prevent_default();
                        let goal = goal_on()
                            .then(|| app.read().read_target(goal_typed().as_deref(), goal_amount(), &goal_unit()))
                            .transpose();
                        let goal = match goal {
                            Ok(amount) => amount.map(|amount| (amount, goal_unit())),
                            Err(problem) => {
                                message.set(Some(super::deeds::error_key(problem)));
                                return;
                            }
                        };
                        let draft = CustomDeedDraft { name: name(), weekdays: weekdays(), goal };
                        match draft.deed() {
                            Ok(deed) => add(deed),
                            Err(CustomDeedError::EmptyName) => message.set(Some("support-error-name")),
                            Err(CustomDeedError::NoWeekday) => message.set(Some("editor-error-no-weekday")),
                            Err(CustomDeedError::InvalidGoal) => message.set(Some("editor-error-invalid-target")),
                        }
                    }},
                    label { class: "editor-label", r#for: "support-add-name", {i18n.t("support-add-name")} }
                    input { id: "support-add-name", class: "editor-input", value: "{name}",
                        oninput: move |event| name.set(event.value()) }
                    fieldset { class: "editor-field",
                        legend { {i18n.t("support-add-schedule")} }
                        div { class: "chip-list",
                            button { class: "choice-chip", r#type: "button", aria_pressed: "{weekdays().is_none()}",
                                onclick: move |_| weekdays.set(None), {i18n.t("support-add-every-day")} }
                            button { class: "choice-chip", r#type: "button", aria_pressed: "{weekdays().is_some()}",
                                onclick: move |_| if weekdays().is_none() { weekdays.set(Some(BTreeSet::new())) },
                                {i18n.t("editor-weekdays")} }
                        }
                        if let Some(days) = weekdays() {
                            div { class: "weekday-list",
                                for day in crate::i18n::WEEKDAY_ORDER {
                                    button { class: "weekday-chip", r#type: "button", aria_pressed: "{days.contains(&day)}",
                                        onclick: move |_| {
                                            let mut days = weekdays().unwrap_or_default();
                                            if !days.remove(&day) { days.insert(day); }
                                            weekdays.set(Some(days));
                                        },
                                        {i18n.t(crate::i18n::weekday_key(day))} }
                                }
                            }
                        }
                    }
                    div { class: "target-card",
                        label { class: "target-toggle",
                            input { r#type: "checkbox", checked: goal_on(), onchange: move |event| goal_on.set(event.checked()) }
                            span { {i18n.t("editor-target")} }
                        }
                        if goal_on() {
                            div { class: "target-controls",
                                button { class: "step-button", r#type: "button", aria_label: i18n.t("editor-target-minus"),
                                    onclick: move |_| step_goal(false), "−" }
                                if types_goal {
                                    super::deeds::TargetInput { value: goal_typed().unwrap_or_else(|| i18n.amount(goal_amount())), oninput: move |text| goal_typed.set(Some(text)) }
                                } else {
                                    output { {i18n.amount(goal_amount())} }
                                }
                                button { class: "step-button", r#type: "button", aria_label: i18n.t("editor-target-plus"),
                                    onclick: move |_| step_goal(true), "+" }
                                label { class: "editor-label", r#for: "target-unit", {i18n.t("editor-unit")} }
                                super::deeds::UnitSelect { units: units.clone(), chosen: goal_unit(), onchange: move |unit| goal_unit.set(unit) }
                            }
                        }
                    }
                    button { class: "primary-button", r#type: "submit", {i18n.t("support-add-submit")} }
                }
                }
                for group in picks {
                    section { key: "{group.group}", class: "cohort-picks", aria_labelledby: "support-pick-{group.group}",
                        h2 { id: "support-pick-{group.group}", class: "cohort-caption", {i18n.t(&format!("cohort-pick-{}", group.group))} }
                        div { class: "cohort-pick-grid",
                            for (key, deed) in group.deeds {
                                button { key: "{key}", r#type: "button", class: "cohort-pick",
                                    onclick: {let add = add.clone(); move |_| add(deed.clone())},
                                    {deed_name(&i18n, &deed.name)}
                                }
                            }
                        }
                    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use dioxus::dioxus_core::Mutation;
    use werdy_core::SlotKey;
    use werdy_store::MemoryStore;

    /// A reload can add or remove cohorts while the dashboard opens; the one
    /// tapped must still be the one shown.
    #[test]
    fn the_cohort_opened_stays_chosen_when_the_list_changes() {
        let info = |id: &str| CohortInfo {
            id: id.into(),
            name: id.into(),
        };
        let mut ui = SupportUi::default();
        ui.open_cohort("c");
        let after_reload = [info("a"), info("b"), info("c")];
        assert_eq!(ui.chosen(&after_reload).map(|c| c.id.as_str()), Some("c"));
        let without_it = [info("a"), info("b")];
        assert_eq!(ui.chosen(&without_it).map(|c| c.id.as_str()), Some("a"));
        assert_eq!(
            SupportUi::default()
                .chosen(&after_reload)
                .map(|c| c.id.as_str()),
            Some("a")
        );
        assert!(ui.chosen(&[]).is_none());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn students_whose_row_failed_are_listed_under_one_status_line() {
        #[component]
        fn Harness(students: Vec<(String, String)>) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let state = use_signal(|| {
                AppState::start(
                    &MemoryStore::default(),
                    WerdyDay::new(2026, 11, 30).unwrap(),
                    Vec::new(),
                )
            });
            use_context_provider(|| state);
            rsx! { FailedStudents { students } }
        }
        let render = |students: Vec<(String, String)>| {
            let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { students });
            dom.rebuild_in_place();
            dioxus_ssr::render(&dom)
        };
        let html = render(vec![
            ("a".into(), "First student".into()),
            ("b".into(), "Second student".into()),
        ]);
        assert!(html.contains("First student") && html.contains("Second student"));
        assert_eq!(html.matches("role=\"status\"").count(), 1);
        assert_eq!(html.matches("class=\"cohort-student\"").count(), 2);
        assert!(!render(Vec::new()).contains("role=\"status\""));
    }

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
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "");
        let positions = [
            "A student",
            "3 under logged days",
            "75%",
            "Prayers 25%",
            "Sunnah 50%",
        ]
        .map(|label| html.find(label).unwrap());
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(html.contains("data-flagged=true"), "{html}");
    }

    #[test]
    fn a_calm_row_with_known_day_times_shows_no_reason() {
        let texts = Rc::new(crate::i18n::Texts::load());
        let i18n = I18n::for_tests(texts, crate::i18n::Language::English);
        let mut row = crate::cohort::StudentRow {
            id: "student".into(),
            name: "A student".into(),
            yesterday: Vec::new(),
            prayers: None,
            sunnah: None,
            week: werdy_core::Score {
                earned: werdy_core::ScoreValue::from_ratio(0, 1).unwrap_or_default(),
                due: 0,
                percent: None,
            },
            logged_yesterday: false,
            flag: werdy_core::FlagState::NotFlagged,
            under_logged_days: 0,
            run_may_continue: false,
        };
        assert_eq!(under_logged_text(&i18n, &row), None);
        row.under_logged_days = 1;
        assert!(under_logged_text(&i18n, &row).is_some());
        row.under_logged_days = 0;
        row.flag = werdy_core::FlagState::Unknown;
        assert!(under_logged_text(&i18n, &row).is_some());
    }

    #[test]
    fn a_successful_change_clears_the_earlier_save_error_only() {
        use crate::cohort::CohortError;
        let mut live = crate::cohort::live::LiveCohorts::default();
        settle_error(&mut live, Some(CohortError::Unavailable));
        assert_eq!(live.error, Some("support-error"));
        settle_error(&mut live, None);
        assert_eq!(live.error, None);
        settle_error(&mut live, Some(CohortError::AlreadyTracked));
        assert_eq!(live.error, None);
        live.error = Some("support-refresh-failed");
        settle_error(&mut live, None);
        assert_eq!(live.error, Some("support-refresh-failed"));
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

    #[test]
    fn yesterday_prayer_bar_percent_clamps_range_and_keeps_empty() {
        assert_eq!(prayer_bar_percent(None), None);
        assert_eq!(prayer_bar_percent(Some(0)), Some(0));
        assert_eq!(prayer_bar_percent(Some(42)), Some(42));
        assert_eq!(prayer_bar_percent(Some(100)), Some(100));
        assert_eq!(prayer_bar_percent(Some(101)), Some(100));
        assert_eq!(prayer_bar_percent(Some(u8::MAX)), Some(100));

        let empty = YesterdayPrayerBar::from_percent(None);
        assert_eq!(empty.tone, Tone::Empty);
        assert_eq!(empty.width_style(), None);

        let zero = YesterdayPrayerBar::from_percent(Some(0));
        assert_eq!(zero.tone, Tone::Low);
        assert_eq!(zero.width_style().as_deref(), Some("width: 0%"));

        let partial = YesterdayPrayerBar::from_percent(Some(42));
        assert_eq!(partial.tone, Tone::Low);
        assert_eq!(partial.width_style().as_deref(), Some("width: 42%"));

        let mid = YesterdayPrayerBar::from_percent(Some(65));
        assert_eq!(mid.tone, Tone::Mid);
        assert_eq!(mid.width_style().as_deref(), Some("width: 65%"));

        let full = YesterdayPrayerBar::from_percent(Some(100));
        assert_eq!(full.tone, Tone::Good);
        assert_eq!(full.width_style().as_deref(), Some("width: 100%"));

        let clamped = YesterdayPrayerBar::from_percent(Some(180));
        assert_eq!(clamped.percent, Some(100));
        assert_eq!(clamped.tone, Tone::Good);
        assert_eq!(clamped.width_style().as_deref(), Some("width: 100%"));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn prayers_card_renders_proportional_bars_for_yesterday_and_cells_for_week() {
        #[component]
        fn Harness(period: PrayerPeriod) -> Element {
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
            let ui = use_signal(|| SupportUi {
                period,
                ..SupportUi::default()
            });
            use_context_provider(|| ui);
            let block = PrayerBlock {
                lines: vec![
                    crate::cohort::PrayerLine {
                        slot: SlotKey::new("fajr"),
                        percent: Some(0),
                        cells: vec![Some(0)],
                    },
                    crate::cohort::PrayerLine {
                        slot: SlotKey::new("dhuhr"),
                        percent: Some(42),
                        cells: vec![Some(42)],
                    },
                    crate::cohort::PrayerLine {
                        slot: SlotKey::new("asr"),
                        percent: Some(100),
                        cells: vec![Some(100)],
                    },
                    crate::cohort::PrayerLine {
                        slot: SlotKey::new("maghrib"),
                        percent: None,
                        cells: vec![None],
                    },
                ],
                total: Some(47),
                sunnah: Some(50),
            };
            rsx! { PrayersCard { block, cohort: true } }
        }

        let mut yesterday_dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                period: PrayerPeriod::Yesterday,
            },
        );
        yesterday_dom.rebuild_in_place();
        let yesterday_html = dioxus_ssr::render(&yesterday_dom);
        assert!(yesterday_html.contains("class=\"cohort-bar-track\" role=\"progressbar\""));
        assert!(yesterday_html.contains("aria-valuenow=\"0\""));
        assert!(yesterday_html.contains("style=\"width: 0%\""));
        assert!(yesterday_html.contains("aria-valuenow=\"42\""));
        assert!(yesterday_html.contains("style=\"width: 42%\""));
        assert!(yesterday_html.contains("aria-valuenow=\"100\""));
        assert!(yesterday_html.contains("style=\"width: 100%\""));
        assert_eq!(
            yesterday_html.matches("class=\"cohort-bar-fill\"").count(),
            3
        );
        assert!(yesterday_html.contains("class=\"cohort-bar-track\" role=\"img\""));
        assert!(!yesterday_html.contains("class=\"cohort-cells\""));

        let mut week_dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                period: PrayerPeriod::Week,
            },
        );
        week_dom.rebuild_in_place();
        let week_html = dioxus_ssr::render(&week_dom);
        assert!(week_html.contains("class=\"cohort-cells\""));
        assert!(!week_html.contains("class=\"cohort-bar-track\""));
    }
}
