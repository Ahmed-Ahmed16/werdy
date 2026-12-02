//! Browser and phone history for pages reached from Settings and Support.

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use super::cohort::SupportUi;
use super::context::use_actions;
use crate::state::{AppState, Screen, SettingsPage};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Entry {
    Settings(SettingsPage),
    Cohort {
        id: String,
        student: Option<String>,
        generation: u64,
    },
}

impl Entry {
    fn shown(app: &AppState, support: &SupportUi) -> Option<Self> {
        match app.screen {
            Screen::SettingsPage(page) => Some(Self::Settings(page)),
            Screen::SupportDashboard => Some(Self::Cohort {
                id: support.cohort.clone()?,
                student: support.student.clone(),
                generation: app.records_generation,
            }),
            _ => None,
        }
    }

    fn parent(&self) -> Option<Self> {
        if let Self::Cohort {
            id,
            student: Some(_),
            generation,
        } = self
        {
            Some(Self::Cohort {
                id: id.clone(),
                student: None,
                generation: *generation,
            })
        } else {
            None
        }
    }

    fn depth(&self) -> i32 {
        if matches!(
            self,
            Self::Cohort {
                student: Some(_),
                ..
            }
        ) {
            2
        } else {
            1
        }
    }

    fn home(&self) -> Screen {
        match self {
            Self::Settings(_) => Screen::Settings,
            Self::Cohort { .. } => Screen::Support,
        }
    }

    fn restore(&self, generation: u64, support: &mut SupportUi) -> Screen {
        match self {
            Self::Settings(page) => Screen::SettingsPage(*page),
            Self::Cohort {
                id,
                student,
                generation: owner,
            } if generation == *owner => {
                support.open_cohort(id);
                support.student.clone_from(student);
                Screen::SupportDashboard
            }
            Self::Cohort { .. } => Screen::Support,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Push(Entry),
    Replace(Entry),
    Back(i32),
}

impl Step {
    fn apply(self) {
        match self {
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
        let _ = document::eval(&format!("window.werdyWriteRoute?.('{method}', {entry})"));
    }
}

#[derive(Default)]
struct BackHistory {
    current: Option<Entry>,
    moving_back: bool,
}

impl BackHistory {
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
    const routes = new Map();
    // Only a key survives in browser history. Student and cohort ids stay
    // in this document, and a new tab or reload cannot resurrect its routes.
    const prefix = Date.now() + '-' + Math.random() + '-';
    let next = 0;
    window.werdyWriteRoute = (method, route) => {
        const old = history.state?.werdyRoute;
        const key = method === 'replaceState' && routes.has(old) ? old : prefix + next++;
        routes.set(key, route);
        history[method]({werdyRoute: key}, '');
    };
    const back = event => {
        const legacyPage = event.state?.werdySettings;
        dioxus.send(routes.get(event.state?.werdyRoute) ?? (legacyPage ? {Settings: legacyPage} : null));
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
    let mut history = use_signal(BackHistory::default);
    let mut listener = use_hook(|| document::eval(LISTEN));
    use_drop(move || {
        let _ = listener.send(());
    });
    use_hook(move || {
        spawn(async move {
            while let Ok(value) = listener.recv::<serde_json::Value>().await {
                let entry = serde_json::from_value::<Option<Entry>>(value).unwrap_or_default();
                let (internal, old) = {
                    let mut history = history.write();
                    (
                        std::mem::take(&mut history.moving_back),
                        std::mem::replace(&mut history.current, entry.clone()),
                    )
                };
                if !internal {
                    let screen = if let Some(entry) = entry {
                        Some(entry.restore(state.peek().records_generation, &mut support.write()))
                    } else {
                        old.as_ref().map(Entry::home)
                    };
                    if let Some(screen) = screen {
                        actions.view(|app| app.show_screen(screen));
                    }
                }
                let target = Entry::shown(&state.peek(), &support.peek());
                for step in history.write().on_screen(target) {
                    step.apply();
                }
            }
        })
    });
    use_effect(move || {
        let target = Entry::shown(&state.read(), &support.read());
        for step in history.write().on_screen(target) {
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
        let entry = cohort(Some("a"));
        assert_eq!(entry.restore(2, &mut ui), Screen::Support);
        assert!(ui.student.is_none());
        assert_eq!(entry.restore(1, &mut ui), Screen::SupportDashboard);
        assert_eq!(ui.student.as_deref(), Some("a"));
    }
}
