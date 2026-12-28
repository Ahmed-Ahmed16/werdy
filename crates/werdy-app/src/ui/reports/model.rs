//! What the reports screen shows, worked out from a report before any
//! component draws it: labels, selected cells and the grid density.

use std::collections::BTreeSet;

use fluent_bundle::FluentValue;
use werdy_core::{
    Band, DayDot, DeedId, PrayerDay, Report, Score, ScoreBands, SeriesEntry, WerdyDay,
    before_logging, percent_change,
};
use werdy_store::DeedName;

use crate::starter::{fard_prayer_sources, sunnah_other_sources, sunnah_sources};
use crate::state::AppState;
use crate::ui::context::I18n;

pub(crate) fn range_text(i18n: &I18n, first: WerdyDay, last: WerdyDay) -> String {
    let (start_year, start_month, start_day) = first.date_parts();
    let (end_year, end_month, end_day) = last.date_parts();
    let key = if start_year == end_year {
        "reports-range-one-year"
    } else {
        "reports-range"
    };
    i18n.t_with(
        key,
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

/// Trend name and text for the change from the previous period.
pub(super) fn change_line(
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

pub(super) fn trend_sign(trend: &str) -> Option<&'static str> {
    match trend {
        "up" => Some("▲"),
        "down" => Some("▼"),
        _ => None,
    }
}

/// Selected prayer cell in the daily prayer grid.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SelectedPrayerCell {
    pub(super) slot: String,
    pub(super) day: WerdyDay,
}

/// Content rendered inside the compact inline day strip of a report card.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct InlineDayStripContent {
    pub(super) day: WerdyDay,
    pub(super) date_label: String,
    pub(super) score_text: Option<String>,
    pub(super) band: Option<Band>,
    pub(super) detail: String,
    /// Each prayer to name: how its mark draws, and the prayer with its mark.
    pub(super) prayers: Vec<(&'static str, String)>,
    pub(super) open_label: String,
}

/// Toggles a selected day bar. Tapping the already selected day clears it.
pub(super) fn toggle_day_selection(
    current: Option<WerdyDay>,
    tapped: WerdyDay,
) -> Option<WerdyDay> {
    if current == Some(tapped) {
        None
    } else {
        Some(tapped)
    }
}

/// Toggles a selected prayer cell. Tapping the same prayer and day clears it;
/// tapping another prayer or day moves selection there.
pub(super) fn toggle_prayer_selection(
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

/// Toggles a whole day of a tight grid, where the squares are too small to
/// pick one prayer. Any prayer of the open day closes it.
pub(super) fn toggle_whole_day(
    current: Option<SelectedPrayerCell>,
    slot: &str,
    day: WerdyDay,
) -> Option<SelectedPrayerCell> {
    let open = current.filter(|selected| selected.day == day);
    let slot = open
        .as_ref()
        .map_or(slot, |selected| selected.slot.as_str())
        .to_owned();
    toggle_prayer_selection(open, &slot, day)
}

/// The days before and after `day` in the period, if it has them.
pub(super) fn neighbour_days(
    days: &[WerdyDay],
    day: WerdyDay,
) -> (Option<WerdyDay>, Option<WerdyDay>) {
    let Some(at) = days.iter().position(|other| *other == day) else {
        return (None, None);
    };
    let before = at.checked_sub(1).and_then(|index| days.get(index));
    (before.copied(), days.get(at.saturating_add(1)).copied())
}

pub(super) fn day_in_bounds(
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
pub(super) fn retain_selected_day(
    selected: Option<WerdyDay>,
    days: &[WerdyDay],
    today: Option<WerdyDay>,
) -> Option<WerdyDay> {
    selected.filter(|day| days.contains(day) || today == Some(*day))
}

/// Keeps a selected prayer cell only while the grid shows single days and
/// both the day and prayer remain in the active report.
pub(super) fn retain_selected_prayer(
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
pub(super) fn day_entry(report: &Report, day: WerdyDay) -> Option<(Score, Option<Band>)> {
    report.series.iter().find_map(|entry| match entry {
        SeriesEntry::Day {
            day: entry_day,
            score,
            band,
        } if *entry_day == day => Some((*score, *band)),
        _ => None,
    })
}

pub(super) fn find_prayer_cell<'a>(
    day_rows: &'a [(String, Vec<PrayerDay>)],
    selected: &SelectedPrayerCell,
) -> Option<&'a PrayerDay> {
    day_rows
        .iter()
        .find(|(slot, _)| slot == &selected.slot)
        .and_then(|(_, cells)| cells.iter().find(|cell| cell.day == selected.day))
}

pub(super) fn append_detail(i18n: &I18n, base: String, extra: &str) -> String {
    if base.is_empty() {
        extra.to_owned()
    } else {
        detail_label(i18n, &base, extra)
    }
}

/// Builds the inline day strip content for a tapped bar in the daily chart.
pub(super) fn day_bar_strip(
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
            prayers: Vec::new(),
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
        prayers: Vec::new(),
        open_label: i18n.t("reports-open-day"),
    })
}

