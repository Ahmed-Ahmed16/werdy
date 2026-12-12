//! Undoing a page that failed part way, without copying the engine first.
//!
//! A watch view used to copy itself (engine and records) before every page,
//! so a bad page could leave it untouched. The copy grows with the whole
//! history. Instead, [`Sync::savepoint`] notes the few values a page can
//! change, and while a savepoint is open every accepted row that a page
//! overwrites is kept in a log. [`Sync::rollback`] puts those back.

use crate::{Accepted, HeldRow, Sync};

/// What the engine looked like when a page started. Pages only add accepted
/// rows, overwrite them (logged), replace the held rows, add bindings and
/// move the cursor, so this is enough to go back.
#[must_use = "a savepoint must be committed or rolled back"]
pub(crate) struct Savepoint {
    cursor: u64,
    next_deed: u64,
    accepted: usize,
    bindings: usize,
    held: Vec<HeldRow>,
    log: usize,
    /// Fields a page never changes, checked on rollback in debug builds.
    #[cfg(debug_assertions)]
    unchanged: (u64, usize, usize, usize),
}

/// Accepted rows a page overwrote, oldest first, while a savepoint is open.
#[derive(Debug, Default)]
pub(crate) struct UndoLog {
    open: usize,
    overwritten: Vec<(usize, Accepted)>,
}

/// A copy starts closed and empty: nothing would ever commit or roll back
/// the savepoints of the engine it was copied from.
impl Clone for UndoLog {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl UndoLog {
    /// Keeps the row at `at` as it was, if a savepoint is open.
    pub(crate) fn keep(&mut self, at: usize, row: &Accepted) {
        if self.open > 0 {
            self.overwritten.push((at, row.clone()));
        }
    }
}

impl Sync {
    pub(crate) fn savepoint(&mut self) -> Savepoint {
        self.undo.open += 1;
        Savepoint {
            cursor: self.cursor,
            next_deed: self.next_deed,
            accepted: self.accepted.len(),
            bindings: self.bindings.len(),
            held: self.held.clone(),
            log: self.undo.overwritten.len(),
            #[cfg(debug_assertions)]
            unchanged: self.unchanged(),
        }
    }

    #[cfg(debug_assertions)]
    fn unchanged(&self) -> (u64, usize, usize, usize) {
        (
            self.next_operation,
            self.observed.len(),
            self.outbox.len(),
            self.local_only.len(),
        )
    }

    /// Keeps what happened since `savepoint`.
    pub(crate) fn commit(&mut self, _savepoint: Savepoint) {
        self.close();
    }

    /// Puts the engine back as it was at `savepoint`.
    pub(crate) fn rollback(&mut self, savepoint: Savepoint) {
        #[cfg(debug_assertions)]
        debug_assert_eq!(
            savepoint.unchanged,
            self.unchanged(),
            "a page changed a field rollback does not restore"
        );
        // Newest first, so a row overwritten twice ends with its first value.
        while self.undo.overwritten.len() > savepoint.log {
            if let Some((at, row)) = self.undo.overwritten.pop()
                && let Some(slot) = self.accepted.get_mut(at)
            {
                *slot = row;
            }
        }
        self.accepted.truncate(savepoint.accepted);
        self.bindings.truncate(savepoint.bindings);
        self.cursor = savepoint.cursor;
        self.next_deed = savepoint.next_deed;
        self.held = savepoint.held;
        self.close();
    }

    /// An inner commit keeps its log entries: an outer savepoint may still
    /// roll back past them. The log empties when the last savepoint closes.
    fn close(&mut self) {
        self.undo.open = self.undo.open.saturating_sub(1);
        if self.undo.open == 0 {
            self.undo.overwritten.clear();
        }
    }
}
