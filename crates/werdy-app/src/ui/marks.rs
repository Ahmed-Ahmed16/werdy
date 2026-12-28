//! Mark buttons and the count entry on a deed row.

use std::cell::Cell;
use std::rc::Rc;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{Amount, DeedId, Mark};

use super::context::{use_actions, use_i18n};
use super::icons::{CheckIcon, CrossIcon, HalfIcon};
use crate::i18n::amount_value;
use crate::state::{AppState, Tap, is_on, is_on_counted, parse_typed_count, shown_count};

/// One mark button, drawn small inside a full finger sized tap area.
/// A second tap on a button that is on clears the mark. With a target, done
/// and missed follow ADR 0040, except while the row's count field is open:
/// then they set their mark and close the field (#353).
#[component]
pub fn MarkButton(
    deed_id: DeedId,
    tap: Tap,
    mark: Option<Mark>,
    target: Option<Amount>,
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
    let seen = use_hook(|| Rc::new(Cell::new((on, false))));
    let drawn = ticks(seen.get(), on);
    seen.set(drawn);
    let face = if drawn.1 {
        "mark-face adhkar-tick"
    } else {
        "mark-face"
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
            span { class: face,
                match tap {
                    Tap::Done => rsx! { CheckIcon {} },
                    Tap::Partial => rsx! { HalfIcon {} },
                    Tap::Missed => rsx! { CrossIcon {} },
                }
            }
        }
    }
}

/// Whether a mark's face plays its tick, as `(on, ticking)`: it turned on
/// while the button was on screen. `was` is what the last draw saw. A mark
/// that was on when the row appeared stays still (decision 0082).
fn ticks(was: (bool, bool), on: bool) -> (bool, bool) {
    let (was_on, ticking) = was;
    (on, on && (ticking || !was_on))
}

/// The middle control of a counted deed: a number button that opens an inline
/// quick stepper and numeric field to enter the count (ADR 0040). It sits where
/// partial sits on other deeds.
#[component]
pub fn CountEntry(
    deed_id: DeedId,
    mark: Option<Mark>,
    target: Amount,
    // The decimal places the deed's unit takes.
    #[props(default)] places: u8,
    // Shared with the row's mark buttons, so they know the field is open.
    #[props(default)] editing: Option<Signal<bool>>,
) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let read_only = super::sharing::read_only();
    let count = shown_count(mark);
    let kind = count_kind(mark, target);
    let face = if matches!(mark, Some(Mark::Count(_))) {
        i18n.amount(count)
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
    let apply_count = move |next: Amount| {
        if super::sharing::read_only() {
            return;
        }
        let mut applied = None;
        actions.change(|state| applied = Some(apply_stepper_count(state, deed_id, next)));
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
                    places,
                    read_only,
                    on_input: move |value| {
                        typed.set(true);
                        draft.set(value);
                    },
                    on_step: move |delta| {
                        step_draft_signal(mark, draft, delta, places, apply_count);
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
                        draft.set(if count == Amount::ZERO {
                            String::new()
                        } else {
                            count.to_string()
                        });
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
                    {i18n.t_with(
                        if places == 0 { "count-invalid" } else { "count-invalid-decimal" },
                        &[("max", FluentValue::from(u32::MAX))],
                    )}
                }
            }
        }
    }
}

