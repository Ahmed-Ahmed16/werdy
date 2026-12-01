//! The phone and browser Back button on Settings pages.
//!
//! A Settings page pushes one history entry, so Back (in the browser, or
//! the phone's Back, which the Android webview turns into history back)
//! returns to the Settings list instead of leaving the app. Leaving the page
//! any other way takes that entry off again, so Back never needs an extra
//! press.

use dioxus::prelude::*;

use super::context::use_actions;
use crate::state::{AppState, Screen};

/// Where Back goes from this screen, or None when it leaves the app.
pub fn back_target(screen: Screen) -> Option<Screen> {
    match screen {
        Screen::SettingsPage(_) => Some(Screen::Settings),
        _ => None,
    }
}

/// What the history needs after the screen changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryStep {
    Push,
    Pop,
    Nothing,
}

/// Whether our entry is on the history, and how many Back events are our
/// own pops still to arrive.
#[derive(Clone, Copy, Debug, Default)]
pub struct BackHistory {
    pushed: bool,
    own_pops: u32,
}

impl BackHistory {
    /// The screen changed: push an entry for a page that has Back, or take
    /// ours off when the page was left another way.
    pub fn on_screen(&mut self, screen: Screen) -> HistoryStep {
        match (back_target(screen).is_some(), self.pushed) {
            (true, false) => {
                self.pushed = true;
                HistoryStep::Push
            }
            (false, true) => {
                self.pushed = false;
                self.own_pops = self.own_pops.saturating_add(1);
                HistoryStep::Pop
            }
            _ => HistoryStep::Nothing,
        }
    }

    /// A Back event arrived. Our own pops move nothing; a real Back leaves
    /// the page.
    pub fn on_popstate(&mut self, screen: Screen) -> Option<Screen> {
        if self.own_pops > 0 {
            self.own_pops -= 1;
            return None;
        }
        self.pushed = false;
        back_target(screen)
    }
}

const LISTEN: &str = r#"
    const back = () => dioxus.send(true);
    window.addEventListener('popstate', back);
    try {
        await dioxus.recv();
    } finally {
        window.removeEventListener('popstate', back);
    }
"#;

/// Connects Back to the screen. Call once, in the shell.
pub fn use_back_button() {
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let mut history = use_signal(BackHistory::default);
    use_hook(move || {
        spawn(async move {
            let mut listener = document::eval(LISTEN);
            while listener.recv::<bool>().await.is_ok() {
                let screen = state.peek().screen;
                if let Some(target) = history.write().on_popstate(screen) {
                    actions.view(|state| state.show_screen(target));
                }
            }
        })
    });
    use_effect(move || {
        let screen = state.read().screen;
        let script = match history.write().on_screen(screen) {
            HistoryStep::Push => "history.pushState({werdy: 'page'}, '')",
            HistoryStep::Pop => "history.back()",
            HistoryStep::Nothing => return,
        };
        let _ = document::eval(script);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Screen, SettingsPage};

    const PAGE: Screen = Screen::SettingsPage(SettingsPage::Account);

    #[test]
    fn back_on_a_settings_page_returns_to_the_settings_list() {
        assert_eq!(back_target(PAGE), Some(Screen::Settings));
        assert_eq!(back_target(Screen::Settings), None);
        assert_eq!(back_target(Screen::Sheet), None);
    }

    #[test]
    fn a_page_pushes_one_entry_and_back_returns_to_the_list() {
        let mut history = BackHistory::default();
        assert_eq!(history.on_screen(Screen::Settings), HistoryStep::Nothing);
        assert_eq!(history.on_screen(PAGE), HistoryStep::Push);
        // A render of the same page pushes nothing more.
        assert_eq!(history.on_screen(PAGE), HistoryStep::Nothing);
        assert_eq!(history.on_popstate(PAGE), Some(Screen::Settings));
        // The entry is gone already: showing the list pops nothing.
        assert_eq!(history.on_screen(Screen::Settings), HistoryStep::Nothing);
    }

    #[test]
    fn leaving_a_page_another_way_takes_its_entry_off() {
        let mut history = BackHistory::default();
        history.on_screen(PAGE);
        // The in app back arrow, or a tab in the bottom bar.
        assert_eq!(history.on_screen(Screen::Sheet), HistoryStep::Pop);
        // That pop arrives later as a Back event; it must not move anything,
        // even when a new page opened meanwhile.
        assert_eq!(history.on_screen(PAGE), HistoryStep::Push);
        assert_eq!(history.on_popstate(PAGE), None);
        // A real Back after that still works.
        assert_eq!(history.on_popstate(PAGE), Some(Screen::Settings));
    }

    #[test]
    fn back_elsewhere_does_nothing() {
        let mut history = BackHistory::default();
        assert_eq!(history.on_popstate(Screen::Sheet), None);
    }
}
