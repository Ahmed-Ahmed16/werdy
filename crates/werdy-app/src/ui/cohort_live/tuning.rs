use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_core::{DeedId, Pin, PinInfo, Weight, WerdyDay, pinned_by};

use crate::{account::runtime::AccountHandle, cohort::StudentInfo};

use super::super::{
    cohort::{CohortHandle, deed_name},
    context::{I18n, use_i18n},
    deeds::WeightChips,
    header::date_text,
};

#[derive(Clone, PartialEq)]
struct DeedTuning {
    id: DeedId,
    name: String,
    weight: Weight,
    catch_up: bool,
    weight_set_by: Option<String>,
    catch_up_set_by: Option<String>,
}

#[derive(Clone, Copy)]
enum TuneChange {
    Weight(Pin<Weight>),
    CatchUp(Pin<bool>),
}

fn attribution<T>(i18n: &I18n, mentor: Option<&str>, pin: PinInfo<T>) -> String {
    let key = if mentor == Some(pin.by.as_str()) {
        "support-tuning-you"
    } else {
        "support-tuning-other"
    };
    let date = date_text(i18n, pin.from_day);
    i18n.t_with(key, &[("date", FluentValue::from(date))])
}

#[component]
pub(in crate::ui) fn StudentTuning(student: StudentInfo, today: WerdyDay) -> Element {
    let i18n = use_i18n();
    let handle = use_context::<CohortHandle>();
    handle.subscribe();
    let disabled = handle.current_live().is_some_and(|live| {
        let live = live.borrow();
        live.busy || live.pending.is_some() || live.error == Some("support-refresh-failed")
    });
    let account = try_use_context::<AccountHandle>();
    let mentor = if handle.live.is_none() {
        Some(crate::cohort::DEMO_MENTOR_ID.to_owned())
    } else {
        account.and_then(|account| {
            account
                .0
                .account
                .borrow()
                .session
                .as_ref()
                .map(|session| session.user_id.clone())
        })
    };
    let mut deeds: Vec<_> = student
        .records
        .deeds
        .iter()
        .filter(|deed| !deed.is_archived_on(today))
        .filter_map(|deed| {
            let rule = deed.rule_on(today)?;
            let events = student
                .records
                .pin_events
                .get(&deed.id)
                .map_or(&[][..], Vec::as_slice);
            let (weight, catch_up) = pinned_by(deed.created_on(), events, today);
            let name = student.records.names.get(&deed.id).map_or_else(
                || i18n.t("deeds-name-unavailable"),
                |name| deed_name(&i18n, name),
            );
            Some(DeedTuning {
                id: deed.id,
                name,
                weight: rule.weight,
                catch_up: rule.catch_up,
                weight_set_by: weight.map(|pin| attribution(&i18n, mentor.as_deref(), pin)),
                catch_up_set_by: catch_up.map(|pin| attribution(&i18n, mentor.as_deref(), pin)),
            })
        })
        .collect();
    deeds.sort_by(|a, b| a.name.cmp(&b.name));
    let empty = deeds.is_empty();
    let save = move |(id, change)| {
        let (weight, catch_up) = match change {
            TuneChange::Weight(pin) => (Some(pin), None),
            TuneChange::CatchUp(pin) => (None, Some(pin)),
        };
        let _ = handle.change(|source| source.tune_deed(&student.id, id, today, weight, catch_up));
    };

    rsx! {
        details { class: "cohort-card cohort-tuning",
            summary { class: "cohort-card-title", {i18n.t("support-tuning-title")} }
            if empty {
                p { class: "cohort-caption", {i18n.t("support-tuning-empty")} }
            } else {
                p { class: "cohort-caption", {i18n.t("support-tuning-today")} }
                for deed in deeds {
                    DeedTuningRow { key: "{deed.id.0}", deed, disabled, on_change: save.clone() }
                }
            }
        }
    }
}