/// Builds the inline day strip content for the prayers picked in the grid:
/// one cell, or every prayer of a day. The cells share one day. `None` when
/// nothing is picked.
pub(super) fn prayer_strip(
    i18n: &I18n,
    report: &Report,
    picked: &[(&str, &PrayerDay)],
    first_marked: Option<WerdyDay>,
) -> Option<InlineDayStripContent> {
    let day = picked.first()?.1.day;
    let prayers = picked
        .iter()
        .map(|(slot, cell)| {
            let before = cell.unmarked && before_logging(cell.day, first_marked);
            let (kind, status_key) =
                prayer_dot_style(cell.dot, cell.unmarked, cell.congregation, before);
            let status = i18n.t_with(
                "reports-prayer-status",
                &[
                    ("prayer", FluentValue::from(i18n.t(&format!("slot-{slot}")))),
                    ("status", FluentValue::from(i18n.t(status_key))),
                ],
            );
            (kind, status)
        })
        .collect();
    let (score_text, band) = match day_entry(report, day) {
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
    if picked.iter().any(|(_, cell)| cell.noted) || report.noted_days.contains(&day) {
        detail = append_detail(i18n, detail, &i18n.t("reports-note"));
    }
    if picked.iter().any(|(_, cell)| cell.added_later) || report.late_noted_days.contains(&day) {
        detail = append_detail(i18n, detail, &i18n.t("mark-added-later"));
    }
    Some(InlineDayStripContent {
        day,
        date_label: short_date(i18n, day),
        score_text,
        band,
        detail,
        prayers,
        open_label: i18n.t("reports-open-day"),
    })
}

pub(super) fn entry_label(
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

pub(super) fn short_date(i18n: &I18n, day: WerdyDay) -> String {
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

/// The series without its opening months that say nothing: no deed was due
/// in them, they have no note, and they come before the first mark. Only what
/// is listed changes, never a total: a month left out has nothing due.
pub(super) fn from_first_record<'a>(
    series: &'a [SeriesEntry],
    noted_days: &BTreeSet<WerdyDay>,
    first_marked: Option<WerdyDay>,
) -> &'a [SeriesEntry] {
    let start = series.iter().position(|entry| match entry {
        SeriesEntry::Day { .. } => true,
        SeriesEntry::Month {
            year, month, score, ..
        } => {
            score.due > 0
                || entry_is_noted(entry, noted_days)
                || first_marked.is_some_and(|first| first.year_month() <= (*year, *month))
        }
    });
    &series[start.unwrap_or(series.len())..]
}

pub(super) fn entry_is_noted(entry: &SeriesEntry, noted_days: &BTreeSet<WerdyDay>) -> bool {
    match entry {
        SeriesEntry::Day { day, .. } => noted_days.contains(day),
        SeriesEntry::Month { year, month, .. } => noted_days
            .iter()
            .any(|day| day.year_month() == (*year, *month)),
    }
}

pub(super) fn series_label(i18n: &I18n, entry: &SeriesEntry) -> String {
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

pub(super) fn percent_text(i18n: &I18n, percent: u8) -> String {
    i18n.t_with(
        "reports-percent",
        &[("percent", FluentValue::from(percent))],
    )
}

pub(super) fn detail_label(i18n: &I18n, base: &str, detail: &str) -> String {
    i18n.t_with(
        "reports-detail-label",
        &[
            ("base", FluentValue::from(base.to_owned())),
            ("detail", FluentValue::from(detail.to_owned())),
        ],
    )
}

pub(super) fn band_name(band: Option<Band>) -> &'static str {
    match band {
        Some(Band::Good) => "good",
        Some(Band::Mid) => "mid",
        Some(Band::Low) => "low",
        None => "none",
    }
}

/// Columns past this count draw small, tight cells without icons.
pub(super) const ROOMY_COLUMNS_MAX: usize = 10;

/// How tightly the prayer grid packs its cells: `roomy` with icons up to ten
/// columns, else `dense`, small tight cells that fit a month on a phone.
pub(super) fn grid_density(columns: usize) -> &'static str {
    if columns <= ROOMY_COLUMNS_MAX {
        "roomy"
    } else {
        "dense"
    }
}

/// A week or month cell of the prayer grid.
pub(super) struct ShareCell {
    pub(super) kind: &'static str,
    pub(super) label: String,
}

/// How a week or month cell draws: `none` when the prayer was never due
/// there, `before` when every day in it comes before the owner's first mark,
/// else the band of the prayer's score there.
pub(super) fn share_kind(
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

pub(super) fn share_cell(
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

pub(super) fn prayer_deeds(data: &werdy_store::OwnerData) -> BTreeSet<DeedId> {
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

pub(super) fn prayer_dot_style(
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

pub(super) fn toggle_slot_selection<'a>(
    selected: Option<&'a str>,
    slot: &'a str,
) -> Option<&'a str> {
    (selected != Some(slot)).then_some(slot)
}

pub(super) fn habit_name_key(key: &str) -> String {
    format!("habit-{}", key.replace('_', "-"))
}

pub(crate) fn deed_name(state: &AppState, i18n: &I18n, id: DeedId) -> String {
    match state.deed_name(id) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => i18n.t("reports-unknown-deed"),
    }
}
