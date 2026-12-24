//! The two cards, "log something else", the confirm before anything is
//! saved, and the undo right after it.

use std::ops::Range;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{
    Direction, Fill, HalfAyahs, PageHalf, QuranLogKind, Revision, WerdyDay, suggested_log_kind,
};
use werdy_data::quran::{LogUnit, Quran};

use super::super::context::{I18n, use_actions, use_i18n};
use super::super::note::deed_name;
use super::super::summary::StatusBanner;
use super::dialog::Dialog;
use super::{order_for, portion_text, surah_name};
use crate::state::{AppState, Effect, Job, Line, NewLog, SaveStatus, Undo};
use crate::{platform, quran};

const PICK: &str = "quran-pick";
const CONFIRM: &str = "quran-confirm";
const CONFIRM_SAVE: &str = "quran-confirm-save";

/// A card with the portion it offers and the button that logs it.
#[component]
fn PortionCard(
    id: &'static str,
    title: String,
    /// Why there is nothing to log, when there is nothing.
    empty: Option<String>,
    portion: HalfAyahs,
    /// The order the portion's surahs are named in.
    order: Direction,
    button: String,
    on_log: EventHandler<HalfAyahs>,
) -> Element {
    let i18n = use_i18n();
    let Some(data) = quran::data() else {
        return rsx! {};
    };

    rsx! {
        div { class: "quran-panel",
            h2 { "{title}" }
            if let Some(line) = empty {
                p { class: "quran-why", "{line}" }
            } else {
                p { {portion_text(&i18n, data, &portion, order)} }
                button {
                    r#type: "button",
                    class: "primary-button",
                    id,
                    onclick: move |_| on_log.call(portion.clone()),
                    "{button}"
                }
            }
        }
    }
}

fn new_log(state: &AppState, kind: QuranLogKind, ranges: HalfAyahs) -> NewLog {
    NewLog {
        kind,
        ranges,
        day: state.today,
        reading: false,
    }
}

#[component]
pub fn MemoriseCard(on_log: EventHandler<NewLog>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let app = state.read();
    let records = app.quran_records();
    let amount = app.quran_plan_view().new;
    let portion = amount.map_or_else(HalfAyahs::default, |amount| {
        let order = app.quran_direction();
        data.mushaf.next_to_memorise(&records.held, order, amount)
    });
    let empty = match amount {
        None => Some(i18n.t("quran-paused")),
        Some(_) => portion.is_empty().then(|| i18n.t("quran-all-held")),
    };

    rsx! {
        PortionCard {
            id: "quran-memorise",
            title: i18n.t("quran-card-memorise"),
            empty,
            portion,
            order: app.quran_direction(),
            button: i18n.t("quran-log-memorised"),
            on_log: move |ranges| {
                on_log.call(new_log(&state.peek(), QuranLogKind::Memorised, ranges))
            },
        }
    }
}

#[component]
pub fn ReviseCard(on_log: EventHandler<NewLog>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let app = state.read();
    let records = app.quran_records();
    let plan = app.quran_plan_view().revise;
    let next = data.mushaf.next_to_revise(&records.logs, app.today, plan);
    let (empty, portion) = match next {
        _ if records.held.is_empty() => (Some("quran-nothing-to-revise"), HalfAyahs::default()),
        Revision::Done => (Some("quran-revise-done"), HalfAyahs::default()),
        // Everything memorised was seen today.
        Revision::Portion(portion) if portion.is_empty() => (Some("quran-revise-done"), portion),
        Revision::Portion(portion) => (None, portion),
    };

    rsx! {
        PortionCard {
            id: "quran-revise",
            title: i18n.t("quran-card-revise"),
            empty: empty.map(|key| i18n.t(key)),
            portion,
            order: Direction::FromStart,
            button: i18n.t("quran-log-revised"),
            on_log: move |ranges| {
                on_log.call(new_log(&state.peek(), QuranLogKind::Revised, ranges))
            },
        }
    }
}

