//! Mark buttons and the count entry on a deed row.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedId, Mark};

use super::context::{use_actions, use_i18n};
use super::icons::{CheckIcon, CrossIcon, HalfIcon};
use crate::state::{Tap, is_on, is_on_counted, shown_count};

/// One mark button, drawn small inside a full finger sized tap area.
/// A second tap on a button that is on clears the mark. With a target, done
/// and missed follow ADR 0040.
#[component]
pub fn MarkButton(deed_id: DeedId, tap: Tap, mark: Option<Mark>, target: Option<u32>) -> Element {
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

    rsx! {
        button {
            disabled: super::sharing::read_only(),
            class: "mark-button",
            "data-kind": kind,
            aria_pressed: if on { "true" } else { "false" },
            aria_label: i18n.t(label_key),
            title: i18n.t(label_key),
            onclick: move |_| actions.change(|state| match target {
                Some(target) => state.tap_counted(deed_id, tap, target),
                None => state.tap(deed_id, tap),
            }),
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

/// The middle control of a counted deed: a number button that opens a field
/// to type the count (ADR 0040). It sits where partial sits on other deeds.
#[component]
pub fn CountEntry(deed_id: DeedId, mark: Option<Mark>, target: u32) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();
    let count = shown_count(mark);
    let kind = count_kind(mark, target);
    let face = if matches!(mark, Some(Mark::Count(_))) {
        i18n.num(count)
    } else {
        i18n.t("count-empty")
    };
    let mut editing = use_signal(|| false);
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
        if *editing.peek() && *opened_with.peek() != mark {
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

    rsx! {
        div { class: "count-entry", dir: i18n.language.dir(),
            if open {
                input {
                    id: "count-input-{deed_id.0}",
                    class: "count-input",
                    r#type: "number", inputmode: "numeric", min: "0", max: "{u32::MAX}", step: "1",
                    aria_label: i18n.t("count-edit"),
                    aria_describedby: "count-progress-{deed_id.0}",
                    value: "{draft}",
                    onmounted: move |_| select_count_input(deed_id),
                    oninput: move |event| {
                        typed.set(true);
                        draft.set(event.value());
                    },
                    onblur: move |_| save(),
                    onkeydown: move |event| match event.key() {
                        Key::Enter => { event.prevent_default(); save(); }
                        Key::Escape => { event.prevent_default(); editing.set(false); invalid.set(false); }
                        _ => {}
                    },
                }
            } else {
                button {
                    class: "mark-button count-button",
                    "data-kind": "partial",
                    aria_pressed: if kind == "partial" { "true" } else { "false" },
                    disabled: super::sharing::read_only(),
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

fn select_count_input(deed_id: DeedId) {
    let _ = document::eval(&format!(
        "const inputId = 'count-input-{}';\n{}",
        deed_id.0,
        include_str!("counter-input.js")
    ));
}

#[cfg(test)]
mod tests {
    use super::{Closing, closing, count_kind, field_open};
    use werdy_core::Mark;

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
}
