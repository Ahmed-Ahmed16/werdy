//! Page helpers: scrolling, dialogs, focus, layout and change watching,
//! moved out of `platform.rs` (#450).

use super::*;

/// Scrolls a visible time slot into view in the browser.
pub fn scroll_slot(slot: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(&format!("slot-{slot}"));
        let _ =
            dioxus::document::eval(&format!("document.getElementById({id})?.scrollIntoView();"));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(&format!("slot-{slot}")))
    {
        element.scroll_into_view();
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = slot;
}

/// Brings the current chip into view without moving the page down to the strip.
pub fn reveal_current_chip() {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let _ = dioxus::document::eval(
        r#"
        const strip = document.querySelector(".slot-strip");
        const chip = strip?.querySelector('[data-current="true"]');
        if (chip) {
            const viewport = strip.getBoundingClientRect();
            const bounds = chip.getBoundingClientRect();
            if (bounds.left < viewport.left) {
                strip.scrollBy(bounds.left - viewport.left, 0);
            } else if (bounds.right > viewport.right) {
                strip.scrollBy(bounds.right - viewport.right, 0);
            }
        }
        "#,
    );
}

/// Brings a deed's row up under the sticky bar and its heading, gives it the
/// focus and lets it flash once, so the eye finds it (decision 0082).
pub fn jump_to_deed(deed: werdy_core::DeedId) {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    let _ = dioxus::document::eval(&format!(
        r#"
        const row = document.querySelector('[aria-labelledby="deed-name-{}"]');
        if (row) {{
            // A section still closing scrolls the page too, which would stop a
            // smooth scroll halfway.
            const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches
                || document.querySelector('.slot[data-folding="true"]');
            row.setAttribute("tabindex", "-1");
            row.focus({{ preventScroll: true }});
            row.scrollIntoView({{ block: "start", behavior: still ? "auto" : "smooth" }});
            row.classList.remove("deed-row-found");
            void row.offsetWidth;
            row.classList.add("deed-row-found");
        }}
        "#,
        deed.0
    ));
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = deed;
}

const FOLD_SLOT_JS: &str = include_str!("../ui/fold-slot.js");

/// Closes the rows of a finished section over a moment (`fold-slot.js`). True
/// once they are closed, false when the section was opened again meanwhile.
pub async fn fold_slot(slot: &str) -> bool {
    let id = crate::ui::js_string(&format!("slot-{slot}"));
    let script = format!("const slotId = {id};\n{FOLD_SLOT_JS}");
    // With no page to run it there is nothing to wait for.
    dioxus::document::eval(&script)
        .join::<bool>()
        .await
        .unwrap_or(true)
}

/// Restores the top after a new screen has rendered its content.
pub fn scroll_to_top() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "try { requestAnimationFrame(() => window.scrollTo(0, 0)); }
         catch (_) { window.scrollTo(0, 0); }",
    );
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        use wasm_bindgen::JsCast;

        let scrolling_window = window.clone();
        let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
            scrolling_window.scroll_to_with_x_and_y(0.0, 0.0);
        });
        if window
            .request_animation_frame(callback.unchecked_ref())
            .is_err()
        {
            window.scroll_to_with_x_and_y(0.0, 0.0);
        }
    }
}

/// Opens the browser's modal dialog.
pub fn open_note_dialog() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "const dialog = document.getElementById('note-dialog');
         if (dialog instanceof HTMLDialogElement) {
             try {
                 dialog.showModal();
                 (document.querySelector('#note-picker input') || document.getElementById('note-text'))?.focus();
             } catch (error) { console.error(error); }
         }",
    );
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        if let Some(dialog) = note_dialog() {
            match dialog.show_modal() {
                Ok(()) => {
                    if let Ok(Some(first)) = dialog.query_selector("#note-picker input")
                        && let Some(input) = first.dyn_ref::<web_sys::HtmlElement>()
                    {
                        let _ = input.focus();
                    } else {
                        focus_element("note-text");
                    }
                }
                Err(error) => web_sys::console::error_1(&error),
            }
        }
    }
}

/// Closes the modal so the Note button can receive focus again.
pub fn close_note_dialog() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "const dialog = document.getElementById('note-dialog');
         if (dialog instanceof HTMLDialogElement) { dialog.close(); }",
    );
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(dialog) = note_dialog() {
            dialog.close();
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) fn note_dialog() -> Option<web_sys::HtmlDialogElement> {
    dialog_by_id("note-dialog")
}

#[cfg(target_arch = "wasm32")]
pub(super) fn dialog_by_id(id: &str) -> Option<web_sys::HtmlDialogElement> {
    use wasm_bindgen::JsCast;

    web_sys::window()?
        .document()?
        .get_element_by_id(id)?
        .dyn_into::<web_sys::HtmlDialogElement>()
        .ok()
}

