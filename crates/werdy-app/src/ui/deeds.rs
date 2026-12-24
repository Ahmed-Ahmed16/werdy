//! My deeds and the deed editor.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{
    DEFAULT_CONSISTENCY_WINDOW, Deed, DeedId, Schedule, active_deed_count, archived_deed_count,
    consistency,
};
use werdy_store::DeedName;

use super::context::{use_actions, use_i18n};
use super::icons::{ChevronForward, LineIcon, PlusIcon, line};
use crate::editor_data;
use crate::i18n::amount_value;
use crate::starter::place_name_key;
use crate::state::{AppState, EditorError, Screen};

fn deed_name(state: &AppState, id: DeedId, i18n: &super::context::I18n) -> String {
    match state.deed_name(id) {
        Some(DeedName::Key(key)) => i18n.t(key),
        Some(DeedName::Text(name)) => name.clone(),
        None => i18n.t("deeds-name-unavailable"),
    }
}

#[component]
pub fn MyDeeds() -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let mut archived_open = use_signal(|| false);
    let mut query = use_signal(String::new);
    let filter = query.read().trim().to_lowercase();
    let app = state.read();
    let active_count = active_deed_count(&app.data.deeds, app.today);
    let archived: Vec<_> = app
        .data
        .deeds
        .iter()
        .filter(|deed| deed.is_archived_on(app.today))
        .cloned()
        .collect();
    let archived_count = archived_deed_count(&app.data.deeds, app.today);
    let mut slots = app.slot_order.clone();
    for deed in &app.data.deeds {
        if let Some(rule) = deed.rule_on(app.today)
            && !slots.contains(&rule.slot)
        {
            slots.push(rule.slot.clone());
        }
    }
    let groups: Vec<_> = slots
        .iter()
        .filter_map(|slot| {
            let group_matches = filter.is_empty()
                || i18n
                    .t(&place_name_key(&slot.0))
                    .to_lowercase()
                    .contains(&filter);
            let members: Vec<_> = app
                .data
                .deeds
                .iter()
                .filter(|deed| {
                    deed.created_on() <= app.today
                        && !deed.is_archived_on(app.today)
                        && deed
                            .rule_on(app.today)
                            .is_some_and(|rule| rule.slot == *slot)
                        && (group_matches
                            || deed_name(&app, deed.id, &i18n)
                                .to_lowercase()
                                .contains(&filter))
                })
                .cloned()
                .collect();
            (!members.is_empty()).then(|| (slot.clone(), members))
        })
        .collect();
    let count_text = i18n.t_with(
        "deeds-active-count",
        &[("count", FluentValue::from(active_count as i64))],
    );
    let archived_text = i18n.t_with(
        "deeds-archived",
        &[("count", FluentValue::from(archived_count as i64))],
    );

    rsx! {
        section { class: "deeds-screen",
            header { class: "deeds-header",
                div { h1 { class: "day-title", {i18n.t("deeds-title")} } p { class: "deeds-subtitle", "{count_text}" } }
                button { class: "primary-button", onclick: move |_| actions.view(|state| state.show_screen(Screen::Editor(None))), PlusIcon {} {i18n.t("deeds-add")} }
            }
            button { class: "ready-set-entry", onclick: move |_| actions.view(|state| state.show_screen(Screen::SetPicker)),
                span { class: "place-symbol", LineIcon { path: line::CHECKLIST } }
                span { class: "set-entry-copy",
                    strong { {i18n.t("sets-open-from-deeds")} }
                    span { class: "deeds-meta", {i18n.t("sets-open-detail")} }
                }
                ChevronForward {}
            }
            if active_count == 0 { p { class: "sheet-empty", {i18n.t("deeds-empty")} } }
            if active_count > 0 {
                label { class: "deed-search",
                    LineIcon { path: "M16 16l5 5M18 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0" }
                    span { class: "sr-only", {i18n.t("deeds-search")} }
                    input { r#type: "search", placeholder: i18n.t("deeds-search"), value: "{query}",
                        oninput: move |event| query.set(event.value())
                    }
                }
                if groups.is_empty() { p { class: "sheet-empty", role: "status", {i18n.t("deeds-no-matches")} } }
            }
            for (slot, members) in groups {
                section { class: "deeds-group", key: "{slot.0}",
                    h2 { class: "slot-title deed-group-heading",
                        span { class: "place-symbol", LineIcon { path: super::prayer_icon::place_icon(&slot.0) } }
                        {i18n.t(&place_name_key(&slot.0))}
                    }
                    div { class: "deeds-list",
                        for deed in members { DeedListRow { key: "{deed.id.0}", deed } }
                    }
                }
            }
            if archived_count > 0 {
                button { class: "archived-toggle", aria_expanded: "{archived_open()}", onclick: move |_| archived_open.toggle(), "{archived_text}" }
                if archived_open() {
                    div { class: "deeds-list",
                        for deed in archived { DeedListRow { key: "archived-{deed.id.0}", deed } }
                    }
                }
            }
        }
    }
}

