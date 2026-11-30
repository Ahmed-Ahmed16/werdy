use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use super::context::{use_actions, use_i18n};
use super::note::{DeedNoteDetails, covered_deed_names};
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
    let mut error = use_signal(|| false);
    let app = state.read();
    let name = match app.deed_name(prompt.deed) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => i18n.t("deeds-name-unavailable"),
    };
    let notes: Vec<_> = app.deed_notes_on(prompt.day).cloned().collect();
    use_effect(platform::open_note_dialog);

    rsx! {
        dialog { id: "note-dialog", class: "note-dialog", aria_labelledby: "note-prompt-title",
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    on_close.call(());
                }
            },
            h2 { id: "note-prompt-title", {i18n.t_with("note-prompt-title", &[("deed", FluentValue::from(name))])} }
            if notes.len() > 1 {
                p { {i18n.t("note-prompt-choose")} }
            }
            ul {
                for note in notes {
                    {let id = note.id();
                     let covered_deeds = covered_deed_names(&note, &app.data, &i18n);
                     rsx! {
                        li { key: "{id.0}",
                            DeedNoteDetails { note, covered_deeds }
                            button { class: "primary-button", onclick: move |_| {
                                if actions.add_prompted_deed(prompt, id).is_ok() {
                                    on_close.call(());
                                } else {
                                    error.set(true);
                                }
                            }, {i18n.t("note-prompt-add")} }
                        }
                     }}
                }
            }
            if error() {
                p { class: "editor-error", role: "alert", {i18n.t("note-save-error")} }
            }
            button { class: "secondary-button", onclick: move |_| on_close.call(()), {i18n.t("note-prompt-no")} }
        }
    }
}
