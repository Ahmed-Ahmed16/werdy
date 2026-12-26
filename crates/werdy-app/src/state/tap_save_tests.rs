//! One mark tap and its save, on a large history (#447).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::{AppState, Tap};
use crate::account::{AccountStore, storage::MemoryVault};
use std::rc::Rc;
use werdy_core::{DeedId, WerdyDay};
use werdy_store::{MemoryStore, OwnerData, Store};
use werdy_sync::Session;

fn session() -> Session {
    Session {
        access_token: "access".into(),
        refresh_token: "refresh".into(),
        expires_at: 5000,
        user_id: "00000000-0000-4000-8000-000000000447".into(),
        email: None,
    }
}

fn account_store() -> AccountStore {
    AccountStore::open(
        Rc::new(MemoryStore::default()),
        Rc::new(MemoryVault::default()),
        true,
    )
}

/// Counts loads, so a test can see a save skip one.
#[derive(Default)]
struct CountingStore {
    inner: MemoryStore,
    loads: std::cell::Cell<usize>,
}

impl Store for CountingStore {
    fn load(&self) -> Result<Option<OwnerData>, werdy_store::StoreError> {
        self.loads.set(self.loads.get() + 1);
        self.inner.load()
    }
    fn save(&self, data: &OwnerData) -> Result<(), werdy_store::StoreError> {
        self.inner.save(data)
    }
    fn records_token(&self) -> Option<u64> {
        self.inner.records_token()
    }
    fn saved_token(&self) -> Option<u64> {
        self.inner.saved_token()
    }
}

fn small() -> OwnerData {
    werdy_bench::history(werdy_bench::Scale::SMALL).unwrap()
}

fn today() -> WerdyDay {
    werdy_bench::today().unwrap()
}

fn start(store: &dyn Store) -> AppState {
    AppState::start(store, today(), crate::starter::slot_order())
}

fn tap_on(state: &mut AppState, store: &dyn Store, deed: u64, action: Tap) {
    assert!(state.change_on_day(Ok(today()), |state| state.tap(DeedId(deed), action)));
    state.save_to(store);
    assert_eq!(state.save_status, super::SaveStatus::Saved);
}

fn saved_mark(store: &dyn Store, deed: u64) -> Option<werdy_core::Mark> {
    store
        .load()
        .unwrap()
        .unwrap()
        .marks
        .get(&(DeedId(deed), today()))
        .map(|entry| entry.mark)
}

#[test]
fn a_second_tap_saves_without_reading_the_history_again() {
    let store = CountingStore::default();
    store.save(&small()).unwrap();
    let mut state = start(&store);
    tap_on(&mut state, &store, 1, Tap::Done);
    let loads = store.loads.get();
    tap_on(&mut state, &store, 2, Tap::Missed);
    tap_on(&mut state, &store, 1, Tap::Missed);
    assert_eq!(store.loads.get(), loads);
    assert_eq!(saved_mark(&store, 1), Some(werdy_core::Mark::Missed));
    assert_eq!(saved_mark(&store, 2), Some(werdy_core::Mark::Missed));
    assert_eq!(start(&store).data, state.data);
}

#[test]
fn a_save_from_another_screen_on_the_same_store_is_read_and_kept() {
    let store = CountingStore::default();
    store.save(&small()).unwrap();
    let mut first = start(&store);
    let mut second = start(&store);
    tap_on(&mut first, &store, 1, Tap::Done);
    tap_on(&mut second, &store, 2, Tap::Done);
    let loads = store.loads.get();
    tap_on(&mut first, &store, 3, Tap::Done);
    assert_eq!(store.loads.get(), loads + 1);
    for deed in 1..=3 {
        assert_eq!(saved_mark(&store, deed), Some(werdy_core::Mark::Done));
        assert_eq!(
            first
                .data
                .marks
                .get(&(DeedId(deed), today()))
                .map(|e| e.mark),
            Some(werdy_core::Mark::Done)
        );
    }
}