#[component]
fn DeedListRow(deed: Deed) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let mut error = use_signal(|| None::<EditorError>);
    let app = state.read();
    let Some(rule) = deed.rule_on(app.today) else {
        return rsx! {};
    };
    let name = deed_name(&app, deed.id, &i18n);
    let category = i18n.t(&format!("category-{}", rule.category.0));
    let schedule = i18n.schedule_sentence(&rule.schedule);
    let recent = consistency(
        &app.data.records(),
        deed.id,
        app.today,
        DEFAULT_CONSISTENCY_WINDOW,
    );
    let recent_line = i18n.consistency_line(recent);
    let target = rule.target.as_ref().map(|target| {
        let unit = i18n.t_with(
            &format!("unit-{}", target.unit()),
            &[("count", amount_value(target.amount()))],
        );
        i18n.t_with(
            "deeds-target",
            &[
                ("amount", amount_value(target.amount())),
                ("unit", FluentValue::from(unit)),
            ],
        )
    });
    let archived = deed.is_archived_on(app.today);
    let not_due = !archived
        && !deed
            .status_on(app.today, &app.data.settings.calendar, &app.data.marks)
            .is_on_sheet();
    let id = deed.id;
    let locked = super::cohort::is_locked(id);
    rsx! {
        div { class: "deeds-list-row",
            button { class: "deeds-row-main", disabled: locked, onclick: move |_| actions.view(|state| state.show_screen(Screen::Editor(Some(id)))),
                span { class: "deed-name", "{name}" }
                span { class: "deeds-meta", "{category} · {schedule}" }
                span { class: "deeds-meta", "{recent_line}" }
                if let Some(target) = target { span { class: "deeds-meta", "{target}" } }
            }
            if locked { super::cohort::LockedTag {} }
            if not_due { span { class: "not-due-tag", {i18n.t("deeds-not-due")} } }
            if archived && !locked {
                button { class: "secondary-button", onclick: move |_| {
                    error.set(actions.change_deed(|state| state.restore_deed(id)).err());
                }, {i18n.t("deeds-restore")} }
            }
            if let Some(problem) = error() { p { class: "editor-error", role: "alert", {i18n.t(error_key(problem))} } }
        }
    }
}

pub(super) fn error_key(error: EditorError) -> &'static str {
    match error {
        EditorError::EmptyName => "editor-error-empty-name",
        EditorError::NameTooLong => "editor-error-name-too-long",
        EditorError::NoWeekday => "editor-error-no-weekday",
        EditorError::InvalidTarget => "editor-error-invalid-target",
        EditorError::TargetNotAmount => "editor-error-target-not-amount",
        EditorError::FractionTarget => "editor-error-whole-target",
        EditorError::MissingDeed => "editor-error-missing-deed",
        EditorError::LockedDeed => "editor-error-locked-deed",
        EditorError::StarterAlreadyTracked => "editor-error-starter-already-tracked",
        EditorError::RuleChange | EditorError::DeleteNotConfirmed => "editor-error-rule-change",
    }
}