/// The line after a confirm, with the way to take it back.
#[component]
pub fn Saved(
    mut undo: Signal<Option<Confirmed>>,
    /// Whether this is the place beside the grid, for a log made there.
    by_grid: bool,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let shown = undo.read().clone();
    let shown = shown.filter(|last| last.tapped.is_some() == by_grid);

    rsx! {
        // In the page before its words arrive, so a screen reader says them.
        div { class: "quran-status", role: "status",
            if let Some(last) = shown {
                div { class: "quran-panel quran-saved",
                    // A failed write says so instead, and is tried again.
                    if state.read().save_status == SaveStatus::Saved {
                        span { {i18n.t("quran-saved")} }
                    } else {
                        StatusBanner {}
                    }
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        id: "quran-undo",
                        onclick: move |_| {
                            actions.change_with_store(|app, store| app.undo_quran(store, &last.undo));
                            undo.set(None);
                            platform::focus_element(last.tapped.as_deref().unwrap_or("quran-back"));
                        },
                        {i18n.t("quran-undo")}
                    }
                }
            }
        }
    }
}

/// What the person typed or chose in "log something else".
fn picked(data: &Quran, unit: LogUnit, number: &str, part: &str) -> HalfAyahs {
    let number = werdy_core::Amount::parse(number.trim())
        .filter(|amount| amount.hundredths() % 100 == 0)
        .and_then(|amount| u32::try_from(amount.hundredths() / 100).ok());
    let Some(number) = number else {
        return HalfAyahs::default();
    };
    let mushaf = &data.mushaf;
    HalfAyahs::new(match (unit, part) {
        (LogUnit::Page, "first") => mushaf.half_page(number, PageHalf::First),
        (LogUnit::Page, "second") => mushaf.half_page(number, PageHalf::Second),
        (LogUnit::Page, _) => mushaf.page(number),
        (LogUnit::Surah, _) => mushaf.surah(number),
        (LogUnit::Juz, _) => mushaf.juz(number),
    })
}

fn unit_key(unit: LogUnit) -> &'static str {
    match unit {
        LogUnit::Page => "page",
        LogUnit::Surah => "surah",
        LogUnit::Juz => "juz",
    }
}

/// A page or the juz button tapped in the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tapped {
    pub unit: LogUnit,
    pub number: u32,
}

/// What a tap asks to confirm: memorising until all of it is memorised, then
/// revising. The sheet lets the person choose the other.
pub fn tapped_log(state: &AppState, tapped: Tapped) -> Option<NewLog> {
    let data = quran::data()?;
    let ranges = picked(data, tapped.unit, &tapped.number.to_string(), "whole");
    let kind = suggested_log_kind(&state.quran_records().held, &ranges);
    Some(new_log(state, kind, ranges))
}

/// A log that can be taken back.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirmed {
    pub undo: Undo,
    /// The square or the juz button it was made from, when it was the grid.
    pub tapped: Option<String>,
}

/// What a log says was done.
#[component]
fn KindChoice(kind: Signal<QuranLogKind>) -> Element {
    let i18n = use_i18n();

    rsx! {
        fieldset { class: "quran-field quran-choices",
            legend { {i18n.t("quran-pick-kind")} }
            for (value , key) in [
                (QuranLogKind::Memorised, "quran-kind-memorised"),
                (QuranLogKind::Revised, "quran-kind-revised"),
            ]
            {
                label { key: "{key}",
                    input {
                        r#type: "radio",
                        name: "quran-kind",
                        checked: kind() == value,
                        onchange: move |_| kind.set(value),
                    }
                    {i18n.t(key)}
                }
            }
        }
    }
}

/// How much of a page: all of it, or one half.
#[component]
fn PartChoice(part: Signal<String>) -> Element {
    let i18n = use_i18n();

    rsx! {
        label { class: "quran-field",
            {i18n.t("quran-pick-part")}
            select { onchange: move |event| part.set(event.value()),
                for value in ["whole", "first", "second"] {
                    option {
                        key: "{value}",
                        value,
                        selected: part() == value,
                        {i18n.t(&format!("quran-part-{value}"))}
                    }
                }
            }
        }
    }
}

