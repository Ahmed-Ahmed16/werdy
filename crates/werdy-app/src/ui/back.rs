//! Browser and phone history for the main tabs and their Settings and Support pages.

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use super::adhkar::AdhkarUi;
use super::cohort::SupportUi;
use super::context::use_actions;
use crate::state::{AppState, Screen, SettingsPage};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Tab {
    #[default]
    Today,
    Reports,
    Deeds,
    Support,
    Settings,
}

impl Tab {
    fn shown(screen: Screen) -> Option<Self> {
        match screen {
            Screen::Sheet | Screen::Adhkar | Screen::Quran => Some(Self::Today),
            Screen::Reports => Some(Self::Reports),
            Screen::Deeds => Some(Self::Deeds),
            Screen::Support | Screen::SupportDashboard => Some(Self::Support),
            Screen::Settings | Screen::SettingsPage(_) => Some(Self::Settings),
            _ => None,
        }
    }

    fn screen(self) -> Screen {
        match self {
            Self::Today => Screen::Sheet,
            Self::Reports => Screen::Reports,
            Self::Deeds => Screen::Deeds,
            Self::Support => Screen::Support,
            Self::Settings => Screen::Settings,
        }
    }
}

#[derive(Deserialize)]
struct Destination {
    tab: Option<Tab>,
    entry: Option<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Entry {
    Settings(SettingsPage),
    /// Streak and badges, a page under Today or Reports, whichever opened it (0068).
    Streak {
        #[serde(default)]
        under_reports: bool,
    },
    Cohort {
        id: String,
        student: Option<String>,
        generation: u64,
    },
    /// An adhkar list under Today, and the counter of one dhikr above it
    /// (#528).
    Adhkar {
        list: String,
        dhikr: Option<String>,
    },
    /// The Quran page under Today (#530).
    Quran,
}

impl Entry {
    fn shown(app: &AppState, support: &SupportUi, adhkar: &AdhkarUi) -> Option<Self> {
        match app.screen {
            Screen::SettingsPage(page) => Some(Self::Settings(page)),
            Screen::Streak => Some(Self::Streak {
                under_reports: app.streak_parent == Screen::Reports,
            }),
            Screen::SupportDashboard => Some(Self::Cohort {
                id: support.cohort.clone()?,
                student: support.student.clone(),
                generation: app.records_generation,
            }),
            Screen::Adhkar => Some(Self::Adhkar {
                list: adhkar.list.clone(),
                dhikr: adhkar.open.clone(),
            }),
            Screen::Quran => Some(Self::Quran),
            _ => None,
        }
    }

    fn parent(&self) -> Option<Self> {
        match self {
            Self::Cohort {
                id,
                student: Some(_),
                generation,
            } => Some(Self::Cohort {
                id: id.clone(),
                student: None,
                generation: *generation,
            }),
            Self::Adhkar {
                list,
                dhikr: Some(_),
            } => Some(Self::Adhkar {
                list: list.clone(),
                dhikr: None,
            }),
            _ => None,
        }
    }

    /// The tab a page sits under when its screen alone does not say.
    fn tab(&self) -> Option<Tab> {
        match self {
            Self::Streak { under_reports } => Some(if *under_reports {
                Tab::Reports
            } else {
                Tab::Today
            }),
            _ => None,
        }
    }

    fn depth(&self) -> i32 {
        if self.parent().is_some() { 2 } else { 1 }
    }

    fn home(&self) -> Screen {
        match self {
            Self::Settings(_) => Screen::Settings,
            Self::Streak {
                under_reports: true,
            } => Screen::Reports,
            Self::Streak { .. } | Self::Adhkar { .. } | Self::Quran => Screen::Sheet,
            Self::Cohort { .. } => Screen::Support,
        }
    }