/// Files stand in for the browser storage another tab writes to.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn a_write_by_another_copy_of_the_app_is_read_and_kept() {
    let folder = std::env::temp_dir().join(format!(
        "werdy-tap-save-{}-{}",
        std::process::id(),
        crate::platform::change_time()
    ));
    let path = folder.join("records.json");
    let (this, other) = (
        werdy_store::FileStore::new(path.clone()),
        werdy_store::FileStore::new(path),
    );
    this.save(&small()).unwrap();
    let mut here = start(&this);
    let mut there = start(&other);
    tap_on(&mut here, &this, 1, Tap::Done);
    tap_on(&mut here, &this, 2, Tap::Done);
    tap_on(&mut there, &other, 3, Tap::Missed);
    tap_on(&mut here, &this, 4, Tap::Done);
    assert_eq!(saved_mark(&this, 3), Some(werdy_core::Mark::Missed));
    assert_eq!(saved_mark(&this, 4), Some(werdy_core::Mark::Done));
    assert_eq!(start(&other).data, here.data);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_signed_in_tap_keeps_what_another_tab_saved() {
    let vault = Rc::new(MemoryVault::default());
    let inner = Rc::new(MemoryStore::default());
    let this = AccountStore::open(inner.clone(), vault.clone(), true);
    this.sign_in(session(), &small()).unwrap();
    let other = AccountStore::open(inner, vault, true);
    let mut here = start(&this);
    let mut there = start(&other);
    tap_on(&mut here, &this, 1, Tap::Done);
    tap_on(&mut here, &this, 2, Tap::Done);
    tap_on(&mut there, &other, 3, Tap::Missed);
    tap_on(&mut here, &this, 4, Tap::Done);
    assert_eq!(saved_mark(&this, 3), Some(werdy_core::Mark::Missed));
    assert_eq!(saved_mark(&other, 4), Some(werdy_core::Mark::Done));
    assert_eq!(start(&other).data, here.data);
}

#[test]
fn a_signed_in_save_that_adds_a_deed_key_is_read_back_on_the_next_save() {
    let store = account_store();
    let mut records = small();
    store.sign_in(session(), &records).unwrap();
    assert!(store.saved_token().is_none());
    records = store.load().unwrap().unwrap();
    store.save(&records).unwrap();
    assert!(store.saved_token().is_some());
    assert_eq!(store.saved_token(), store.records_token());
    let new_deed = werdy_core::Deed::new(
        DeedId(99),
        today(),
        records.deeds[0].rule_on(today()).unwrap().clone(),
    );
    records.deeds.push(new_deed);
    records.last_deed_id = 99;
    store.save(&records).unwrap();
    assert!(
        store.saved_token().is_none(),
        "sync gave the new deed a key"
    );
    assert!(
        store
            .load()
            .unwrap()
            .unwrap()
            .sync
            .deed_keys
            .contains_key(&DeedId(99))
    );
}

/// The marks, notes and logs this screen changed, found the way the code did
/// before #447: copy everything, then drop what matches the saved copy.
fn local_by_copy(state: &AppState) -> OwnerData {
    let mut local = OwnerData::clone(&state.data);
    let saved = &state.last_saved_data;
    let data = &state.data;
    let mark_changed = |key: &(DeedId, WerdyDay)| {
        data.marks.get(key) != saved.marks.get(key)
            || data.mark_revisions.get(key) != saved.mark_revisions.get(key)
            || data.cleared_marks.get(key) != saved.cleared_marks.get(key)
    };
    local.marks.retain(|key, _| mark_changed(key));
    local.mark_revisions.retain(|key, _| mark_changed(key));
    local.cleared_marks.retain(|key, _| mark_changed(key));
    let note_changed = |day: &WerdyDay| {
        data.day_notes.get(day) != saved.day_notes.get(day)
            || data.note_revisions.get(day) != saved.note_revisions.get(day)
            || data.cleared_notes.get(day) != saved.cleared_notes.get(day)
    };
    local.day_notes.retain(|day, _| note_changed(day));
    local.note_revisions.retain(|day, _| note_changed(day));
    local.cleared_notes.retain(|day, _| note_changed(day));
    let deed_note_changed = |id| {
        data.deed_note_revisions.get(&id) != saved.deed_note_revisions.get(&id)
            || data.cleared_deed_notes.get(&id) != saved.cleared_deed_notes.get(&id)
    };
    local.deed_notes.retain(|note| deed_note_changed(note.id()));
    local
        .deed_note_revisions
        .retain(|id, _| deed_note_changed(*id));
    local
        .cleared_deed_notes
        .retain(|id, _| deed_note_changed(*id));
    let log_changed = |id| {
        data.quran_log_revisions.get(&id) != saved.quran_log_revisions.get(&id)
            || data.cleared_quran_logs.get(&id) != saved.cleared_quran_logs.get(&id)
    };
    local.quran_logs.retain(|log| log_changed(log.id()));
    local.quran_log_revisions.retain(|id, _| log_changed(*id));
    local.cleared_quran_logs.retain(|id, _| log_changed(*id));
    local
}

