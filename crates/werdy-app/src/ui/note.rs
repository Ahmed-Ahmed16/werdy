//! The day notes sheet: the list of the day's notes and the note editor.
//!
//! It opens from the note button in the day header (the list) or from the
//! note button on a yellow deed row (the editor for that deed).

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedId, DeedNote, Error, ExcuseCredit, NoteId, WerdyDay};

use super::context::{I18n, use_actions, use_i18n};
use super::header::hijri_day_text;
use super::icons::{CrossIcon, HalfIcon, InfoIcon, NoteIcon, PencilIcon, PlusIcon};
use crate::{
    platform,
    state::{AppState, NoteError},
};
use werdy_store::{DeedName, OwnerData};

/// What the notes sheet shows first.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum NoteStart {
    /// The list of the day's notes.
    List,
    /// A new note with this deed already chosen.
    NewFor(DeedId),
    /// The editor for this note.
    Edit(NoteId),
}

/// A request to open the notes sheet. `from` is the deed row that asked, so
/// focus can go back to its button when the sheet closes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NoteOpen {
    pub day: WerdyDay,
    pub start: NoteStart,
    pub from: Option<DeedId>,
}

impl NoteOpen {
    /// The note sheet for a deed row: its note if one covers it, else a new
    /// note with the deed chosen.
    pub fn for_deed(app: &AppState, day: WerdyDay, deed: DeedId) -> Self {
        let start = app
            .note_covering(day, deed)
            .map_or(NoteStart::NewFor(deed), NoteStart::Edit);
        Self {
            day,
            start,
            from: Some(deed),
        }
    }

    /// The element that gets focus back when the sheet closes.
    pub fn return_focus(&self) -> String {
        self.from
            .map_or_else(|| "note-open".to_owned(), deed_note_button_id)
    }
}

pub(super) fn deed_note_button_id(deed: DeedId) -> String {
    format!("deed-note-{}", deed.0)
}

/// The shell's open request, shared with the header and the deed rows.
pub(super) fn use_note_open() -> Option<Signal<Option<NoteOpen>>> {
    try_consume_context::<Signal<Option<NoteOpen>>>()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NoteEditorKind {
    New(Option<DeedId>),
    Legacy,
    Deed(NoteId),
}

impl NoteEditorKind {
    fn first(start: NoteStart) -> Option<Self> {
        match start {
            NoteStart::List => None,
            NoteStart::NewFor(deed) => Some(Self::New(Some(deed))),
            NoteStart::Edit(id) => Some(Self::Deed(id)),
        }
    }

    fn title_key(self) -> &'static str {
        match self {
            Self::New(_) => "note-new-title",
            Self::Legacy => "note-title",
            Self::Deed(_) => "note-edit-title",
        }
    }
}

/// What Cancel in the editor does: back to the list once it has been shown
/// and has notes to show, else close the sheet.
fn cancel_to_list(list_seen: bool, has_notes: bool) -> bool {
    list_seen && has_notes
}

/// The deeds ticked when the editor opens: the note's own deeds, the deed
/// whose row opened it, or for a plain new note the yellow deeds that no
/// note covers yet.
fn first_selection(
    kind: NoteEditorKind,
    existing: Option<&[DeedId]>,
    uncovered: &[DeedId],
) -> Vec<DeedId> {
    match (kind, existing) {
        (_, Some(deeds)) => deeds.to_vec(),
        (NoteEditorKind::New(Some(deed)), None) => vec![deed],
        (NoteEditorKind::New(None), None) => uncovered.to_vec(),
        _ => Vec::new(),
    }
}

/// Deeds that another note on the day covers, with that note's number as
/// shown on its card (its place in the day's list, from one). The note being
/// edited is left out.
fn other_note_numbers(notes: &[DeedNote], editing: Option<NoteId>) -> Vec<(DeedId, usize)> {
    notes
        .iter()
        .enumerate()
        .filter(|(_, note)| Some(note.id()) != editing)
        .flat_map(|(index, note)| note.deeds().iter().map(move |deed| (*deed, index + 1)))
        .collect()
}

