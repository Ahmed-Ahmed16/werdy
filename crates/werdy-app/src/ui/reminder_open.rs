use dioxus::prelude::*;
use werdy_core::SlotKey;

use crate::state::{Screen, SettingsPage};

#[derive(Clone, Copy)]
pub(super) struct ReminderTarget(Signal<Option<SlotKey>>);

impl ReminderTarget {
    pub(super) fn set(mut self, prayer: SlotKey) {
        self.0.set(Some(prayer));
    }

    pub(super) fn take(mut self) -> Option<SlotKey> {
        if self.0.read().is_none() {
            return None;
        }
        self.0.write().take()
    }
}

pub(super) fn provide_reminder_target(target: Option<SlotKey>) -> ReminderTarget {
    use_context_provider(|| ReminderTarget(Signal::new(target)))
}

#[derive(Debug, Eq, PartialEq)]
enum ReminderDestination {
    Stay,
    Jump,
    OpenToday,
}

fn reminder_destination(screen: Screen, is_today: bool, protected: bool) -> ReminderDestination {
    if protected {
        return ReminderDestination::Stay;
    }
    match screen {
        // The same page Today opens, so a prayer leaves it from here too.
        Screen::SettingsPage(SettingsPage::Quran) => ReminderDestination::OpenToday,
        Screen::Sheet if is_today => ReminderDestination::Jump,
        Screen::Sheet
        | Screen::Reports
        | Screen::Deeds
        | Screen::Support
        | Screen::SupportDashboard
        | Screen::Settings
        | Screen::Streak
        | Screen::Adhkar
        | Screen::Quran => ReminderDestination::OpenToday,
        Screen::FirstRunSets
        | Screen::FirstRunOwnDeeds
        | Screen::FirstRunLocation
        | Screen::FirstRunWatcher
        | Screen::FirstRunSummary
        | Screen::FirstRunImport
        | Screen::SetPicker
        | Screen::SettingsPage(_)
        | Screen::Editor(_) => ReminderDestination::Stay,
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use dioxus::prelude::*;
    use werdy_core::SlotKey;

    use super::{ReminderDestination, ReminderTarget, reminder_destination};
    use crate::platform;
    use crate::state::{AppState, Screen};
    use crate::ui::{note::NoteOpen, quran::QuranUi, sharing::Sharing};

    pub(crate) fn use_reminder_clicks(
        state: Signal<AppState>,
        last_screen: Signal<Screen>,
        note_open: Signal<Option<NoteOpen>>,
        sharing: Signal<Sharing>,
    ) {
        let target = try_use_context::<ReminderTarget>();
        let quran = try_use_context::<Signal<QuranUi>>();
        let listener = use_hook(move || target.map(|_| platform::listen_reminder_clicks()));
        use_drop(move || {
            if let Some(listener) = listener {
                let _ = listener.send(());
            }
        });
        use_future(move || async move {
            let (Some(mut listener), Some(target)) = (listener, target) else {
                return;
            };
            while let Ok(prayer) = listener.recv::<String>().await {
                let Some(prayer) = platform::reminder_prayer(&prayer) else {
                    continue;
                };
                let destination = {
                    let app = state.peek();
                    let protected = sharing.peek().selected.is_some()
                        || note_open
                            .peek()
                            .as_ref()
                            .is_some_and(|note| note.records_generation == app.records_generation)
                        || platform::has_open_reminder_draft();
                    reminder_destination(app.screen, app.is_today(), protected)
                };
                match destination {
                    ReminderDestination::Stay => continue,
                    ReminderDestination::Jump => {}
                    ReminderDestination::OpenToday => {
                        // The focus belongs to the prayer, not the way back.
                        if let Some(mut quran) = quran {
                            quran.write().forget();
                        }
                        show_today(state, last_screen, &prayer);
                    }
                }
                target.set(prayer);
            }
        });
    }

    fn show_today(mut state: Signal<AppState>, mut last_screen: Signal<Screen>, prayer: &SlotKey) {
        let mut app = state.write();
        app.show_today();
        app.show_screen(Screen::Sheet);
        if app
            .sheet_on_screen()
            .slots
            .iter()
            .any(|slot| &slot.slot == prayer && !slot.rows.is_empty())
        {
            // The usual tab scroll to the top would undo the prayer jump.
            last_screen.set(Screen::Sheet);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub(super) use web::use_reminder_clicks;

#[cfg(test)]
mod tests {
    use super::{ReminderDestination, reminder_destination};
    use crate::state::{Screen, SettingsPage};

    #[test]
    fn reminder_opens_today_from_browsing_screens() {
        assert_eq!(
            reminder_destination(Screen::Sheet, true, false),
            ReminderDestination::Jump
        );
        for (screen, is_today) in [
            (Screen::Sheet, false),
            (Screen::Reports, true),
            (Screen::Deeds, true),
            (Screen::Support, true),
            (Screen::SupportDashboard, true),
            (Screen::Settings, true),
            (Screen::Quran, true),
            (Screen::SettingsPage(SettingsPage::Quran), true),
        ] {
            assert_eq!(
                reminder_destination(screen, is_today, false),
                ReminderDestination::OpenToday,
                "{screen:?}"
            );
        }
    }

    #[test]
    fn reminder_keeps_editors_setup_and_protected_views_open() {
        for screen in [
            Screen::FirstRunSets,
            Screen::FirstRunOwnDeeds,
            Screen::FirstRunLocation,
            Screen::FirstRunWatcher,
            Screen::FirstRunSummary,
            Screen::FirstRunImport,
            Screen::SetPicker,
            Screen::Editor(None),
            Screen::SettingsPage(SettingsPage::Location),
        ] {
            assert_eq!(
                reminder_destination(screen, true, false),
                ReminderDestination::Stay,
                "{screen:?}"
            );
        }
        for (screen, is_today) in [
            (Screen::Sheet, true),
            (Screen::Sheet, false),
            (Screen::Support, true),
            (Screen::SupportDashboard, true),
        ] {
            assert_eq!(
                reminder_destination(screen, is_today, true),
                ReminderDestination::Stay,
                "{screen:?}"
            );
        }
    }
}