#[component]
fn DeedTuningRow(
    deed: DeedTuning,
    disabled: bool,
    on_change: EventHandler<(DeedId, TuneChange)>,
) -> Element {
    let i18n = use_i18n();
    let id = deed.id;
    let catch_up = deed.catch_up;
    let student_decides = i18n.t("support-tuning-student");
    rsx! {
        details { class: "cohort-tune-deed",
            summary { "{deed.name}" }
            div { class: "cohort-tune-controls",
                fieldset { class: "cohort-tune-field weight-field", disabled,
                    legend { {i18n.t("editor-weight")} }
                    WeightChips { weight: deed.weight, disabled,
                        on_change: move |weight| on_change.call((id, TuneChange::Weight(Pin::Set(weight)))),
                    }
                    p { class: "cohort-caption", {deed.weight_set_by.as_deref().unwrap_or(&student_decides)} }
                    if deed.weight_set_by.is_some() {
                        button { class: "text-button cohort-tune-release", r#type: "button",
                            aria_label: i18n.t("support-tuning-release-weight"),
                            onclick: move |_| on_change.call((id, TuneChange::Weight(Pin::Release))),
                            {i18n.t("support-tuning-release")}
                        }
                    }
                }
                fieldset { class: "cohort-tune-field", disabled,
                    legend { {i18n.t("editor-catch-up")} }
                    button { class: "cohort-tune-switch", r#type: "button", role: "switch",
                        aria_label: i18n.t("editor-catch-up"), aria_checked: "{catch_up}",
                        onclick: move |_| on_change.call((id, TuneChange::CatchUp(Pin::Set(!catch_up)))),
                        span { aria_hidden: "true" }
                    }
                    p { class: "cohort-caption", {deed.catch_up_set_by.as_deref().unwrap_or(&student_decides)} }
                    if deed.catch_up_set_by.is_some() {
                        button { class: "text-button cohort-tune-release", r#type: "button",
                            aria_label: i18n.t("support-tuning-release-catch-up"),
                            onclick: move |_| on_change.call((id, TuneChange::CatchUp(Pin::Release))),
                            {i18n.t("support-tuning-release")}
                        }
                    } else {
                        button { class: "text-button", r#type: "button",
                            onclick: move |_| on_change.call((id, TuneChange::CatchUp(Pin::Set(catch_up)))),
                            {i18n.t("support-tuning-pin-catch-up")}
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cohort::{CohortSource, FakeCohorts},
        state::AppState,
    };

    #[test]
    #[allow(clippy::expect_used)]
    fn mentor_can_release_one_field_and_pin_current_catch_up() {
        fn harness() -> Element {
            use_context_provider(|| std::rc::Rc::new(crate::i18n::Texts::load()));
            let today = WerdyDay::new(2026, 12, 1).expect("valid date");
            let state = use_signal(|| {
                let mut app = AppState::start(&werdy_store::MemoryStore::default(), today, vec![]);
                app.data.settings.language = "en".into();
                app
            });
            use_context_provider(|| state);
            let mut source = FakeCohorts::demo(today, true);
            let student = &source.students("cohort-1")[0];
            let deed = student.records.deeds[0].id;
            source
                .tune_deed(
                    &student.id,
                    deed,
                    today,
                    Some(Pin::Set(Weight::new(5).expect("valid weight"))),
                    None,
                )
                .expect("mentor can pin weight");
            let student = source.students("cohort-1").remove(0);
            let version = use_signal(|| 0);
            use_context_provider(|| CohortHandle::new(source, version));
            rsx! { StudentTuning { student, today } }
        }

        let mut dom = VirtualDom::new(harness);
        dom.rebuild_in_place();
        let html = dioxus_ssr::render(&dom);
        assert_eq!(html.matches("aria-label=\"Release weight\"").count(), 1);
        assert!(!html.contains("aria-label=\"Release catch up\""));
        assert!(html.contains("Set current catch up value"));
        assert!(html.contains("Set by you"));
        assert!(html.contains("the student decides"));
    }
}
