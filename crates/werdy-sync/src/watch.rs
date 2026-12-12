use crate::{Batch, Sync, SyncError, rows};
use werdy_store::OwnerData;

/// Why a saved watch view could not be written or read back. The text is
/// the text `SyncError::Invalid` held before this type existed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CheckpointError {
    /// serde could not write or read the saved state. Holds serde's own
    /// message, since its error type cannot be cloned or compared.
    Json(String),
    /// The saved state holds local rows, which a view never has.
    LocalRows,
}

impl std::fmt::Display for CheckpointError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Json(reason) => reason,
            Self::LocalRows => "a watch view has no local rows",
        })
    }
}

fn corrupt_checkpoint(error: &serde_json::Error) -> SyncError {
    SyncError::CorruptCheckpoint(CheckpointError::Json(error.to_string()))
}

/// An isolated projection of one owner's stream. No capture, push or mutable
/// records API is exposed. Drop this view when access is refused or left.
#[derive(Clone)]
pub struct WatchView {
    engine: Sync,
    records: OwnerData,
}
impl PartialEq for WatchView {
    fn eq(&self, other: &Self) -> bool {
        self.cursor() == other.cursor() && self.records == other.records
    }
}

impl WatchView {
    pub fn new() -> Result<Self, SyncError> {
        Ok(Self {
            engine: Sync::new("watch_view")?,
            records: OwnerData::default(),
        })
    }

    pub fn cursor(&self) -> u64 {
        self.engine.cursor
    }
    pub fn records(&self) -> &OwnerData {
        &self.records
    }

    /// Saves the stream state as JSON. The records are rebuilt from it on
    /// restore, so a resumed view matches one that read every page.
    pub fn save(&self) -> Result<String, SyncError> {
        serde_json::to_string(&self.engine).map_err(|error| corrupt_checkpoint(&error))
    }

    /// Rebuilds a view saved by [`Self::save`]. A view never captures or
    /// pushes, so saved state with local rows is refused.
    pub fn restore(saved: &str) -> Result<Self, SyncError> {
        let mut engine: Sync =
            serde_json::from_str(saved).map_err(|error| corrupt_checkpoint(&error))?;
        if !engine.outbox.is_empty() || !engine.local_only.is_empty() {
            return Err(SyncError::CorruptCheckpoint(CheckpointError::LocalRows));
        }
        engine.retry_held()?;
        let records = projected(&mut engine)?;
        Ok(Self { engine, records })
    }

    /// Pages must be complete through their cursor, including deferred headers.
    /// Bad input leaves both records and cursor untouched.
    pub fn apply(&mut self, page: Batch) -> Result<(), SyncError> {
        self.engine.validate_pull(&page, self.cursor())?;
        self.atomically(|view| {
            view.engine.retry_held()?;
            view.engine.accept_pull(page)?;
            rows::project(&mut view.engine, &mut view.records)
        })
    }

    /// Runs `step` on the view. When it fails, the view goes back to how it
    /// was before, as if `step` never ran.
    ///
    /// Nothing is copied up front: the engine keeps a log of the rows a page
    /// overwrites, and on failure the records are projected again from the
    /// restored engine, the same way [`Self::restore`] builds them. Steps may
    /// nest.
    pub fn atomically<T, E: From<SyncError>>(
        &mut self,
        step: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let savepoint = self.engine.savepoint();
        match step(self) {
            Ok(value) => {
                self.engine.commit(savepoint);
                Ok(value)
            }
            Err(error) => {
                self.engine.rollback(savepoint);
                // The same engine state projected before this step, so it
                // projects again. If it ever did not, the view starts over
                // from the first change: records and cursor then still agree,
                // and the caller reads the stream again. The step's own error
                // is the one to report.
                match projected(&mut self.engine) {
                    Ok(records) => self.records = records,
                    Err(_) => {
                        if let Ok(fresh) = Self::new() {
                            *self = fresh;
                        }
                    }
                }
                Err(error)
            }
        }
    }
}

/// The records a view of `engine` shows, built from nothing. Local ids
/// already handed out stay taken, as in a view that never stopped.
fn projected(engine: &mut Sync) -> Result<OwnerData, SyncError> {
    let mut records = OwnerData {
        last_deed_id: engine
            .bindings
            .iter()
            .map(|binding| binding.local.0)
            .max()
            .unwrap_or(0),
        ..OwnerData::default()
    };
    rows::project(engine, &mut records)?;
    Ok(records)
}
