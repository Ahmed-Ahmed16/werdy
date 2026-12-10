//! Non blocking bottom toast after a deed turns yellow on a day that already
//! has a note: add it to a note, start a new note for it, or keep tapping.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedNote, NoteId};

use super::context::{use_actions, use_i18n};
use super::header::hijri_day_text;
use super::icons::{CrossIcon, NoteIcon, PlusIcon};
use super::note::{DeedNoteDetails, NoteOpen, NoteStart, covered_deed_names, use_note_open};
use crate::state::{AppState, NotePrompt};
use werdy_store::DeedName;

/// How the toast offers existing notes on the day.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PromptAction {
    /// No existing note to attach to; offer a new note or dismiss.
    NewOnly,
    /// Exactly one existing note: offer a single tap to add right away.
    Single(NoteId),
    /// Two or more notes: expand an inline picker on tap so the toast stays compact.
    Choose,
}

fn prompt_action(notes: &[DeedNote]) -> PromptAction {
    match notes {
        [] => PromptAction::NewOnly,
        [only] => PromptAction::Single(only.id()),
        _ => PromptAction::Choose,
    }
}

/// Renders the yellow deed note prompt as a non blocking bottom toast.
#[component]
pub(super) fn NotePromptDialog(prompt: NotePrompt, on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let state = use_context::<Signal<AppState>>();
    let note_open = use_note_open();
    let mut error = use_signal(|| false);
    let mut choosing = use_signal(|| false);
    let app = state.read();
    let records_generation = app.records_generation;
    let name = match app.deed_name(prompt.deed) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(text)) => text.clone(),
        None => i18n.t("deeds-name-unavailable"),
    };
    let notes: Vec<_> = app.deed_notes_on(prompt.day).cloned().collect();
    let action = prompt_action(&notes);
    let single_preview = match notes.as_slice() {
        [only] if !only.text().is_empty() => Some(only.text().to_owned()),
        _ => None,
    };
    let date = hijri_day_text(
        &i18n,
        prompt.day,
        app.data.settings.calendar.offset_on(prompt.day),
    );

    rsx! {
        aside {
            id: "note-prompt-toast",
            class: "note-prompt-toast",
            role: "status",
            aria_live: "polite",
            aria_labelledby: "note-prompt-title",
            dir: i18n.language.dir(),
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    on_close.call(());
                }
            },
            div { class: "note-prompt-head",
                div { class: "note-prompt-summary",
                    p { id: "note-prompt-title", class: "note-prompt-title",
                        NoteIcon {}
                        {i18n.t_with("note-prompt-title", &[("deed", FluentValue::from(name))])}
                    }
                    p { class: "note-prompt-meta", "{date}" }
                    if let Some(preview) = single_preview {
                        p { class: "note-prompt-preview", dir: "auto", "{preview}" }
                    }
                }
                button {
                    r#type: "button",
                    class: "icon-button note-prompt-dismiss",
                    aria_label: i18n.t("note-prompt-no"),
                    title: i18n.t("note-prompt-no"),
                    onclick: move |_| on_close.call(()),
                    CrossIcon {}
                }
            }
            if error() {
                p { class: "editor-error", role: "alert", {i18n.t("note-save-error")} }
            }
            div { class: "note-prompt-actions",
                match action {
                    PromptAction::Single(id) => rsx! {
                        button {
                            r#type: "button",
                            class: "primary-button note-prompt-add-button",
                            onclick: move |_| {
                                if actions.add_prompted_deed(prompt, id).is_ok() {
                                    on_close.call(());
                                } else {
                                    error.set(true);
                                }
                            },
                            {i18n.t("note-prompt-add")}
                        }
                    },
                    PromptAction::Choose => rsx! {
                        button {
                            r#type: "button",
                            class: "primary-button note-prompt-choose-button",
                            aria_expanded: if choosing() { "true" } else { "false" },
                            aria_controls: "note-prompt-picker",
                            onclick: move |_| choosing.toggle(),
                            {i18n.t("note-prompt-choose-button")}
                        }
                    },
                    PromptAction::NewOnly => rsx! {},
                }
                if let Some(mut note_open) = note_open {
                    button {
                        r#type: "button",
                        class: "secondary-button note-prompt-new-button",
                        onclick: move |_| {
                            on_close.call(());
                            note_open.set(Some(NoteOpen {
                                records_generation,
                                day: prompt.day,
                                start: NoteStart::NewFor(prompt.deed),
                                from: Some(prompt.deed),
                            }));
                        },
                        PlusIcon {}
                        {i18n.t("note-prompt-new")}
                    }
                }
            }
            if choosing() && matches!(action, PromptAction::Choose) {
                div { id: "note-prompt-picker", class: "note-prompt-picker",
                    p { class: "note-how-to", {i18n.t("note-prompt-choose")} }
                    for (index, note) in notes.into_iter().enumerate() {
                        {
                            let id = note.id();
                            let covered_deeds = covered_deed_names(&note, &app.data, &i18n);
                            let number = i18n.t_with(
                                "note-card-title",
                                &[("number", FluentValue::from(index + 1))],
                            );
                            rsx! {
                                article { key: "{id.0}", class: "note-card note-prompt-card",
                                    DeedNoteDetails { note, covered_deeds, title: number }
                                    button {
                                        r#type: "button",
                                        class: "primary-button",
                                        onclick: move |_| {
                                            if actions.add_prompted_deed(prompt, id).is_ok() {
                                                on_close.call(());
                                            } else {
                                                error.set(true);
                                            }
                                        },
                                        {i18n.t("note-prompt-add")}
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::{
        CategoryKey, Deed, DeedId, DeedNote, DeedRule, ExcuseCredit, NoteId, Schedule, SlotKey,
        Weight, WerdyDay,
    };
    use werdy_store::{DeedName, MemoryStore, Store};

    use super::{NotePromptDialog, PromptAction, prompt_action};
    use crate::state::{AppState, NotePrompt, Tap};
    use crate::ui::context::Actions;
    use crate::ui::note::NoteOpen;

    #[allow(clippy::unwrap_used)]
    fn sample_note(id: u128, day: WerdyDay, text: &str) -> DeedNote {
        DeedNote::new(
            NoteId(id),
            day,
            text,
            ExcuseCredit::Full,
            vec![DeedId(1)],
            day,
        )
        .unwrap()
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn prompt_action_picks_new_only_single_or_choose() {
        let day = WerdyDay::new(2026, 12, 9).unwrap();
        let first = sample_note(1, day, "Travelling");
        let second = sample_note(2, day, "Fever");

        assert_eq!(prompt_action(&[]), PromptAction::NewOnly);
        assert_eq!(
            prompt_action(std::slice::from_ref(&first)),
            PromptAction::Single(NoteId(1))
        );
        assert_eq!(prompt_action(&[first, second]), PromptAction::Choose);
    }

    #[allow(clippy::unwrap_used)]
    fn render_toast(note_texts: Vec<&'static str>) -> String {
        #[component]
        fn Root(note_texts: Vec<&'static str>) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let day = WerdyDay::new(2026, 12, 9).unwrap();
            let state = use_signal(|| {
                let mut app = AppState::start(store.read().as_ref(), day, Vec::new());
                app.data.settings.language = "en".into();
                let rule = DeedRule {
                    schedule: Schedule::EveryDay,
                    target: None,
                    category: CategoryKey::new("prayer"),
                    slot: SlotKey::new("fajr"),
                    weight: Weight::DEFAULT,
                    catch_up: true,
                };
                app.data.deeds.push(Deed::new(DeedId(1), day, rule.clone()));
                app.data
                    .names
                    .insert(DeedId(1), DeedName::Text("Fajr".into()));
                app.data.deeds.push(Deed::new(DeedId(2), day, rule));
                app.data
                    .names
                    .insert(DeedId(2), DeedName::Text("Wird".into()));
                app.tap(DeedId(1), Tap::Partial);
                for text in &note_texts {
                    app.save_deed_note(day, None, text, ExcuseCredit::Full, vec![DeedId(1)])
                        .unwrap();
                }
                app.tap(DeedId(2), Tap::Partial);
                app
            });
            let note_open = use_signal(|| None::<NoteOpen>);
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            use_context_provider(|| note_open);
            rsx! {
                NotePromptDialog {
                    prompt: NotePrompt { day, deed: DeedId(2) },
                    on_close: |_| {},
                }
            }
        }
        let mut dom = VirtualDom::new_with_props(Root, RootProps { note_texts });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn single_note_renders_non_blocking_toast_with_direct_add_and_new_actions() {
        let html = render_toast(vec!["Travelling"]);
        assert!(html.contains("<aside"), "{html}");
        assert!(!html.contains("<dialog"), "{html}");
        assert!(html.contains("class=\"note-prompt-toast\""), "{html}");
        assert!(html.contains("role=\"status\""), "{html}");
        assert!(html.contains("aria-live=\"polite\""), "{html}");
        assert!(html.contains("Add Wird to a note?"), "{html}");
        assert!(html.contains("Travelling"), "{html}");
        assert!(html.contains("Add to this note"), "{html}");
        assert!(html.contains("New note for this deed"), "{html}");
        assert!(html.contains("No, keep the mark"), "{html}");
    }

    #[test]
    fn multiple_notes_render_compact_toast_with_choose_toggle() {
        let html = render_toast(vec!["Travelling", "Hospital visit"]);
        assert!(html.contains("<aside"), "{html}");
        assert!(!html.contains("<dialog"), "{html}");
        assert!(html.contains("note-prompt-choose-button"), "{html}");
        assert!(html.contains("aria-expanded=\"false\""), "{html}");
        assert!(html.contains("Choose note"), "{html}");
        assert!(html.contains("New note for this deed"), "{html}");
        assert!(!html.contains("id=\"note-prompt-picker\""), "{html}");
    }
}
