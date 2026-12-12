//! Mark buttons and the count entry on a deed row.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedId, Mark};

use super::context::{use_actions, use_i18n};
use super::icons::{CheckIcon, CrossIcon, HalfIcon};
use crate::state::{AppState, Tap, is_on, is_on_counted, parse_count, shown_count};

/// One mark button, drawn small inside a full finger sized tap area.
/// A second tap on a button that is on clears the mark. With a target, done
/// and missed follow ADR 0040, except while the row's count field is open:
/// then they set their mark and close the field (#353).
#[component]
pub fn MarkButton(
    deed_id: DeedId,
    tap: Tap,
    mark: Option<Mark>,
    target: Option<u32>,
    // Whether this row's count field is open. Then done and missed set their
    // mark instead of toggling it, and close the field (#353).
    #[props(default)] count_editing: Option<Signal<bool>>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let (kind, label_key) = match tap {
        Tap::Done => ("done", "mark-done"),
        Tap::Partial => ("partial", "mark-partial"),
        Tap::Missed => ("missed", "mark-missed"),
    };
    let on = match target {
        Some(target) => is_on_counted(mark, tap, target),
        None => is_on(mark, tap),
    };
    let field_is_open = move || count_editing.is_some_and(|editing| *editing.peek());
    let mut armed = use_signal(|| false);
    let mut pressing = use_signal(|| false);

    rsx! {
        button {
            disabled: super::sharing::read_only(),
            class: "mark-button",
            "data-kind": kind,
            aria_pressed: if on { "true" } else { "false" },
            aria_label: i18n.t(label_key),
            title: i18n.t(label_key),
            // Keyboard focus arrives just before the stepper saves its draft, so
            // the button notes then that the field was open (#353). A pointer
            // press keeps the field open until its click, so it needs no note.
            onpointerdown: move |_| {
                pressing.set(true);
                armed.set(false);
            },
            // A press that ends without a click must not block a later note.
            onpointerup: move |_| pressing.set(false),
            onpointercancel: move |_| pressing.set(false),
            onpointerleave: move |_| pressing.set(false),
            onfocus: move |_| armed.set(!*pressing.peek() && field_is_open()),
            onblur: move |_| {
                pressing.set(false);
                armed.set(false);
            },
            onclick: move |_| {
                let set = *armed.peek() || field_is_open();
                armed.set(false);
                pressing.set(false);
                actions.change(|state| match target {
                    Some(target) if set => state.set_counted(deed_id, tap, target),
                    Some(target) => state.tap_counted(deed_id, tap, target),
                    None => state.tap(deed_id, tap),
                });
                if let Some(mut editing) = count_editing.filter(|_| set) {
                    editing.set(false);
                }
            },
            span { class: "mark-face",
                match tap {
                    Tap::Done => rsx! { CheckIcon {} },
                    Tap::Partial => rsx! { HalfIcon {} },
                    Tap::Missed => rsx! { CrossIcon {} },
                }
            }
        }
    }
}

