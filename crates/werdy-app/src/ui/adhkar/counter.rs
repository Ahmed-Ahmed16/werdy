//! The counter of one dhikr: the text, a ring of beads and Undo. A tap
//! anywhere under the header counts, and a swipe sideways moves to the
//! dhikr next to it.

use std::f64::consts::{FRAC_PI_2, TAU};

use dioxus::prelude::*;
use fluent_bundle::FluentValue;

use super::{ReaderProp, Words, times, words};
use crate::adhkar::{self, Part};
use crate::ui::context::use_i18n;
use crate::ui::icons::{CheckIcon, LineIcon, line};

/// One bead of the ring: where it sits, in percent of the ring, and how much
/// of it is filled, from 0 to 100.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bead {
    left: f64,
    top: f64,
    filled: u32,
}

/// The beads of a ring: one for each count up to `group`, then one for each
/// `group` counts.
fn beads(count: u32, target: u32, group: u32) -> Vec<Bead> {
    let each = if target > group { group.max(1) } else { 1 };
    let total = target.div_ceil(each);
    (0..total)
        .map(|index| {
            let angle = f64::from(index) / f64::from(total) * TAU - FRAC_PI_2;
            let size = each.min(target - index * each);
            let filled = count.saturating_sub(index * each).min(size);
            Bead {
                left: 50.0 + 46.0 * angle.cos(),
                top: 50.0 + 46.0 * angle.sin(),
                filled: filled * 100 / size.max(1),
            }
        })
        .collect()
}

/// How far a finger has to move sideways, in CSS pixels, to count as a
/// swipe and not a tap.
const SWIPE_PX: f64 = 48.0;

/// Whether a move of `dx`, `dy` pixels is a swipe, and if so whether it goes
/// to the next dhikr. The next dhikr comes from the side the text reads
/// towards: the left in Arabic, the right in English.
fn swipe(dx: f64, dy: f64, rtl: bool) -> Option<bool> {
    if dx.abs() < SWIPE_PX || dx.abs() < dy.abs() * 1.5 {
        return None;
    }
    Some((dx > 0.0) == rtl)
}

/// Whether an arrow key goes to the next dhikr, following the same sides as
/// a swipe.
fn arrow(key: &Key, rtl: bool) -> Option<bool> {
    match key {
        Key::ArrowLeft => Some(rtl),
        Key::ArrowRight => Some(!rtl),
        _ => None,
    }
}

