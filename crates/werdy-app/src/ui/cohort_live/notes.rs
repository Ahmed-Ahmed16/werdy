use std::collections::BTreeSet;

use dioxus::prelude::*;
use werdy_core::{DayNote, ExcuseCredit, WerdyDay};

use super::{CohortHandle, run, use_i18n};
use crate::ui::{
    header::date_text,
    note::{CreditChoice, DeedNoteDetails, covered_deed_names},
};

fn input_date(day: WerdyDay) -> String {
    let (year, month, day) = day.date_parts();
    format!("{year:04}-{month:02}-{day:02}")
}

fn parse_input_date(value: &str) -> Option<WerdyDay> {
    let (year, rest) = value.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let year = year.parse().ok()?;
    if year <= 0 {
        return None;
    }
    WerdyDay::new(year, month.parse().ok()?, day.parse().ok()?).ok()
}

#[component]
pub(in crate::ui) fn StudentNotes(student: String, today: WerdyDay) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    handle.subscribe();
    let latest = input_date(today);
    let mut date = use_signal(|| latest.clone());
    let mut editor = use_signal(|| None::<(WerdyDay, Option<DayNote>)>);
    let Some(live) = &handle.live else {
        return rsx! {};
    };
    let live = live.borrow();
    let Some(records) = live.snapshot.records.get(&student) else {
        return rsx! {};
    };
    let blocked = live.busy || live.pending.is_some() || live.error == Some("support-note-refresh");
    let chosen = parse_input_date(&date()).filter(|day| *day <= today);
    let note = chosen.and_then(|day| records.day_notes.get(&day)).cloned();
    let note_days: BTreeSet<_> = records
        .day_notes
        .keys()
        .copied()
        .chain(records.deed_notes.iter().map(werdy_core::DeedNote::day))
        .collect();
    let deed_notes = records
        .deed_notes
        .iter()
        .filter(|note| Some(note.day()) == chosen);
    let open_note = note.clone();
    let text = note.as_ref().map(|note| note.text()).unwrap_or_default();
    let credit = note.as_ref().map(|note| match note.credit() {
        ExcuseCredit::None => "note-credit-none",
        ExcuseCredit::Half => "note-credit-half",
        ExcuseCredit::Full => "note-credit-full",
    });

    rsx! {
        section { class: "cohort-card", aria_labelledby: "support-notes-title",
            h2 { id: "support-notes-title", class: "cohort-card-title", {i18n.t("support-notes-title")} }
            if !note_days.is_empty() {
                label { r#for: "support-existing-notes", class: "editor-label", {i18n.t("support-notes-saved")} }
                select { id: "support-existing-notes", class: "editor-input", value: "{date}",
                    onchange: move |event| { date.set(event.value()); editor.set(None); },
                    option { value: "", {i18n.t("support-notes-choose")} }
                    for day in note_days.into_iter().rev() {
                        {let iso = input_date(day);
                        let label = date_text(&i18n, day);
                        rsx! { option { key: "{iso}", value: "{iso}", "{label}" } }}
                    }
                }
            }
            label { class: "editor-label", r#for: "support-note-date", {i18n.t("support-note-date")} }
            input { id: "support-note-date", class: "editor-input", r#type: "date", value: "{date}", max: "{latest}",
                oninput: move |event| { date.set(event.value()); editor.set(None); } }
            if let Some(credit) = credit {
                if !text.is_empty() { p { "{text}" } }
                p { class: "cohort-caption", {i18n.t("note-credit-label")} " " {i18n.t(credit)} }
            }
            for note in deed_notes {
                div { key: "{note.id().0}",
                    DeedNoteDetails { note: note.clone(), covered_deeds: covered_deed_names(note, records, &i18n) }
                }
            }
            if let Some((day, existing)) = editor() {
                StudentNoteEditor { student: student.clone(), day, today, existing, blocked,
                    on_close: move |_| editor.set(None) }
            } else if let Some(day) = chosen {
                button { class: "secondary-button", disabled: blocked,
                    onclick: move |_| editor.set(Some((day, open_note.clone()))),
                    {i18n.t(if note.is_some() { "support-note-edit" } else { "support-note-add" })}
                }
            }
        }
    }
}

#[component]
fn StudentNoteEditor(
    student: String,
    day: WerdyDay,
    today: WerdyDay,
    existing: Option<DayNote>,
    blocked: bool,
    on_close: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let mut text = use_signal(|| {
        existing
            .as_ref()
            .map(|note| note.text().to_owned())
            .unwrap_or_default()
    });
    let mut credit = use_signal(|| {
        existing
            .as_ref()
            .map(|note| note.credit())
            .unwrap_or(ExcuseCredit::None)
    });
    let mut error = use_signal(|| None::<&'static str>);
    let Some(live) = handle.live.clone() else {
        return rsx! {};
    };
    let unchanged = existing
        .as_ref()
        .is_some_and(|note| note.text() == text() && note.credit() == credit());
    let save_student = student.clone();
    let save_live = live.clone();
    let save_handle = handle.clone();

    rsx! {
        form { onsubmit: move |event| {
            event.prevent_default();
            if blocked || unchanged {
                return;
            }
            let value = text();
            if value.len() > werdy_sync::MAX_NOTE_BYTES {
                error.set(Some("note-length-error"));
                return;
            }
            let Ok(note) = DayNote::new(&value, credit(), today) else {
                error.set(Some("note-empty-error"));
                return;
            };
            let request = save_live.borrow_mut().save_student_note(&save_student, day, note);
            match request {
                Ok(request) => { run(save_handle.clone(), request); on_close.call(()); }
                Err(_) => error.set(Some("note-save-error")),
            }
        },
            label { class: "editor-label", r#for: "support-note-text", {i18n.t("note-text-label")} }
            textarea { id: "support-note-text", class: "note-text", rows: "4", value: "{text}", disabled: blocked,
                oninput: move |event| text.set(event.value()) }
            fieldset { class: "note-credit", disabled: blocked,
                legend { class: "editor-label", {i18n.t("note-credit-label")} }
                div { class: "note-choices",
                    CreditChoice { choice: ExcuseCredit::None, selected: credit(), on_pick: move |choice| credit.set(choice) }
                    CreditChoice { choice: ExcuseCredit::Half, selected: credit(), on_pick: move |choice| credit.set(choice) }
                    CreditChoice { choice: ExcuseCredit::Full, selected: credit(), on_pick: move |choice| credit.set(choice) }
                }
            }
            if let Some(key) = error() { p { class: "editor-error", role: "alert", {i18n.t(key)} } }
            div { class: "note-actions",
                button { r#type: "submit", class: "primary-button", disabled: blocked || unchanged, {i18n.t("note-save")} }
                button { r#type: "button", class: "secondary-button", onclick: move |_| on_close.call(()), {i18n.t("note-cancel")} }
                if let Some(expected) = existing {
                    button { r#type: "button", class: "secondary-button", disabled: blocked,
                        onclick: move |_| {
                            let request = live.borrow_mut().archive_student_note(&student, day, &expected);
                            match request {
                                Ok(request) => { run(handle.clone(), request); on_close.call(()); }
                                Err(_) => error.set(Some("support-note-refresh")),
                            }
                        },
                        {i18n.t("support-note-archive")}
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_input_round_trips_real_dates_and_rejects_an_invalid_leap_day() {
        let day = parse_input_date("2024-02-29").expect("valid leap day");
        assert_eq!(day.date_parts(), (2024, 2, 29));
        assert_eq!(input_date(day), "2024-02-29");
        assert!(parse_input_date("2023-02-29").is_none());
    }
}