/// The middle control of a counted deed: a number button that opens an inline
/// quick stepper and numeric field to enter the count (ADR 0040). It sits where
/// partial sits on other deeds.
#[component]
pub fn CountEntry(
    deed_id: DeedId,
    mark: Option<Mark>,
    target: u32,
    // Shared with the row's mark buttons, so they know the field is open.
    #[props(default)] editing: Option<Signal<bool>>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let read_only = super::sharing::read_only();
    let count = shown_count(mark);
    let kind = count_kind(mark, target);
    let face = if matches!(mark, Some(Mark::Count(_))) {
        i18n.num(count)
    } else {
        i18n.t("count-empty")
    };
    let own_editing = use_signal(|| false);
    let mut editing = editing.unwrap_or(own_editing);
    // The row keeps the shared signal, so close it when this entry goes away,
    // for example when a sync removes the target, or it would reopen later.
    use_drop(move || {
        if let Ok(mut open) = editing.try_write() {
            *open = false;
        }
    });
    let mut draft = use_signal(String::new);
    let mut invalid = use_signal(|| false);
    // Whether anything was typed since the field opened. A number field reports
    // text it cannot read as empty, so an empty draft alone does not mean the
    // person typed nothing.
    let mut typed = use_signal(|| false);
    // The mark when the field opened. A done or missed tap changes the mark,
    // and then the field and its error give way to the new mark (#352).
    let mut opened_with = use_signal(|| mark);
    let open = field_open(editing(), opened_with(), mark);
    // Once the mark moves on, the old draft and error are dropped too, so a
    // second tap that restores the old mark does not bring the field back.
    use_effect(use_reactive((&mark,), move |(mark,)| {
        let was_editing = *editing.peek();
        let was_opened_with = *opened_with.peek();
        if was_editing && was_opened_with != mark {
            editing.set(false);
            invalid.set(false);
        }
    }));
    let mut save = move || {
        // Closing after a valid save stops the following blur from saving twice.
        // Invalid text keeps the field open with the person's draft.
        if !field_open(editing(), opened_with(), mark) {
            return;
        }
        if closing(typed()) == Closing::Cancel {
            editing.set(false);
            invalid.set(false);
            return;
        }
        let mut accepted = false;
        actions.change(|state| accepted = state.type_count(deed_id, &draft()));
        invalid.set(!accepted);
        if accepted {
            editing.set(false);
        }
    };
    let apply_count = move |next: u32| {
        if super::sharing::read_only() {
            return;
        }
        let mut applied = None;
        actions.change(|state| applied = apply_stepper_count(state, deed_id, next));
        if let Some((next_mark, text)) = applied {
            // Keep the inline stepper open after a quick step or preset tap,
            // while external done or missed taps still close it (#352).
            opened_with.set(next_mark);
            draft.set(text);
            invalid.set(false);
            typed.set(false);
        }
    };

    rsx! {
        div {
            class: "count-entry",
            "data-open": if open { "true" } else { "false" },
            "data-reminder-draft": if open && typed() { "true" } else { "false" },
            dir: i18n.language.dir(),
            if open {
                CountStepper {
                    deed_id,
                    target,
                    draft: draft(),
                    read_only,
                    on_input: move |value| {
                        typed.set(true);
                        draft.set(value);
                    },
                    on_step: move |delta| {
                        step_draft_signal(mark, draft, delta, apply_count);
                    },
                    on_preset: apply_count,
                    on_save: move |_| save(),
                    on_cancel: move |_| {
                        editing.set(false);
                        invalid.set(false);
                    },
                }
            } else {
                button {
                    class: "mark-button count-button",
                    "data-kind": "partial",
                    aria_pressed: if kind == "partial" { "true" } else { "false" },
                    disabled: read_only,
                    aria_label: i18n.t("count-edit"),
                    aria_describedby: "count-progress-{deed_id.0}",
                    title: i18n.t("count-edit"),
                    onclick: move |_| {
                        draft.set(if count == 0 { String::new() } else { count.to_string() });
                        invalid.set(false);
                        typed.set(false);
                        opened_with.set(mark);
                        editing.set(true);
                    },
                    span { class: "mark-face count-face", "{face}" }
                }
            }
            if open && invalid() {
                span { class: "count-error", role: "alert",
                    {i18n.t_with("count-invalid", &[("max", FluentValue::from(u32::MAX))])}
                }
            }
        }
    }
}

