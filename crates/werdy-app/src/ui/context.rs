//! Shared handles for components: text lookup and state changes.

use std::rc::Rc;

use dioxus::prelude::*;
use fluent_bundle::FluentValue;
use werdy_store::{Digits, Store};

use crate::i18n::{Language, Texts};
use crate::platform::tab_lock::{self, TabLock};
use crate::state::EditorError;
use crate::state::{AppState, NoteError, SaveStatus};
use werdy_core::{Consistency, DeedId, Error, ExcuseCredit, NoteId, Schedule, WerdyDay};

/// Text lookup in the current language.
#[derive(Clone)]
pub struct I18n {
    texts: Rc<Texts>,
    /// Current interface language.
    pub language: Language,
    digits: Digits,
}

impl I18n {
    /// Text for a key without variables.
    pub fn t(&self, key: &str) -> String {
        crate::i18n::format_digits(&self.texts.get(self.language, key, &[]), self.digits)
    }

    /// Text for a key with variables.
    pub fn t_with(&self, key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        self.texts
            .get_with_digits(self.language, self.digits, key, args)
    }

    /// Texts outside a component, with western digits, for tests.
    #[cfg(test)]
    pub fn for_tests(texts: Rc<Texts>, language: Language) -> Self {
        Self {
            texts,
            language,
            digits: Digits::Western,
        }
    }

    pub fn num(&self, value: impl std::fmt::Display) -> String {
        crate::i18n::format_digits(&value.to_string(), self.digits)
    }

    /// A stored cohort name in the interface language ("Cohort 2" reads "دفعة 2").
    pub fn cohort_name(&self, stored: &str) -> String {
        crate::i18n::cohort_label(&self.texts, self.language, self.digits, stored)
    }

    pub fn schedule_sentence(&self, schedule: &Schedule) -> String {
        crate::i18n::format_digits(
            &crate::i18n::schedule_sentence(&self.texts, self.language, schedule),
            self.digits,
        )
    }

    pub fn consistency_line(&self, value: Consistency) -> String {
        if value.of == 0 {
            return self.t("consistency-no-due");
        }
        self.t_with(
            "consistency-line",
            &[
                ("done", FluentValue::from(value.done)),
                ("due", FluentValue::from(value.of)),
            ],
        )
    }
}

/// Reads texts and the language from context. The component renders again when
/// the language changes.
pub fn use_i18n() -> I18n {
    let texts = use_context::<Rc<Texts>>();
    let state = use_context::<Signal<AppState>>();
    let settings = &state.read().data.settings;
    let language = Language::from_code(&settings.language);
    I18n {
        texts,
        language,
        digits: settings.digits,
    }
}

/// Changes to the app state. Data changes are saved right away.
#[derive(Clone, Copy)]
pub struct Actions {
    read_only: bool,
    state: Signal<AppState>,
    store: Signal<Rc<dyn Store>>,
    /// Shared by every copy of the app on this device, and by sync.
    lock: Signal<Rc<dyn TabLock>>,
}

impl Actions {
    /// Creates the handle from the state and store signals and the lock
    /// that saves share with other copies of the app.
    pub fn new(
        state: Signal<AppState>,
        store: Signal<Rc<dyn Store>>,
        lock: Rc<dyn TabLock>,
    ) -> Self {
        Self {
            state,
            store,
            lock: Signal::new(lock),
            read_only: false,
        }
    }

    pub fn read_only(state: Signal<AppState>, store: Signal<Rc<dyn Store>>) -> Self {
        Self {
            state,
            store,
            lock: Signal::new(crate::platform::tab_lock::open()),
            read_only: true,
        }
    }

    /// Changes the owner's data, then saves it.
    pub fn change(self, change: impl FnOnce(&mut AppState)) {
        if self.read_only {
            return;
        }
        let mut state = self.state;
        {
            let mut state = state.write();
            let today = crate::platform::today_with_settings(&state.data.settings);
            if !state.change_on_day(today, change) {
                return;
            }
            if let Ok(today) = crate::platform::today_with_settings(&state.data.settings) {
                state.update_today(today);
            }
        }
        self.save();
    }

