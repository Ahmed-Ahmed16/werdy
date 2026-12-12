//! The glass look of the app chrome (issue 383).
//!
//! The bottom bar, the side rail, the first run footer and the sheets can be frosted
//! glass or solid. Glass is the default. The choice belongs to this device,
//! not to the account: glass costs a blur on every frame, and an older phone
//! may want it off while a newer one keeps it. So it is kept in the webview's
//! own storage, never synced, and needs no server change.
//!
//! The styles read one attribute on the app root, `data-surface`, and draw
//! glass only where the browser supports `backdrop-filter`. Everywhere else
//! the chrome stays solid whatever the setting says, and the switch hides.
//!
//! Known limit: on Android the choice is read after the first paint, so a
//! person who picked solid sees glass for a moment at start.

use dioxus::prelude::*;

/// The storage key for the choice. Only the value `solid` turns glass off.
pub(crate) const SURFACE_KEY: &str = "werdy.surface";

/// The two looks of the app chrome.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Surface {
    #[default]
    Glass,
    Solid,
}

impl Surface {
    /// The `data-surface` value the styles read.
    pub fn code(self) -> &'static str {
        match self {
            Self::Glass => "glass",
            Self::Solid => "solid",
        }
    }

    /// Reads a saved value. Anything but `solid`, a missing entry included,
    /// is glass, so a damaged entry never hides the default look.
    pub fn from_saved(saved: Option<&str>) -> Self {
        match saved {
            Some("solid") => Self::Solid,
            _ => Self::Glass,
        }
    }
}

/// The current look, shared through the context.
#[derive(Clone, Copy)]
pub struct SurfaceChoice {
    pub current: Signal<Surface>,
    /// Whether the person used the switch since the app started.
    changed: Signal<bool>,
}

/// Provides the look for the app, read from this device's storage.
pub fn use_surface_provider() -> SurfaceChoice {
    let choice = use_context_provider(|| SurfaceChoice {
        current: Signal::new(saved_surface()),
        changed: Signal::new(false),
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Outside the browser build the storage lives in the webview, so it is
        // read once through a script after the first paint. A person who
        // already used the switch wins over that late read.
        let SurfaceChoice {
            mut current,
            changed,
        } = choice;
        use_effect(move || {
            spawn(async move {
                let script = format!("return localStorage.getItem(\"{SURFACE_KEY}\") ?? \"\";");
                if let Ok(value) = document::eval(&script).join::<String>().await
                    && !*changed.peek()
                {
                    current.set(Surface::from_saved(Some(value.as_str())));
                }
            });
        });
    }
    choice
}

/// The look, or glass where no provider exists (screens rendered alone in
/// tests).
pub fn current_surface() -> Surface {
    try_consume_context::<SurfaceChoice>().map_or(Surface::Glass, |choice| *choice.current.read())
}

/// Changes the look on this device and keeps it for the next start.
pub fn set_surface(surface: Surface) {
    if let Some(SurfaceChoice {
        mut current,
        mut changed,
    }) = try_consume_context::<SurfaceChoice>()
    {
        changed.set(true);
        current.set(surface);
    }
    save_surface(surface);
}

#[cfg(target_arch = "wasm32")]
fn saved_surface() -> Surface {
    let saved = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(SURFACE_KEY).ok().flatten());
    Surface::from_saved(saved.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
fn saved_surface() -> Surface {
    Surface::Glass
}

/// Storage can be full or off. The look is only a nicety, so a failure means
/// the default shows again on the next start.
fn save_surface(surface: Surface) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.set_item(SURFACE_KEY, surface.code());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let script = format!(
            "try {{ localStorage.setItem(\"{SURFACE_KEY}\", \"{}\"); }} catch {{}}",
            surface.code()
        );
        let _ = document::eval(&script);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_solid_turns_glass_off() {
        assert_eq!(Surface::from_saved(Some("solid")), Surface::Solid);
        assert_eq!(Surface::from_saved(Some("glass")), Surface::Glass);
        assert_eq!(Surface::from_saved(None), Surface::Glass);
        assert_eq!(Surface::from_saved(Some("")), Surface::Glass);
        assert_eq!(Surface::from_saved(Some("SOLID ")), Surface::Glass);
    }

    #[test]
    fn codes_match_the_style_attribute() {
        assert_eq!(Surface::Glass.code(), "glass");
        assert_eq!(Surface::Solid.code(), "solid");
        let css = include_str!("../../assets/app.css");
        assert!(css.contains(r#".werdy-root:not([data-surface="solid"])"#));
    }
}
