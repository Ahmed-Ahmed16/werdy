//! Day note editor for the day on screen.

use dioxus::prelude::*;
use werdy_core::{DeedId, DeedNote, Error, ExcuseCredit, NoteId, WerdyDay};

use super::context::{I18n, use_actions, use_i18n};
use super::header::date_text;
use super::icons::CrossIcon;
use crate::{
    platform,
    state::{AppState, NoteError},
};
use werdy_store::{DeedName, OwnerData};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NoteEditorKind {
    New,
    Legacy,
    Deed(NoteId),
}

#[component]
pub fn NoteDialog(day: WerdyDay, on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let app = state.read();
    let legacy = app.data.day_notes.get(&day).cloned();
    let notes: Vec<_> = app.deed_notes_on(day).cloned().collect();
    let has_notes = legacy.is_some() || !notes.is_empty();
    let mut editor = use_signal(|| (!has_notes).then_some(NoteEditorKind::New));
    use_effect(platform::open_note_dialog);
    rsx! {
        dialog { id: "note-dialog", class: "note-dialog", aria_labelledby: "note-title",
                onkeydown: move |event| {
                    if event.key() == Key::Escape {
                        event.prevent_default();
                        on_close.call(());
                    }
                },
                div { class: "note-dialog-head",
                    div {
                        h2 { id: "note-title", {i18n.t("note-list-title")} }
                        p { class: "note-date", {date_text(&i18n, day)} }
                    }
                    button { class: "icon-button", aria_label: i18n.t("note-close"), onclick: move |_| on_close.call(()), CrossIcon {} }
                }
                if let Some(kind) = editor() {
                    NoteEditor { key: "{kind:?}", day, kind,
                        on_cancel: move |_| if has_notes { editor.set(None) } else { on_close.call(()) },
                        on_saved: move |_| editor.set(None),
                    }
                } else {
                    if let Some(note) = legacy {
                        section {
                            h3 { {i18n.t("note-title")} }
                            p { dir: "auto", {note.text()} }
                            p { {i18n.t(credit_key(note.credit()))} }
                            button { class: "text-button", onclick: move |_| editor.set(Some(NoteEditorKind::Legacy)), {i18n.t("note-edit-legacy")} }
                        }
                    }
                    for note in notes {
                        {let id = note.id();
                         let covered_deeds = covered_deed_names(&note, &app.data, &i18n);
                         rsx! {
                            section { key: "{id.0}",
                                DeedNoteDetails { note, covered_deeds }
                                button { class: "text-button", onclick: move |_| editor.set(Some(NoteEditorKind::Deed(id))), {i18n.t("note-edit")} }
                            }
                         }}
                    }
                    button { class: "primary-button", onclick: move |_| editor.set(Some(NoteEditorKind::New)), {i18n.t("note-add")} }
                }
        }
    }
}

