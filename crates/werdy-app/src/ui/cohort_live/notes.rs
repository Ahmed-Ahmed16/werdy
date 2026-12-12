use std::collections::BTreeSet;

use dioxus::prelude::*;
use werdy_core::{DayNote, DeedNote, ExcuseCredit, WerdyDay, yellow_deeds_on};

use super::{CohortHandle, run, use_i18n};
use crate::cohort::live::{DraftProblem, ResumedDraft};
use crate::state::{NoteError, new_note_id};
use crate::ui::{
    header::date_text,
    note::{
        CreditChoice, DeedNoteDetails, DeedPicker, covered_deed_names, note_deed_choices,
        note_error_key,
    },
};

#[derive(Clone)]
enum StudentNoteEdit {
    Legacy(DayNote),
    Deed {
        existing: Option<DeedNote>,
        cursor: u64,
        draft: Option<Box<ResumedDraft>>,
    },
}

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
    let mut editor = use_signal(|| None::<(WerdyDay, StudentNoteEdit)>);
    let Some(live) = &handle.live else {
        return rsx! {
            section { class: "cohort-card", aria_labelledby: "support-notes-title",
                h2 { id: "support-notes-title", class: "cohort-card-title", {i18n.t("support-notes-title")} }
                p { class: "cohort-caption", {i18n.t("support-notes-demo")} }
            }
        };
    };
    let live = live.borrow();
    let Some(records) = live.snapshot.records.get(&student) else {
        return rsx! {};
    };
    let cursor = live.snapshot.student_cursors.get(&student).copied();
    let kept = live.note_draft(&student).cloned();
    let blocked = live.busy || live.pending.is_some() || live.error == Some("support-note-refresh");
    // While a draft is kept, other deed note edits wait, so they can not
    // replace it before Support resumes or discards it.
    let draft_kept = kept.is_some();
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
                {let existing = note.clone();
                 let day = note.day();
                 rsx! {
                div { key: "{note.id().0}",
                    DeedNoteDetails { note: note.clone(), covered_deeds: covered_deed_names(note, records, &i18n) }
                    if editor().is_none() && let Some(cursor) = cursor {
                        button { class: "text-button", disabled: blocked || draft_kept,
                            onclick: move |_| editor.set(Some((day, StudentNoteEdit::Deed { existing: Some(existing.clone()), cursor, draft: None }))),
                            {i18n.t("note-edit")}
                        }
                    }
                }
                 }}
            }
            if let Some((day, StudentNoteEdit::Legacy(existing))) = editor() {
                StudentNoteEditor { student: student.clone(), day, today, existing: Some(existing), blocked,
                    on_close: move |_| editor.set(None) }
            } else if let Some((day, StudentNoteEdit::Deed { existing, cursor, draft })) = editor() {
                SupportDeedNoteEditor { student: student.clone(), day, today, existing, cursor, draft: draft.map(|draft| *draft), blocked,
                    on_close: move |_| editor.set(None) }
            } else if let (Some(draft), Some(cursor), false) = (kept, cursor, blocked) {
                {let resumed = draft.rebase(records, false);
                 let deleted = resumed == Err(DraftProblem::NoteDeleted);
                 let resumed = resumed.or_else(|_| draft.rebase(records, true)).ok();
                 let resume_live = handle.live.clone();
                 let discard_live = handle.live.clone();
                 let resume_student = student.clone();
                 let discard_student = student.clone();
                 let discard_handle = handle.clone();
                 let day = draft.day;
                 rsx! {
                    div { class: "note-hint", role: "status",
                        span { {i18n.t(if deleted { "support-note-draft-deleted" } else { "support-note-draft-kept" })} }
                        if let Some(resumed) = resumed {
                            button { class: "ghost-button", onclick: move |_| {
                                if let Some(live) = &resume_live { live.borrow_mut().discard_note_draft(&resume_student); }
                                editor.set(Some((day, StudentNoteEdit::Deed { existing: resumed.existing.clone(), cursor, draft: Some(Box::new(resumed.clone())) })));
                            }, {i18n.t(if deleted { "support-note-draft-as-new" } else { "support-note-draft-resume" })} }
                        }
                        button { class: "ghost-button", onclick: move |_| {
                            if let Some(live) = &discard_live { live.borrow_mut().discard_note_draft(&discard_student); }
                            discard_handle.notify();
                        }, {i18n.t("support-note-draft-discard")} }
                    }
                 }}
            } else if let Some(day) = chosen {
                if let Some(note) = open_note {
                    button { class: "secondary-button", disabled: blocked,
                        onclick: move |_| editor.set(Some((day, StudentNoteEdit::Legacy(note.clone())))),
                        {i18n.t("note-edit-legacy")}
                    }
                }
                if let Some(cursor) = cursor {
                    button { class: "primary-button", disabled: blocked,
                        onclick: move |_| editor.set(Some((day, StudentNoteEdit::Deed { existing: None, cursor, draft: None }))),
                        {i18n.t("note-add")}
                    }
                }
            }
        }
    }
}

