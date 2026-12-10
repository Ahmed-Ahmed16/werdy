use crate::{Batch, SYNC_SCHEMA, Sync, SyncError, rows};
use werdy_store::OwnerData;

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
        serde_json::to_string(&self.engine).map_err(|error| SyncError::Invalid(error.to_string()))
    }

    /// Rebuilds a view saved by [`Self::save`]. A view never captures or
    /// pushes, so saved state with local rows is refused.
    /// A checkpoint from another sync schema needs a replay from the first row.
    pub fn restore(saved: &str) -> Result<Self, SyncError> {
        let mut engine: Sync =
            serde_json::from_str(saved).map_err(|error| SyncError::Invalid(error.to_string()))?;
        if engine.schema != SYNC_SCHEMA {
            return Err(SyncError::Invalid(
                "watch checkpoint uses a different sync schema".to_owned(),
            ));
        }
        if !engine.outbox.is_empty() || !engine.local_only.is_empty() {
            return Err(SyncError::Invalid(
                "a watch view has no local rows".to_owned(),
            ));
        }
        engine.retry_held()?;
        // Local ids already handed out stay taken, as in a view that never stopped.
        let mut records = OwnerData {
            last_deed_id: engine
                .bindings
                .iter()
                .map(|binding| binding.local.0)
                .max()
                .unwrap_or(0),
            ..OwnerData::default()
        };
        rows::project(&mut engine, &mut records)?;
        Ok(Self { engine, records })
    }

    /// Pages must be complete through their cursor, including deferred headers.
    /// Bad input leaves both records and cursor untouched.
    pub fn apply(&mut self, page: Batch) -> Result<(), SyncError> {
        let mut staged = self.clone();
        staged.engine.retry_held()?;
        self.engine.validate_pull(&page, self.cursor())?;
        staged.engine.accept_pull(page)?;
        rows::project(&mut staged.engine, &mut staged.records)?;
        *self = staged;
        Ok(())
    }
}