#[component]
fn CountStepper(
    deed_id: DeedId,
    target: u32,
    draft: String,
    read_only: bool,
    on_input: EventHandler<String>,
    on_step: EventHandler<i32>,
    on_preset: EventHandler<u32>,
    on_save: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let half = half_target(target);
    let half_label = i18n.t_with(
        "count-preset-half-label",
        &[("count", FluentValue::from(half))],
    );
    let goal_label = i18n.t_with(
        "count-preset-goal-label",
        &[("count", FluentValue::from(target))],
    );

    rsx! {
        form {
            id: "count-stepper-{deed_id.0}",
            class: "count-stepper",
            "data-count-stepper": "true",
            aria_label: i18n.t("count-edit"),
            onsubmit: move |event| {
                event.prevent_default();
                on_save.call(());
            },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    on_cancel.call(());
                }
            },
            div { class: "count-stepper-row", dir: "ltr",
                button {
                    r#type: "button",
                    class: "count-step-button",
                    "data-step": "-10",
                    disabled: read_only,
                    aria_label: i18n.t("count-step-minus-10"),
                    title: i18n.t("count-step-minus-10"),
                    onclick: move |_| on_step.call(-10),
                    {i18n.num("-10")}
                }
                button {
                    r#type: "button",
                    class: "count-step-button",
                    "data-step": "-1",
                    disabled: read_only,
                    aria_label: i18n.t("count-step-minus-1"),
                    title: i18n.t("count-step-minus-1"),
                    onclick: move |_| on_step.call(-1),
                    {i18n.num("-1")}
                }
                input {
                    id: "count-input-{deed_id.0}",
                    class: "count-input",
                    r#type: "number", inputmode: "numeric", min: "0", max: "{u32::MAX}", step: "1",
                    aria_label: i18n.t("count-edit"),
                    aria_describedby: "count-progress-{deed_id.0}",
                    value: "{draft}",
                    onmounted: move |_| select_count_input(deed_id),
                    oninput: move |event| on_input.call(event.value()),
                    onkeydown: move |event| match event.key() {
                        Key::Enter => { event.prevent_default(); on_save.call(()); }
                        Key::Escape => { event.prevent_default(); on_cancel.call(()); }
                        _ => {}
                    },
                }
                button {
                    r#type: "button",
                    class: "count-step-button",
                    "data-step": "+1",
                    disabled: read_only,
                    aria_label: i18n.t("count-step-plus-1"),
                    title: i18n.t("count-step-plus-1"),
                    onclick: move |_| on_step.call(1),
                    {i18n.num("+1")}
                }
                button {
                    r#type: "button",
                    class: "count-step-button",
                    "data-step": "+10",
                    disabled: read_only,
                    aria_label: i18n.t("count-step-plus-10"),
                    title: i18n.t("count-step-plus-10"),
                    onclick: move |_| on_step.call(10),
                    {i18n.num("+10")}
                }
            }
            div { class: "count-preset-row", dir: i18n.language.dir(),
                button {
                    r#type: "button",
                    class: "count-preset-button",
                    "data-preset": "half",
                    disabled: read_only,
                    aria_label: half_label.clone(),
                    title: half_label,
                    onclick: move |_| on_preset.call(half),
                    {i18n.t("count-preset-half")}
                }
                button {
                    r#type: "button",
                    class: "count-preset-button",
                    "data-preset": "goal",
                    disabled: read_only,
                    aria_label: goal_label.clone(),
                    title: goal_label,
                    onclick: move |_| on_preset.call(target),
                    {i18n.t("count-preset-goal")}
                }
            }
        }
    }
}

/// The target and the typed count beside a counted deed's name.
#[component]
pub fn CountTag(deed_id: DeedId, mark: Option<Mark>, target: u32) -> Element {
    let i18n = use_i18n();
    let text = match mark {
        Some(Mark::Count(count)) => i18n.t_with(
            "count-progress",
            &[
                ("count", FluentValue::from(count)),
                ("target", FluentValue::from(target)),
            ],
        ),
        _ => i18n.t_with("count-goal", &[("target", FluentValue::from(target))]),
    };
    rsx! {
        span { id: "count-progress-{deed_id.0}", class: "count-tag", aria_live: "polite", "{text}" }
    }
}

/// Adds a signed step to a count, clamped between 0 and `u32::MAX`.
/// Counts above the target stay allowed (ADR 0040).
pub(crate) fn step_count(current: u32, delta: i32) -> u32 {
    if delta >= 0 {
        current.saturating_add(delta.unsigned_abs())
    } else {
        current.saturating_sub(delta.unsigned_abs())
    }
}

/// Half preset for a counted deed: exact half for even targets, rounded half up
/// for odd targets so the preset reaches at least half of the goal, and 0 for 0.
pub(crate) fn half_target(target: u32) -> u32 {
    target.div_ceil(2)
}