#[component]
pub(super) fn Counter(reader: ReaderProp, dhikr: String) -> Element {
    let ReaderProp(reader) = reader;
    let i18n = use_i18n();
    let data = reader.data;
    let progress = reader.progress();
    let tashkil = reader.reading.read().tashkil(data);
    let found = adhkar::shown(&data.hundreds, reader.list)
        .into_iter()
        .zip(reader.order())
        .find(|((_, entry), _)| entry.key == dhikr);
    let Some(((part, entry), line)) = found else {
        return rsx! {};
    };
    let count = progress.count(&line);
    let full = progress.is_read(&line);
    let Words {
        name,
        text,
        name_only,
    } = words(entry, tashkil);
    let label = i18n.t_with(
        "adhkar-ring",
        &[
            ("count", FluentValue::from(count)),
            ("target", FluentValue::from(line.target)),
        ],
    );
    let of_target = i18n.t_with(
        "adhkar-of-target",
        &[("total", FluentValue::from(line.target))],
    );
    let number = i18n.num(count);
    let tap_key = dhikr.clone();
    let swipe_key = dhikr.clone();
    let arrow_key = dhikr.clone();
    let rtl = i18n.language.dir() == "rtl";
    // Where a press began, and whether it ended as a swipe, so the click
    // that follows it does not count.
    let mut pressed_at = use_signal(|| None::<(f64, f64)>);
    let mut swiped = use_signal(|| false);

    rsx! {
        div {
            class: "adhkar-counter",
            tabindex: "-1",
            onclick: move |_| {
                if !std::mem::replace(&mut *swiped.write(), false) {
                    reader.tap(&tap_key);
                }
            },
            // A swipe sideways moves to the dhikr next to this one, read or
            // not, so a finished dhikr never leaves the person stuck.
            onpointerdown: move |event: PointerEvent| {
                let at = event.client_coordinates();
                pressed_at.set(Some((at.x, at.y)));
                swiped.set(false);
            },
            onpointerup: move |event: PointerEvent| {
                let Some((x, y)) = pressed_at.take() else {
                    return;
                };
                let at = event.client_coordinates();
                if let Some(forward) = swipe(at.x - x, at.y - y, rtl) {
                    swiped.set(true);
                    reader.step(&swipe_key, forward);
                }
            },
            onpointercancel: move |_| pressed_at.set(None),
            // A held key counts once. The arrow keys move like a swipe.
            onkeydown: move |event: KeyboardEvent| {
                if let Some(forward) = arrow(&event.key(), rtl) {
                    event.prevent_default();
                    reader.step(&arrow_key, forward);
                    return;
                }
                if event.is_auto_repeating() && event.key() != Key::Escape {
                    event.prevent_default();
                }
            },
            for key in [dhikr.clone()] {
                div { key: "{key}", class: "adhkar-say",
                    if part == Part::Hundreds && !data.hundreds.required {
                        button {
                            r#type: "button",
                            class: "adhkar-skip",
                            // Back to the adhkar the list still needs.
                            onclick: move |event: MouseEvent| {
                                event.stop_propagation();
                                reader.show_part(reader.needed_part());
                            },
                            {i18n.t("adhkar-skip")}
                        }
                    }
                    span { class: "adhkar-times", {times(&i18n, line.target)} }
                    if let Some(name) = &name {
                        p { class: "adhkar-name", lang: "ar", dir: "rtl", "{name}" }
                    }
                    p { class: "adhkar-dhikr", lang: "ar", dir: "rtl", "{text}" }
                    if name_only {
                        p { class: "adhkar-name-only", {i18n.t("adhkar-name-only")} }
                    }
                }
            }
            div { class: "adhkar-ring-zone",
                button {
                    r#type: "button",
                    class: "adhkar-ring",
                    "data-full": if full { "true" } else { "false" },
                    id: "adhkar-ring",
                    aria_label: "{label}",
                    onmounted: move |event: MountedEvent| {
                        spawn(async move {
                            let _ = event.set_focus(true).await;
                        });
                    },
                    for (index, bead) in beads(count, line.target, data.bead_group).into_iter().enumerate() {
                        span {
                            key: "{index}",
                            class: "adhkar-bead",
                            "data-full": if bead.filled == 100 { "true" } else { "false" },
                            style: "left:{bead.left:.2}%;top:{bead.top:.2}%;--filled:{bead.filled}%",
                        }
                    }
                    if full {
                        span { class: "adhkar-number adhkar-done", aria_hidden: "true", CheckIcon {} }
                    } else {
                        for tick in [count] {
                            span {
                                key: "{tick}",
                                class: if tick > 0 { "adhkar-number adhkar-tick" } else { "adhkar-number" },
                                aria_hidden: "true",
                                "{number}"
                                small { "{of_target}" }
                            }
                        }
                    }
                }
            }
            div { class: "adhkar-actions",
                button {
                    r#type: "button",
                    class: "secondary-button adhkar-undo",
                    disabled: !progress.can_undo(),
                    onclick: move |event: MouseEvent| {
                        event.stop_propagation();
                        reader.undo();
                    },
                    LineIcon { path: line::UNDO }
                    span { {i18n.t("adhkar-undo")} }
                }
                p { class: "adhkar-tap-hint",
                    if full { {i18n.t("adhkar-swipe-hint")} } else { {i18n.t("adhkar-tap-anywhere")} }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sideways_move_is_a_swipe_towards_the_side_the_text_reads() {
        // Arabic: a finger moving right brings the next dhikr.
        assert_eq!(swipe(80.0, 5.0, true), Some(true));
        assert_eq!(swipe(-80.0, 5.0, true), Some(false));
        // English: a finger moving left brings the next dhikr.
        assert_eq!(swipe(-80.0, 5.0, false), Some(true));
        assert_eq!(swipe(80.0, 5.0, false), Some(false));
        assert_eq!(swipe(20.0, 0.0, true), None, "a small move is a tap");
        assert_eq!(
            swipe(80.0, 70.0, true),
            None,
            "a mostly upward move scrolls"
        );
        assert_eq!(arrow(&Key::ArrowLeft, true), Some(true));
        assert_eq!(arrow(&Key::ArrowLeft, false), Some(false));
        assert_eq!(arrow(&Key::Enter, false), None);
    }

    #[test]
    fn a_ring_has_a_bead_for_each_count_up_to_the_group_then_one_for_each_group() {
        let filled = |count, target| -> Vec<u32> {
            beads(count, target, 10)
                .iter()
                .map(|bead| bead.filled)
                .collect()
        };
        assert_eq!(filled(1, 3), [100, 0, 0]);
        assert_eq!(filled(10, 10), [100; 10]);
        assert_eq!(filled(25, 100)[..4], [100, 100, 50, 0]);
        assert_eq!(filled(12, 15), [100, 40], "the last group is short");
        assert_eq!(filled(0, 1), [0]);
        let first = beads(0, 4, 10)[0];
        assert!((first.left - 50.0).abs() < 0.001 && (first.top - 4.0).abs() < 0.001);
    }
}