#[component]
pub fn PickDialog(on_close: EventHandler<()>, on_pick: EventHandler<NewLog>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let kind = use_signal(|| QuranLogKind::Memorised);
    let mut unit =
        use_signal(|| quran::data().and_then(|data| data.page.log_units.first().copied()));
    let mut number = use_signal(String::new);
    let part = use_signal(|| "whole".to_owned());
    let (Some(data), Some(chosen)) = (quran::data(), unit()) else {
        return rsx! {};
    };
    // A list starts on its first entry.
    let entry = match (chosen, number().as_str()) {
        (LogUnit::Surah | LogUnit::Juz, "") => "1".to_owned(),
        (_, typed) => typed.to_owned(),
    };
    let portion = picked(data, chosen, &entry, &part());
    let close = move || {
        platform::close_modal(PICK);
        on_close.call(());
    };
    let next = {
        let portion = portion.clone();
        move |_| {
            platform::close_modal(PICK);
            on_pick.call(new_log(&state.peek(), kind(), portion.clone()));
        }
    };

    rsx! {
        Dialog { id: PICK, title: i18n.t("quran-card-log"), on_close,
            KindChoice { kind }
            fieldset { class: "quran-field quran-choices",
                legend { {i18n.t("quran-pick-unit")} }
                for one in data.page.log_units.iter().copied() {
                    label { key: "{unit_key(one)}",
                        input {
                            r#type: "radio",
                            name: "quran-unit",
                            checked: chosen == one,
                            onchange: move |_| {
                                unit.set(Some(one));
                                number.set(String::new());
                            },
                        }
                        {i18n.t(&format!("quran-unit-{}", unit_key(one)))}
                    }
                }
            }
            match chosen {
                LogUnit::Page => rsx! {
                    label { class: "quran-field",
                        {i18n.t_with("quran-pick-page", &[("first", FluentValue::from(1)), ("total", FluentValue::from(data.mushaf.page_count()))])}
                        input {
                            class: "quran-search",
                            id: "quran-pick-page",
                            inputmode: "numeric",
                            autocomplete: "off",
                            value: "{number}",
                            oninput: move |event| number.set(event.value()),
                        }
                    }
                    PartChoice { part }
                },
                LogUnit::Surah => rsx! {
                    label { class: "quran-field",
                        {i18n.t("quran-unit-surah")}
                        select { onchange: move |event| number.set(event.value()),
                            for one in 1..=data.mushaf.surah_count() {
                                option { key: "{one}", value: "{one}", selected: entry == one.to_string(),
                                    {surah_name(&i18n, data, one)}
                                }
                            }
                        }
                    }
                },
                LogUnit::Juz => rsx! {
                    label { class: "quran-field",
                        {i18n.t("quran-unit-juz")}
                        select { onchange: move |event| number.set(event.value()),
                            for one in 1..=data.mushaf.juz_count() {
                                option { key: "{one}", value: "{one}", selected: entry == one.to_string(),
                                    {i18n.t_with("quran-juz-grid-pick", &[("number", FluentValue::from(one))])}
                                }
                            }
                        }
                    }
                },
            }
            div { class: "quran-question-foot",
                if !portion.is_empty() {
                    p { role: "status", {portion_text(&i18n, data, &portion, order_for(&state.read(), kind()))} }
                }
                div { class: "quran-question-actions",
                    button {
                        r#type: "button",
                        class: "primary-button",
                        disabled: portion.is_empty(),
                        onclick: next,
                        {i18n.t("quran-pick-next")}
                    }
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        onclick: move |_| close(),
                        {i18n.t("quran-before-cancel")}
                    }
                }
            }
        }
    }
}

/// What a confirm does to one deed, in words.
fn effect_text(i18n: &I18n, effect: Effect) -> String {
    let fill = match effect {
        Effect::Fill(fill) => fill,
        Effect::NotThatDay => return i18n.t("quran-effect-not-that-day"),
        Effect::NoDeed => return i18n.t("quran-effect-none"),
    };
    match fill {
        Fill::Count { before, after } => i18n.t_with(
            "quran-effect-count",
            &[
                ("before", FluentValue::from(i18n.amount(before))),
                ("after", FluentValue::from(i18n.amount(after))),
            ],
        ),
        Fill::Done => i18n.t("quran-effect-done"),
        Fill::DoneByLog => i18n.t("quran-effect-done-by-log"),
        Fill::AlreadyDone => i18n.t("quran-effect-already"),
        Fill::OtherUnit => i18n.t("quran-effect-other-unit"),
    }
}

/// The deed's name, or the job's when there is no such deed.
fn line_name(i18n: &I18n, app: &AppState, line: Line) -> String {
    line.deed.map_or_else(
        || {
            i18n.t(match line.job {
                Job::Memorise => "quran-job-memorise",
                Job::Revise => "quran-job-revise",
                Job::Reading => "quran-job-reading",
            })
        },
        |deed| deed_name(&app.data, deed, i18n),
    )
}

