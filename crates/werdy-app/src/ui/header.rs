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
    let streak_chip = is_today && state.read().streak_shown();
    let date = date_text(&i18n, viewing);
    let hijri = hijri_text(&i18n, viewing, hijri_offset);

    rsx! {
        header { class: "day-header",
            div { class: "day-header-row",
                div { class: "day-nav",
                    button {
                        r#type: "button",
                        class: "icon-button day-nav-btn",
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
                        r#type: "button",
                        class: "icon-button day-nav-btn",
                        aria_label: i18n.t("sheet-next-day"),
                        title: i18n.t("sheet-next-day"),
                        disabled: is_today,
                        onclick: move |_| actions.view(AppState::show_next_day),
                        ChevronForward {}
                    }
                }
                if let Some(mut note_open) = note_open.filter(|_| !super::sharing::read_only()) {
                    div { class: "header-tools",
                        if streak_chip { super::streak::StreakChip {} }
                        button {
                            id: "note-open",
                            r#type: "button",
                            class: "note-pill",
                            title: i18n.t("note-button"),
                            onclick: move |_| note_open.set(Some(NoteOpen { records_generation, day: viewing, start: NoteStart::List, from: None })),
                            NoteIcon {}
                            span { class: "note-pill-label", {i18n.t("note-button")} }
                            if note_count > 0 {
                                span { class: "note-pill-count", aria_label: i18n.t_with("note-count", &[("count", FluentValue::from(note_count))]),
                                    {i18n.num(note_count)}
                                }
                            }
                        }
                    }
                }
            }
            if !is_today {
                button {
                    r#type: "button",
                    class: "text-button day-back-today",
                    onclick: move |_| actions.view(AppState::show_today),
                    {i18n.t("sheet-back-to-today")}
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

pub(super) fn hijri_text(i18n: &I18n, day: WerdyDay, offset: werdy_core::HijriOffset) -> String {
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

pub(super) fn weekday_key(weekday: Weekday) -> &'static str {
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

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::WerdyDay;
    use werdy_store::{MemoryStore, Store};

    use super::DayHeader;
    use crate::state::AppState;
    use crate::ui::context::Actions;
    use crate::ui::note::NoteOpen;
    use crate::ui::sharing::ReadOnly;

    fn render_header(viewing_past: bool, read_only: bool) -> String {
        render_header_with(viewing_past, read_only, true)
    }

    #[allow(clippy::unwrap_used)]
    fn render_header_with(viewing_past: bool, read_only: bool, show_streak: bool) -> String {
        #[component]
        fn Harness(viewing_past: bool, read_only: bool, show_streak: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_hook(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let today = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| {
                let mut app = AppState::start(store.as_ref(), today, Vec::new());
                app.data.settings.language = "en".into();
                app.data.settings.show_streak = show_streak;
                if viewing_past {
                    app.show_previous_day();
                }
                app
            });
            let store_signal = use_signal(|| store);
            let note_open = use_signal(|| None::<NoteOpen>);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store_signal));
            use_context_provider(|| note_open);
            if read_only {
                use_context_provider(|| ReadOnly(true));
            }
            rsx! { DayHeader {} }
        }
        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                viewing_past,
                read_only,
                show_streak,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn today_header_puts_date_nav_and_note_pill_in_one_compact_row() {
        let html = render_header(false, false);
        assert!(html.contains("class=\"day-header-row\""));
        assert!(html.contains("class=\"day-nav\""));
        assert!(html.contains("id=\"note-open\""));
        assert!(html.contains("class=\"note-pill-label\""));
        assert!(!html.contains("day-back-today"));
    }

    #[test]
    fn streak_chip_shows_on_today_only() {
        let today = render_header(false, false);
        assert!(today.contains("id=\"streak-open\""));
        assert!(today.contains("Open streak and badges"));
        let past = render_header(true, false);
        assert!(!past.contains("id=\"streak-open\""));
        let read_only = render_header(false, true);
        assert!(!read_only.contains("id=\"streak-open\""));
        let switched_off = render_header_with(false, false, false);
        assert!(!switched_off.contains("id=\"streak-open\""));
        assert!(switched_off.contains("id=\"note-open\""));
    }

    #[test]
    fn past_day_header_shows_back_to_today_as_text_button() {
        let html = render_header(true, false);
        assert!(html.contains("class=\"text-button day-back-today\""));
        assert!(html.contains("Back to today"));
    }

    #[test]
    fn read_only_header_hides_note_pill() {
        let html = render_header(false, true);
        assert!(!html.contains("id=\"note-open\""));
    }
}