#[component]
pub fn NoteDialog(open: NoteOpen, on_close: EventHandler<()>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let app = state.read();
    let day = open.day;
    let legacy = app.data.day_notes.get(&day).cloned();
    let notes: Vec<_> = app.deed_notes_on(day).cloned().collect();
    let has_notes = legacy.is_some() || !notes.is_empty();
    let can_add = !app.note_candidates(day).is_empty();
    let uncovered: Vec<_> = app
        .yellow_without_note(day)
        .into_iter()
        .map(|deed| (deed, deed_name(&app.data, deed, &i18n)))
        .collect();
    let mut editor = use_signal(|| NoteEditorKind::first(open.start));
    // A save waits for the lock shared with other tabs. Until it answers the
    // sheet stays open and takes no new input, so nothing typed meanwhile is
    // lost and one tap cannot save a new note twice.
    let busy = use_signal(|| false);
    // Cancel goes back to the list only once the list has been on screen;
    // a note opened from a deed row cancels back to the sheet.
    let mut list_seen = use_signal(|| open.start == NoteStart::List);
    let date = hijri_day_text(&i18n, day, app.data.settings.calendar.offset_on(day));
    let count = notes.len() + usize::from(legacy.is_some());
    let subtitle = i18n.t_with(
        "note-list-subtitle",
        &[
            ("date", FluentValue::from(date.clone())),
            (
                "notes",
                FluentValue::from(
                    i18n.t_with("note-count", &[("count", FluentValue::from(count))]),
                ),
            ),
        ],
    );
    let title = editor().map_or("note-list-title", NoteEditorKind::title_key);
    use_effect(platform::open_note_dialog);
    rsx! {
        dialog { id: "note-dialog", class: "note-dialog", aria_labelledby: "note-title",
            // The browser closes a modal dialog on Escape even when focus is
            // outside it; this keeps the app's open state in step.
            oncancel: move |event| {
                event.prevent_default();
                if !busy() {
                    on_close.call(());
                }
            },
                onkeydown: move |event| {
                    if event.key() == Key::Escape {
                        event.prevent_default();
                        if !busy() {
                            on_close.call(());
                        }
                    }
                },
                span { class: "sheet-grip", "aria-hidden": "true" }
                div { class: "note-dialog-head",
                    div {
                        h2 { id: "note-title", class: "note-heading", NoteIcon {} {i18n.t(title)} }
                        p { class: "note-date",
                            if editor().is_some() { "{date}" } else { "{subtitle}" }
                        }
                    }
                    button { class: "icon-button sheet-close", aria_label: i18n.t("note-close"), disabled: busy(), onclick: move |_| on_close.call(()), CrossIcon {} }
                }
                if let Some(kind) = editor() {
                    NoteEditor { key: "{kind:?}", day, kind, busy,
                        on_cancel: move |_| if cancel_to_list(list_seen(), has_notes) { editor.set(None) } else { on_close.call(()) },
                        on_saved: move |_| { list_seen.set(true); editor.set(None); },
                    }
                } else {
                    if let Some(note) = legacy {
                        article { class: "note-card",
                            div { class: "note-card-head",
                                span { class: "note-card-title", {i18n.t("note-title")} }
                                CreditPill { credit: note.credit() }
                            }
                            if !note.text().is_empty() {
                                p { class: "note-card-text", dir: "auto", {note.text()} }
                            }
                            div { class: "note-card-actions",
                                button { class: "ghost-button", onclick: move |_| editor.set(Some(NoteEditorKind::Legacy)), PencilIcon {} {i18n.t("note-edit-legacy")} }
                            }
                        }
                    }
                    for (index, note) in notes.into_iter().enumerate() {
                        {let id = note.id();
                         let covered_deeds = covered_deed_names(&note, &app.data, &i18n);
                         let number = i18n.t_with("note-card-title", &[("number", FluentValue::from(index + 1))]);
                         rsx! {
                            article { key: "{id.0}", class: "note-card",
                                DeedNoteDetails { note, covered_deeds, title: number }
                                div { class: "note-card-actions",
                                    button { class: "ghost-button", onclick: move |_| editor.set(Some(NoteEditorKind::Deed(id))), PencilIcon {} {i18n.t("note-edit")} }
                                }
                            }
                         }}
                    }
                    if !has_notes {
                        p { class: "note-empty", {i18n.t("note-empty")} }
                    }
                    for (deed, name) in uncovered {
                        div { key: "{deed.0}", class: "note-hint",
                            InfoIcon {}
                            span { dir: "auto", {i18n.t_with("note-yellow-hint", &[("deed", FluentValue::from(name))])} }
                            button { class: "ghost-button", onclick: move |_| editor.set(Some(NoteEditorKind::New(Some(deed)))), {i18n.t("note-yellow-hint-add")} }
                        }
                    }
                    if can_add {
                        button { class: "primary-button note-new-button", onclick: move |_| editor.set(Some(NoteEditorKind::New(None))), PlusIcon {} {i18n.t("note-new")} }
                    } else {
                        p { class: "note-how-to", {i18n.t("note-how-to")} }
                    }
                }
        }
    }
}