/// Opens a page `<dialog>` as a modal, so the page behind it takes no
/// clicks, keys or screen reader focus until it closes.
pub fn show_modal(id: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(id);
        let _ = dioxus::document::eval(&format!(
            "const dialog = document.getElementById({id});
             if (dialog instanceof HTMLDialogElement && !dialog.open) {{
                 try {{ dialog.showModal(); }} catch (error) {{ console.error(error); }}
             }}"
        ));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(dialog) = dialog_by_id(id)
        && !dialog.open()
        && let Err(error) = dialog.show_modal()
    {
        web_sys::console::error_1(&error);
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = id;
}

/// Closes a modal opened with `show_modal`.
pub fn close_modal(id: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(id);
        let _ = dioxus::document::eval(&format!(
            "const dialog = document.getElementById({id});
             if (dialog instanceof HTMLDialogElement) {{ dialog.close(); }}"
        ));
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(dialog) = dialog_by_id(id) {
        dialog.close();
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = id;
}

#[cfg(target_arch = "wasm32")]
thread_local! {
    static FOCUS_RETURN: std::cell::RefCell<Option<web_sys::HtmlElement>> =
        const { std::cell::RefCell::new(None) };
}

/// Remembers the control that has focus before a modal takes it.
pub fn remember_focus() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval(
        "window.werdyFocusReturn = document.activeElement === document.body ? null : document.activeElement;",
    );
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        let document = web_sys::window().and_then(|window| window.document());
        let body = document.as_ref().and_then(web_sys::Document::body);
        let active = document
            .and_then(|document| document.active_element())
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            .filter(|element| body.as_ref() != Some(element));
        FOCUS_RETURN.with(|slot| slot.replace(active));
    }
}

/// Drops the control remembered by `remember_focus` without focusing it.
pub fn forget_focus() {
    #[cfg(target_os = "android")]
    let _ = dioxus::document::eval("window.werdyFocusReturn = null;");
    #[cfg(target_arch = "wasm32")]
    FOCUS_RETURN.with(|slot| slot.replace(None));
}

/// Gives focus back to the control remembered by `remember_focus`. When
/// that control has left the page, focus goes to the element with id
/// `fallback`, so keyboard users never land at the top of the page.
pub fn restore_focus(fallback: &str) {
    #[cfg(target_os = "android")]
    {
        let fallback = crate::ui::js_string(fallback);
        let _ = dioxus::document::eval(&format!(
            "const back = window.werdyFocusReturn;
             window.werdyFocusReturn = null;
             if (back && back.isConnected) {{ back.focus(); }}
             else {{ document.getElementById({fallback})?.focus(); }}"
        ));
    }
    #[cfg(target_arch = "wasm32")]
    {
        let back = FOCUS_RETURN.with(|slot| slot.take());
        match back {
            Some(element) if element.is_connected() => {
                let _ = element.focus();
            }
            _ => focus_element(fallback),
        }
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = fallback;
}

/// Focuses a page control after modal state changes.
pub fn focus_element(id: &str) {
    #[cfg(target_os = "android")]
    {
        let id = crate::ui::js_string(id);
        let _ = dioxus::document::eval(&format!("document.getElementById({id})?.focus();"));
    }
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;

        if let Some(element) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| document.get_element_by_id(id))
            .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = element.focus();
        }
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    let _ = id;
}

#[cfg(target_arch = "wasm32")]
pub use web::WatchHandle;

#[cfg(target_os = "android")]
pub use android::WatchHandle;

#[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
pub struct WatchHandle;

/// Matches the width where the week card becomes visible.
#[cfg(any(target_arch = "wasm32", target_os = "android", test))]
pub(super) fn week_card_visible_at(width: f64) -> bool {
    width >= 840.0
}

/// Reads current width for the week card.
pub fn wide_layout() -> bool {
    #[cfg(target_os = "android")]
    {
        android::wide_layout()
    }
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.inner_width().ok())
            .and_then(|width| width.as_f64())
            .is_some_and(week_card_visible_at)
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        false
    }
}

/// Watches for a new day, saved changes, and viewport resize.
pub fn watch_changes(
    mode: DataMode,
    on_clock: impl FnMut() + 'static,
    on_storage: impl FnMut() + 'static,
    on_resize: impl FnMut() + 'static,
) -> WatchHandle {
    #[cfg(target_arch = "wasm32")]
    {
        web::watch_changes(mode.key(), on_clock, on_storage, on_resize)
    }
    #[cfg(target_os = "android")]
    {
        let _ = (mode, on_storage);
        android::watch_changes(on_clock, on_resize)
    }
    #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
    {
        let _ = (mode, on_clock, on_storage, on_resize);
        WatchHandle
    }
}