    pub fn change_deed<T>(
        self,
        change: impl FnOnce(&mut AppState) -> Result<T, EditorError>,
    ) -> Result<T, EditorError> {
        if self.read_only {
            return Err(EditorError::RuleChange);
        }
        let mut state = self.state;
        let changed = {
            let mut state = state.write();
            let today =
                crate::platform::today_with_settings(&state.data.settings).map_err(|_| {
                    state.save_status = SaveStatus::DateFailed;
                    EditorError::RuleChange
                })?;
            state.update_today(today);
            let changed = change(&mut state)?;
            if let Ok(today) = crate::platform::today_with_settings(&state.data.settings) {
                state.update_today(today);
            }
            changed
        };
        self.save();
        Ok(changed)
    }

    /// Saves under the lock shared with other copies of the app and with
    /// sync, so the load, merge and write run as one stretch that no other
    /// copy can split. On the web the lock may be granted a moment later, and
    /// the status reads "saving" until then. A native build is the only copy
    /// of the app, so it saves before this returns.
    fn save(self) {
        let store = self.store.peek().clone();
        let lock = self.lock.peek().clone();
        let owner = store.owner_generation();
        let mut state = self.state;
        state.write().begin_save(owner);
        lock.run(Box::new(move || {
            let mut state = state.write();
            state.save_for_owner(store.as_ref(), owner);
            state.finish_save();
        }));
    }

    /// Applies a note change to a fresh read of storage and keeps it only if
    /// it saved. The read, change and write run under the shared lock, so
    /// the caller waits for the answer.
    async fn change_note(
        self,
        day: WerdyDay,
        change: impl FnOnce(&mut AppState) -> Result<(), NoteError> + 'static,
    ) -> Result<(), NoteError> {
        if self.read_only {
            return Err(Error::InvalidDate.into());
        }
        let store = self.store.peek().clone();
        let lock = self.lock.peek().clone();
        let owner = store.owner_generation();
        let mut state = self.state;
        state.write().begin_save(owner);
        let saved = tab_lock::locked(lock.as_ref(), move || {
            let mut state = state.write();
            let saved = if state.drop_for_new_owner(store.as_ref(), owner) {
                Err(NoteError::Unavailable)
            } else {
                note_change(&mut state, store.as_ref(), day, change)
            };
            state.finish_save();
            saved
        })
        .await;
        saved.unwrap_or_else(|| {
            // The lock dropped the job without running it, as when the page
            // closes. Nothing was written, and the editor keeps the text.
            state.write().finish_save();
            Err(NoteError::Unavailable)
        })
    }

    /// Validates and saves a note for the chosen day.
    pub async fn save_note(
        self,
        day: WerdyDay,
        text: String,
        credit: ExcuseCredit,
    ) -> Result<(), NoteError> {
        self.change_note(day, move |state| {
            if !state.data.day_notes.contains_key(&day) {
                return Err(NoteError::MissingNote);
            }
            state.save_day_note(day, &text, credit)
        })
        .await
    }

    /// Deletes a note for the chosen day.
    pub async fn delete_note(self, day: WerdyDay) -> Result<(), NoteError> {
        self.change_note(day, move |state| {
            if !state.data.day_notes.contains_key(&day) {
                return Err(NoteError::MissingNote);
            }
            state.delete_day_note(day);
            Ok(())
        })
        .await
    }

    pub async fn save_deed_note(
        self,
        day: WerdyDay,
        id: Option<NoteId>,
        text: String,
        credit: ExcuseCredit,
        deeds: Vec<DeedId>,
    ) -> Result<(), NoteError> {
        self.change_note(day, move |state| {
            state
                .save_deed_note(day, id, &text, credit, deeds)
                .map(|_| ())
        })
        .await
    }

    pub async fn delete_deed_note(self, day: WerdyDay, id: NoteId) -> Result<(), NoteError> {
        self.change_note(day, move |state| state.delete_deed_note(day, id))
            .await
    }

    pub async fn add_prompted_deed(
        self,
        prompt: crate::state::NotePrompt,
        id: NoteId,
    ) -> Result<(), NoteError> {
        self.change_note(prompt.day, move |state| state.add_prompted_deed(prompt, id))
            .await
    }