#[component]
fn NoteEditor(
    day: WerdyDay,
    kind: NoteEditorKind,
    busy: Signal<bool>,
    on_cancel: EventHandler<()>,
    on_saved: EventHandler<()>,
) -> Element {
    let mut busy = busy;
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
        NoteEditorKind::New(_) => None,
    };
    let mut text = use_signal(|| {
        existing
            .as_ref()
            .map_or_else(String::new, |note| note.0.to_owned())
    });
    let mut credit = use_signal(|| existing.as_ref().map_or(ExcuseCredit::None, |note| note.1));
    let uncovered = app.yellow_without_note(day);
    let selected = use_signal(|| {
        first_selection(
            kind,
            existing.as_ref().map(|note| note.2.as_slice()),
            &uncovered,
        )
    });
    let mut error = use_signal(|| None::<&'static str>);
    let mut candidates = app.note_candidates(day);
    let covered = existing
        .as_ref()
        .map_or(&[][..], |(_, _, covered)| covered.as_slice());
    let choices = note_deed_choices(&app.data, &i18n, &mut candidates, covered);
    let day_notes: Vec<_> = app.deed_notes_on(day).cloned().collect();
    let editing = match kind {
        NoteEditorKind::Deed(id) => Some(id),
        _ => None,
    };
    let in_other_notes = other_note_numbers(&day_notes, editing);
    let explanation = match (legacy, credit()) {
        (_, ExcuseCredit::None) => "note-credit-none-explain",
        (true, ExcuseCredit::Half) => "note-credit-half-explain",
        (true, ExcuseCredit::Full) => "note-credit-full-explain",
        (false, ExcuseCredit::Half) => "note-deed-credit-half",
        (false, ExcuseCredit::Full) => "note-deed-credit-full",
    };
    let save_label = if legacy {
        i18n.t("note-save")
    } else {
        i18n.t_with(
            "note-save-deeds",
            &[("count", FluentValue::from(selected.read().len()))],
        )
    };
    rsx! {
        if !legacy {
            DeedPicker { choices, selected, disabled: busy(), in_other_notes }
        }
                label { class: "editor-label", r#for: "note-text", {i18n.t(if legacy { "note-text-label" } else { "note-reason-label" })} }
                textarea { id: "note-text", class: "note-text", rows: "3", disabled: busy(), value: "{text}", oninput: move |event| text.set(event.value()) }
                fieldset { class: "note-credit", disabled: busy(),
                    legend { class: "editor-label", {i18n.t(if legacy { "note-credit-label" } else { "note-deed-credit-legend" })} }
                    div { class: "note-choices",
                        CreditChoice { choice: ExcuseCredit::None, selected: credit(), on_pick: move |choice| credit.set(choice) }
                        CreditChoice { choice: ExcuseCredit::Half, selected: credit(), on_pick: move |choice| credit.set(choice) }
                        CreditChoice { choice: ExcuseCredit::Full, selected: credit(), on_pick: move |choice| credit.set(choice) }
                    }
                    p { class: "note-explanation", {i18n.t(explanation)} }
                }
                if let Some(message) = error() { p { class: "editor-error", role: "alert", {i18n.t(message)} } }
                div { class: "note-actions",
                    button { class: "primary-button", disabled: busy() || (!legacy && selected.read().is_empty()), onclick: move |_| async move {
                        busy.set(true);
                        let saved = match kind {
                            NoteEditorKind::Legacy => actions.save_note(day, text(), credit()).await,
                            NoteEditorKind::New(_) => actions.save_deed_note(day, None, text(), credit(), selected()).await,
                            NoteEditorKind::Deed(id) => actions.save_deed_note(day, Some(id), text(), credit(), selected()).await,
                        };
                        busy.set(false);
                        match saved {
                            Ok(()) => on_saved.call(()),
                            Err(reason) => error.set(Some(note_error_key(reason))),
                        }
                    }, "{save_label}" }
                    button { class: "secondary-button", disabled: busy(), onclick: move |_| on_cancel.call(()), {i18n.t("note-cancel")} }
                    if !matches!(kind, NoteEditorKind::New(_)) {
                        button { class: "danger-button", disabled: busy(), onclick: move |_| async move {
                            busy.set(true);
                            let deleted = match kind {
                                NoteEditorKind::Legacy => actions.delete_note(day).await,
                                NoteEditorKind::Deed(id) => actions.delete_deed_note(day, id).await,
                                NoteEditorKind::New(_) => Ok(()),
                            };
                            busy.set(false);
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

/// The yellow deeds a note can cover, as a list of rows with a check box.
/// `in_other_notes` marks a deed that another note on the day already covers.
#[component]
pub(super) fn DeedPicker(
    choices: Vec<(DeedId, String)>,
    mut selected: Signal<Vec<DeedId>>,
    disabled: bool,
    #[props(default)] in_other_notes: Vec<(DeedId, usize)>,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        fieldset { id: "note-picker", class: "note-credit note-picker", disabled,
            legend { class: "editor-label", {i18n.t("note-pick-legend")} }
            if choices.is_empty() {
                p { class: "note-how-to", {i18n.t("note-no-yellow")} }
            } else {
                div { class: "note-pick-list",
                    for (id, name) in choices {
                        {let other = in_other_notes.iter().find(|(deed, _)| *deed == id).map(|(_, number)| *number);
                         rsx! {
                            label { key: "{id.0}", class: "note-pick-row",
                                span { class: "note-pick-mark", HalfIcon {} }
                                span { class: "note-pick-name",
                                    span { dir: "auto", "{name}" }
                                    if let Some(number) = other {
                                        small { class: "note-pick-other", NoteIcon {}
                                            {i18n.t_with("note-in-note", &[("number", FluentValue::from(number))])}
                                        }
                                    }
                                }
                                input { r#type: "checkbox", checked: selected.read().contains(&id),
                                    onchange: move |event| {
                                        if event.checked() {
                                            selected.write().push(id);
                                        } else {
                                            selected.write().retain(|selected_id| *selected_id != id);
                                        }
                                    }
                                }
                            }
                         }}
                    }
                }
                p { class: "note-pick-help", {i18n.t("note-pick-help")} }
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

/// The excuse credit as a small pill.
#[component]
fn CreditPill(credit: ExcuseCredit) -> Element {
    let i18n = use_i18n();
    let value = i18n.t(credit_key(credit));
    rsx! {
        span { class: "credit-pill", "data-credit": credit_key(credit),
            {i18n.t_with("note-credit-pill", &[("credit", FluentValue::from(value))])}
        }
    }
}

/// A deed note's credit, text, late sign and covered deeds. `title` heads the
/// card when given.
#[component]
pub(super) fn DeedNoteDetails(
    note: DeedNote,
    covered_deeds: Vec<String>,
    #[props(default)] title: Option<String>,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        div { class: "note-card-head",
            if let Some(title) = title {
                span { class: "note-card-title", "{title}" }
            }
            CreditPill { credit: note.credit() }
        }
        if !note.text().is_empty() {
            p { class: "note-card-text", dir: "auto", {note.text()} }
        }
        if note.is_late_for(note.day()) {
            small { class: "late-sign", {i18n.t("mark-added-later")} }
        }
        ul { class: "note-deeds",
            for (id, name) in note.deeds().iter().zip(covered_deeds) {
                li { key: "{id.0}", class: "note-deed-chip", dir: "auto", HalfIcon {} "{name}" }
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

#[cfg(test)]
mod tests {
    use werdy_core::{DeedId, DeedNote, ExcuseCredit, NoteId, WerdyDay};

    use super::{NoteEditorKind, cancel_to_list, first_selection, other_note_numbers};

    #[test]
    fn a_plain_new_note_ticks_the_yellow_deeds_without_a_note() {
        let uncovered = [DeedId(4), DeedId(6)];
        assert_eq!(
            first_selection(NoteEditorKind::New(None), None, &uncovered),
            uncovered.to_vec()
        );
        assert_eq!(
            first_selection(NoteEditorKind::New(Some(DeedId(6))), None, &uncovered),
            vec![DeedId(6)]
        );
        assert_eq!(
            first_selection(
                NoteEditorKind::Deed(NoteId(1)),
                Some(&[DeedId(2)]),
                &uncovered
            ),
            vec![DeedId(2)]
        );
    }

    /// The editor for a legacy day note, rendered while a save waits or not.
    #[allow(clippy::unwrap_used)]
    fn rendered_editor(waiting: bool) -> String {
        use dioxus::prelude::*;
        use std::rc::Rc;
        use werdy_core::DayNote;
        use werdy_store::{MemoryStore, Store};

        #[component]
        fn Harness(waiting: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let day = WerdyDay::new(2026, 11, 30).unwrap();
            let state = use_signal(|| {
                let mut app = crate::state::AppState::start(&MemoryStore::default(), day, vec![]);
                app.data.set_day_note(
                    day,
                    Some(DayNote::new("Ill", ExcuseCredit::Full, day).unwrap()),
                    1,
                );
                app
            });
            use_context_provider(|| state);
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            use_context_provider(|| {
                super::super::context::Actions::new(state, store, crate::platform::tab_lock::open())
            });
            let busy = use_signal(|| waiting);
            rsx! {
                super::NoteEditor { day, kind: NoteEditorKind::Legacy, busy,
                    on_cancel: move |_| {}, on_saved: move |_| {} }
            }
        }

        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { waiting });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    /// Opening tags of `tag` in `html` that carry the `disabled` attribute.
    fn tags(html: &str, tag: &str) -> Vec<bool> {
        html.split(&format!("<{tag}"))
            .skip(1)
            .map(|rest| rest.split('>').next().unwrap_or("").contains("disabled"))
            .collect()
    }

    #[test]
    fn while_a_save_waits_the_editor_takes_no_new_input() {
        let waiting = rendered_editor(true);
        assert_eq!(tags(&waiting, "textarea"), [true]);
        assert!(tags(&waiting, "fieldset").iter().all(|disabled| *disabled));
        // Save, Cancel and Delete.
        assert_eq!(tags(&waiting, "button"), [true, true, true]);

        let idle = rendered_editor(false);
        assert_eq!(tags(&idle, "textarea"), [false]);
        assert_eq!(tags(&idle, "button"), [false, false, false]);
    }

    #[test]
    fn cancel_from_a_row_note_goes_back_to_the_sheet() {
        assert!(!cancel_to_list(false, true), "row note went to the list");
        assert!(cancel_to_list(true, true));
        assert!(!cancel_to_list(true, false));
    }

    fn note(id: u128, deeds: &[u64]) -> Result<DeedNote, werdy_core::Error> {
        let day = WerdyDay::new(2026, 11, 30)?;
        DeedNote::new(
            NoteId(id),
            day,
            "",
            ExcuseCredit::Half,
            deeds.iter().copied().map(DeedId).collect(),
            day,
        )
    }

    #[test]
    fn other_note_numbers_follow_the_card_order_and_skip_the_note_being_edited()
    -> Result<(), werdy_core::Error> {
        let notes = [note(7, &[1, 2])?, note(9, &[3])?];
        assert_eq!(
            other_note_numbers(&notes, None),
            vec![(DeedId(1), 1), (DeedId(2), 1), (DeedId(3), 2)]
        );
        assert_eq!(
            other_note_numbers(&notes, Some(NoteId(7))),
            vec![(DeedId(3), 2)]
        );
        Ok(())
    }
}
