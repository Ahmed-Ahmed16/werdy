//! Navigation rail and phone tabs. Both draw the same items from
//! [`nav_items`], each an icon with a short word under it.

use dioxus::prelude::*;

use super::context::{use_actions, use_i18n};
use super::icons::{LineIcon, line};
use crate::state::{AppState, Screen};

/// One place the navigation can open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NavItem {
    pub screen: Screen,
    /// Locale key of the short word under the icon.
    pub label: &'static str,
    /// Path for [`LineIcon`].
    pub icon: &'static str,
}

impl NavItem {
    /// Whether this item marks the open screen. The deed editor belongs to
    /// My deeds.
    pub fn is_current(&self, screen: Screen) -> bool {
        match self.screen {
            Screen::Deeds => matches!(screen, Screen::Deeds | Screen::Editor(_)),
            Screen::Settings => matches!(screen, Screen::Settings | Screen::SettingsPage(_)),
            own => own == screen,
        }
    }
}

/// The navigation items in order. Support shows only when the user has it;
/// Settings is always last.
pub fn nav_items(support: bool) -> Vec<NavItem> {
    let mut items = vec![
        NavItem {
            screen: Screen::Sheet,
            label: "nav-sheet",
            icon: line::SHEET,
        },
        NavItem {
            screen: Screen::Reports,
            label: "nav-reports",
            icon: line::CHART,
        },
        NavItem {
            screen: Screen::Deeds,
            label: "nav-deeds",
            icon: line::CHECKLIST,
        },
    ];
    if support {
        items.push(NavItem {
            screen: Screen::Support,
            label: "nav-support",
            icon: line::PEOPLE,
        });
    }
    items.push(NavItem {
        screen: Screen::Settings,
        label: "nav-settings",
        icon: line::GEAR,
    });
    items
}

/// The items for the current user and the open screen.
fn use_nav() -> (Vec<NavItem>, Screen) {
    let state = use_context::<Signal<AppState>>();
    let support = use_context::<super::cohort::CohortHandle>().has_support();
    (nav_items(support), state.read().screen)
}

/// Navigation rail, shown from the expanded breakpoint up.
#[component]
pub fn Rail() -> Element {
    let i18n = use_i18n();
    let (items, screen) = use_nav();

    rsx! {
        nav { class: "rail", aria_label: i18n.t("nav-label"),
            span { class: "rail-brand", {i18n.t("app-name")} }
            for item in items {
                NavButton { key: "{item.label}", item, class: "rail-item", current: item.is_current(screen) }
            }
        }
    }
}

/// Navigation below the expanded breakpoint.
#[component]
pub fn BottomNav() -> Element {
    let i18n = use_i18n();
    let (items, screen) = use_nav();
    let count = format!("--nav-items: {}", items.len());

    rsx! {
        nav { class: "bottom-nav", aria_label: i18n.t("nav-label"), style: count,
            for item in items {
                NavButton { key: "{item.label}", item, class: "bottom-item", current: item.is_current(screen) }
            }
        }
    }
}

/// One navigation button: the icon in a pill, the word under it.
#[component]
fn NavButton(item: NavItem, class: &'static str, current: bool) -> Element {
    let i18n = use_i18n();
    let actions = use_actions();

    rsx! {
        button { class, aria_current: if current { Some("page") } else { None },
            onclick: move |_| actions.view(|state| state.show_screen(item.screen)),
            span { class: "nav-pill", LineIcon { path: item.icon } }
            span { class: "nav-word", {i18n.t(item.label)} }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens(support: bool) -> Vec<Screen> {
        nav_items(support).iter().map(|item| item.screen).collect()
    }

    #[test]
    fn settings_is_the_last_item_with_or_without_support() {
        assert_eq!(
            screens(false),
            [
                Screen::Sheet,
                Screen::Reports,
                Screen::Deeds,
                Screen::Settings
            ]
        );
        assert_eq!(
            screens(true),
            [
                Screen::Sheet,
                Screen::Reports,
                Screen::Deeds,
                Screen::Support,
                Screen::Settings
            ]
        );
    }

    #[test]
    fn every_item_has_its_own_icon() {
        let items = nav_items(true);
        for (index, item) in items.iter().enumerate() {
            assert!(!item.icon.is_empty(), "{} has no icon", item.label);
            assert!(
                items[..index].iter().all(|other| other.icon != item.icon),
                "{} repeats an icon",
                item.label
            );
        }
    }

    #[test]
    fn settings_item_stays_current_on_every_settings_page() {
        let settings = nav_items(false)
            .into_iter()
            .find(|item| item.screen == Screen::Settings);
        assert!(settings.is_some_and(|item| {
            item.is_current(Screen::SettingsPage(crate::state::SettingsPage::Account))
        }));
    }

    #[test]
    fn deeds_item_stays_current_in_the_deed_editor() {
        let deeds = nav_items(false)
            .into_iter()
            .find(|item| item.screen == Screen::Deeds);
        assert!(deeds.is_some_and(|item| item.is_current(Screen::Editor(None))));
    }
}