    /// Changes only what is on screen, such as the day shown. Nothing is saved.
    pub fn view(self, change: impl FnOnce(&mut AppState)) {
        let mut state = self.state;
        change(&mut state.write());
    }
}

/// Stages a note change on a fresh read of storage and saves it. The state
/// on screen takes the change only when it saved.
fn note_change(
    state: &mut AppState,
    store: &dyn Store,
    day: WerdyDay,
    change: impl FnOnce(&mut AppState) -> Result<(), NoteError>,
) -> Result<(), NoteError> {
    let mut staged = state.clone();
    staged.reload_from(store);
    if staged.save_status == SaveStatus::LoadFailed {
        return Err(NoteError::Unavailable);
    }
    let today = crate::platform::today_with_settings(&staged.data.settings).inspect_err(|_| {
        state.save_status = SaveStatus::DateFailed;
    })?;
    staged.update_today(today);
    if day > today {
        return Err(Error::InvalidDate.into());
    }
    change(&mut staged)?;
    staged.save_to(store);
    if staged.save_status != SaveStatus::Saved {
        return Err(NoteError::Unavailable);
    }
    *state = staged;
    Ok(())
}

/// Reads the actions handle from context.
pub fn use_actions() -> Actions {
    use_context::<Actions>()
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use fluent_bundle::FluentValue;
    use werdy_store::Digits;

    use super::{I18n, Language, Texts};
    use werdy_core::Consistency;

    /// Runs a save that needs no wait, as every save does without a lock
    /// held by another copy of the app.
    #[allow(clippy::panic)]
    fn now<F: std::future::Future>(future: F) -> F::Output {
        let mut future = std::pin::pin!(future);
        let waker = std::task::Waker::noop();
        match future
            .as_mut()
            .poll(&mut std::task::Context::from_waker(waker))
        {
            std::task::Poll::Ready(value) => value,
            std::task::Poll::Pending => panic!("the save waited for a lock nobody holds"),
        }
    }

    #[test]
    #[allow(clippy::unwrap_used, clippy::panic)]
    fn watched_actions_refuse_all_mutations_and_never_save() {
        use dioxus::prelude::*;
        use werdy_store::{MemoryStore, Store};
        fn root() -> Element {
            let memory = use_hook(|| Rc::new(MemoryStore::default()));
            let state = use_signal(|| {
                crate::state::AppState::start(
                    memory.as_ref(),
                    werdy_core::WerdyDay::new(2026, 10, 28).unwrap(),
                    vec![],
                )
            });
            let store = use_signal(|| {
                let store: Rc<dyn Store> = memory.clone();
                store
            });
            let actions = super::Actions::read_only(state, store);
            use_hook(move || {
                let before = state.read().data.clone();
                actions.change(|_| panic!("read only change ran"));
                assert!(
                    actions
                        .change_deed::<()>(|_| panic!("read only deed change ran"))
                        .is_err()
                );
                let today = state.read().today;
                assert!(
                    now(actions.save_note(
                        today,
                        "forbidden".into(),
                        werdy_core::ExcuseCredit::None
                    ))
                    .is_err()
                );
                assert!(now(actions.delete_note(today)).is_err());
                assert!(
                    now(actions.save_deed_note(
                        today,
                        None,
                        "forbidden".into(),
                        werdy_core::ExcuseCredit::None,
                        vec![],
                    ))
                    .is_err()
                );
                assert!(state.read().data == before);
                assert!(memory.load().unwrap().is_none());
            });
            rsx! {}
        }
        let mut dom = VirtualDom::new(root);
        dom.rebuild_in_place();
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn failed_note_save_can_be_retried_without_creating_two_notes() {
        use dioxus::prelude::*;
        use std::cell::Cell;
        use werdy_core::{
            CategoryKey, Deed, DeedId, DeedRule, ExcuseCredit, Mark, MarkEntry, Schedule, SlotKey,
            WerdyDay,
        };
        use werdy_store::{MemoryStore, OwnerData, Store, StoreError};

        #[derive(Default)]
        struct RetryStore {
            memory: MemoryStore,
            fail_next_save: Cell<bool>,
        }
        impl Store for RetryStore {
            fn load(&self) -> Result<Option<OwnerData>, StoreError> {
                self.memory.load()
            }
            fn save(&self, records: &OwnerData) -> Result<(), StoreError> {
                if self.fail_next_save.replace(false) {
                    return Err(StoreError::Backend("temporarily unavailable".into()));
                }
                self.memory.save(records)
            }
        }
        fn root() -> Element {
            let day = WerdyDay::new(2026, 10, 28).unwrap();
            let memory = use_hook(|| {
                let store = Rc::new(RetryStore::default());
                let mut records = OwnerData::default();
                records.deeds.push(Deed::new(
                    DeedId(1),
                    day,
                    DeedRule {
                        schedule: Schedule::EveryDay,
                        target: None,
                        category: CategoryKey::new("other"),
                        slot: SlotKey::new("any_time"),
                    },
                ));
                records.set_mark(
                    DeedId(1),
                    day,
                    Some(MarkEntry::new(Mark::partial_without_target(), day)),
                    1,
                );
                store.save(&records).unwrap();
                store
            });
            let state = use_signal(|| crate::state::AppState::start(memory.as_ref(), day, vec![]));
            let store = use_signal::<Rc<dyn Store>>(|| memory.clone());
            let actions = super::Actions::new(state, store, crate::platform::tab_lock::open());
            use_hook(move || {
                memory.fail_next_save.set(true);
                let save = || {
                    now(actions.save_deed_note(
                        day,
                        None,
                        "Ill".into(),
                        ExcuseCredit::Full,
                        vec![DeedId(1)],
                    ))
                };
                assert!(save().is_err());
                assert!(state.read().data.deed_notes.is_empty());
                save().unwrap();
                assert_eq!(memory.load().unwrap().unwrap().deed_notes.len(), 1);
            });
            rsx! {}
        }
        VirtualDom::new(root).rebuild_in_place();
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn stale_editor_cannot_restore_a_deleted_legacy_note() {
        use dioxus::prelude::*;
        use werdy_core::{DayNote, ExcuseCredit, WerdyDay};
        use werdy_store::{MemoryStore, OwnerData, Store};

        fn root() -> Element {
            let day = WerdyDay::new(2026, 10, 28).unwrap();
            let memory = use_hook(|| {
                let store = Rc::new(MemoryStore::default());
                let mut records = OwnerData::default();
                records.set_day_note(
                    day,
                    Some(DayNote::new("Ill", ExcuseCredit::Full, day).unwrap()),
                    1,
                );
                store.save(&records).unwrap();
                store
            });
            let state = use_signal(|| crate::state::AppState::start(memory.as_ref(), day, vec![]));
            let store = use_signal::<Rc<dyn Store>>(|| memory.clone());
            let actions = super::Actions::new(state, store, crate::platform::tab_lock::open());
            use_hook(move || {
                let mut remote = memory.load().unwrap().unwrap();
                remote.set_day_note(day, None, 2);
                memory.save(&remote).unwrap();

                assert_eq!(
                    now(actions.save_note(day, "Correction".into(), ExcuseCredit::Full)),
                    Err(crate::state::NoteError::MissingNote)
                );
                assert!(memory.load().unwrap().unwrap().day_notes.is_empty());
            });
            rsx! {}
        }
        VirtualDom::new(root).rebuild_in_place();
    }

    /// Browser storage shared by two tabs. The other tab's step runs right
    /// after this tab reads and before it writes, the gap where a save could
    /// be lost.
    #[derive(Default)]
    struct PausingStore {
        memory: werdy_store::MemoryStore,
        on_load: std::cell::RefCell<Option<Box<dyn FnOnce()>>>,
    }

    impl werdy_store::Store for PausingStore {
        fn load(&self) -> Result<Option<werdy_store::OwnerData>, werdy_store::StoreError> {
            let loaded = self.memory.load();
            let step = self.on_load.borrow_mut().take();
            if let Some(step) = step {
                step();
            }
            loaded
        }
        fn save(&self, records: &werdy_store::OwnerData) -> Result<(), werdy_store::StoreError> {
            self.memory.save(records)
        }
    }

    #[allow(clippy::unwrap_used)]
    fn two_deeds_from_yesterday() -> werdy_store::OwnerData {
        use werdy_core::{CategoryKey, Deed, DeedId, DeedRule, Schedule, SlotKey};
        let start = crate::platform::today().unwrap().previous().unwrap();
        let mut records = werdy_store::OwnerData::default();
        for id in [1, 2] {
            records.deeds.push(Deed::new(
                DeedId(id),
                start,
                DeedRule {
                    schedule: Schedule::EveryDay,
                    target: None,
                    category: CategoryKey::new("other"),
                    slot: SlotKey::new("any_time"),
                },
            ));
        }
        records
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn two_tabs_saving_in_the_same_instant_keep_both_marks() {
        use crate::platform::tab_lock::{QueueLock, TabLock};
        use crate::state::{AppState, Tap};
        use dioxus::prelude::*;
        use werdy_core::DeedId;
        use werdy_store::Store;

        type Marked = Rc<std::cell::RefCell<Vec<DeedId>>>;
        // A panic inside a hook is caught by the VirtualDom, so the result is
        // handed out and checked after the render.
        fn root(marked: Marked) -> Element {
            let shared = use_hook(|| {
                let store = Rc::new(PausingStore::default());
                store.memory.save(&two_deeds_from_yesterday()).unwrap();
                store
            });
            let lock = use_hook(|| -> Rc<dyn TabLock> { Rc::new(QueueLock::default()) });
            let today = crate::platform::today().unwrap();
            let first_state = use_signal(|| AppState::start(shared.as_ref(), today, vec![]));
            let second_state = use_signal(|| AppState::start(shared.as_ref(), today, vec![]));
            let store = use_signal::<Rc<dyn Store>>(|| shared.clone());
            let first = super::Actions::new(first_state, store, lock.clone());
            let second = super::Actions::new(second_state, store, lock);
            use_hook(move || {
                *shared.on_load.borrow_mut() = Some(Box::new(move || {
                    second.change(|state| state.tap(DeedId(2), Tap::Done));
                }));

                first.change(|state| state.tap(DeedId(1), Tap::Done));

                let saved = shared.memory.load().unwrap().unwrap();
                *marked.borrow_mut() = saved.marks.keys().map(|(id, _)| *id).collect();
            });
            rsx! {}
        }
        let marked = Marked::default();
        VirtualDom::new_with_props(root, marked.clone()).rebuild_in_place();
        assert_eq!(*marked.borrow(), [DeedId(1), DeedId(2)]);
    }

    /// What a copy of the app shows and has stored at one moment.
    #[derive(Debug, PartialEq)]
    struct Seen {
        status: crate::state::SaveStatus,
        marks_stored: usize,
        notes_stored: usize,
        note_answer: Option<Result<(), crate::state::NoteError>>,
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_save_while_another_tab_holds_the_lock_shows_saving_then_saves() {
        use crate::platform::tab_lock::{QueueLock, TabLock};
        use crate::state::{AppState, Tap};
        use dioxus::prelude::*;
        use std::cell::RefCell;
        use std::task::{Context, Poll, Waker};
        use werdy_core::{DeedId, ExcuseCredit};
        use werdy_store::{MemoryStore, Store};

        type Log = Rc<RefCell<Vec<Seen>>>;
        fn root(log: Log) -> Element {
            let memory = use_hook(|| {
                let store = Rc::new(MemoryStore::default());
                store.save(&two_deeds_from_yesterday()).unwrap();
                store
            });
            let lock = use_hook(|| Rc::new(QueueLock::default()));
            let today = crate::platform::today().unwrap();
            let state = use_signal(|| AppState::start(memory.as_ref(), today, vec![]));
            let store = use_signal::<Rc<dyn Store>>(|| memory.clone());
            let actions = super::Actions::new(state, store, lock.clone());
            use_hook(move || {
                let seen = Rc::new(move |answer| {
                    let stored = memory.load().unwrap().unwrap();
                    Seen {
                        status: state.peek().save_status,
                        marks_stored: stored.marks.len(),
                        notes_stored: stored.deed_notes.len(),
                        note_answer: answer,
                    }
                });
                // A note covers a partial deed, so deed 2 is marked partial first.
                actions.change(|state| state.tap(DeedId(2), Tap::Partial));
                let mut note = Box::pin(actions.save_deed_note(
                    today,
                    None,
                    "Ill".into(),
                    ExcuseCredit::Full,
                    vec![DeedId(2)],
                ));
                let mut poll_note =
                    move || match note.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                        Poll::Ready(answer) => Some(answer),
                        Poll::Pending => None,
                    };
                let poll_later = Rc::new(RefCell::new(None));
                // Another tab holds the lock while this one marks and saves a note.
                lock.run(Box::new({
                    let (log, poll_later, seen) = (log.clone(), poll_later.clone(), seen.clone());
                    move || {
                        actions.change(|state| state.tap(DeedId(1), Tap::Done));
                        let answer = poll_note();
                        log.borrow_mut().push(seen(answer));
                        *poll_later.borrow_mut() = Some(poll_note);
                    }
                }));
                let answer = poll_later.borrow_mut().as_mut().and_then(|poll| poll());
                log.borrow_mut().push(seen(answer));
            });
            rsx! {}
        }
        let log = Log::default();
        VirtualDom::new_with_props(root, log.clone()).rebuild_in_place();
        assert_eq!(
            *log.borrow(),
            [
                Seen {
                    status: crate::state::SaveStatus::Saving,
                    marks_stored: 1,
                    notes_stored: 0,
                    note_answer: None,
                },
                Seen {
                    status: crate::state::SaveStatus::Saved,
                    marks_stored: 2,
                    notes_stored: 1,
                    note_answer: Some(Ok(())),
                },
            ]
        );
    }

    #[test]
    fn fluent_arguments_keep_name_digits_and_format_number_digits() {
        for (digits, count) in [(Digits::Western, "2"), (Digits::ArabicIndic, "٢")] {
            let i18n = I18n {
                texts: Rc::new(Texts::load()),
                language: Language::English,
                digits,
            };
            let name = i18n.t_with(
                "reports-lead-missed",
                &[("deed", FluentValue::from("Read 2 pages"))],
            );
            let due = i18n.t_with("reports-cell-due", &[("due", FluentValue::from(2))]);
            assert!(name.contains("Read 2 pages"));
            assert!(due.contains(count));
        }
    }

    #[test]
    fn notice_and_consistency_counts_use_language_plural_forms() {
        let texts = Rc::new(Texts::load());
        let cases = [
            (1, "يوم واحد", "يوم مستحق", "1 due day"),
            (2, "يومين", "يومين مستحقين", "2 due days"),
            (7, "7 أيام", "7 أيام مستحقة", "7 due days"),
            (11, "11 يومًا", "11 يومًا مستحقًا", "11 due days"),
            (30, "30 يومًا", "30 يومًا مستحقًا", "30 due days"),
            (100, "100 يوم", "100 يوم مستحق", "100 due days"),
        ];
        for language in [Language::Arabic, Language::English] {
            for digits in [Digits::Western, Digits::ArabicIndic] {
                let i18n = I18n {
                    texts: texts.clone(),
                    language,
                    digits,
                };
                for (days, arabic_milestone, arabic_due, english_due) in cases {
                    let milestone =
                        i18n.t_with("sheet-milestone", &[("days", FluentValue::from(days))]);
                    let consistency = i18n.consistency_line(Consistency {
                        done: 0,
                        of: days as usize,
                    });
                    let milestone = milestone.replace(['\u{2068}', '\u{2069}'], "");
                    let consistency = consistency.replace(['\u{2068}', '\u{2069}'], "");
                    match language {
                        Language::Arabic => {
                            let expected_milestone =
                                crate::i18n::format_digits(arabic_milestone, digits);
                            let expected_due = crate::i18n::format_digits(arabic_due, digits);
                            assert!(milestone.contains(&expected_milestone), "{milestone}");
                            assert!(consistency.contains(&expected_due), "{consistency}");
                        }
                        Language::English => {
                            let expected = crate::i18n::format_digits(english_due, digits);
                            assert!(consistency.contains(&expected), "{consistency}");
                            let count = crate::i18n::format_digits(&days.to_string(), digits);
                            assert!(milestone.contains(&count), "{milestone}");
                        }
                    }
                }
            }
        }
    }
}
