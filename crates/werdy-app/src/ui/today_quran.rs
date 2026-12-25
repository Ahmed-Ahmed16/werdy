//! Whether the Quran tracking card shows on Today.
//!
//! Quran tracking is optional, unlike the adhkar, so the owner can hide its
//! card from Today. The Quran page, its logs and its deeds stay as they are,
//! and Settings still opens the page. Like the glass look, the choice belongs
//! to this device: it is kept in the webview's own storage, never synced, and
//! needs no server change.
//!
//! Known limit: on Android the choice is read after the first paint, so a
//! person who hid the card can see it for a moment at start.

use dioxus::prelude::*;

/// The storage key for the choice. Only the value `hidden` hides the card.
pub(crate) const TODAY_QURAN_KEY: &str = "werdy.today-quran";

/// Whether the card shows on Today.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TodayQuran {
    #[default]
    Shown,
    Hidden,
}

impl TodayQuran {
    /// The value kept in storage.
    pub fn code(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Hidden => "hidden",
        }
    }

    /// Reads a saved value. Anything but `hidden`, a missing entry included,
    /// shows the card, so a damaged entry never hides it by mistake.
    pub fn from_saved(saved: Option<&str>) -> Self {
        match saved {
            Some("hidden") => Self::Hidden,
            _ => Self::Shown,
        }
    }

    /// The choice the switch stands for.
    pub fn from_switch(on: bool) -> Self {
        if on { Self::Shown } else { Self::Hidden }
    }
}

/// The current choice, shared through the context.
#[derive(Clone, Copy)]
pub struct TodayQuranChoice {
    pub current: Signal<TodayQuran>,
    /// Whether the person used the switch since the app started.
    changed: Signal<bool>,
}

/// Provides the choice for the app, read from this device's storage.
pub fn use_today_quran_provider() -> TodayQuranChoice {
    let choice = use_context_provider(|| TodayQuranChoice {
        current: Signal::new(saved_choice()),
        changed: Signal::new(false),
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Outside the browser build the storage lives in the webview, so it is
        // read once through a script after the first paint. A person who
        // already used the switch wins over that late read.
        let TodayQuranChoice {
            mut current,
            changed,
        } = choice;
        use_effect(move || {
            spawn(async move {
                let script = format!("return localStorage.getItem(\"{TODAY_QURAN_KEY}\") ?? \"\";");
                if let Ok(value) = document::eval(&script).join::<String>().await
                    && !*changed.peek()
                {
                    current.set(TodayQuran::from_saved(Some(value.as_str())));
                }
            });
        });
    }
    choice
}

/// The choice, or shown where no provider exists (screens rendered alone in
/// tests).
pub fn current_today_quran() -> TodayQuran {
    try_consume_context::<TodayQuranChoice>()
        .map_or(TodayQuran::Shown, |choice| *choice.current.read())
}

/// Changes the choice on this device and keeps it for the next start.
pub fn set_today_quran(choice: TodayQuran) {
    if let Some(TodayQuranChoice {
        mut current,
        mut changed,
    }) = try_consume_context::<TodayQuranChoice>()
    {
        changed.set(true);
        current.set(choice);
    }
    save_choice(choice);
}

#[cfg(target_arch = "wasm32")]
fn saved_choice() -> TodayQuran {
    let saved = web_sys::window()
        .and_then(|window| window.local_storage().ok().flatten())
        .and_then(|storage| storage.get_item(TODAY_QURAN_KEY).ok().flatten());
    TodayQuran::from_saved(saved.as_deref())
}

#[cfg(not(target_arch = "wasm32"))]
fn saved_choice() -> TodayQuran {
    #[cfg(test)]
    {
        START_FOR_TESTS.with(std::cell::Cell::get)
    }
    #[cfg(not(test))]
    {
        TodayQuran::Shown
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
thread_local! {
    /// What the next app start reads as saved, in tests.
    pub(crate) static START_FOR_TESTS: std::cell::Cell<TodayQuran> =
        const { std::cell::Cell::new(TodayQuran::Shown) };
}

/// Storage can be full or off. A failure means the card shows again on the
/// next start, which loses nothing.
fn save_choice(choice: TodayQuran) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.set_item(TODAY_QURAN_KEY, choice.code());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let script = format!(
            "try {{ localStorage.setItem(\"{TODAY_QURAN_KEY}\", \"{}\"); }} catch {{}}",
            choice.code()
        );
        let _ = document::eval(&script);
    }
}

#[cfg(test)]
mod tests {
    use super::TodayQuran;

    #[test]
    fn only_hidden_hides_the_card() {
        assert_eq!(TodayQuran::from_saved(Some("hidden")), TodayQuran::Hidden);
        assert_eq!(TodayQuran::from_saved(Some("shown")), TodayQuran::Shown);
        assert_eq!(TodayQuran::from_saved(None), TodayQuran::Shown);
        assert_eq!(TodayQuran::from_saved(Some("")), TodayQuran::Shown);
        assert_eq!(TodayQuran::from_saved(Some("HIDDEN ")), TodayQuran::Shown);
    }

    #[test]
    fn codes_read_back_as_the_same_choice() {
        for choice in [TodayQuran::Shown, TodayQuran::Hidden] {
            assert_eq!(TodayQuran::from_saved(Some(choice.code())), choice);
        }
    }

    #[test]
    fn the_switch_on_means_shown() {
        assert_eq!(TodayQuran::from_switch(true), TodayQuran::Shown);
        assert_eq!(TodayQuran::from_switch(false), TodayQuran::Hidden);
    }
}