/// Applies a quick step or preset count and returns the updated mark and draft
/// text so the inline stepper stays open while external taps still close it.
fn apply_stepper_count(
    state: &mut AppState,
    deed_id: DeedId,
    next: u32,
) -> Option<(Option<Mark>, String)> {
    let text = next.to_string();
    state
        .type_count(deed_id, &text)
        .then(|| (state.mark(deed_id), text))
}

/// Starting count for a quick step: the typed draft when valid, otherwise
/// the saved count on the mark.
pub(crate) fn stepper_base(draft: &str, mark: Option<Mark>) -> u32 {
    parse_count(draft).unwrap_or_else(|| shown_count(mark))
}

/// Reads the draft signal and drops its borrow before applying the next step,
/// so mutating `draft` inside `apply_count` cannot trigger a borrow panic.
fn step_draft_signal(
    mark: Option<Mark>,
    draft: Signal<String>,
    delta: i32,
    mut apply_count: impl FnMut(u32),
) {
    let current_draft = draft.peek().clone();
    if let Some(next) = next_stepper_count(mark, &current_draft, delta) {
        apply_count(next);
    }
}

/// Next count for a quick step, or `None` when stepping down from an unmarked
/// deed with an empty draft so tapping minus does not turn an open deed into a
/// miss.
pub(crate) fn next_stepper_count(mark: Option<Mark>, draft: &str, delta: i32) -> Option<u32> {
    if mark.is_none() && draft.trim().is_empty() && delta < 0 {
        return None;
    }
    Some(step_count(stepper_base(draft, mark), delta))
}

/// What leaving the count field does with the draft.
#[derive(Debug, PartialEq, Eq)]
enum Closing {
    /// Nothing was typed, so the field closes and the mark stays as it was.
    Cancel,
    /// The draft is checked and saved, or kept open with an error if invalid.
    /// Text cleared by hand still shows the error, since clearing is not a count.
    Save,
}

fn closing(typed: bool) -> Closing {
    if typed {
        Closing::Save
    } else {
        Closing::Cancel
    }
}

/// The field shows only while it is being edited and the mark has not changed
/// since it opened. A done or missed tap, or a sync, closes it.
fn field_open(editing: bool, opened_with: Option<Mark>, mark: Option<Mark>) -> bool {
    editing && opened_with == mark
}

fn count_kind(mark: Option<Mark>, target: u32) -> &'static str {
    match mark {
        None => "open",
        Some(mark) => match shown_count(Some(mark)) {
            0 => "missed",
            count if count >= target => "done",
            _ => "partial",
        },
    }
}

/// Defines `window.werdyCountInput` once, so opening a counter sends one
/// short call, not the whole script, to be parsed again (#442).
const COUNT_INPUT_HELPER: &str = concat!(
    "window.werdyCountInput = (inputId) => {\n",
    include_str!("counter-input.js"),
    "\n};"
);

/// Loads the counter field helper once, when the app starts.
pub(super) fn use_count_input_helper() {
    use_hook(|| {
        let _ = document::eval(COUNT_INPUT_HELPER);
    });
}

fn count_input_call(deed_id: DeedId) -> String {
    let id = serde_json::to_string(&format!("count-input-{}", deed_id.0))
        .unwrap_or_else(|_| "\"\"".into());
    format!("window.werdyCountInput?.({id});")
}