#[component]
fn NoteEditor(
    day: WerdyDay,
    kind: NoteEditorKind,
    on_cancel: EventHandler<()>,
    on_saved: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let app = state.read();
    let legacy = kind == NoteEditorKind::Legacy;
    let existing = match kind {
        NoteEditorKind::Deed(id) => app
            .deed_notes_on(day)
            .find(|note| note.id() == id)
            .map(|note| (note.text(), note.credit(), note.deeds().to_vec())),
        NoteEditorKind::Legacy => app
            .data
            .day_notes
            .get(&day)
            .map(|note| (note.text(), note.credit(), Vec::new())),
        NoteEditorKind::New => None,
    };
    let mut text = use_signal(|| {
        existing
            .as_ref()
            .map_or_else(String::new, |note| note.0.to_owned())
    });
    let mut credit = use_signal(|| existing.as_ref().map_or(ExcuseCredit::None, |note| note.1));
    let selected = use_signal(|| {
        existing
            .as_ref()
            .map_or_else(Vec::new, |note| note.2.clone())
    });
    let mut error = use_signal(|| None::<&'static str>);
    let mut candidates = app.note_candidates(day);
    let covered = existing
        .as_ref()
        .map_or(&[][..], |(_, _, covered)| covered.as_slice());
    let choices = note_deed_choices(&app.data, &i18n, &mut candidates, covered);
    let explanation = match (legacy, credit()) {
        (_, ExcuseCredit::None) => "note-credit-none-explain",
        (true, ExcuseCredit::Half) => "note-credit-half-explain",
        (true, ExcuseCredit::Full) => "note-credit-full-explain",
        (false, ExcuseCredit::Half) => "note-deed-credit-half",
        (false, ExcuseCredit::Full) => "note-deed-credit-full",
    };
    rsx! {
        if !legacy {
            DeedPicker { choices, selected, disabled: false }
        }
                label { class: "editor-label", r#for: "note-text", {i18n.t("note-text-label")} }
                textarea { id: "note-text", class: "note-text", rows: "4", value: "{text}", oninput: move |event| text.set(event.value()) }
                fieldset { class: "note-credit",
                    legend { class: "editor-label", {i18n.t("note-credit-label")} }
                    div { class: "note-choices",
                        CreditChoice { choice: ExcuseCredit::None, selected: credit(), on_pick: move |choice| credit.set(choice) }
                        CreditChoice { choice: ExcuseCredit::Half, selected: credit(), on_pick: move |choice| credit.set(choice) }
                        CreditChoice { choice: ExcuseCredit::Full, selected: credit(), on_pick: move |choice| credit.set(choice) }
                    }
                    p { class: "note-explanation", {i18n.t(explanation)} }
                }
                if let Some(message) = error() { p { class: "editor-error", role: "alert", {i18n.t(message)} } }
                div { class: "note-actions",
                    button { class: "primary-button", disabled: !legacy && selected.read().is_empty(), onclick: move |_| {
                        let saved = match kind {
                            NoteEditorKind::Legacy => actions.save_note(day, &text(), credit()),
                            NoteEditorKind::New => actions.save_deed_note(day, None, &text(), credit(), selected()),
                            NoteEditorKind::Deed(id) => actions.save_deed_note(day, Some(id), &text(), credit(), selected()),
                        };
                        match saved {
                            Ok(()) => on_saved.call(()),
                            Err(reason) => error.set(Some(note_error_key(reason))),
                        }
                    }, {i18n.t("note-save")} }
                    button { class: "secondary-button", onclick: move |_| on_cancel.call(()), {i18n.t("note-cancel")} }
                    if kind != NoteEditorKind::New {
                        button { class: "danger-button", onclick: move |_| {
                            let deleted = match kind {
                                NoteEditorKind::Legacy => actions.delete_note(day),
                                NoteEditorKind::Deed(id) => actions.delete_deed_note(day, id),
                                NoteEditorKind::New => return,
                            };
                            match deleted {
                                Ok(()) => on_saved.call(()),
                                Err(reason) => error.set(Some(note_error_key(reason))),
                            }
                        }, {i18n.t("note-delete")} }
                    }
                }
    }
}

pub(super) fn note_error_key(reason: NoteError) -> &'static str {
    match reason {
        NoteError::TooLong => "note-length-error",
        NoteError::Invalid(Error::EmptyDayNote) => "note-empty-error",
        NoteError::Invalid(Error::InvalidDate) => "note-date-error",
        NoteError::Invalid(Error::NoteCoversNoDeeds) | NoteError::NotEligible => {
            "note-pick-yellow-error"
        }
        _ => "note-save-error",
    }
}

pub(super) fn note_deed_choices(
    records: &OwnerData,
    i18n: &I18n,
    candidates: &mut Vec<DeedId>,
    covered: &[DeedId],
) -> Vec<(DeedId, String)> {
    candidates.extend(covered);
    candidates.sort_unstable();
    candidates.dedup();
    candidates
        .iter()
        .map(|id| (*id, deed_name(records, *id, i18n)))
        .collect()
}

#[component]
pub(super) fn DeedPicker(
    choices: Vec<(DeedId, String)>,
    mut selected: Signal<Vec<DeedId>>,
    disabled: bool,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        fieldset { id: "note-picker", class: "note-credit", disabled,
            legend { class: "editor-label", {i18n.t("note-cover-deeds")} }
            if choices.is_empty() {
                p { {i18n.t("note-no-yellow")} }
            }
            for (id, name) in choices {
                label { key: "{id.0}", class: "note-choice",
                    input { r#type: "checkbox", checked: selected.read().contains(&id),
                        onchange: move |event| {
                            if event.checked() {
                                selected.write().push(id);
                            } else {
                                selected.write().retain(|selected_id| *selected_id != id);
                            }
                        }
                    }
                    span { "{name}" }
                }
            }
        }
    }
}

#[component]
pub(super) fn CreditChoice(
    choice: ExcuseCredit,
    selected: ExcuseCredit,
    on_pick: EventHandler<ExcuseCredit>,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        label { class: "note-choice",
            input { r#type: "radio", name: "note-credit", checked: selected == choice,
                onchange: move |_| on_pick.call(choice) }
            span { {i18n.t(credit_key(choice))} }
        }
    }
}

pub(super) fn credit_key(credit: ExcuseCredit) -> &'static str {
    match credit {
        ExcuseCredit::None => "note-credit-none",
        ExcuseCredit::Half => "note-credit-half",
        ExcuseCredit::Full => "note-credit-full",
    }
}

#[component]
pub(super) fn DeedNoteDetails(note: DeedNote, covered_deeds: Vec<String>) -> Element {
    let i18n = use_i18n();
    rsx! {
        if !note.text().is_empty() {
            p { dir: "auto", {note.text()} }
        }
        p { {i18n.t(credit_key(note.credit()))} }
        if note.is_late_for(note.day()) {
            small { {i18n.t("mark-added-later")} }
        }
        ul {
            for (id, name) in note.deeds().iter().zip(covered_deeds) {
                li { key: "{id.0}", dir: "auto", "{name}" }
            }
        }
    }
}

pub(super) fn covered_deed_names(note: &DeedNote, records: &OwnerData, i18n: &I18n) -> Vec<String> {
    note.deeds()
        .iter()
        .map(|id| deed_name(records, *id, i18n))
        .collect()
}

fn deed_name(records: &OwnerData, id: DeedId, i18n: &I18n) -> String {
    match records.names.get(&id) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => i18n.t("deeds-name-unavailable"),
    }
}
