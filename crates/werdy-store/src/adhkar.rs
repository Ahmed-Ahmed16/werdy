//! The adhkar counts of one werdy day on this phone (issue #528).
//!
//! Kept apart from the owner's records: it never syncs, and a tap never
//! rewrites them.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use werdy_core::{ListProgress, WerdyDay};

use crate::{Corruption, StoreError};

/// Where the text of the record lives, such as localStorage or a file.
pub trait TextStore {
    fn read(&self) -> Result<Option<String>, StoreError>;
    fn write(&self, text: &str) -> Result<(), StoreError>;
    fn remove(&self) -> Result<(), StoreError>;
}

/// Keeps the text in memory. Used in tests and on builds with no storage.
#[derive(Debug, Default)]
pub struct MemoryText(RefCell<Option<String>>);

impl TextStore for MemoryText {
    fn read(&self) -> Result<Option<String>, StoreError> {
        Ok(self.0.borrow().clone())
    }

    fn write(&self, text: &str) -> Result<(), StoreError> {
        *self.0.borrow_mut() = Some(text.to_owned());
        Ok(())
    }

    fn remove(&self) -> Result<(), StoreError> {
        self.0.borrow_mut().take();
        Ok(())
    }
}

/// The reading choices, each empty until the person makes it. They stay from
/// day to day.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AdhkarPrefs {
    /// Whether the tashkil shows.
    pub tashkil: Option<bool>,
    /// Which text size shows.
    pub text_step: Option<u8>,
}

/// What a person has read on one werdy day, and how they like to read.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct AdhkarRecord {
    /// The werdy day the counts belong to.
    pub day: WerdyDay,
    /// Progress by list key.
    #[serde(default)]
    pub lists: BTreeMap<String, ListProgress>,
    #[serde(default)]
    pub prefs: AdhkarPrefs,
}

impl AdhkarRecord {
    /// This record on `today`. Another day's counts are dropped and the
    /// reading choices stay.
    fn on(self, today: WerdyDay) -> Self {
        if self.day == today {
            self
        } else {
            Self {
                prefs: self.prefs,
                ..Self::fresh(today)
            }
        }
    }

    fn fresh(today: WerdyDay) -> Self {
        Self {
            day: today,
            lists: BTreeMap::new(),
            prefs: AdhkarPrefs::default(),
        }
    }
}

/// Reads and writes the record on this phone. Every change starts from what
/// is stored, so two tabs do not undo each other.
pub struct AdhkarPhone {
    store: Rc<dyn TextStore>,
    /// The record while the store refuses it. It is lost when the app closes.
    unsaved: RefCell<Option<AdhkarRecord>>,
}

impl AdhkarPhone {
    pub fn new(store: Rc<dyn TextStore>) -> Self {
        Self {
            store,
            unsaved: RefCell::default(),
        }
    }

    /// The record of `today`. With nothing readable it is a fresh one.
    pub fn load(&self, today: WerdyDay) -> AdhkarRecord {
        let record = self.unsaved.borrow().clone().or_else(|| self.stored());
        record.map_or_else(|| AdhkarRecord::fresh(today), |record| record.on(today))
    }

    /// Loads the record of `today`, applies `change` and saves it. On an
    /// error the record is kept in memory and the next change saves it again.
    pub fn update(
        &self,
        today: WerdyDay,
        change: impl FnOnce(&mut AdhkarRecord),
    ) -> (AdhkarRecord, Result<(), StoreError>) {
        let mut record = self.load(today);
        change(&mut record);
        let saved = self.save(&record);
        *self.unsaved.borrow_mut() = saved.is_err().then(|| record.clone());
        (record, saved)
    }

    /// Forgets every count and choice.
    pub fn clear(&self) -> Result<(), StoreError> {
        self.unsaved.take();
        self.store.remove()
    }

    /// Unreadable or bad data is no record, so the reader starts fresh.
    fn stored(&self) -> Option<AdhkarRecord> {
        let text = self.store.read().ok()??;
        serde_json::from_str(&text).ok()
    }

    fn save(&self, record: &AdhkarRecord) -> Result<(), StoreError> {
        let text = serde_json::to_string(record)
            .map_err(|error| StoreError::Corrupt(Corruption::Json(error.to_string())))?;
        self.store.write(&text)
    }
}