    fn restore(&self, generation: u64, support: &mut SupportUi, adhkar: &mut AdhkarUi) -> Screen {
        match self {
            Self::Settings(page) => Screen::SettingsPage(*page),
            Self::Quran => Screen::Quran,
            Self::Streak { .. } => Screen::Streak,
            Self::Cohort {
                id,
                student,
                generation: owner,
            } if generation == *owner => {
                support.restore_cohort(id, student.clone());
                Screen::SupportDashboard
            }
            Self::Cohort { .. } => Screen::Support,
            Self::Adhkar { list, dhikr } => {
                adhkar.list.clone_from(list);
                adhkar.open.clone_from(dhikr);
                adhkar.at_hundreds = false;
                Screen::Adhkar
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    PushTab(Tab),
    Push(Entry),
    Replace(Entry),
    Back(i32),
}

impl Step {
    fn apply(self) {
        match self {
            Self::PushTab(tab) => {
                if let Ok(tab) = serde_json::to_string(&tab) {
                    let _ = document::eval(&format!("history.pushState({{werdyTab: {tab}}}, '')"));
                }
            }
            Self::Push(entry) => write_entry("pushState", &entry),
            Self::Replace(entry) => write_entry("replaceState", &entry),
            Self::Back(count) => {
                let _ = document::eval(&format!("history.go(-{count})"));
            }
        }
    }
}

fn write_entry(method: &str, entry: &Entry) {
    if let Ok(entry) = serde_json::to_string(entry) {
        let method = super::js_string(method);
        let _ = document::eval(&format!("window.werdyWriteRoute?.({method}, {entry})"));
    }
}

#[derive(Default)]
struct BackHistory {
    tab: Tab,
    current: Option<Entry>,
    moving_back: bool,
}

impl BackHistory {
    fn on_view(&mut self, screen: Screen, target: Option<Entry>) -> Vec<Step> {
        let shown = Tab::shown(screen).or_else(|| target.as_ref().and_then(Entry::tab));
        let Some(tab) = shown.filter(|tab| *tab != self.tab) else {
            return self.on_screen(target);
        };
        // Leaving a nested page first removes its entries. The popstate
        // handler then adds the newly selected tab at the former tab's level.
        if self.moving_back || self.current.is_some() {
            return self.on_screen(None);
        }
        self.tab = tab;
        let mut steps = vec![Step::PushTab(tab)];
        steps.extend(self.on_screen(target));
        steps
    }

    fn on_screen(&mut self, target: Option<Entry>) -> Vec<Step> {
        if self.moving_back || self.current == target {
            return Vec::new();
        }
        let old_depth = self.current.as_ref().map_or(0, Entry::depth);
        let new_depth = target.as_ref().map_or(0, Entry::depth);
        if old_depth > new_depth {
            self.moving_back = true;
            return vec![Step::Back(old_depth - new_depth)];
        }
        let Some(entry) = target else {
            return Vec::new();
        };
        let mut steps = Vec::new();
        if new_depth > old_depth {
            if let Some(parent) = entry.parent() {
                if old_depth == 0 {
                    steps.push(Step::Push(parent));
                } else if self.current.as_ref() != Some(&parent) {
                    steps.push(Step::Replace(parent));
                }
            }
            steps.push(Step::Push(entry.clone()));
        } else {
            steps.push(Step::Replace(entry.clone()));
        }
        self.current = Some(entry);
        steps
    }
}

const LISTEN: &str = r#"
    // Each document starts on Today, even when reloading a nested history entry.
    const {werdyRoute, werdySettings, ...state} = history.state ?? {};
    history.replaceState({...state, werdyTab: 'Today'}, '');
    const routes = new Map();
    // Only a key survives in browser history. Student and cohort ids stay
    // in this document, and a new tab or reload cannot resurrect its routes.
    const prefix = Date.now() + '-' + Math.random() + '-';
    let next = 0;
    window.werdyWriteRoute = (method, route) => {
        const old = history.state?.werdyRoute;
        const key = method === 'replaceState' && routes.has(old) ? old : prefix + next++;
        routes.set(key, route);
        history[method]({werdyTab: history.state?.werdyTab, werdyRoute: key}, '');
    };
    const back = event => {
        const legacyPage = event.state?.werdySettings;
        dioxus.send({
            tab: event.state?.werdyTab ?? (legacyPage ? "Settings" : null),
            entry: routes.get(event.state?.werdyRoute) ?? (legacyPage ? {Settings: legacyPage} : null)
        });
    };
    window.addEventListener('popstate', back);
    try {
        await dioxus.recv();
    } finally {
        window.removeEventListener('popstate', back);
        delete window.werdyWriteRoute;
    }
"#;

pub fn use_back_button() {
    let state = use_context::<Signal<AppState>>();
    let actions = use_actions();
    let mut support = use_context::<Signal<SupportUi>>();
    let mut adhkar = use_context::<Signal<AdhkarUi>>();
    let mut history = use_signal(BackHistory::default);
    let mut listener = use_hook(|| document::eval(LISTEN));
    use_drop(move || {
        let _ = listener.send(());
    });
    use_hook(move || {
        spawn(async move {
            while let Ok(value) = listener.recv::<serde_json::Value>().await {
                let Ok(destination) = serde_json::from_value::<Destination>(value) else {
                    continue;
                };
                if !state.peek().data.setup.first_run_complete {
                    history.set(BackHistory::default());
                    continue;
                }
                let entry = destination.entry;
                let (internal, old) = {
                    let mut history = history.write();
                    history.tab = destination.tab.unwrap_or_default();
                    (
                        std::mem::take(&mut history.moving_back),
                        std::mem::replace(&mut history.current, entry.clone()),
                    )
                };
                if !internal {
                    let screen = if let Some(entry) = entry {
                        entry.restore(
                            state.peek().records_generation,
                            &mut support.write(),
                            &mut adhkar.write(),
                        )
                    } else if let Some(tab) = destination.tab {
                        tab.screen()
                    } else {
                        // The launch entry has no marker. Older nested entries
                        // may also lack a tab, so keep their original landing page.
                        old.as_ref().map_or(Screen::Sheet, Entry::home)
                    };
                    actions.view(|app| app.show_screen(screen));
                }
                let app = state.peek();
                let target = Entry::shown(&app, &support.peek(), &adhkar.peek());
                for step in history.write().on_view(app.screen, target) {
                    step.apply();
                }
            }
        })
    });
    use_effect(move || {
        let app = state.read();
        if !app.data.setup.first_run_complete {
            return;
        }
        let target = Entry::shown(&app, &support.read(), &adhkar.read());
        for step in history.write().on_view(app.screen, target) {
            step.apply();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cohort(student: Option<&str>) -> Entry {
        Entry::Cohort {
            id: "c".into(),
            student: student.map(str::to_owned),
            generation: 1,
        }
    }

    #[test]
    fn streak_page_is_a_page_under_today() {
        let under_today = Entry::Streak {
            under_reports: false,
        };
        let mut history = BackHistory::default();
        assert_eq!(
            history.on_view(Screen::Streak, Some(under_today.clone())),
            vec![Step::Push(under_today.clone())]
        );
        assert_eq!(under_today.home(), Screen::Sheet);
        assert_eq!(history.on_view(Screen::Sheet, None), vec![Step::Back(1)]);
    }

    #[test]
    fn streak_page_opened_from_reports_stays_under_reports() {
        let under_reports = Entry::Streak {
            under_reports: true,
        };
        let mut history = BackHistory::default();
        assert_eq!(
            history.on_view(Screen::Reports, None),
            vec![Step::PushTab(Tab::Reports)]
        );
        assert_eq!(
            history.on_view(Screen::Streak, Some(under_reports.clone())),
            vec![Step::Push(under_reports.clone())]
        );
        assert_eq!(under_reports.home(), Screen::Reports);
        assert_eq!(history.on_view(Screen::Reports, None), vec![Step::Back(1)]);
    }

    #[test]
    fn back_goes_from_the_counter_to_the_list_and_then_to_today() {
        let adhkar = |dhikr: Option<&str>| Entry::Adhkar {
            list: "morning".into(),
            dhikr: dhikr.map(str::to_owned),
        };
        let mut history = BackHistory::default();
        assert_eq!(
            history.on_view(Screen::Adhkar, Some(adhkar(None))),
            vec![Step::Push(adhkar(None))]
        );
        assert_eq!(
            history.on_view(Screen::Adhkar, Some(adhkar(Some("m03")))),
            vec![Step::Push(adhkar(Some("m03")))]
        );
        // Moving to the next dhikr keeps one counter entry.
        assert_eq!(
            history.on_view(Screen::Adhkar, Some(adhkar(Some("m04")))),
            vec![Step::Replace(adhkar(Some("m04")))]
        );
        assert_eq!(
            history.on_view(Screen::Adhkar, Some(adhkar(None))),
            vec![Step::Back(1)]
        );
        history.moving_back = false;
        history.current = Some(adhkar(None));
        assert_eq!(history.on_view(Screen::Sheet, None), vec![Step::Back(1)]);
        assert_eq!(adhkar(None).home(), Screen::Sheet);
    }

    #[test]
    fn a_forward_step_opens_the_same_list_and_dhikr() {
        let mut adhkar = AdhkarUi::default();
        let entry = Entry::Adhkar {
            list: "evening".into(),
            dhikr: Some("e03".into()),
        };

        let screen = entry.restore(1, &mut SupportUi::default(), &mut adhkar);

        assert_eq!(screen, Screen::Adhkar);
        assert_eq!(adhkar.list, "evening");
        assert_eq!(adhkar.open.as_deref(), Some("e03"));
    }

    #[test]
    fn back_goes_from_the_quran_page_to_today() -> Result<(), werdy_core::Error> {
        let today = werdy_core::WerdyDay::new(2026, 12, 24)?;
        let store = werdy_store::MemoryStore::default();
        let mut app = AppState::start(&store, today, crate::starter::slot_order());
        app.screen = Screen::Quran;
        let entry = Entry::shown(&app, &SupportUi::default(), &AdhkarUi::default());

        assert_eq!(entry, Some(Entry::Quran));
        let mut history = BackHistory::default();
        assert_eq!(
            history.on_view(app.screen, entry),
            vec![Step::Push(Entry::Quran)]
        );
        assert_eq!(history.on_view(Screen::Sheet, None), vec![Step::Back(1)]);
        assert_eq!(Entry::Quran.home(), Screen::Sheet);
        let restored = Entry::Quran.restore(1, &mut SupportUi::default(), &mut AdhkarUi::default());
        assert_eq!(restored, Screen::Quran);
        Ok(())
    }

    #[test]
    fn opening_a_student_adds_to_the_dashboard_history() {
        let mut history = BackHistory::default();
        assert_eq!(
            history.on_screen(Some(cohort(None))),
            vec![Step::Push(cohort(None))]
        );
        assert_eq!(
            history.on_screen(Some(cohort(Some("a")))),
            vec![Step::Push(cohort(Some("a")))]
        );
        assert!(history.on_screen(Some(cohort(Some("a")))).is_empty());
        assert_eq!(history.on_screen(None), vec![Step::Back(2)]);
        // A fast second tap waits for the asynchronous traversal.
        assert!(
            history
                .on_screen(Some(Entry::Settings(SettingsPage::Account)))
                .is_empty()
        );
    }

    #[test]
    fn changing_settings_pages_replaces_one_entry() {
        let mut history = BackHistory::default();
        let account = Entry::Settings(SettingsPage::Account);
        let location = Entry::Settings(SettingsPage::Location);
        assert_eq!(
            history.on_screen(Some(account.clone())),
            vec![Step::Push(account)]
        );
        assert_eq!(
            history.on_screen(Some(location.clone())),
            vec![Step::Replace(location)]
        );
        assert_eq!(history.on_screen(None), vec![Step::Back(1)]);
    }

    #[test]
    fn forward_cannot_restore_a_student_from_a_previous_account() {
        let mut ui = SupportUi::default();
        let adhkar = &mut AdhkarUi::default();
        let entry = cohort(Some("a"));
        assert_eq!(entry.restore(2, &mut ui, adhkar), Screen::Support);
        assert!(ui.student.is_none());
        assert_eq!(entry.restore(1, &mut ui, adhkar), Screen::SupportDashboard);
        assert_eq!(ui.student.as_deref(), Some("a"));
    }
}
