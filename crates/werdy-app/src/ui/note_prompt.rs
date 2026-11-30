//! The question after a deed turns yellow on a day that already has a note:
//! add it to a note, start a new note for it, or keep the mark as it is.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use super::context::{use_actions, use_i18n};
use super::header::hijri_day_text;
use super::icons::{CrossIcon, NoteIcon, PlusIcon};
use super::note::{DeedNoteDetails, NoteOpen, NoteStart, covered_deed_names, use_note_open};
use crate::{
    platform,
    state::{AppState, NotePrompt},
};
use werdy_store::DeedName;

#[component]
pub(super) fn NotePromptDialog(prompt: NotePrompt, on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let note_open = use_note_open();
    let mut error = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let app = state.read();
    let name = match app.deed_name(prompt.deed) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => i18n.t("deeds-name-unavailable"),
    };
    let notes: Vec<_> = app.deed_notes_on(prompt.day).cloned().collect();
    let date = hijri_day_text(
        &i18n,
        prompt.day,
        app.data.settings.calendar.offset_on(prompt.day),
    );
    use_effect(platform::open_note_dialog);

    rsx! {
        dialog { id: "note-dialog", class: "note-dialog", aria_labelledby: "note-prompt-title",
            // The browser closes a modal dialog on Escape even when focus is
            // outside it; this keeps the app's open state in step.
            oncancel: move |event| {
                event.prevent_default();
                on_close.call(());
            },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    on_close.call(());
                }
            },
            span { class: "sheet-grip", "aria-hidden": "true" }
            div { class: "note-dialog-head",
                div {
                    h2 { id: "note-prompt-title", class: "note-heading", NoteIcon {}
                        {i18n.t_with("note-prompt-title", &[("deed", FluentValue::from(name))])}
                    }
                    p { class: "note-date", "{date}" }
                }
                button { class: "icon-button sheet-close", aria_label: i18n.t("note-close"), onclick: move |_| on_close.call(()), CrossIcon {} }
            }
            if notes.len() > 1 {
                p { class: "note-how-to", {i18n.t("note-prompt-choose")} }
            }
            for (index, note) in notes.into_iter().enumerate() {
                {let id = note.id();
                 let covered_deeds = covered_deed_names(&note, &app.data, &i18n);
                 let number = i18n.t_with("note-card-title", &[("number", FluentValue::from(index + 1))]);
                 rsx! {
                    article { key: "{id.0}", class: "note-card",
                        DeedNoteDetails { note, covered_deeds, title: number }
                        button { class: "primary-button", disabled: busy(), onclick: move |_| async move {
                            busy.set(true);
                            let added = actions.add_prompted_deed(prompt, id).await;
                            busy.set(false);
                            if added.is_ok() {
                                on_close.call(());
                            } else {
                                error.set(true);
                            }
                        }, {i18n.t("note-prompt-add")} }
                    }
                 }}
            }
            if error() {
                p { class: "editor-error", role: "alert", {i18n.t("note-save-error")} }
            }
            div { class: "note-stack",
                if let Some(mut note_open) = note_open {
                    button { class: "secondary-button note-new-button", onclick: move |_| {
                        on_close.call(());
                        note_open.set(Some(NoteOpen { day: prompt.day, start: NoteStart::NewFor(prompt.deed), from: Some(prompt.deed) }));
                    }, PlusIcon {} {i18n.t("note-prompt-new")} }
                }
                button { class: "ghost-button note-keep-button", onclick: move |_| on_close.call(()), {i18n.t("note-prompt-no")} }
            }
        }
    }
}
