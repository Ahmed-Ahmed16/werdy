//! A list: every dhikr with its circle, the finished panel after the last
//! needed one, and the dock with Undo and Continue.

use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use super::finished::FinishedPanel;
use super::{
    ReaderProp, TOP_ID, UNDO_ID, Words, jump_script, line_id, part_id, part_name, row_id, times,
    words,
};
use crate::adhkar::{self, Part};
use crate::ui::context::use_i18n;
use crate::ui::icons::{BeyondCheck, CheckIcon, LineIcon, line};

#[component]
pub(super) fn DhikrList(reader: ReaderProp) -> Element {
    let ReaderProp(reader) = reader;
    let i18n = use_i18n();
    let data = reader.data;
    let progress = reader.progress();
    let order = reader.order();
    let shown = adhkar::shown(&data.hundreds, reader.list);
    let tashkil = reader.reading.read().tashkil(data);
    let finished = progress.is_finished(&order);
    // The panel sits after the last needed dhikr.
    let panel_after = order.iter().rposition(|dhikr| dhikr.required);
    let (read, total) = progress.read_and_total(&order);
    let jump = reader.jump;
    // The list may not be on the page yet when the jump is set.
    let mut mounted = use_signal(|| false);
    use_effect(move || {
        let jump = jump.read().clone();
        if mounted() && !(jump.to.is_empty() && jump.focus.is_none()) {
            document::eval(&jump_script(&jump));
        }
    });

    let here = reader.here();
    let can_check_all = reader
        .check_all_lines(here)
        .iter()
        .any(|dhikr| !progress.is_read(dhikr));
    let next = progress
        .resume(&order)
        .map(|key| adhkar::part_of(&data.hundreds, reader.list, key));
    let go = {
        let word = i18n.t(if progress.can_undo() {
            "adhkar-continue"
        } else {
            "adhkar-start"
        });
        let rest = if next == Some(Part::Hundreds) {
            i18n.t("adhkar-hundreds")
        } else {
            i18n.t_with("adhkar-left", &[("count", FluentValue::from(total - read))])
        };
        format!("{word} · {rest}")
    };

    rsx! {
        div { class: "adhkar-scroll", onmounted: move |_| mounted.set(true),
            p { class: "adhkar-hint", id: TOP_ID, {i18n.t("adhkar-hint")} }
            for (index, ((part, dhikr), line)) in shown.iter().zip(&order).enumerate() {
                {
                    let read = progress.is_read(line);
                    let beyond = progress.is_beyond(line);
                    let count = progress.count(line);
                    let Words {
                        name,
                        text,
                        name_only,
                    } = words(dhikr, tashkil);
                    // The hundreds count from one again; the groups count on.
                    let hundred = *part == Part::Hundreds;
                    let number = shown[..=index]
                        .iter()
                        .filter(|(at, _)| (*at == Part::Hundreds) == hundred)
                        .count();
                    let label = i18n.t_with(
                        "adhkar-dhikr",
                        &[
                            ("number", FluentValue::from(number)),
                            ("text", FluentValue::from(name.clone().unwrap_or_else(|| text.clone()))),
                        ],
                    );
                    // A part's heading sits above its first dhikr.
                    let heading = (index == 0 || shown[index - 1].0 != *part)
                        .then(|| (part_id(*part), part_name(&i18n, reader.list, *part)));
                    let mut detail = times(&i18n, line.target);
                    if name_only {
                        detail = format!("{detail} · {}", i18n.t("adhkar-name-only"));
                    }
                    if beyond {
                        let said = progress.total(line);
                        detail = format!(
                            "{detail} · {}",
                            i18n.t_with("adhkar-said", &[("count", FluentValue::from(said))])
                        );
                    }
                    let (check_key, open_key) = (dhikr.key.clone(), dhikr.key.clone());
                    rsx! {
                        Fragment { key: "{dhikr.key}",
                            if let Some((id, name)) = heading {
                                h2 { class: "adhkar-section", id: "{id}", "{name}" }
                            }
                            div {
                                class: "adhkar-row",
                                id: row_id(&dhikr.key),
                                "data-read": if read { "true" } else { "false" },
                                "data-beyond": if beyond { "true" } else { "false" },
                                button {
                                    r#type: "button",
                                    class: "adhkar-circle",
                                    aria_pressed: if read { "true" } else { "false" },
                                    aria_label: "{label}",
                                    onclick: move |_| reader.check(&check_key),
                                    if beyond {
                                        BeyondCheck {}
                                    } else if read {
                                        CheckIcon {}
                                    } else if line.target > 1 {
                                        span { dir: "ltr", "{count}/{line.target}" }
                                    }
                                }
                                button {
                                    r#type: "button",
                                    class: "adhkar-line",
                                    id: line_id(&dhikr.key),
                                    onclick: move |_| reader.open_counter(&open_key),
                                    if let Some(name) = &name {
                                        span { class: "adhkar-name", lang: "ar", dir: "rtl", "{name}" }
                                    }
                                    span { class: "adhkar-text", lang: "ar", dir: "rtl", "{text}" }
                                    small { "{detail}" }
                                }
                            }
                            if finished && panel_after == Some(index) {
                                FinishedPanel { reader: ReaderProp(reader) }
                            }
                        }
                    }
                }
            }
            QuranCredit {}
        }
        // Every button keeps its place: a disabled one is unseen but keeps
        // its room, so a second tap never lands on another button.
        div { class: "adhkar-dock",
            button {
                r#type: "button",
                class: "secondary-button adhkar-undo",
                id: UNDO_ID,
                disabled: !progress.can_undo(),
                onclick: move |_| reader.undo(),
                LineIcon { path: line::UNDO }
                span { {i18n.t("adhkar-undo")} }
            }
            button {
                r#type: "button",
                class: "secondary-button adhkar-all",
                disabled: !can_check_all,
                onclick: move |_| reader.check_all(here),
                {i18n.t("adhkar-check-all")}
            }
            button {
                r#type: "button",
                class: "primary-button adhkar-go",
                disabled: finished,
                onclick: move |_| {
                    let order = reader.order();
                    if let Some(key) = reader.progress().resume(&order) {
                        reader.open_counter(key);
                    }
                },
                "{go}"
            }
        }
    }
}

/// Names and links the source of the Quran words, as its licence asks.
#[component]
fn QuranCredit() -> Element {
    let i18n = use_i18n();
    let Some(credit) = adhkar::data().and_then(|data| data.quran_credit.as_ref()) else {
        return rsx! {};
    };
    let text = i18n.t_with(
        "adhkar-quran-credit",
        &[
            ("name", FluentValue::from(credit.name.as_str())),
            ("licence", FluentValue::from(credit.licence.as_str())),
        ],
    );

    rsx! {
        p { class: "quran-credit",
            a {
                href: "{credit.url}",
                target: "_blank",
                rel: "noopener noreferrer",
                ..crate::ui::settings::project_link_events(&credit.url),
                "{text}"
            }
        }
    }
}
