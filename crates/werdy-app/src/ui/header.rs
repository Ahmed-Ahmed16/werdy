//! The date, day arrows, and note tools on the daily sheet.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Weekday, WerdyDay};

use super::context::{I18n, use_actions, use_i18n};
use super::icons::{ChevronBack, ChevronForward, NoteIcon};
use super::note::{NoteOpen, NoteStart, use_note_open};
use crate::state::AppState;

/// Date line with previous and next day arrows. Next is off on today.
#[component]
pub fn DayHeader() -> Element {
    let i18n = use_i18n();
    let note_open = use_note_open();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let (viewing, is_today, hijri_offset, note_late, note_count) = {
        let state = state.read();
        let notes = state.note_signs(state.viewing);
        let count = state.deed_notes_on(state.viewing).count()
            + usize::from(state.data.day_notes.contains_key(&state.viewing));
        (
            state.viewing,
            state.is_today(),
            state.data.settings.calendar.offset_on(state.viewing),
            notes.late,
            count,
        )
    };
    let records_generation = state.read().records_generation;
    let date = date_text(&i18n, viewing);
    let hijri = hijri_text(&i18n, viewing, hijri_offset);

    rsx! {
        header { class: "day-header",
            div { class: "day-nav",
                button {
                    class: "icon-button",
                    aria_label: i18n.t("sheet-previous-day"),
                    title: i18n.t("sheet-previous-day"),
                    onclick: move |_| actions.view(AppState::show_previous_day),
                    ChevronBack {}
                }
                div { class: "day-dates",
                    h1 { class: "day-title", "{date}" }
                    p { class: "hijri-date", "{hijri}" }
                    if note_late { span { class: "late-sign", aria_label: i18n.t("mark-added-later"), {i18n.t("mark-added-later")} } }
                }
                button {
                    class: "icon-button",
                    aria_label: i18n.t("sheet-next-day"),
                    title: i18n.t("sheet-next-day"),
                    disabled: is_today,
                    onclick: move |_| actions.view(AppState::show_next_day),
                    ChevronForward {}
                }
            }
            div { class: "header-tools",
                if let Some(mut note_open) = note_open.filter(|_| !super::sharing::read_only()) {
                    button { id: "note-open", class: "note-pill",
                        onclick: move |_| note_open.set(Some(NoteOpen { records_generation, day: viewing, start: NoteStart::List, from: None })),
                        NoteIcon {}
                        span { {i18n.t("note-button")} }
                        if note_count > 0 {
                            span { class: "note-pill-count", aria_label: i18n.t_with("note-count", &[("count", FluentValue::from(note_count))]),
                                {i18n.num(note_count)}
                            }
                        }
                    }
                }
                if !is_today {
                    button {
                        class: "text-button",
                        onclick: move |_| actions.view(AppState::show_today),
                        {i18n.t("sheet-back-to-today")}
                    }
                }
            }
        }
    }
}

/// Weekday and Hijri date, as the note sheets show them under their title.
pub(super) fn hijri_day_text(
    i18n: &I18n,
    day: WerdyDay,
    offset: werdy_core::HijriOffset,
) -> String {
    i18n.t_with(
        "note-hijri-day",
        &[
            (
                "weekday",
                FluentValue::from(i18n.t(weekday_key(day.weekday()))),
            ),
            ("hijri", FluentValue::from(hijri_text(i18n, day, offset))),
        ],
    )
}

fn hijri_text(i18n: &I18n, day: WerdyDay, offset: werdy_core::HijriOffset) -> String {
    let Ok(date) = day.hijri(offset) else {
        return i18n.t("sheet-hijri-unavailable");
    };
    let month = i18n.t(&format!("hijri-month-{}", date.month));
    i18n.t_with(
        "sheet-hijri-date",
        &[
            ("day", FluentValue::from(date.day)),
            ("month", FluentValue::from(month)),
            ("year", FluentValue::from(i18n.num(date.year))),
        ],
    )
}

pub(super) fn date_text(i18n: &I18n, day: WerdyDay) -> String {
    let (year, month, day_of_month) = day.date_parts();
    let weekday = i18n.t(weekday_key(day.weekday()));
    let month_name = i18n.t(&format!("month-{month}"));
    i18n.t_with(
        "sheet-date",
        &[
            ("weekday", FluentValue::from(weekday)),
            ("day", FluentValue::from(day_of_month)),
            ("month", FluentValue::from(month_name)),
            // As text, so the year is never formatted with a group separator.
            ("year", FluentValue::from(i18n.num(year))),
        ],
    )
}

fn weekday_key(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "weekday-monday",
        Weekday::Tuesday => "weekday-tuesday",
        Weekday::Wednesday => "weekday-wednesday",
        Weekday::Thursday => "weekday-thursday",
        Weekday::Friday => "weekday-friday",
        Weekday::Saturday => "weekday-saturday",
        Weekday::Sunday => "weekday-sunday",
    }
}