#[component]
fn SupportDeedNoteEditor(
    student: String,
    day: WerdyDay,
    today: WerdyDay,
    existing: Option<DeedNote>,
    cursor: u64,
    draft: Option<ResumedDraft>,
    blocked: bool,
    on_close: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    let mut text = use_signal(|| match (&draft, &existing) {
        (Some(draft), _) => draft.text.clone(),
        (None, Some(note)) => note.text().to_owned(),
        (None, None) => String::new(),
    });
    let mut credit = use_signal(|| match (&draft, &existing) {
        (Some(draft), _) => draft.credit,
        (None, Some(note)) => note.credit(),
        (None, None) => ExcuseCredit::None,
    });
    let selected = use_signal(|| match (&draft, &existing) {
        (Some(draft), _) => draft.deeds.clone(),
        (None, Some(note)) => note.deeds().to_vec(),
        (None, None) => Vec::new(),
    });
    let mut error = use_signal(|| None::<&'static str>);
    let Some(live) = handle.live.clone() else {
        return rsx! {};
    };
    let choices = {
        let live = live.borrow();
        let Some(records) = live.snapshot.records.get(&student) else {
            return rsx! {};
        };
        let mut eligible = yellow_deeds_on(&records.records(), day);
        let covered = existing.as_ref().map_or(&[][..], DeedNote::deeds);
        note_deed_choices(records, &i18n, &mut eligible, covered)
    };
    let save_student = student.clone();
    let save_live = live.clone();
    let save_handle = handle.clone();
    let save_existing = existing.clone();
    let both_changed = draft.as_ref().is_some_and(|draft| draft.both_changed);

    rsx! {
        form { onsubmit: move |event| {
            event.prevent_default();
            if blocked || selected.read().is_empty() { return; }
            let id = {
                let live = save_live.borrow();
                save_existing.as_ref().map_or_else(
                    || live.snapshot.records.get(&save_student).ok_or(NoteError::Unavailable).and_then(|records| new_note_id(records)),
                    |note| Ok(note.id()),
                )
            };
            let note = id.and_then(|id| DeedNote::new(id, day, &text(), credit(), selected(), today).map_err(NoteError::from));
            let note = match note {
                Ok(note) => note,
                Err(reason) => { error.set(Some(note_error_key(reason))); return; }
            };
            let request = save_live.borrow_mut().save_student_deed_note(&save_student, save_existing.as_ref(), &note, cursor);
            match request {
                Ok(Some(request)) => {
                    // The save keeps the typed draft itself until it lands (#257).
                    run(save_handle.clone(), request);
                    on_close.call(());
                }
                Ok(None) => on_close.call(()),
                Err(_) => error.set(Some("note-save-error")),
            }
        },
            if both_changed {
                p { class: "note-hint", role: "status", {i18n.t("support-note-draft-both-changed")} }
            }
            DeedPicker { choices, selected, disabled: blocked }
            label { class: "editor-label", r#for: "support-deed-note-text", {i18n.t("note-text-label")} }
            textarea { id: "support-deed-note-text", class: "note-text", rows: "4", value: "{text}", disabled: blocked,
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
                button { r#type: "submit", class: "primary-button", disabled: blocked || selected.read().is_empty(), {i18n.t("note-save")} }
                button { r#type: "button", class: "secondary-button", onclick: move |_| on_close.call(()), {i18n.t("note-cancel")} }
                if let Some(expected) = existing {
                    button { r#type: "button", class: "secondary-button", disabled: blocked,
                        onclick: move |_| {
                            let request = live.borrow_mut().archive_student_deed_note(&student, &expected);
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
    fn demo_student_notes_explain_the_empty_page() {
        fn harness() -> Element {
            use_context_provider(|| std::rc::Rc::new(crate::i18n::Texts::load()));
            let today = WerdyDay::new(2026, 12, 1).expect("valid date");
            let state = use_signal(|| {
                let mut state = crate::state::AppState::start(
                    &werdy_store::MemoryStore::default(),
                    today,
                    vec![],
                );
                state.data.settings.language = "en".into();
                state
            });
            use_context_provider(|| state);
            let version = use_signal(|| 0);
            use_context_provider(|| {
                CohortHandle::new(crate::cohort::FakeCohorts::demo(today, true), version)
            });
            rsx! { StudentNotes { student: "student-1", today } }
        }
        let mut dom = VirtualDom::new(harness);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("Student notes"));
        assert!(html.contains("Demo students have no saved notes."));
        assert!(!html.contains("<textarea"));
    }

    #[test]
    fn date_input_round_trips_real_dates_and_rejects_an_invalid_leap_day() {
        let day = parse_input_date("2024-02-29").expect("valid leap day");
        assert_eq!(day.date_parts(), (2024, 2, 29));
        assert_eq!(input_date(day), "2024-02-29");
        assert!(parse_input_date("2023-02-29").is_none());
    }
}
