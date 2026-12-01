//! The phone and browser Back button on Settings pages.
//!
//! A Settings page pushes one history entry, so Back (in the browser, or
//! the phone's Back, which the Android webview turns into history back)
//! returns to the Settings list instead of leaving the app. Leaving the page
//! any other way takes that entry off again, so Back never needs an extra
//! press.

use dioxus::prelude::*;

use super::context::use_actions;
use crate::state::{AppState, Screen, SettingsPage};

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
    Push(SettingsPage),
    Pop,
    Nothing,
}

/// Tracks the extra history entry while a Settings page is open.
#[derive(Clone, Copy, Debug, Default)]
pub struct BackHistory {
    pushed: bool,
    pop_pending: bool,
}

impl BackHistory {
    pub fn on_screen(&mut self, screen: Screen) -> HistoryStep {
        // history.back() completes later. Pushing before popstate would
        // let the browser land behind the newly opened page.
        if self.pop_pending {
            return HistoryStep::Nothing;
        }
        match (screen, self.pushed) {
            (Screen::SettingsPage(page), false) => {
                self.pushed = true;
                HistoryStep::Push(page)
            }
            (Screen::SettingsPage(_), true) | (_, false) => HistoryStep::Nothing,
            (_, true) => {
                self.pushed = false;
                self.pop_pending = true;
                HistoryStep::Pop
            }
        }
    }

    pub fn on_popstate(&mut self, screen: Screen, page: Option<SettingsPage>) -> Option<Screen> {
        let our_back = std::mem::take(&mut self.pop_pending);
        self.pushed = page.is_some();
        if let Some(page) = page {
            // Browser Forward revisits a Settings entry.
            Some(Screen::SettingsPage(page))
        } else if our_back {
            None
        } else {
            back_target(screen)
        }
    }
}

impl HistoryStep {
    fn apply(self) {
        match self {
            Self::Push(page) => {
                if let Ok(page) = serde_json::to_string(&page) {
                    let _ = document::eval(&format!(
                        "history.pushState({{werdySettings: {page}}}, '')"
                    ));
                }
            }
            Self::Pop => {
                let _ = document::eval("history.back()");
            }
            Self::Nothing => {}
        }
    }
}

const LISTEN: &str = r#"
    const back = event => dioxus.send(event.state?.werdySettings ?? null);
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
    let mut listener = use_hook(|| document::eval(LISTEN));
    use_drop(move || {
        let _ = listener.send(());
    });
    use_hook(move || {
        spawn(async move {
            while let Ok(entry) = listener.recv::<serde_json::Value>().await {
                let page = serde_json::from_value::<SettingsPage>(entry).ok();
                let screen = state.peek().screen;
                let target = history.write().on_popstate(screen, page);
                if let Some(target) = target {
                    actions.view(|state| state.show_screen(target));
                } else {
                    history.write().on_screen(screen).apply();
                }
            }
        })
    });
    use_effect(move || {
        let screen = state.read().screen;
        history.write().on_screen(screen).apply();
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
        assert_eq!(
            history.on_screen(PAGE),
            HistoryStep::Push(SettingsPage::Account)
        );
        // A render of the same page pushes nothing more.
        assert_eq!(history.on_screen(PAGE), HistoryStep::Nothing);
        assert_eq!(history.on_popstate(PAGE, None), Some(Screen::Settings));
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
        assert_eq!(history.on_screen(PAGE), HistoryStep::Nothing);
        assert_eq!(history.on_popstate(PAGE, None), None);
        assert_eq!(
            history.on_screen(PAGE),
            HistoryStep::Push(SettingsPage::Account)
        );
        // A real Back after that still works.
        assert_eq!(history.on_popstate(PAGE, None), Some(Screen::Settings));
    }

    #[test]
    fn forward_restores_the_page_without_pushing_another_entry() {
        let mut history = BackHistory::default();
        history.on_screen(PAGE);
        history.on_popstate(PAGE, None);
        assert_eq!(
            history.on_popstate(Screen::Settings, Some(SettingsPage::Account)),
            Some(PAGE)
        );
        assert_eq!(history.on_screen(PAGE), HistoryStep::Nothing);
        assert_eq!(history.on_popstate(PAGE, None), Some(Screen::Settings));
    }

    #[test]
    fn back_elsewhere_does_nothing() {
        let mut history = BackHistory::default();
        assert_eq!(history.on_popstate(Screen::Sheet, None), None);
    }
}
