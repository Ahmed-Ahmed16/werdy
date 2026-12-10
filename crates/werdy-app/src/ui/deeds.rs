//! My deeds and the deed editor.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{
    DEFAULT_CONSISTENCY_WINDOW, Deed, DeedId, Schedule, Weight, WerdyDay, active_deed_count,
    archived_deed_count, consistency,
};
use werdy_store::DeedName;

use super::context::{use_actions, use_i18n};
use super::icons::{ChevronForward, LineIcon, PlusIcon, line};
use crate::editor_data;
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
            if app.ignored_deed_fields.weight {
                p { class: "editor-save-notice", role: "status", {i18n.t("editor-weight-change-ignored")} }
            }
            if app.ignored_deed_fields.catch_up {
                p { class: "editor-save-notice", role: "status", {i18n.t("editor-catch-up-change-ignored")} }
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
            &[("count", FluentValue::from(target.amount() as i64))],
        );
        i18n.t_with(
            "deeds-target",
            &[
                ("amount", FluentValue::from(target.amount() as i64)),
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
            if locked { LockedDeedPins { id } }
            if let Some(problem) = error() { p { class: "editor-error", role: "alert", {i18n.t(error_key(problem))} } }
        }
    }
}

#[component]
fn LockedDeedPins(id: DeedId) -> Element {
    let i18n = use_i18n();
    let state = use_context::<Signal<AppState>>();
    let app = state.read();
    let weight = app.weight_pin(id);
    let catch_up = app.catch_up_pin(id);
    if weight.is_none() && catch_up.is_none() {
        return rsx! {};
    }
    rsx! {
        div { class: "deeds-pin-notes",
            if let Some(pin) = weight {
                p { class: "deeds-meta editor-pin-note",
                    {i18n.t_with("editor-weight-option", &[("weight", FluentValue::from(pin.value.get()))])}
                    " · "
                    {pin_attribution(&i18n, pin.from_day)}
                }
            }
            if let Some(pin) = catch_up {
                p { class: "deeds-meta editor-pin-note",
                    {i18n.t(if pin.value { "deeds-pinned-catch-up-on" } else { "deeds-pinned-catch-up-off" })}
                    " · "
                    {pin_attribution(&i18n, pin.from_day)}
                }
            }
        }
    }
}

fn error_key(error: EditorError) -> &'static str {
    match error {
        EditorError::EmptyName => "editor-error-empty-name",
        EditorError::NameTooLong => "editor-error-name-too-long",
        EditorError::NoWeekday => "editor-error-no-weekday",
        EditorError::InvalidTarget => "editor-error-invalid-target",
        EditorError::InvalidWeight => "editor-error-invalid-weight",
        EditorError::MissingDeed => "editor-error-missing-deed",
        EditorError::LockedDeed => "editor-error-locked-deed",
        EditorError::StarterAlreadyTracked => "editor-error-starter-already-tracked",
        EditorError::RuleChange | EditorError::DeleteNotConfirmed => "editor-error-rule-change",
    }
}

#[component]
pub(super) fn WeightChips(
    weight: Weight,
    #[props(default)] disabled: bool,
    on_change: EventHandler<Weight>,
) -> Element {
    let i18n = use_i18n();
    rsx! {
        div { class: "chip-list",
            for option in (1..=5).filter_map(|number| Weight::new(number).ok()) {
                button {
                    r#type: "button",
                    class: "choice-chip weight-chip",
                    key: "{option.get()}",
                    disabled,
                    aria_disabled: disabled.then_some("true"),
                    aria_pressed: "{option == weight}",
                    aria_label: i18n.t_with("editor-weight-option", &[("weight", FluentValue::from(option.get()))]),
                    onclick: move |_| {
                        if !disabled {
                            on_change.call(option);
                        }
                    },
                    {i18n.num(option.get())}
                }
            }
        }
    }
}

#[component]
fn PinNote(day: WerdyDay, id: &'static str) -> Element {
    let i18n = use_i18n();
    rsx! {
        p { id, class: "deeds-meta editor-pin-note",
            {pin_attribution(&i18n, day)}
        }
    }
}