fn select_count_input(deed_id: DeedId) {
    let _ = document::eval(&count_input_call(deed_id));
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::{DeedId, Mark, WerdyDay};
    use werdy_store::{MemoryStore, Store};

    use super::{
        COUNT_INPUT_HELPER, Closing, CountEntry, CountStepper, apply_stepper_count, closing,
        count_input_call, count_kind, field_open, half_target, next_stepper_count, step_count,
        step_draft_signal, stepper_base,
    };
    use crate::state::{AppState, Tap};
    use crate::ui::context::Actions;

    #[test]
    fn a_counter_calls_the_helper_loaded_once_with_a_quoted_id() {
        // tests/counter-input.test.mjs wraps the script the same way.
        assert!(COUNT_INPUT_HELPER.starts_with("window.werdyCountInput = (inputId) => {\n"));
        assert!(
            COUNT_INPUT_HELPER.ends_with(&format!("{}\n}};", include_str!("counter-input.js")))
        );
        assert_eq!(
            count_input_call(DeedId(42)),
            r#"window.werdyCountInput?.("count-input-42");"#
        );
        assert!(!count_input_call(DeedId(42)).contains("getElementById"));
    }

    #[test]
    fn leaving_the_count_field_untouched_closes_it_without_an_error() {
        // #352: opening the field and leaving it untouched used to fail the
        // save and keep the field open with an error.
        assert_eq!(closing(false), Closing::Cancel);
        // Anything typed is checked, even text the number field reports as
        // empty, so a bad entry still shows the error.
        assert_eq!(closing(true), Closing::Save);
    }

    #[test]
    fn a_done_or_missed_tap_closes_the_open_count_field() {
        // #352: done and missed taps changed the mark but left the field open.
        assert!(field_open(true, None, None));
        assert!(field_open(true, Some(Mark::Count(1)), Some(Mark::Count(1))));
        assert!(!field_open(false, None, None));
        for (opened_with, now) in [
            (None, Some(Mark::Count(2))),
            (None, Some(Mark::Missed)),
            (Some(Mark::Count(1)), None),
            (Some(Mark::Count(1)), Some(Mark::Count(0))),
        ] {
            assert!(
                !field_open(true, opened_with, now),
                "{opened_with:?} {now:?}"
            );
        }
    }

    #[test]
    fn counter_colors_follow_zero_partial_and_full_values() {
        // An unmarked counter is still open; only an explicit zero is a miss.
        assert_eq!(count_kind(None, 100), "open");
        for (count, expected) in [
            (0, "missed"),
            (1, "partial"),
            (99, "partial"),
            (100, "done"),
            (101, "done"),
            (u32::MAX, "done"),
        ] {
            assert_eq!(count_kind(Some(Mark::Count(count)), 100), expected);
        }
    }

    #[test]
    fn step_count_clamps_to_zero_and_u32_max_without_panicking() {
        assert_eq!(step_count(0, -1), 0);
        assert_eq!(step_count(0, -10), 0);
        assert_eq!(step_count(5, -10), 0);
        assert_eq!(step_count(10, -10), 0);
        assert_eq!(step_count(15, -1), 14);
        assert_eq!(step_count(0, 1), 1);
        assert_eq!(step_count(0, 10), 10);
        assert_eq!(step_count(100, 10), 110);
        assert_eq!(step_count(u32::MAX - 5, 10), u32::MAX);
        assert_eq!(step_count(u32::MAX, i32::MAX), u32::MAX);
        assert_eq!(step_count(10, i32::MIN), 0);
    }

    #[test]
    fn half_target_rounds_sensibly_without_panicking() {
        for (target, expected_half) in [
            (0, 0),
            (1, 1),
            (2, 1),
            (3, 2),
            (5, 3),
            (10, 5),
            (33, 17),
            (100, 50),
            (u32::MAX, 2_147_483_648),
        ] {
            assert_eq!(half_target(target), expected_half, "target={target}");
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn done_and_missed_with_the_field_open_set_the_mark_without_clearing_it() {
        use werdy_core::{CategoryKey, Deed, DeedRule, Schedule, SlotKey, Target};
        use werdy_store::OwnerData;

        let day = WerdyDay::new(2026, 12, 9).unwrap();
        let store = MemoryStore::default();
        let mut records = OwnerData::default();
        records.deeds.push(Deed::new(
            DeedId(1),
            day,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: Some(Target::new(10, "pages").unwrap()),
                category: CategoryKey::new("worship"),
                slot: SlotKey::new("fajr"),
            },
        ));
        store.save(&records).unwrap();
        let mut app = AppState::start(&store, day, vec![SlotKey::new("fajr")]);

        // #353: a deed already done stays done when done is tapped with the field open.
        app.tap_counted(DeedId(1), Tap::Done, 10);
        app.set_counted(DeedId(1), Tap::Done, 10);
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(10)));
        app.set_counted(DeedId(1), Tap::Missed, 10);
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Missed));
        app.set_counted(DeedId(1), Tap::Missed, 10);
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Missed));
        // A mark that stays the same is not written again (ADR 0021).
        let before = app.data.marks.clone();
        app.set_counted(DeedId(1), Tap::Missed, 10);
        assert_eq!(app.data.marks, before);
        // With the field closed, done still toggles as before (ADR 0040).
        app.tap_counted(DeedId(1), Tap::Done, 10);
        app.tap_counted(DeedId(1), Tap::Done, 10);
        assert_eq!(app.mark(DeedId(1)), None);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn apply_stepper_count_keeps_stepper_open_for_zero_and_positive_until_external_tap() {
        use werdy_core::{CategoryKey, Deed, DeedRule, Schedule, SlotKey, Target};
        use werdy_store::OwnerData;

        let day = WerdyDay::new(2026, 12, 9).unwrap();
        let store = MemoryStore::default();
        let mut records = OwnerData::default();
        records.deeds.push(Deed::new(
            DeedId(1),
            day,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: Some(Target::new(10, "pages").unwrap()),
                category: CategoryKey::new("worship"),
                slot: SlotKey::new("fajr"),
            },
        ));
        store.save(&records).unwrap();
        let mut app = AppState::start(&store, day, vec![SlotKey::new("fajr")]);

        // Positive step updates opened_with so the inline stepper stays open.
        let (opened_with, draft) = apply_stepper_count(&mut app, DeedId(1), 5).unwrap();
        assert_eq!(opened_with, Some(Mark::Count(5)));
        assert_eq!(draft, "5");
        assert!(field_open(true, opened_with, app.mark(DeedId(1))));

        // Stepping down to zero also updates opened_with and keeps the stepper open.
        let (opened_with, draft) = apply_stepper_count(&mut app, DeedId(1), 0).unwrap();
        assert_eq!(opened_with, Some(Mark::Count(0)));
        assert_eq!(draft, "0");
        assert!(field_open(true, opened_with, app.mark(DeedId(1))));

        // An external done tap changes the mark away from opened_with and closes the stepper.
        app.tap_counted(DeedId(1), Tap::Done, 10);
        assert!(!field_open(true, opened_with, app.mark(DeedId(1))));

        // Stepping again reanchors opened_with, and an external missed tap closes it.
        let (opened_with, _) = apply_stepper_count(&mut app, DeedId(1), 5).unwrap();
        assert!(field_open(true, opened_with, app.mark(DeedId(1))));
        app.tap_counted(DeedId(1), Tap::Missed, 10);
        assert!(!field_open(true, opened_with, app.mark(DeedId(1))));
    }

    #[test]
    fn stepper_base_prefers_valid_draft_and_falls_back_to_mark() {
        assert_eq!(stepper_base("25", None), 25);
        assert_eq!(stepper_base("٢٥", Some(Mark::Count(4))), 25);
        assert_eq!(stepper_base("", Some(Mark::Count(12))), 12);
        assert_eq!(stepper_base("bad", Some(Mark::Count(12))), 12);
        assert_eq!(stepper_base("", None), 0);
    }

    #[test]
    fn next_stepper_count_ignores_negative_steps_on_unmarked_empty_draft() {
        assert_eq!(next_stepper_count(None, "", -1), None);
        assert_eq!(next_stepper_count(None, "", -10), None);
        assert_eq!(next_stepper_count(None, "   ", -1), None);
        assert_eq!(next_stepper_count(None, "", 1), Some(1));
        assert_eq!(next_stepper_count(None, "", 10), Some(10));
        assert_eq!(next_stepper_count(None, "5", -1), Some(4));
        assert_eq!(next_stepper_count(Some(Mark::Count(0)), "", -1), Some(0));
        assert_eq!(next_stepper_count(Some(Mark::Count(5)), "", -10), Some(0));
        assert_eq!(next_stepper_count(Some(Mark::Count(5)), "5", -10), Some(0));
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fixture {
        Empty,
        Filled,
        OpenStepper,
    }

    #[allow(clippy::unwrap_used)]
    fn render_in_app(language: &'static str, fixture: Fixture) -> String {
        #[component]
        fn Root(language: &'static str, fixture: Fixture) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let state = use_signal(|| {
                let mut app = AppState::start(
                    store.read().as_ref(),
                    WerdyDay::new(2026, 12, 9).unwrap(),
                    Vec::new(),
                );
                app.data.settings.language = language.into();
                app
            });
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            match fixture {
                Fixture::Empty => {
                    rsx! { CountEntry { deed_id: DeedId(7), mark: None, target: 100 } }
                }
                Fixture::Filled => {
                    rsx! { CountEntry { deed_id: DeedId(7), mark: Some(Mark::Count(12)), target: 100 } }
                }
                Fixture::OpenStepper => rsx! {
                    CountStepper {
                        deed_id: DeedId(3),
                        target: 33,
                        draft: "10".to_owned(),
                        read_only: false,
                        on_input: |_| {},
                        on_step: |_| {},
                        on_preset: |_| {},
                        on_save: |_| {},
                        on_cancel: |_| {},
                    }
                },
            }
        }
        let mut dom = VirtualDom::new_with_props(Root, RootProps { language, fixture });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn empty_counted_face_shows_hash_with_accessible_label_in_both_languages() {
        let en = render_in_app("en", Fixture::Empty);
        assert!(en.contains(">#<"), "{en}");
        assert!(en.contains("aria-label=\"Enter count\""), "{en}");
        assert!(!en.contains(">123<"), "{en}");

        let ar = render_in_app("ar", Fixture::Empty);
        assert!(ar.contains(">#<"), "{ar}");
        assert!(ar.contains("aria-label=\"أدخل العدد\""), "{ar}");
        assert!(!ar.contains(">١٢٣<"), "{ar}");

        let filled_html = render_in_app("en", Fixture::Filled);
        assert!(filled_html.contains(">12<"), "{filled_html}");
        assert!(!filled_html.contains(">#<"), "{filled_html}");
    }

    #[test]
    fn inline_stepper_renders_quick_steps_input_and_presets() {
        let html = render_in_app("en", Fixture::OpenStepper);
        assert!(html.contains("class=\"count-stepper\""), "{html}");
        assert!(html.contains("id=\"count-input-3\""), "{html}");
        for expected in [
            "data-step=\"-10\"",
            "data-step=\"-1\"",
            "data-step=\"+1\"",
            "data-step=\"+10\"",
            "data-preset=\"half\"",
            "data-preset=\"goal\"",
            ">Half<",
            ">Goal<",
            "Set count to half, 17",
            "Set count to goal, 33",
        ] {
            assert!(html.contains(expected), "missing {expected} in {html}");
        }

        let ar = render_in_app("ar", Fixture::OpenStepper);
        assert!(ar.contains(">نصف<"), "{ar}");
        assert!(ar.contains(">الهدف<"), "{ar}");
    }

    #[test]
    fn stepping_draft_signal_updates_draft_without_borrow_panic() {
        let mut results = Vec::new();
        let results_cell = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let sink = results_cell.clone();

        #[component]
        fn Harness(sink: Rc<std::cell::RefCell<Vec<String>>>) -> Element {
            let mut draft = use_signal(String::new);
            let mut mark = use_signal(|| None::<Mark>);
            let mut apply = move |next: u32| {
                mark.set(Some(Mark::Count(next)));
                draft.set(next.to_string());
            };
            use_hook(move || {
                for delta in [10, 1, -1, -10] {
                    let current_mark = *mark.peek();
                    step_draft_signal(current_mark, draft, delta, &mut apply);
                    sink.borrow_mut().push(draft.peek().clone());
                }
            });
            rsx! {}
        }

        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { sink });
        dom.rebuild_in_place();
        results.extend(results_cell.borrow().iter().cloned());
        assert_eq!(results, vec!["10", "11", "10", "0"]);
    }
}
