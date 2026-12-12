//! The sheet that rises over a screen: a shade behind it, then the panel.

use dioxus::prelude::*;

/// A modal sheet. A tap on the shade closes it, and so does Escape while
/// focus is in the panel. Escape also stops there, so the screen behind
/// does not act on it too. This is the key handling of the note dialog.
///
/// `class` styles the panel. Name it with `label`, or with `labelled_by`,
/// the id of its own heading. `draft` marks a panel that holds typing, so
/// a reminder tap does not open over it.
#[component]
pub(super) fn ModalSheet(
    class: String,
    #[props(default)] label: Option<String>,
    #[props(default)] labelled_by: Option<String>,
    #[props(default)] draft: bool,
    on_close: EventHandler<()>,
    children: Element,
) -> Element {
    rsx! {
        div { class: "support-backdrop", onclick: move |_| on_close.call(()) }
        div {
            class: "{class}",
            "data-reminder-draft": draft.then_some("true"),
            role: "dialog",
            aria_modal: "true",
            aria_label: label,
            aria_labelledby: labelled_by,
            onkeydown: move |event: KeyboardEvent| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    on_close.call(());
                }
            },
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use dioxus::prelude::*;

    fn rendered(root: fn() -> Element) -> String {
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    #[test]
    fn a_named_draft_sheet_is_a_modal_dialog_over_a_shade() {
        let html = rendered(|| {
            rsx! {
                super::ModalSheet { class: "support-sheet", label: "Follow", draft: true, on_close: |_| {},
                    p { "inside" }
                }
            }
        });
        assert_eq!(
            html,
            concat!(
                "<div class=\"support-backdrop\"></div>",
                "<div class=\"support-sheet\" data-reminder-draft=\"true\" role=\"dialog\"",
                " aria-modal=\"true\" aria-label=\"Follow\"><p>inside</p></div>",
            )
        );
    }

    #[test]
    fn a_sheet_can_take_its_name_from_its_heading() {
        let html = rendered(|| {
            rsx! {
                super::ModalSheet { class: "support-sheet streak-intro", labelled_by: "intro-title", on_close: |_| {},
                    h2 { id: "intro-title", "Intro" }
                }
            }
        });
        assert!(html.contains("aria-labelledby=\"intro-title\""), "{html}");
        assert!(!html.contains("aria-label="), "{html}");
        assert!(!html.contains("data-reminder-draft"), "{html}");
    }
}