fn pin_attribution(i18n: &super::context::I18n, day: WerdyDay) -> String {
    let date = super::header::date_text(i18n, day);
    i18n.t_with(
        "editor-pinned-by-mentor",
        &[("date", FluentValue::from(date))],
    )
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
    let mut weight_changed = use_signal(|| false);
    let mut catch_up_changed = use_signal(|| false);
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
    let (archived, weight_pin, catch_up_pin, current_tuning) = {
        let app = state.read();
        let deed = id.and_then(|id| app.data.deeds.iter().find(|deed| deed.id == id));
        (
            deed.is_some_and(|deed| deed.is_archived_on(app.today)),
            id.and_then(|id| app.weight_pin(id)),
            id.and_then(|id| app.catch_up_pin(id)),
            deed.and_then(|deed| deed.rule_on(app.today))
                .map_or((selected.weight, selected.catch_up), |rule| {
                    (rule.weight, rule.catch_up)
                }),
        )
    };
    let weight_locked = weight_pin.is_some();
    let catch_up_locked = catch_up_pin.is_some();
    let owner_weight = if weight_changed() {
        selected.weight
    } else {
        current_tuning.0
    };
    let owner_catch_up = if catch_up_changed() {
        selected.catch_up
    } else {
        current_tuning.1
    };
    let weight = weight_pin.as_ref().map_or(owner_weight, |pin| pin.value);
    let catch_up = catch_up_pin
        .as_ref()
        .map_or(owner_catch_up, |pin| pin.value);

    rsx! {
        section { class: "editor-screen",
            header { class: "editor-header",
                button { class: "secondary-button", onclick: move |_| actions.view(|state| state.show_screen(Screen::Deeds)), {i18n.t("editor-cancel")} }
                h1 { class: "day-title", {i18n.t(if id.is_some() { "editor-edit-title" } else { "editor-add-title" })} }
                button { class: "primary-button", onclick: move |_| {
                    if let Err(problem) = actions.save_editor_deed(id, draft(), (weight_changed(), catch_up_changed())) {
                        error.set(Some(problem));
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
                        button { class: "step-button", aria_label: i18n.t("editor-target-minus"), onclick: move |_| { let amount = werdy_core::decrease_target_amount(draft().target_amount); draft.write().target_amount = amount; }, "−" }
                        output { {i18n.num(selected.target_amount)} }
                        button { class: "step-button", aria_label: i18n.t("editor-target-plus"), onclick: move |_| { let amount = werdy_core::increase_target_amount(draft().target_amount); draft.write().target_amount = amount; }, "+" }
                        label { class: "editor-label", r#for: "target-unit", {i18n.t("editor-unit")} }
                        select { id: "target-unit", class: "editor-input", value: "{selected.target_unit}", onchange: move |event| draft.write().target_unit = event.value(),
                            for unit in units { option { value: "{unit.key}", {i18n.t(&format!("editor-unit-{}", unit.key))} } }
                        }
                    }
                }
            }
            fieldset {
                class: if weight_locked { "editor-field editor-card weight-field editor-pinned" } else { "editor-field editor-card weight-field" },
                aria_disabled: weight_locked.then_some("true"),
                aria_describedby: if weight_locked { "editor-weight-help editor-weight-pin" } else { "editor-weight-help" },
                legend { {i18n.t("editor-weight")} }
                p { id: "editor-weight-help", class: "deeds-meta", {i18n.t("editor-weight-help")} }
                WeightChips {
                    weight,
                    disabled: weight_locked,
                    on_change: move |weight: Weight| {
                        if id.and_then(|id| state.read().weight_pin(id)).is_none() {
                            match draft.write().set_weight(weight.get()) {
                                Ok(()) => weight_changed.set(true),
                                Err(problem) => error.set(Some(problem)),
                            }
                        }
                    },
                }
                if let Some(pin) = weight_pin { PinNote { id: "editor-weight-pin", day: pin.from_day } }
            }
            div {
                class: if catch_up_locked { "editor-card target-card editor-catch-up-field editor-pinned" } else { "editor-card target-card editor-catch-up-field" },
                aria_disabled: catch_up_locked.then_some("true"),
                label { class: "target-toggle",
                    input {
                        r#type: "checkbox",
                        checked: catch_up,
                        disabled: catch_up_locked,
                        aria_disabled: catch_up_locked.then_some("true"),
                        aria_describedby: if catch_up_locked { "editor-catch-up-help editor-catch-up-pin" } else { "editor-catch-up-help" },
                        onchange: move |event| {
                            if !catch_up_locked && id.and_then(|id| state.read().catch_up_pin(id)).is_none() {
                                draft.write().catch_up = event.checked();
                                catch_up_changed.set(true);
                            }
                        },
                    }
                    span { {i18n.t("editor-catch-up")} }
                }
                p { id: "editor-catch-up-help", class: "deeds-meta", {i18n.t("editor-catch-up-help")} }
                if let Some(pin) = catch_up_pin { PinNote { id: "editor-catch-up-pin", day: pin.from_day } }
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

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use werdy_core::{Pin, PinEvent};
    use werdy_store::{MemoryStore, Store};

    use super::*;
    use crate::ui::context::Actions;

    #[allow(clippy::unwrap_used)]
    fn render_deed(view_released_day: bool, locked: bool) -> String {
        #[component]
        fn Harness(view_released_day: bool, locked: bool) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let id = DeedId(1);
            let state = use_signal(|| {
                let pinned = WerdyDay::new(2026, 12, 9).unwrap();
                let released = pinned.next().unwrap();
                let mut data = crate::starter::five_prayers(pinned.previous().unwrap()).unwrap();
                data.settings.language = "en".into();
                if locked {
                    data.cohort_locked_deeds.insert(id);
                }
                let deed = data.owner_deed(id).unwrap().clone();
                data.project_deed_pins(
                    deed,
                    vec![
                        PinEvent {
                            from_day: pinned,
                            weight: Some(Pin::Set(Weight::new(5).unwrap())),
                            catch_up: Some(Pin::Set(false)),
                            by: "mentor".into(),
                            at: 123,
                        },
                        PinEvent {
                            from_day: released,
                            weight: Some(Pin::Release),
                            catch_up: None,
                            by: "mentor".into(),
                            at: 456,
                        },
                    ],
                );
                store.read().save(&data).unwrap();
                let mut state = AppState::start(store.read().as_ref(), released, vec![]);
                if !view_released_day {
                    state.viewing = pinned;
                }
                state
            });
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            let version = use_signal(|| 0);
            let account = use_signal(crate::account::runtime::AccountView::default);
            use_context_provider(|| crate::ui::cohort::CohortHandle::real(version, account));
            if locked {
                let deed = state.read().data.deeds[0].clone();
                rsx! { DeedListRow { deed } }
            } else {
                rsx! { DeedEditor { id: Some(id) } }
            }
        }

        let mut dom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                view_released_day,
                locked,
            },
        );
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn mentor_fields_show_the_viewed_days_values_and_lock_independently() {
        let pinned = render_deed(false, false);
        let chip = pinned
            .split("<button")
            .find(|chip| chip.contains("weight-chip") && chip.contains(">5</button>"))
            .unwrap();
        assert!(chip.contains("aria-pressed=\"true\""));
        assert!(chip.contains("disabled"));
        assert!(chip.contains("aria-disabled=\"true\""));
        assert_eq!(
            pinned
                .matches("class=\"deeds-meta editor-pin-note\"")
                .count(),
            2
        );
        assert!(pinned.contains("December 2026"));

        let released = render_deed(true, false);
        let weight = released
            .split("weight-field")
            .nth(1)
            .unwrap()
            .split("</fieldset>")
            .next()
            .unwrap();
        assert!(!weight.contains("disabled"));
        assert_eq!(
            released
                .matches("class=\"deeds-meta editor-pin-note\"")
                .count(),
            1
        );
        let catch_up = released.split("editor-catch-up-field").nth(1).unwrap();
        let control = catch_up
            .split("<input")
            .nth(1)
            .unwrap()
            .split('>')
            .next()
            .unwrap();
        assert!(control.contains("disabled"));
        assert!(control.contains("aria-disabled=\"true\""));
        assert!(!control.contains("checked"));
    }

    #[test]
    fn support_deed_row_shows_pins_without_opening_editor() {
        let row = render_deed(false, true);
        assert!(row.contains("deeds-row-main"));
        assert!(row.contains("disabled"));
        assert!(row.contains("Weight 5"));
        assert!(row.contains("Catch up off"));
        assert_eq!(row.matches("9 December 2026").count(), 2);
        let released = render_deed(true, true);
        assert!(!released.contains("Weight 5"));
        assert!(released.contains("Catch up off"));
    }
}
