//! A modal sheet of the Quran page. Escape closes it and saves nothing.

use dioxus::prelude::*;

use crate::platform;

#[component]
pub fn Dialog(
    id: &'static str,
    title: String,
    on_close: EventHandler<()>,
    children: Element,
) -> Element {
    use_effect(move || platform::show_modal(id));
    let close = move || {
        platform::close_modal(id);
        on_close.call(());
    };

    rsx! {
        dialog {
            id,
            class: "quran-question",
            aria_labelledby: "{id}-title",
            "data-reminder-draft": "true",
            oncancel: move |event| {
                event.prevent_default();
                close();
            },
            onkeydown: move |event| {
                if event.key() == Key::Escape {
                    event.prevent_default();
                    close();
                }
            },
            h2 { id: "{id}-title", "{title}" }
            {children}
        }
    }
}
