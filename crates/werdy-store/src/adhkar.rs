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

    /// This record, built without the store having been read, on top of what
    /// the store turned out to hold. Lists touched here and choices made here
    /// win, and the rest of the stored record stays.
    fn over(self, stored: Self) -> Self {
        let mut combined = stored.on(self.day);
        let untouched = ListProgress::default();
        let touched = self
            .lists
            .into_iter()
            .filter(|(_, list)| *list != untouched);
        combined.lists.extend(touched);
        combined.prefs.tashkil = self.prefs.tashkil.or(combined.prefs.tashkil);
        combined.prefs.text_step = self.prefs.text_step.or(combined.prefs.text_step);
        combined
    }
}

/// Reads and writes the record on this phone. Every change starts from what
/// is stored, so two tabs do not undo each other.
pub struct AdhkarPhone {
    store: Rc<dyn TextStore>,
    memory: RefCell<Memory>,
}

/// What the phone holds while it runs.
#[derive(Default)]
struct Memory {
    /// The record last read or saved, with any change the store refused.
    record: Option<AdhkarRecord>,
    /// The store refused the last save, so `record` is ahead of it.
    unsaved: bool,
    /// The store has answered a read. Before that a write could wipe it.
    read: bool,
}

impl AdhkarPhone {
    pub fn new(store: Rc<dyn TextStore>) -> Self {
        Self {
            store,
            memory: RefCell::default(),
        }
    }

    /// The record of `today`. While the store refuses to be read, it is the
    /// last one read or saved. With none it is a fresh one.
    pub fn load(&self, today: WerdyDay) -> AdhkarRecord {
        // A refused read leaves the record in memory, which `held` returns.
        let _ = self.read_store(today);
        self.held(today)
    }

    /// Loads the record of `today`, applies `change` and saves it. On an
    /// error the record is kept in memory and the next change saves it again.
    /// A store that was never read is not written to.
    pub fn update(
        &self,
        today: WerdyDay,
        change: impl FnOnce(&mut AdhkarRecord),
    ) -> (AdhkarRecord, Result<(), StoreError>) {
        let read = self.read_store(today);
        let mut record = self.held(today);
        change(&mut record);
        let saved = if self.memory.borrow().read {
            self.save(&record)
        } else {
            read
        };
        let mut memory = self.memory.borrow_mut();
        memory.record = Some(record.clone());
        memory.unsaved = saved.is_err();
        (record, saved)
    }

    /// Forgets every count and choice.
    pub fn clear(&self) -> Result<(), StoreError> {
        self.memory.take();
        self.store.remove()
    }

    /// Takes what is stored into memory. Bad data is no record, so the reader
    /// starts fresh. A refused read is an error and changes nothing.
    fn read_store(&self, today: WerdyDay) -> Result<(), StoreError> {
        let mut memory = self.memory.borrow_mut();
        // Memory is ahead of a store that has been read and refused a save.
        if memory.read && memory.unsaved {
            return Ok(());
        }
        let text = self.store.read()?;
        let stored: Option<AdhkarRecord> = text.and_then(|text| serde_json::from_str(&text).ok());
        memory.record = match memory.record.take() {
            // Changes made before the store could be read.
            Some(held) if memory.unsaved => Some(match stored {
                Some(stored) => held.on(today).over(stored),
                None => held,
            }),
            _ => stored,
        };
        memory.read = true;
        Ok(())
    }

    /// The record in memory on `today`.
    fn held(&self, today: WerdyDay) -> AdhkarRecord {
        let record = self.memory.borrow().record.clone();
        record.map_or_else(|| AdhkarRecord::fresh(today), |record| record.on(today))
    }

    fn save(&self, record: &AdhkarRecord) -> Result<(), StoreError> {
        let text = serde_json::to_string(record)
            .map_err(|error| StoreError::Corrupt(Corruption::Json(error.to_string())))?;
        self.store.write(&text)
    }
}