fn set_log(data: &mut OwnerData, id: u128, range: Option<std::ops::Range<u32>>, changed_at: u64) {
    let id = werdy_core::QuranLogId(id);
    let entry = range.map(|range| {
        let log = werdy_core::QuranLog {
            kind: werdy_core::QuranLogKind::Revised,
            day: Some(today()),
            ranges: werdy_core::HalfAyahs::new(std::iter::once(range)),
        };
        werdy_core::QuranLogEntry::new(id, log, vec![DeedId(1)], today()).unwrap()
    });
    data.replace_quran_log(id, entry, changed_at).unwrap();
}

#[test]
fn local_changes_match_the_copy_and_drop_way() {
    let store = MemoryStore::default();
    let mut records = small();
    // Logs 11 to 13 are live, 14 and 15 are cleared.
    for id in 11..=13 {
        set_log(&mut records, id, Some(0..10), 1);
    }
    set_log(&mut records, 14, None, 1);
    set_log(&mut records, 15, None, 1);
    store.save(&records).unwrap();
    let mut state = start(&store);
    let check = |state: &mut AppState| {
        let expected = local_by_copy(state);
        let before = state.data.clone();
        assert_eq!(state.local_records_for_merge(), expected);
        assert_eq!(state.data, before, "the history went back in place");
    };
    check(&mut state);
    let yesterday = today().previous().unwrap();
    let first_day = *state.data.marks.keys().next().map(|(_, day)| day).unwrap();
    let data = &mut state.data;
    data.set_mark(
        DeedId(1),
        today(),
        Some(werdy_core::MarkEntry::new(werdy_core::Mark::Done, today())),
        5,
    );
    data.set_mark(DeedId(2), yesterday, None, 6);
    data.set_mark(DeedId(3), first_day, None, 7);
    data.set_mark(
        DeedId(3),
        first_day,
        Some(werdy_core::MarkEntry::new(
            werdy_core::Mark::Missed,
            today(),
        )),
        8,
    );
    let note = werdy_core::DayNote::new("ill", werdy_core::ExcuseCredit::Full, today()).unwrap();
    data.set_day_note(yesterday, Some(note), 9);
    data.set_day_note(first_day, None, 10);
    let deed_note = data.deed_notes[0].clone();
    data.set_deed_note(deed_note.id(), None, 11).unwrap();
    data.mark_revisions.remove(&(DeedId(4), yesterday));
    data.cleared_marks.insert((DeedId(5), today()), 12);
    // Edit one log, delete one, bring one back and add one.
    set_log(data, 12, Some(0..20), 13);
    set_log(data, 13, None, 14);
    set_log(data, 15, Some(30..40), 15);
    set_log(data, 16, Some(50..60), 16);
    check(&mut state);
}

/// Times a tap and its save on the large history. Native only, for `Instant`.
#[cfg(not(target_arch = "wasm32"))]
mod timing {
    use super::*;

    /// A store with the history saved, signed in or not, and a screen on it.
    fn opened(records: &OwnerData, signed_in: bool) -> (AccountStore, AppState, WerdyDay) {
        let store = account_store();
        if signed_in {
            store.sign_in(session(), records).unwrap();
        } else {
            store.save(records).unwrap();
        }
        let today = werdy_bench::today().unwrap();
        let state = AppState::start(&store, today, crate::starter::slot_order());
        (store, state, today)
    }

    /// Taps done, then missed, so every tap changes the mark.
    fn tap(state: &mut AppState, store: &dyn Store, today: WerdyDay, count: usize) {
        let action = if count.is_multiple_of(2) {
            Tap::Done
        } else {
            Tap::Missed
        };
        assert!(state.change_on_day(Ok(today), |state| state.tap(DeedId(1), action)));
        state.save_to(store);
    }

    /// Prints how long one tap and its save take on the history named in #442.
    /// Run with `cargo test --release -p werdy-app tap_save_timing -- --ignored --nocapture`.
    #[test]
    #[ignore = "timing, run by hand"]
    fn tap_save_timing() {
        use std::time::{Duration, Instant};
        let records = werdy_bench::history(werdy_bench::Scale::LARGE).unwrap();
        for (name, signed_in) in [("signed out", false), ("signed in", true)] {
            let (store, mut state, today) = opened(&records, signed_in);
            let mut best = Duration::MAX;
            for count in 0..3 {
                let start = Instant::now();
                tap(&mut state, &store, today, count);
                best = best.min(start.elapsed());
            }
            eprintln!(
                "app tap and save, {name:<10} {:>12.3} ms",
                best.as_secs_f64() * 1000.0
            );
        }
    }
}