#[component]
pub fn ConfirmDialog(
    log: NewLog,
    /// What was tapped in the grid. The sheet then asks what was done, and how
    /// much of a page.
    #[props(default)]
    tapped: Option<Tapped>,
    on_close: EventHandler<()>,
    on_saved: EventHandler<Undo>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let mut day = use_signal(|| log.day);
    let mut reading = use_signal(|| log.reading);
    let kind = use_signal(|| log.kind);
    let part = use_signal(|| "whole".to_owned());
    let Some(data) = quran::data() else {
        return rsx! {};
    };
    let app = state.read();
    let records = app.quran_records();
    let page = tapped.filter(|tapped| tapped.unit == LogUnit::Page);
    let confirmed = NewLog {
        kind: kind(),
        ranges: page.map_or_else(
            || log.ranges.clone(),
            |page| picked(data, page.unit, &page.number.to_string(), &part()),
        ),
        day: day(),
        reading: reading() && app.quran_reading_on(day()),
        ..log.clone()
    };
    // How many of the chosen ranges are memorised in part, and wholly.
    let touched = |range: &Range<u32>| !records.held.within(range).is_empty();
    let whole = |range: &Range<u32>| records.held.within(range) == HalfAyahs::new([range.clone()]);
    let chosen = confirmed.ranges.ranges();
    let note = match confirmed.kind {
        QuranLogKind::Memorised if chosen.iter().any(touched) => Some("quran-confirm-overlap"),
        QuranLogKind::Revised if !chosen.iter().all(whole) => Some("quran-confirm-not-held"),
        _ => None,
    };
    let days: Vec<(WerdyDay, &str)> = [(Some(app.today), "quran-day-today")]
        .into_iter()
        .chain([(app.today.previous().ok(), "quran-day-yesterday")])
        .filter_map(|(day, key)| Some((day?, key)))
        .collect();
    let lines: Vec<(String, String)> = app
        .quran_lines(&confirmed)
        .into_iter()
        .map(|line| {
            (
                line_name(&i18n, &app, line),
                effect_text(&i18n, line.effect),
            )
        })
        .collect();
    let title = i18n.t(match confirmed.kind {
        QuranLogKind::Revised => "quran-kind-revised",
        _ => "quran-kind-memorised",
    });
    let reading_offered = app.quran_reading_on(day());
    let close = move || {
        platform::close_modal(CONFIRM);
        on_close.call(());
    };
    let save = {
        let confirmed = confirmed.clone();
        move |_| {
            let mut saved = None;
            actions.change_with_store(|app, store| saved = app.log_quran(store, &confirmed));
            // Without it the status line says why, and the sheet stays.
            if let Some(saved) = saved {
                platform::close_modal(CONFIRM);
                on_saved.call(saved);
            }
        }
    };

    rsx! {
        Dialog { id: CONFIRM, title, on_close,
            if tapped.is_some() {
                KindChoice { kind }
            }
            if page.is_some() {
                PartChoice { part }
            }
            p { {portion_text(&i18n, data, &confirmed.ranges, order_for(&app, confirmed.kind))} }
            if let Some(key) = note {
                p { class: "quran-why", {i18n.t(key)} }
            }
            fieldset { class: "quran-field quran-choices",
                legend { {i18n.t("quran-confirm-day")} }
                for (value , key) in days {
                    label { key: "{key}",
                        input {
                            r#type: "radio",
                            name: "quran-day",
                            checked: day() == value,
                            onchange: move |_| day.set(value),
                        }
                        {i18n.t(key)}
                    }
                }
            }
            ul { class: "quran-lines",
                for (name , effect) in lines {
                    li { key: "{name}",
                        strong { "{name}" }
                        span { "{effect}" }
                    }
                }
            }
            if reading_offered {
                label { class: "quran-check",
                    input {
                        r#type: "checkbox",
                        checked: reading(),
                        onchange: move |event| reading.set(event.checked()),
                    }
                    {i18n.t("quran-confirm-reading")}
                }
            }
            div { class: "quran-question-foot",
                StatusBanner {}
                div { class: "quran-question-actions",
                    button {
                        r#type: "button",
                        class: "primary-button",
                        id: CONFIRM_SAVE,
                        onclick: save,
                        {i18n.t("quran-confirm-save")}
                    }
                    button {
                        r#type: "button",
                        class: "secondary-button",
                        onclick: move |_| close(),
                        {i18n.t("quran-before-cancel")}
                    }
                }
            }
        }
    }
}
