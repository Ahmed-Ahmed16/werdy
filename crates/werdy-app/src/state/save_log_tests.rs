//! A failed load or save still shows only its status, and the cause goes
//! to the developer console instead of being dropped (#452).

use std::cell::Cell;

use werdy_store::{MemoryStore, OwnerData, Store, StoreError};

use super::{AppState, SaveStatus};
use crate::platform::take_logged;
use crate::starter::slot_order;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// A store whose next load or save fails once.
#[derive(Default)]
struct FailingStore {
    inner: MemoryStore,
    fail_load: Cell<bool>,
    fail_save: Cell<bool>,
}

impl Store for FailingStore {
    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        if self.fail_load.replace(false) {
            return Err(StoreError::Backend("load refused".to_owned()));
        }
        self.inner.load()
    }

    fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
        if self.fail_save.replace(false) {
            return Err(StoreError::Backend("disk full".to_owned()));
        }
        self.inner.save(data)
    }
}

fn today() -> Result<werdy_core::WerdyDay, werdy_core::Error> {
    werdy_core::WerdyDay::new(2026, 12, 12)
}

#[test]
fn a_failed_save_logs_its_cause() -> TestResult {
    let store = FailingStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    take_logged();
    store.fail_save.set(true);
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::SaveFailed);
    assert_eq!(
        take_logged(),
        ["save failed: storage failed: disk full".to_owned()]
    );
    Ok(())
}

#[test]
fn a_save_that_cannot_read_the_stored_records_logs_its_cause() -> TestResult {
    let store = FailingStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    take_logged();
    store.fail_load.set(true);
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::SaveFailed);
    assert_eq!(
        take_logged(),
        ["save failed to read the stored records: storage failed: load refused".to_owned()]
    );
    Ok(())
}

#[test]
fn a_failed_load_logs_its_cause() -> TestResult {
    let store = FailingStore::default();
    store.fail_load.set(true);
    take_logged();
    let state = AppState::start(&store, today()?, slot_order());
    assert_eq!(state.save_status, SaveStatus::LoadFailed);
    assert_eq!(
        take_logged(),
        ["load failed: storage failed: load refused".to_owned()]
    );
    Ok(())
}

#[test]
fn a_failed_reload_logs_its_cause() -> TestResult {
    let store = FailingStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    take_logged();
    store.fail_load.set(true);
    state.reload_from(&store);
    assert_eq!(state.save_status, SaveStatus::LoadFailed);
    assert_eq!(
        take_logged(),
        ["reload failed: storage failed: load refused".to_owned()]
    );
    Ok(())
}

#[test]
fn a_good_save_logs_nothing() -> TestResult {
    let store = FailingStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    take_logged();
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);
    assert!(take_logged().is_empty());
    Ok(())
}