#[component]
pub fn DeedEditor(id: Option<DeedId>) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let mut draft = use_signal(|| {
        let app = state.read();
        let mut draft = id.and_then(|id| app.draft_for(id)).unwrap_or_default();
        if let Some(id) = id
            && let Some(DeedName::Key(key)) = app.deed_name(id)
        {
            draft.name = i18n.t(key);
        }
        if id.is_some() {
            draft.original_name = Some(draft.name.clone());
        }
        draft
    });
    #[cfg(target_os = "android")]
    let reminder = rsx! { super::reminders::DeedReminder { draft } };
    #[cfg(not(target_os = "android"))]
    let reminder = rsx! {};
    let mut error = use_signal(|| None::<EditorError>);
    let mut confirm_delete = use_signal(|| false);
    if id.is_some_and(super::cohort::is_locked) {
        return rsx! {
            section { class: "editor-screen",
                button {
                    class: "secondary-button",
                    onclick: move |_| actions.view(|state| state.show_screen(Screen::Deeds)),
                    {i18n.t("editor-cancel")}
                }
                p { role: "status", {i18n.t(error_key(EditorError::LockedDeed))} }
            }
        };
    }
    let (Ok(catalog), Ok(ranges)) = (editor_data::catalog(), editor_data::ranges()) else {
        return rsx! { p { class: "editor-error", role: "alert", {i18n.t("editor-data-failed")} } };
    };
    let categories = catalog.categories.clone();
    let slots = catalog.slots.clone();
    let groups = catalog.groups.clone();
    let units = catalog.units.clone();
    let first_range = ranges.first().and_then(|choice| choice.range().ok());
    let selected = draft();
    let types_target = state.read().types_target(
        selected.target_typed.as_deref(),
        selected.target_amount,
        &selected.target_unit,
    );
    let archived = {
        let app = state.read();
        id.and_then(|id| app.data.deeds.iter().find(|deed| deed.id == id))
            .is_some_and(|deed| deed.is_archived_on(app.today))
    };

    rsx! {
        section { class: "editor-screen",
            header { class: "editor-header",
                button { class: "secondary-button", onclick: move |_| actions.view(|state| state.show_screen(Screen::Deeds)), {i18n.t("editor-cancel")} }
                h1 { class: "day-title", {i18n.t(if id.is_some() { "editor-edit-title" } else { "editor-add-title" })} }
                button { class: "primary-button", onclick: move |_| {
                    match actions.change_deed(|state| state.save_deed(id, &draft())) {
                        Ok(_) => actions.view(|state| state.show_screen(Screen::Deeds)),
                        Err(problem) => error.set(Some(problem)),
                    }
                }, {i18n.t("editor-save")} }
            }
            if let Some(problem) = error() { p { class: "editor-error", role: "alert", {i18n.t(error_key(problem))} } }
            label { class: "editor-label", r#for: "deed-name", {i18n.t("editor-name")} }
            input { id: "deed-name", class: "editor-input", value: "{selected.name}", oninput: move |event| draft.write().name = event.value() }
            fieldset { class: "editor-field",
                legend { {i18n.t("editor-category")} }
                div { class: "chip-list",
                    for key in categories {
                        button { class: "choice-chip", key: "{key}", aria_pressed: "{selected.category.0 == key}", onclick: move |_| draft.write().category = werdy_core::CategoryKey::new(&key), {i18n.t(&format!("category-{key}"))} }
                    }
                }
            }
            fieldset { class: "editor-field",
                legend { {i18n.t("editor-slot")} }
                div { class: "chip-list",
                    for key in slots {
                        button { class: "choice-chip", key: "{key}", aria_pressed: "{selected.slot.0 == key}", onclick: move |_| draft.write().slot = werdy_core::SlotKey::new(&key), {i18n.t(&format!("slot-{key}"))} }
                    }
                }
            }
            fieldset { class: "editor-field",
                legend { {i18n.t("editor-group")} }
                div { class: "chip-list",
                    for key in groups {
                        button { class: "choice-chip", key: "{key}", aria_pressed: "{selected.slot.0 == key}", onclick: move |_| draft.write().slot = werdy_core::SlotKey::new(&key), {i18n.t(&format!("group-{key}"))} }
                    }
                }
                p { class: "deeds-meta", {i18n.t("editor-place-help")} }
            }
            fieldset { class: "editor-field editor-card",
                legend { {i18n.t("editor-schedule")} }
                div { class: "chip-list",
                    button { class: "choice-chip", aria_pressed: "{matches!(selected.schedule, Schedule::EveryDay)}", onclick: move |_| draft.write().schedule = Schedule::EveryDay, {i18n.t("editor-every-day")} }
                    button { class: "choice-chip", aria_pressed: "{matches!(selected.schedule, Schedule::Weekdays(_))}", onclick: move |_| draft.write().weekdays(), {i18n.t("editor-weekdays")} }
                    button { class: "choice-chip", aria_pressed: "{matches!(selected.schedule, Schedule::Hijri(_))}", onclick: move |_| {
                        if let Some(range) = first_range { draft.write().schedule = Schedule::Hijri(range); }
                    }, {i18n.t("editor-hijri")} }
                    button { class: "choice-chip", aria_pressed: "{matches!(selected.schedule, Schedule::OnceAWeek)}", onclick: move |_| draft.write().schedule = Schedule::OnceAWeek, {i18n.t("editor-once-a-week")} }
                    button { class: "choice-chip", aria_pressed: "{matches!(selected.schedule, Schedule::WhenItComesUp)}", onclick: move |_| draft.write().schedule = Schedule::WhenItComesUp, {i18n.t("editor-when-it-comes-up")} }
                }
                if let Schedule::Weekdays(days) = &selected.schedule {
                    div { class: "weekday-list",
                        for day in crate::i18n::WEEKDAY_ORDER {
                            button { class: "weekday-chip", aria_pressed: "{days.contains(&day)}", onclick: move |_| draft.write().toggle_weekday(day), {i18n.t(crate::i18n::weekday_key(day))} }
                        }
                    }
                }
                if let Schedule::Hijri(chosen) = &selected.schedule {
                    div { class: "range-list",
                        for choice in ranges {
                            button { class: "choice-chip", key: "{choice.key}", aria_pressed: "{choice.range().ok().as_ref() == Some(chosen)}", onclick: move |_| {
                                if let Ok(range) = choice.range() { draft.write().schedule = Schedule::Hijri(range); }
                            }, {i18n.t(&format!("range-{}", choice.key.replace('_', "-")))} }
                        }
                    }
                }
                p { class: "schedule-sentence", {i18n.schedule_sentence(&selected.schedule)} }
            }
            div { class: "editor-card target-card",
                label { class: "target-toggle",
                    input { r#type: "checkbox", checked: selected.target_enabled, onchange: move |event| draft.write().target_enabled = event.checked() }
                    span { {i18n.t("editor-target")} }
                }
                p { class: "deeds-meta", {i18n.t("editor-target-help")} }
                if selected.target_enabled {
                    div { class: "target-controls",
                        button { class: "step-button", aria_label: i18n.t("editor-target-minus"), onclick: move |_| draft.write().step_target(false), "−" }
                        if types_target {
                            TargetInput { value: selected.target_typed.clone().unwrap_or_else(|| i18n.amount(selected.target_amount)), oninput: move |text| draft.write().target_typed = Some(text) }
                        } else {
                            output { {i18n.amount(selected.target_amount)} }
                        }
                        button { class: "step-button", aria_label: i18n.t("editor-target-plus"), onclick: move |_| draft.write().step_target(true), "+" }
                        label { class: "editor-label", r#for: "target-unit", {i18n.t("editor-unit")} }
                        UnitSelect { units: units.iter().map(|unit| unit.key.clone()).collect::<Vec<_>>(), chosen: selected.target_unit.clone(), onchange: move |unit| draft.write().target_unit = unit }
                    }
                }
            }
            {reminder}
            p { class: "deeds-meta", {i18n.t("editor-from-today")} }
            if let Some(id) = id {
                if !archived { button { class: "secondary-button", onclick: move |_| { if actions.change_deed(|state| state.archive_deed(id)).is_ok() { actions.view(|state| state.show_screen(Screen::Deeds)); } else { error.set(Some(EditorError::RuleChange)); } }, {i18n.t("editor-archive")} } }
                button { class: "danger-button", onclick: move |_| confirm_delete.set(true), {i18n.t("editor-delete")} }
                if confirm_delete() {
                    div { class: "confirm-box", role: "alertdialog", aria_label: i18n.t("editor-confirm-delete"),
                        p { {i18n.t("editor-confirm-delete")} }
                        button { class: "danger-button", onclick: move |_| { if actions.change_deed(|state| state.delete_deed_confirmed(id, true)).is_ok() { actions.view(|state| state.show_screen(Screen::Deeds)); } else { error.set(Some(EditorError::RuleChange)); } }, {i18n.t("editor-confirm")} }
                        button { class: "secondary-button", onclick: move |_| confirm_delete.set(false), {i18n.t("editor-cancel")} }
                    }
                }
            }
        }
    }
}

/// A target typed by hand, for a unit that takes decimals (#530).
#[component]
pub(super) fn TargetInput(value: String, oninput: EventHandler<String>) -> Element {
    let i18n = use_i18n();
    rsx! {
        input {
            class: "editor-input target-input",
            inputmode: "decimal",
            aria_label: i18n.t("editor-target"),
            value: "{value}",
            oninput: move |event| oninput.call(event.value()),
        }
    }
}

/// The unit list of a deed's target. Each option carries its own selected
/// state, because a select's value set before its options exist is lost and
/// the browser then shows the first unit while the deed saves another.
#[component]
pub(crate) fn UnitSelect(
    units: Vec<String>,
    chosen: String,
    onchange: EventHandler<String>,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        select { id: "target-unit", class: "editor-input", value: "{chosen}", onchange: move |event| onchange.call(event.value()),
            for unit in units { option { key: "{unit}", value: "{unit}", selected: unit == chosen, {i18n.t(&format!("editor-unit-{unit}"))} } }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dioxus::prelude::*;

    use crate::i18n::Texts;

    fn option_tag<'a>(html: &'a str, unit: &str) -> &'a str {
        let start = html
            .find(&format!("<option value=\"{unit}\""))
            .unwrap_or_else(|| panic!("{unit} option missing"));
        let end = html[start..]
            .find('>')
            .map_or(html.len(), |end| start + end);
        &html[start..end]
    }

    /// The list showed "pages" while a new deed saved as "times".
    #[test]
    fn unit_list_shows_the_chosen_unit() {
        fn root() -> Element {
            use_context_provider(|| Rc::new(Texts::load()));
            let day = werdy_core::WerdyDay::new(2026, 12, 12).unwrap_or_else(|_| unreachable!());
            let state = use_signal(|| {
                crate::state::AppState::start(&werdy_store::MemoryStore::default(), day, Vec::new())
            });
            use_context_provider(|| state);
            let units = crate::editor_data::catalog()
                .map(|catalog| {
                    catalog
                        .units
                        .iter()
                        .map(|unit| unit.key.clone())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            rsx! { super::UnitSelect { units, chosen: "times".to_owned(), onchange: |_| {} } }
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert!(option_tag(&html, "times").contains("selected"), "{html}");
        assert!(!option_tag(&html, "pages").contains("selected"), "{html}");
    }
}