#[component]
fn CountStepper(
    deed_id: DeedId,
    target: Amount,
    draft: String,
    // The decimal places the deed's unit takes.
    #[props(default)] places: u8,
    read_only: bool,
    on_input: EventHandler<String>,
    on_step: EventHandler<i32>,
    on_preset: EventHandler<Amount>,
    on_save: EventHandler<()>,
    on_cancel: EventHandler<()>,
) -> Element {
    let i18n = use_i18n();
    let half = half_target(target, places);
    let half_label = i18n.t_with("count-preset-half-label", &[("count", amount_value(half))]);
    let goal_label = i18n.t_with(
        "count-preset-goal-label",
        &[("count", amount_value(target))],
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
                    // A number field with a step refuses 20.5, and the iOS
                    // number pad has no decimal key.
                    r#type: if places == 0 { "number" } else { "text" },
                    inputmode: if places == 0 { "numeric" } else { "decimal" },
                    min: (places == 0).then_some("0"),
                    max: (places == 0).then(|| u32::MAX.to_string()),
                    step: (places == 0).then_some("1"),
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
pub fn CountTag(deed_id: DeedId, mark: Option<Mark>, target: Amount) -> Element {
    let i18n = use_i18n();
    let text = match mark {
        Some(Mark::Count(count)) => i18n.t_with(
            "count-progress",
            &[
                ("count", amount_value(count)),
                ("target", amount_value(target)),
            ],
        ),
        _ => i18n.t_with("count-goal", &[("target", amount_value(target))]),
    };
    rsx! {
        span { id: "count-progress-{deed_id.0}", class: "count-tag", aria_live: "polite", "{text}" }
    }
}

/// Adds a signed whole step to a count, clamped between 0 and `Amount::MAX`.
/// Counts above the target stay allowed (ADR 0040).
pub(crate) fn step_count(current: Amount, delta: i32) -> Amount {
    let step = Amount::whole(delta.unsigned_abs());
    if delta >= 0 {
        current.saturating_add(step)
    } else {
        current.saturating_sub(step)
    }
}

/// Half preset for a counted deed, and 0 for 0. A unit with decimals takes
/// half the target rounded half up to its places. A whole unit rounds up to a
/// whole number, so the preset reaches at least half of the goal.
pub(crate) fn half_target(target: Amount, places: u8) -> Amount {
    if places > 0 {
        return target.half(places);
    }
    let half = target.hundredths().div_ceil(200);
    u32::try_from(half).map_or(Amount::MAX, Amount::whole)
}

/// Applies a quick step or preset count and returns the updated mark and draft
/// text so the inline stepper stays open while external taps still close it.
fn apply_stepper_count(
    state: &mut AppState,
    deed_id: DeedId,
    next: Amount,
) -> (Option<Mark>, String) {
    state.set_count(deed_id, next);
    (state.mark(deed_id), next.to_string())
}

/// Starting count for a quick step: the typed draft when valid, otherwise
/// the saved count on the mark.
pub(crate) fn stepper_base(draft: &str, mark: Option<Mark>, places: u8) -> Amount {
    parse_typed_count(draft, places).unwrap_or_else(|| shown_count(mark))
}

/// Reads the draft signal and drops its borrow before applying the next step,
/// so mutating `draft` inside `apply_count` cannot trigger a borrow panic.
fn step_draft_signal(
    mark: Option<Mark>,
    draft: Signal<String>,
    delta: i32,
    places: u8,
    mut apply_count: impl FnMut(Amount),
) {
    let current_draft = draft.peek().clone();
    if let Some(next) = next_stepper_count(mark, &current_draft, delta, places) {
        apply_count(next);
    }
}

/// Next count for a quick step, or `None` when stepping down from an unmarked
/// deed with an empty draft so tapping minus does not turn an open deed into a
/// miss.
pub(crate) fn next_stepper_count(
    mark: Option<Mark>,
    draft: &str,
    delta: i32,
    places: u8,
) -> Option<Amount> {
    if mark.is_none() && draft.trim().is_empty() && delta < 0 {
        return None;
    }
    Some(step_count(stepper_base(draft, mark, places), delta))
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

fn count_kind(mark: Option<Mark>, target: Amount) -> &'static str {
    match mark {
        None => "open",
        Some(mark) => match shown_count(Some(mark)) {
            Amount::ZERO => "missed",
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
    let id = super::js_string(&format!("count-input-{}", deed_id.0));
    format!("window.werdyCountInput?.({id});")
}

fn select_count_input(deed_id: DeedId) {
    let _ = document::eval(&count_input_call(deed_id));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_face_ticks_when_its_mark_turns_on_in_front_of_the_person() {
        // A mark already on when the row is drawn is still.
        let drawn = (true, false);
        assert_eq!(super::ticks(drawn, true), (true, false));
        // Turned off and on again, it ticks, and keeps the class through redraws.
        let off = super::ticks(drawn, false);
        assert_eq!(off, (false, false));
        let on = super::ticks(off, true);
        assert_eq!(on, (true, true));
        assert_eq!(super::ticks(on, true), (true, true));
        assert_eq!(super::ticks(on, false), (false, false));
    }

    use std::rc::Rc;

    use dioxus::prelude::*;
    use werdy_core::{Amount, DeedId, Mark, WerdyDay};
    use werdy_store::{MemoryStore, Store};

    use super::{
        COUNT_INPUT_HELPER, Closing, CountEntry, CountStepper, CountTag, apply_stepper_count,
        closing, count_input_call, count_kind, field_open, half_target, next_stepper_count,
        step_count, step_draft_signal, stepper_base,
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
        assert!(field_open(
            true,
            Some(Mark::Count(Amount::whole(1))),
            Some(Mark::Count(Amount::whole(1)))
        ));
        assert!(!field_open(false, None, None));
        for (opened_with, now) in [
            (None, Some(Mark::Count(Amount::whole(2)))),
            (None, Some(Mark::Missed)),
            (Some(Mark::Count(Amount::whole(1))), None),
            (
                Some(Mark::Count(Amount::whole(1))),
                Some(Mark::Count(Amount::whole(0))),
            ),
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
        assert_eq!(count_kind(None, Amount::whole(100)), "open");
        for (count, expected) in [
            (0, "missed"),
            (1, "partial"),
            (99, "partial"),
            (100, "done"),
            (101, "done"),
            (u32::MAX, "done"),
        ] {
            assert_eq!(
                count_kind(Some(Mark::Count(Amount::whole(count))), Amount::whole(100)),
                expected
            );
        }
    }

    #[test]
    fn step_count_clamps_to_zero_and_u32_max_without_panicking() {
        assert_eq!(step_count(Amount::whole(0), -1), Amount::whole(0));
        assert_eq!(step_count(Amount::whole(0), -10), Amount::whole(0));
        assert_eq!(step_count(Amount::whole(5), -10), Amount::whole(0));
        assert_eq!(step_count(Amount::whole(10), -10), Amount::whole(0));
        assert_eq!(step_count(Amount::whole(15), -1), Amount::whole(14));
        assert_eq!(step_count(Amount::whole(0), 1), Amount::whole(1));
        assert_eq!(step_count(Amount::whole(0), 10), Amount::whole(10));
        assert_eq!(step_count(Amount::whole(100), 10), Amount::whole(110));
        assert_eq!(
            step_count(Amount::whole(u32::MAX - 5), 10),
            Amount::whole(u32::MAX)
        );
        assert_eq!(
            step_count(Amount::whole(u32::MAX), i32::MAX),
            Amount::whole(u32::MAX)
        );
        assert_eq!(step_count(Amount::whole(10), i32::MIN), Amount::whole(0));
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
            assert_eq!(
                half_target(Amount::whole(target), 0),
                Amount::whole(expected_half),
                "target={target}"
            );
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
        app.tap_counted(DeedId(1), Tap::Done, Amount::whole(10));
        app.set_counted(DeedId(1), Tap::Done, Amount::whole(10));
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(Amount::whole(10))));
        app.set_counted(DeedId(1), Tap::Missed, Amount::whole(10));
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Missed));
        app.set_counted(DeedId(1), Tap::Missed, Amount::whole(10));
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Missed));
        // A mark that stays the same is not written again (ADR 0021).
        let before = app.data.marks.clone();
        app.set_counted(DeedId(1), Tap::Missed, Amount::whole(10));
        assert_eq!(app.data.marks, before);
        // With the field closed, done still toggles as before (ADR 0040).
        app.tap_counted(DeedId(1), Tap::Done, Amount::whole(10));
        app.tap_counted(DeedId(1), Tap::Done, Amount::whole(10));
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
        let (opened_with, draft) = apply_stepper_count(&mut app, DeedId(1), Amount::whole(5));
        assert_eq!(opened_with, Some(Mark::Count(Amount::whole(5))));
        assert_eq!(draft, "5");
        assert!(field_open(true, opened_with, app.mark(DeedId(1))));

        // Stepping down to zero also updates opened_with and keeps the stepper open.
        let (opened_with, draft) = apply_stepper_count(&mut app, DeedId(1), Amount::whole(0));
        assert_eq!(opened_with, Some(Mark::Count(Amount::whole(0))));
        assert_eq!(draft, "0");
        assert!(field_open(true, opened_with, app.mark(DeedId(1))));

        // An external done tap changes the mark away from opened_with and closes the stepper.
        app.tap_counted(DeedId(1), Tap::Done, Amount::whole(10));
        assert!(!field_open(true, opened_with, app.mark(DeedId(1))));

        // Stepping again reanchors opened_with, and an external missed tap closes it.
        let (opened_with, _) = apply_stepper_count(&mut app, DeedId(1), Amount::whole(5));
        assert!(field_open(true, opened_with, app.mark(DeedId(1))));
        app.tap_counted(DeedId(1), Tap::Missed, Amount::whole(10));
        assert!(!field_open(true, opened_with, app.mark(DeedId(1))));
    }

    #[test]
    fn stepper_base_prefers_valid_draft_and_falls_back_to_mark() {
        assert_eq!(stepper_base("25", None, 0), Amount::whole(25));
        assert_eq!(
            stepper_base("٢٥", Some(Mark::Count(Amount::whole(4))), 0),
            Amount::whole(25)
        );
        assert_eq!(
            stepper_base("", Some(Mark::Count(Amount::whole(12))), 0),
            Amount::whole(12)
        );
        assert_eq!(
            stepper_base("bad", Some(Mark::Count(Amount::whole(12))), 0),
            Amount::whole(12)
        );
        assert_eq!(stepper_base("", None, 0), Amount::whole(0));
    }

    #[test]
    fn next_stepper_count_ignores_negative_steps_on_unmarked_empty_draft() {
        assert_eq!(next_stepper_count(None, "", -1, 0), None);
        assert_eq!(next_stepper_count(None, "", -10, 0), None);
        assert_eq!(next_stepper_count(None, "   ", -1, 0), None);
        assert_eq!(next_stepper_count(None, "", 1, 0), Some(Amount::whole(1)));
        assert_eq!(next_stepper_count(None, "", 10, 0), Some(Amount::whole(10)));
        assert_eq!(next_stepper_count(None, "5", -1, 0), Some(Amount::whole(4)));
        assert_eq!(
            next_stepper_count(Some(Mark::Count(Amount::whole(0))), "", -1, 0),
            Some(Amount::whole(0))
        );
        assert_eq!(
            next_stepper_count(Some(Mark::Count(Amount::whole(5))), "", -10, 0),
            Some(Amount::whole(0))
        );
        assert_eq!(
            next_stepper_count(Some(Mark::Count(Amount::whole(5))), "5", -10, 0),
            Some(Amount::whole(0))
        );
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Fixture {
        Empty,
        Filled,
        OpenStepper,
        PagesStepper,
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
                    rsx! { CountEntry { deed_id: DeedId(7), mark: None, target: Amount::whole(100) } }
                }
                Fixture::Filled => {
                    rsx! { CountEntry { deed_id: DeedId(7), mark: Some(Mark::Count(Amount::whole(12))), target: Amount::whole(100) } }
                }
                Fixture::OpenStepper => rsx! {
                    CountStepper {
                        deed_id: DeedId(3),
                        target: Amount::whole(33),
                        draft: "10".to_owned(),
                        read_only: false,
                        on_input: |_| {},
                        on_step: |_| {},
                        on_preset: |_| {},
                        on_save: |_| {},
                        on_cancel: |_| {},
                    }
                },
                Fixture::PagesStepper => rsx! {
                    CountStepper {
                        deed_id: DeedId(3),
                        target: Amount::whole(1),
                        draft: String::new(),
                        places: 2,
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
            let mut apply = move |next: Amount| {
                mark.set(Some(Mark::Count(next)));
                draft.set(next.to_string());
            };
            use_hook(move || {
                for delta in [10, 1, -1, -10] {
                    let current_mark = *mark.peek();
                    step_draft_signal(current_mark, draft, delta, 0, &mut apply);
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

    #[test]
    fn half_of_a_pages_target_keeps_the_fraction() {
        assert_eq!(half_target(Amount::whole(1), 2), hundredths(50));
        assert_eq!(half_target(hundredths(2050), 2), hundredths(1025));
        // A whole unit still rounds up to a whole number.
        assert_eq!(half_target(hundredths(2050), 0), Amount::whole(11));
    }

    #[test]
    fn quick_steps_start_from_a_typed_decimal() {
        assert_eq!(
            next_stepper_count(None, "٢٠٫٥", 1, 2),
            Some(hundredths(2150))
        );
        assert_eq!(stepper_base("6.5", None, 0), Amount::ZERO);
    }

    #[test]
    fn a_pages_count_box_is_a_text_field_with_a_decimal_pad() {
        let pages = render_in_app("en", Fixture::PagesStepper);
        assert!(pages.contains("type=\"text\""), "{pages}");
        assert!(pages.contains("inputmode=\"decimal\""), "{pages}");
        // A number field with a step would refuse 20.5.
        assert!(!pages.contains("step=\"1\""), "{pages}");
        assert!(pages.contains("Set count to half, 0.5"), "{pages}");

        let whole = render_in_app("en", Fixture::OpenStepper);
        assert!(whole.contains("type=\"number\""), "{whole}");
        assert!(whole.contains("inputmode=\"numeric\""), "{whole}");
    }

    fn hundredths(value: u64) -> Amount {
        Amount::from_hundredths(value).unwrap_or_else(|| unreachable!())
    }

    /// A deed counted toward `target` pages, with `mark` on its only day.
    #[allow(clippy::unwrap_used)]
    fn pages_app(target: Amount, mark: Mark) -> AppState {
        use werdy_core::{CategoryKey, Deed, DeedRule, MarkEntry, Schedule, SlotKey, Target};
        use werdy_store::OwnerData;

        let day = WerdyDay::new(2026, 12, 9).unwrap();
        let store = MemoryStore::default();
        let mut records = OwnerData::default();
        records.deeds.push(Deed::new(
            DeedId(1),
            day,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: Some(Target::new(target, "pages").unwrap()),
                category: CategoryKey::new("quran"),
                slot: SlotKey::new("fajr"),
            },
        ));
        records.set_mark(DeedId(1), day, Some(MarkEntry::new(mark, day)), 1);
        store.save(&records).unwrap();
        AppState::start(&store, day, vec![SlotKey::new("fajr")])
    }

    #[test]
    fn a_decimal_count_reads_with_the_mark_of_the_digits_setting() {
        #[component]
        fn Root(language: &'static str) -> Element {
            use_context_provider(|| Rc::new(crate::i18n::Texts::load()));
            let store = use_signal(|| Rc::new(MemoryStore::default()) as Rc<dyn Store>);
            let state = use_signal(|| {
                let mut app = pages_app(Amount::whole(20), Mark::Done);
                app.data.settings.language = language.into();
                app.data.settings.digits = if language == "ar" {
                    werdy_store::Digits::ArabicIndic
                } else {
                    werdy_store::Digits::Western
                };
                app
            });
            use_context_provider(|| state);
            use_context_provider(|| Actions::new(state, store));
            let mark = Some(Mark::Count(hundredths(550)));
            rsx! {
                CountTag { deed_id: DeedId(1), mark, target: Amount::whole(20) }
                CountEntry { deed_id: DeedId(1), mark, target: Amount::whole(20) }
            }
        }
        for (language, tag, face) in [("en", "5.5 of 20", ">5.5<"), ("ar", "٥٫٥ من ٢٠", ">٥٫٥<")]
        {
            let mut dom = VirtualDom::new_with_props(Root, RootProps { language });
            dom.rebuild_in_place();
            let html = dioxus_ssr::render(&dom).replace(['\u{2068}', '\u{2069}'], "");
            assert!(html.contains(tag), "{html}");
            assert!(html.contains(face), "{html}");
        }
    }

    #[test]
    fn an_unchanged_decimal_in_the_count_box_survives_saving() {
        let mut app = pages_app(Amount::whole(20), Mark::Count(hundredths(550)));
        let before = app.data.marks.clone();

        assert!(app.type_count(DeedId(1), " 5.5 "));
        assert_eq!(app.data.marks, before);

        assert!(app.type_count(DeedId(1), "6.5"));
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(hundredths(650))));
        assert!(app.type_count(DeedId(1), "6"));
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(Amount::whole(6))));
    }

    #[test]
    fn quick_steps_keep_the_fraction_of_a_decimal_count() {
        let mut app = pages_app(Amount::whole(20), Mark::Count(hundredths(150)));
        let step = |app: &mut AppState, draft: &str, delta| {
            let next = next_stepper_count(app.mark(DeedId(1)), draft, delta, 0)
                .unwrap_or_else(|| unreachable!());
            apply_stepper_count(app, DeedId(1), next)
        };

        let (mark, draft) = step(&mut app, "1.5", -1);
        assert_eq!(
            (mark, draft.as_str()),
            (Some(Mark::Count(hundredths(50))), "0.5")
        );
        let (mark, draft) = step(&mut app, &draft, 10);
        assert_eq!(
            (mark, draft.as_str()),
            (Some(Mark::Count(hundredths(1050))), "10.5")
        );
        // Minus down to nothing records a miss, as minus from one does.
        let (mark, draft) = step(&mut app, &draft, -10);
        assert_eq!(mark, Some(Mark::Count(hundredths(50))));
        let (mark, draft) = step(&mut app, &draft, -1);
        assert_eq!(
            (mark, draft.as_str()),
            (Some(Mark::Count(Amount::ZERO)), "0")
        );
    }

    #[test]
    fn a_decimal_target_is_done_only_once_reached() {
        let target = hundredths(2050);
        assert_eq!(
            count_kind(Some(Mark::Count(Amount::whole(20))), target),
            "partial"
        );
        assert_eq!(count_kind(Some(Mark::Count(target)), target), "done");

        let mut app = pages_app(target, Mark::Count(Amount::whole(20)));
        app.tap_counted(DeedId(1), Tap::Done, target);
        assert_eq!(app.mark(DeedId(1)), Some(Mark::Count(target)));
    }
}
