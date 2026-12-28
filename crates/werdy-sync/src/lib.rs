//! The only seam between owner records and a backend (ADRs 0015, 0016, 0027).
//!
//! Call [`Sync::capture`] after local edits, even while offline. Save the whole
//! engine alongside `OwnerData`, atomically, after capture and after every sync
//! attempt, including errors. A failed attempt may have captured new edits.
//! Keep one engine per account and install. Never reuse it for another account.
//! The caller supplies a unique, lasting install id and runs sync in the background.
//! The optional `supabase` feature provides a network adapter. No executor or
//! blocking storage is hidden here.
//!
//! Share codes and watched streams use separate Supabase adapter RPCs.
//! [`WatchView`] projects watched records without capturing or pushing them.

#![forbid(unsafe_code)]

mod bindings;
mod cohort;
mod email;
mod fake;
mod incoming;
mod lookup;
pub use cohort::{
    Cohort, CohortFlagContext, CohortPerson, CohortStudent, MyCohort, WATCHER_INSTALL_PREFIX,
    WatcherOps, check_cohort_batch, check_watcher_batch,
};
pub use email::normalize_email;
mod reasons;
mod rows;
mod undo;
mod watch;
pub use reasons::{
    InputError, InvalidReason, LocalError, Refusal, ReplyError, RowError, StreamError, WatcherError,
};
pub use watch::{CheckpointError, WatchView};
#[cfg(feature = "supabase")]
mod supabase;

pub use fake::FakeBackend;
pub use incoming::{BatchRow, HeldRow};
pub use rows::{
    Change, DeedKey, DeedNoteRow, DeedRow, MAX_NAME_BYTES, MAX_NOTE_BYTES, QuranLogRow, Setting,
    StarterArchiveEdit, StarterEdit,
};
#[cfg(feature = "supabase")]
pub use supabase::PushSubscription;
#[cfg(feature = "supabase")]
pub use supabase::SupabaseBackend;
#[cfg(feature = "supabase")]
pub use supabase::auth::{Session, SupabaseAuth};
#[cfg(feature = "supabase")]
pub use supabase::sharing::{
    LinkRole, PersonalCode, SentWatchRequest, SharePerson, WATCH_REQUEST_LIMIT, WatchDirection,
    WatchPage, WatchRequest,
};
#[cfg(feature = "supabase")]
pub use supabase::warnings::{FlagWarning, FlagWarnings};

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use werdy_core::{DeedId, WerdyDay};
use werdy_store::OwnerData;

use bindings::Bindings;
use incoming::DeedDependency;
use lookup::Lookup;

/// Failures leave local records and queued operations available for retry.
#[derive(Clone, Debug, PartialEq)]
pub enum SyncError {
    Http(u16),
    Backend(String),
    /// Sync data was refused; the reason says why.
    Invalid(InvalidReason),
    /// A saved watch view could not be written or read back.
    CorruptCheckpoint(CheckpointError),
    Exhausted,
    WatchRequestLimit,
    CohortAccessDenied,
    StudentAlreadyInCohort,
    /// The deed or rule was added by a cohort watcher and is locked for the student.
    Locked,
    OperationReused,
    Collision(Box<Collision>),
}

impl std::fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(status) => write!(formatter, "Supabase returned HTTP {status}"),
            Self::Backend(reason) => write!(formatter, "sync backend failed: {reason}"),
            Self::Invalid(reason) => write!(formatter, "invalid sync data: {reason}"),
            Self::CorruptCheckpoint(reason) => write!(formatter, "invalid sync data: {reason}"),
            Self::OperationReused | Self::Collision(_) => {
                formatter.write_str("operation id reused for different change")
            }
            Self::Exhausted => formatter.write_str("sync counter exhausted"),
            Self::WatchRequestLimit => formatter.write_str("watch request limit reached"),
            Self::CohortAccessDenied => formatter.write_str("cohort access denied"),
            Self::StudentAlreadyInCohort => {
                formatter.write_str("student already belongs to a cohort")
            }
            Self::Locked => formatter.write_str("deed is locked by a cohort watcher"),
        }
    }
}

impl std::error::Error for SyncError {}

fn invalid(reason: impl Into<InvalidReason>) -> SyncError {
    SyncError::Invalid(reason.into())
}

/// A lasting operation identity makes an ambiguous network failure safe to retry.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pending {
    pub install: String,
    pub operation: u64,
    pub change: Change,
}

/// Server time in Unix milliseconds. Sequence breaks ties within a millisecond.
/// Time never decreases and sequence strictly increases within an account.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Stamp {
    pub received_at: u64,
    pub sequence: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Accepted {
    pub pending: Pending,
    pub stamp: Stamp,
}

/// Push acknowledges every operation in request order, with its original stamp
/// on retries. Pull returns a complete ordered stream through `cursor`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Batch {
    pub changes: Vec<BatchRow>,
    pub cursor: u64,
}

impl Batch {
    pub fn new(changes: Vec<Accepted>, cursor: u64) -> Self {
        Self {
            changes: changes.into_iter().map(BatchRow::from).collect(),
            cursor,
        }
    }
}

/// A checked pull from an attempt whose push hit an operation collision.
#[derive(Clone, Debug, PartialEq)]
pub struct Collision {
    install: String,
    from_cursor: u64,
    pulled: Batch,
}

/// Werdy operations, scoped by the adapter to one authenticated owner.
/// The cursor is a server sequence, never a phone timestamp. Push is atomic and
/// deduplicates `(install, operation)` forever, rejecting a changed retry payload.
/// Pull includes tombstones and must not omit operations through its cursor.
/// Native returned futures avoid an async trait crate and allow a Send executor.
/// The engine is generic because object dispatch is not needed at this seam.
pub trait Backend {
    fn push(&mut self, changes: &[Pending]) -> impl BackendFuture<Result<Batch, SyncError>>;
    fn pull(&mut self, cursor: u64) -> impl BackendFuture<Result<Batch, SyncError>>;
    /// Actual server time in Unix milliseconds, sampled on every sync attempt.
    fn server_time(&mut self) -> impl BackendFuture<Result<u64, SyncError>>;
}

/// Native backends can run on a Send executor. Browser fetch futures stay on
/// the browser thread, so wasm backends do not need Send.
#[cfg(not(target_arch = "wasm32"))]
pub trait BackendFuture<T>: Future<Output = T> + Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<T, F: Future<Output = T> + Send> BackendFuture<T> for F {}

#[cfg(target_arch = "wasm32")]
pub trait BackendFuture<T>: Future<Output = T> {}
#[cfg(target_arch = "wasm32")]
impl<T, F: Future<Output = T>> BackendFuture<T> for F {}

/// Server minus phone time. A positive offset means the phone is behind.
/// Estimate uses the midpoint of the caller's two clock samples. Network delay
/// adds uncertainty, reported as round trip time. Caller decides what to log.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ClockOffset {
    pub milliseconds: i128,
    pub round_trip_ms: u64,
}

/// Serializable outbox, cursor, row stamps and local id bindings.
/// Lists keep composite keys serializable in JSON. Phone revision timestamps
/// are never consulted. `merge_records` is for local tabs and would lose deeds
/// and choose marks by phone time, so it cannot implement this account merge.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sync {
    install: String,
    next_deed: u64,
    next_operation: u64,
    bindings: Bindings,
    #[serde(deserialize_with = "read_observed")]
    observed: Vec<Change>,
    outbox: Vec<Pending>,
    // Rows refused by server limits stay local until corrected.
    #[serde(default)]
    local_only: Vec<Change>,
    accepted: Vec<Accepted>,
    #[serde(default)]
    held: Vec<HeldRow>,
    cursor: u64,
    /// Rows a page overwrote while a savepoint is open. Never saved.
    #[serde(skip)]
    undo: undo::UndoLog,
}

// Older engines built before palette support existed implicitly observed
// the green palette (the original palette before gold became the default).
// Seeding green here keeps an upgrading device with saved Green from
// pushing a Green edit over an account palette such as Cream on its first sync.
// Engines built before the streak switch (0068) implicitly observed it on, the
// default, so an upgrading device never pushes "on" over another device's "off".
// The Quran plan (#530) is seeded with its default for the same reason.
fn read_observed<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Vec<Change>, D::Error> {
    let mut observed = Vec::<Change>::deserialize(input)?;
    if !observed
        .iter()
        .any(|row| matches!(row, Change::Setting(Setting::Palette(_))))
        && let Some(green) = werdy_store::Palette::from_code("green")
    {
        observed.push(Change::Setting(Setting::Palette(green)));
    }
    if !observed
        .iter()
        .any(|row| matches!(row, Change::Setting(Setting::ShowStreak(_))))
    {
        observed.push(Change::Setting(Setting::ShowStreak(true)));
    }
    if !observed
        .iter()
        .any(|row| matches!(row, Change::Setting(Setting::QuranPlan(_))))
    {
        observed.push(Change::Setting(Setting::QuranPlan(
            werdy_store::QuranPlan::default(),
        )));
    }
    Ok(observed)
}

impl Sync {
    /// Caller generates a unique install id, for example 128 random bits as hex,
    /// and saves it before use. Reinstall needs a new id.
    pub fn new(install: &str) -> Result<Self, SyncError> {
        rows::validate_install(install)?;
        Ok(Self {
            install: install.to_owned(),
            next_deed: 1,
            next_operation: 1,
            bindings: Bindings::default(),
            observed: rows::settings_snapshot(&werdy_store::Settings::default()),
            outbox: Vec::new(),
            local_only: Vec::new(),
            accepted: Vec::new(),
            held: Vec::new(),
            cursor: 0,
            undo: undo::UndoLog::default(),
        })
    }

    /// Last server sequence applied to this owner record.
    pub fn cursor(&self) -> u64 {
        self.cursor
    }

    /// Moves queued operations to a fresh id supplied by the caller.
    /// Deed keys already bound to local deeds keep their original install.
    pub fn move_install(&mut self, new_install: &str) -> Result<(), SyncError> {
        rows::validate_install(new_install)?;
        if new_install == self.install {
            return Err(invalid(StreamError::SameInstall));
        }
        let next = u64::try_from(self.outbox.len())
            .ok()
            .and_then(|count| count.checked_add(1))
            .ok_or(SyncError::Exhausted)?;
        self.install = new_install.to_owned();
        for (operation, row) in (1..next).zip(&mut self.outbox) {
            row.install.clone_from(&self.install);
            row.operation = operation;
        }
        self.next_operation = next;
        Ok(())
    }

    /// Applies the checked pull to the current queue, including edits made during the push.
    /// The caller supplies a fresh install and saves the engine and records together.
    pub fn recover_collision(
        &mut self,
        collision: &Collision,
        new_install: &str,
        records: &mut OwnerData,
    ) -> Result<(), SyncError> {
        if self.install != collision.install || self.cursor != collision.from_cursor {
            return Err(invalid(StreamError::ForeignCollision));
        }
        let mut staged = self.clone();
        staged.retry_held()?;
        let mut merged = records.clone();
        let pulled = &collision.pulled;
        staged.rebind_new_deeds(pulled, new_install);
        staged.drop_superseded(pulled);
        staged.move_install(new_install)?;
        staged.accept_pull(pulled.clone())?;
        rows::project_with_outbox(&mut staged, &mut merged)?;
        staged.remember_deed_keys(&mut merged);
        staged.observed = rows::snapshot(&mut staged, &merged)?;
        *self = staged;
        *records = merged;
        Ok(())
    }

    fn first_deed_headers<'a>(
        &'a self,
        pulled: &'a Batch,
    ) -> BTreeMap<&'a DeedKey, Option<&'a Option<DeedRow>>> {
        // Later renames of a shared deed keep its key. A held first header cannot prove a match.
        let mut first_headers = BTreeMap::new();
        for held in &self.held {
            if let Some(DeedDependency::Deed { id }) = &held.dependency {
                first_headers.entry(id).or_insert(None);
            }
        }
        for row in &pulled.changes {
            match row {
                BatchRow::Readable(accepted) => {
                    if let Change::Deed { id, row } = &accepted.pending.change {
                        first_headers.entry(id).or_insert(Some(row));
                    }
                }
                BatchRow::Held(held) => {
                    if let Some(DeedDependency::Deed { id }) = &held.dependency {
                        first_headers.entry(id).or_insert(None);
                    }
                }
            }
        }
        for accepted in &self.accepted {
            if let Change::Deed { id, .. } = &accepted.pending.change {
                first_headers.remove(id);
            }
        }
        first_headers
    }

    fn rebind_new_deeds(&mut self, pulled: &Batch, new_install: &str) {
        let mut first_headers = self.first_deed_headers(pulled);
        let mut conflicts = BTreeSet::new();
        for change in self
            .outbox
            .iter()
            .map(|row| &row.change)
            .chain(&self.local_only)
        {
            if let Change::Deed { id, row } = change
                && id.install == self.install
                && first_headers
                    .remove(id)
                    .is_some_and(|server| server != Some(row))
            {
                conflicts.insert(id.clone());
            }
        }
        self.bindings.update_remotes(|remote| {
            if conflicts.contains(remote) {
                remote.install = new_install.to_owned();
            }
        });
        for change in self
            .outbox
            .iter_mut()
            .map(|row| &mut row.change)
            .chain(&mut self.observed)
            .chain(&mut self.local_only)
        {
            if let Change::Deed { id, .. } | Change::Rule { id, .. } | Change::Mark { id, .. } =
                change
                && conflicts.contains(id)
            {
                id.install = new_install.to_owned();
            }
            if let Change::DeedNote {
                note: Some(note), ..
            } = change
            {
                for deed in &mut note.deeds {
                    if conflicts.contains(deed) {
                        deed.install = new_install.to_owned();
                    }
                }
                note.deeds.sort_unstable();
            }
            if let Change::QuranLog { log: Some(log), .. } = change {
                for deed in &mut log.filled {
                    if conflicts.contains(deed) {
                        deed.install = new_install.to_owned();
                    }
                }
                log.filled.sort_unstable();
            }
            if let Change::StarterDeedAlias { from, into } = change {
                for deed in [from, into] {
                    if conflicts.contains(deed) {
                        deed.install = new_install.to_owned();
                    }
                }
            }
        }
    }

    fn drop_superseded(&mut self, pulled: &Batch) {
        let receipts: BTreeMap<_, _> = pulled
            .changes
            .iter()
            .filter_map(BatchRow::accepted)
            .map(|row| {
                (
                    (row.pending.install.as_str(), row.pending.operation),
                    &row.pending,
                )
            })
            .collect();
        let mut matched = BTreeSet::new();
        // Walk newest first. A matching clear also settles older values of that row.
        self.outbox.reverse();
        self.outbox.retain(|pending| {
            let key = pending.change.key();
            if receipts.get(&(pending.install.as_str(), pending.operation)) == Some(&pending) {
                matched.insert(key);
                false
            } else {
                !matched.contains(&key)
            }
        });
        self.outbox.reverse();
    }

    pub fn outbox(&self) -> &[Pending] {
        &self.outbox
    }

    /// Reasons oversized rows remain local. Caller logs these without row contents.
    pub fn local_only_errors(&self) -> Vec<SyncError> {
        self.local_only
            .iter()
            .filter_map(|row| rows::validate_capture_limits(row).err())
            .collect()
    }

    fn keep_local(&mut self, change: Change) {
        self.local_only.retain(|row| row.key() != change.key());
        self.local_only.push(change);
    }

    fn discard_delete_mark_tombstones(&mut self) {
        // Older snapshots derived mark clears after the deed deletion.
        // Inspect capture order before push batching groups the headers.
        let mut deleted = BTreeSet::new();
        self.outbox.retain(|pending| match &pending.change {
            Change::Deed { id, row } => {
                if row.is_none() {
                    deleted.insert(id.clone());
                } else {
                    deleted.remove(id);
                }
                true
            }
            Change::Mark {
                id, entry: None, ..
            } => !deleted.contains(id),
            _ => true,
        });
    }

    fn quarantine_oversized(&mut self) {
        let blocked: std::collections::BTreeSet<_> = self
            .outbox
            .iter()
            .filter(|row| rows::validate_capture_limits(&row.change).is_err())
            .filter_map(|row| row.change.deed_id().cloned())
            .collect();
        let pending = std::mem::take(&mut self.outbox);
        for row in pending {
            if rows::validate_capture_limits(&row.change).is_err()
                || row.change.deed_id().is_some_and(|id| blocked.contains(id))
            {
                self.keep_local(row.change);
            } else {
                self.outbox.push(row);
            }
        }
    }

    /// Installs a completed background copy while keeping edits captured since
    /// that copy started. Existing local id bindings take priority, so a deed
    /// created during the request cannot alias a newly downloaded deed.
    /// The caller must save this engine and the resulting records atomically.
    pub fn finish_from(
        &mut self,
        completed: &Self,
        records: &mut OwnerData,
    ) -> Result<(), SyncError> {
        if self.install != completed.install
            || self.next_operation < completed.next_operation
            || self.cursor > completed.cursor
            || !completed.outbox.is_empty()
        {
            return Err(invalid(StreamError::ForeignBackground));
        }
        let mut staged = self.clone();
        for row in &completed.accepted {
            staged.accept(row.clone())?;
        }
        staged.held.clone_from(&completed.held);
        staged.cursor = completed.cursor;
        let mut local_keys: BTreeSet<_> = staged.local_only.iter().map(Change::key).collect();
        for row in &completed.local_only {
            if local_keys.insert(row.key()) {
                staged.local_only.push(row.clone());
            }
        }
        staged
            .outbox
            .retain(|pending| pending.operation >= completed.next_operation);
        let queued: BTreeSet<_> = staged
            .outbox
            .iter()
            .map(|pending| pending.change.key())
            .collect();
        staged.local_only.retain(|row| !queued.contains(&row.key()));
        let mut merged = records.clone();
        rows::project_with_outbox(&mut staged, &mut merged)?;
        staged.observed = rows::snapshot(&mut staged, &merged)?;
        *self = staged;
        *records = merged;
        Ok(())
    }

    /// Captures changed rows, including explicit clears and deed deletion.
    /// First capture imports all local history with fresh namespaced deed ids.
    /// Remote deeds retain their wire ids through saved bindings. Existing local
    /// numeric ids need no migration and two offline counters cannot collide.
    /// Untouched default settings do not replace account preferences on import.
    /// Oversized rows and their related deed rows stay local until corrected,
    /// including on first capture. Other rows can still queue and sync. Inspect
    /// `local_only_errors` to log the reasons without exposing row contents.
    /// No state changes on invalid local input or counter exhaustion.
    pub fn capture(&mut self, records: &OwnerData) -> Result<(), SyncError> {
        let mut staged = self.clone();
        staged.discard_delete_mark_tombstones();
        staged.quarantine_oversized();
        for (local, remote) in &records.sync.deed_keys {
            rows::validate_install(&remote.install)?;
            if remote.sequence == 0
                || staged.bindings.iter().any(|binding| {
                    (binding.local == *local && binding.remote != *remote)
                        || (binding.remote == *remote && binding.local != *local)
                })
            {
                return Err(invalid(StreamError::DeedIdentity));
            }
            if !staged.bindings.has_local(*local) {
                staged.bindings.push(*local, remote.clone());
            }
            if remote.install == staged.install {
                staged.next_deed = staged
                    .next_deed
                    .max(remote.sequence.checked_add(1).ok_or(SyncError::Exhausted)?);
            }
        }
        let snapshot = rows::snapshot(&mut staged, records)?;
        let blocked: std::collections::BTreeSet<_> = snapshot
            .iter()
            .filter(|row| rows::validate_capture_limits(row).is_err())
            .filter_map(|row| row.deed_id().cloned())
            .collect();
        // A full snapshot holds every row of the history, so look rows up in
        // indexes built once instead of scanning the lists for each row.
        let observed = std::mem::take(&mut staged.observed);
        let seen = Lookup::new(&observed, Change::key);
        let mut local_keys: BTreeSet<_> = staged.local_only.iter().map(Change::key).collect();
        for change in &snapshot {
            let key = change.key();
            if change.deed_id().is_some_and(|id| blocked.contains(id))
                || rows::validate_capture_limits(change).is_err()
            {
                // As in `keep_local`: an older row for the key leaves first.
                if !local_keys.insert(key.clone()) {
                    staged.local_only.retain(|row| row.key() != key);
                }
                staged.local_only.push(change.clone());
                continue;
            }
            if !seen.contains(&key, change) || local_keys.contains(&key) {
                let operation = staged.next_operation;
                staged.next_operation = operation.checked_add(1).ok_or(SyncError::Exhausted)?;
                let mut pending = Pending {
                    install: staged.install.clone(),
                    operation,
                    change: change.clone(),
                };
                rows::capture_starter_edit(&mut pending.change, &observed, records);
                rows::validate_pending(&pending)?;
                if local_keys.remove(&key) {
                    staged.local_only.retain(|row| row.key() != key);
                }
                staged.outbox.push(pending);
            }
        }
        staged.observed = snapshot;
        *self = staged;
        Ok(())
    }

    /// Local deeds with a held header, rule or mark in the server stream.
    pub fn held_deed_ids(&self) -> BTreeSet<DeedId> {
        let held_keys: BTreeSet<_> = self
            .held
            .iter()
            .filter_map(|row| match row.dependency.as_ref()? {
                DeedDependency::Deed { id }
                | DeedDependency::Rule { id, .. }
                | DeedDependency::Mark { id } => Some(id),
            })
            .collect();
        self.bindings
            .iter()
            .filter_map(|binding| held_keys.contains(&binding.remote).then_some(binding.local))
            .collect()
    }

    /// Local marks and clears captured but not yet acknowledged by the server.
    pub fn unsent_marks(&self) -> std::collections::BTreeSet<(DeedId, WerdyDay)> {
        self.outbox
            .iter()
            .filter_map(|pending| match &pending.change {
                Change::Mark { id, day, .. } => {
                    self.bindings.local_of(id).map(|local| (local, *day))
                }
                _ => None,
            })
            .collect()
    }

    /// After capture, persist these domain identities with the same records.
    /// They survive deletion of the account session and sync cursor.
    pub fn remember_deed_keys(&self, records: &mut OwnerData) {
        records.sync.deed_keys = self.remembered_deed_keys(records);
    }

    /// The deed keys `remember_deed_keys` would leave in `records`, without
    /// changing them, so a caller copies the records only when keys change.
    pub fn remembered_deed_keys(&self, records: &OwnerData) -> BTreeMap<DeedId, DeedKey> {
        let ids = records.retained_deed_ids();
        let mut keys: BTreeMap<_, _> = records
            .sync
            .deed_keys
            .iter()
            .filter(|(id, _)| ids.contains(id))
            .map(|(id, key)| (*id, key.clone()))
            .collect();
        for binding in self.bindings.iter() {
            if ids.contains(&binding.local) {
                keys.insert(binding.local, binding.remote.clone());
            }
        }
        keys
    }

    /// Captures edits, measures the clock, pushes then pulls from the last read
    /// cursor. The push cursor must not skip changes made by another phone.
    /// On collision, return a checked pull for `recover_collision` and keep the queue.
    /// Oversized rows are retained separately as local only data.
    /// Backend retries keep original server stamps, even if a reply was lost.
    /// A failed pull or validation keeps the queue available for retry.
    pub async fn sync<B: Backend>(
        &mut self,
        backend: &mut B,
        records: &mut OwnerData,
        mut phone_time: impl FnMut() -> u64,
    ) -> Result<ClockOffset, SyncError> {
        self.capture(records)?;
        let mut staged = self.clone();
        staged.retry_held()?;
        let before = phone_time();
        let server_time = backend.server_time().await?;
        let after = phone_time();
        let round_trip_ms = after
            .checked_sub(before)
            .ok_or_else(|| invalid(StreamError::ClockBackwards))?;
        let milliseconds = i128::from(server_time) - (i128::from(before) + i128::from(after)) / 2;
        let mut pushed = Batch {
            changes: Vec::new(),
            cursor: self.cursor,
        };
        let mut collision = false;
        // Keep a deed's rules or starter alias with its header or removal.
        let mut batches = std::collections::VecDeque::from(Self::push_batches(&self.outbox, 32));
        while let Some(batch) = batches.pop_front() {
            let receipt = match backend.push(&batch).await {
                Err(SyncError::Locked) => {
                    // A locked header or rule rejects its whole request. Retry each
                    // deed separately so marks and other edits still reach the server.
                    let groups = Self::push_batches(&batch, 1);
                    if groups.len() > 1 {
                        for group in groups.into_iter().rev() {
                            batches.push_front(group);
                        }
                    } else if batch
                        .iter()
                        .all(|op| Self::atomic_deed_group(&op.change).is_some())
                    {
                        let refused = Lookup::new(&batch, |op| op.operation);
                        staged
                            .outbox
                            .retain(|op| !refused.contains(&op.operation, op));
                    } else {
                        return Err(SyncError::Locked);
                    }
                    continue;
                }
                Err(SyncError::OperationReused) => {
                    collision = true;
                    break;
                }
                result => result?,
            };
            if receipt.changes.len() != batch.len()
                || receipt
                    .changes
                    .iter()
                    .zip(&batch)
                    .any(|(row, pending)| row.accepted().map(|row| &row.pending) != Some(pending))
                || receipt.cursor < pushed.cursor
            {
                return Err(invalid(StreamError::IncompleteAck));
            }
            pushed.cursor = receipt.cursor;
            pushed.changes.extend(receipt.changes);
        }
        if self.outbox.is_empty() {
            pushed = backend.push(&[]).await?;
        }
        if !collision {
            staged.validate_push(&pushed)?;
        }
        let pulled = backend.pull(self.cursor).await?;
        self.validate_pull(&pulled, pushed.cursor)?;
        let streamed = Lookup::new(&pulled.changes, BatchRow::stamp);
        for receipt in &pushed.changes {
            if !streamed.contains(&receipt.stamp(), receipt) {
                return Err(invalid(StreamError::ReceiptDiffers));
            }
        }
        if collision {
            return Err(SyncError::Collision(Box::new(Collision {
                install: self.install.clone(),
                from_cursor: self.cursor,
                pulled,
            })));
        }
        staged.outbox.clear();
        staged.accept_pull(pulled)?;
        let mut merged = records.clone();
        rows::project_with_outbox(&mut staged, &mut merged)?;
        staged.observed = rows::snapshot(&mut staged, &merged)?;
        *records = merged;
        *self = staged;
        Ok(ClockOffset {
            milliseconds,
            round_trip_ms,
        })
    }

    fn push_batches(outbox: &[Pending], limit: usize) -> Vec<Vec<Pending>> {
        let mut batches: Vec<Vec<Pending>> = vec![Vec::new()];
        let mut grouped = std::collections::BTreeSet::new();
        for pending in outbox {
            let group = match Self::atomic_deed_group(&pending.change) {
                Some(id) => {
                    if !grouped.insert(id.clone()) {
                        continue;
                    }
                    outbox
                        .iter()
                        .filter(|pending| Self::atomic_deed_group(&pending.change) == Some(id))
                        .cloned()
                        .collect::<Vec<_>>()
                }
                None => vec![pending.clone()],
            };
            if let Some(batch) = batches.last_mut() {
                if !batch.is_empty() && batch.len() + group.len() > limit {
                    batches.push(group);
                } else {
                    batch.extend(group);
                }
            }
        }
        batches
            .into_iter()
            .filter(|batch| !batch.is_empty())
            .collect()
    }

    fn atomic_deed_group(change: &Change) -> Option<&DeedKey> {
        match change {
            Change::Deed { id, .. } | Change::Rule { id, .. } => Some(id),
            Change::StarterDeedAlias { from, .. } => Some(from),
            _ => None,
        }
    }

    fn validate_push(&self, pushed: &Batch) -> Result<(), SyncError> {
        if pushed.changes.len() != self.outbox.len() || pushed.cursor < self.cursor {
            return Err(invalid(StreamError::IncompleteAck));
        }
        let pending: Vec<_> = Self::push_batches(&self.outbox, 32)
            .into_iter()
            .flatten()
            .collect();
        for (row, pending) in pushed.changes.iter().zip(&pending) {
            let accepted = row
                .accepted()
                .ok_or_else(|| invalid(StreamError::AckUnreadable))?;
            validate_accepted(accepted, pushed.cursor)?;
            if &accepted.pending != pending {
                return Err(invalid(StreamError::AckOtherOperation));
            }
        }
        Ok(())
    }

    fn validate_pull(&self, pulled: &Batch, pushed_cursor: u64) -> Result<(), SyncError> {
        if pulled.cursor < pushed_cursor {
            return Err(invalid(StreamError::CursorBackwards));
        }
        let mut previous = self.cursor;
        let mut previous_time = self
            .accepted
            .iter()
            .map(|row| row.stamp.received_at)
            .chain(self.held.iter().map(|row| row.stamp.received_at))
            .max()
            .unwrap_or(0);
        for row in &pulled.changes {
            let stamp = row.stamp();
            match row {
                BatchRow::Readable(accepted) => validate_accepted(accepted, pulled.cursor)?,
                BatchRow::Held(held) => {
                    rows::validate_operation(&held.install, held.operation)?;
                    validate_stamp(stamp, pulled.cursor)?;
                }
            }
            if stamp.sequence != previous.checked_add(1).ok_or(SyncError::Exhausted)?
                || stamp.received_at < previous_time
            {
                return Err(invalid(StreamError::OutOfOrder));
            }
            previous = stamp.sequence;
            previous_time = stamp.received_at;
        }
        if previous != pulled.cursor {
            return Err(invalid(StreamError::CursorSkipped));
        }
        Ok(())
    }

    fn retry_held(&mut self) -> Result<(), SyncError> {
        for held in std::mem::take(&mut self.held) {
            if let Some(accepted) = held.decode() {
                validate_accepted(&accepted, self.cursor)?;
                self.accept(accepted)?;
            } else {
                self.held.push(held);
            }
        }
        Ok(())
    }

    fn accept_pull(&mut self, pulled: Batch) -> Result<(), SyncError> {
        // A long stream is read in many pages. Looking each row up by key keeps
        // a page linear in its size instead of in the whole stream.
        let mut index: Option<BTreeMap<rows::RowKey, usize>> = None;
        for row in pulled.changes {
            match row {
                BatchRow::Readable(accepted) => {
                    let index = index.get_or_insert_with(|| {
                        self.accepted
                            .iter()
                            .enumerate()
                            .map(|(at, row)| (row.pending.change.key(), at))
                            .collect()
                    });
                    let key = accepted.pending.change.key();
                    let at = self.accept_at(accepted, index.get(&key).copied())?;
                    index.insert(key, at);
                }
                BatchRow::Held(held) => self.held.push(held),
            }
        }
        self.cursor = pulled.cursor;
        Ok(())
    }

    fn accept(&mut self, incoming: Accepted) -> Result<(), SyncError> {
        let key = incoming.pending.change.key();
        let position = self
            .accepted
            .iter()
            .position(|row| row.pending.change.key() == key);
        self.accept_at(incoming, position).map(|_| ())
    }

    /// Stores `incoming` over the row at `position`, which must hold the same
    /// key, or adds it. Returns where the row for this key now is.
    fn accept_at(
        &mut self,
        mut incoming: Accepted,
        position: Option<usize>,
    ) -> Result<usize, SyncError> {
        if let Some(at) = position {
            let current = self
                .accepted
                .get_mut(at)
                .ok_or_else(|| invalid(StreamError::AcceptedIndex))?;
            self.undo.keep(at, current);
            if incoming.stamp < current.stamp {
                // A held header can become readable after a newer plain header.
                current
                    .pending
                    .change
                    .inherit_deed_metadata(&incoming.pending.change);
                return Ok(at);
            }
            incoming
                .pending
                .change
                .inherit_deed_metadata(&current.pending.change);
            if incoming.stamp == current.stamp && incoming != *current {
                return Err(invalid(StreamError::StampTwoValues));
            }
            if incoming.stamp > current.stamp {
                *current = incoming;
            }
            return Ok(at);
        }
        self.accepted.push(incoming);
        Ok(self.accepted.len() - 1)
    }

    fn wire_id(&mut self, local: DeedId) -> Result<DeedKey, SyncError> {
        if let Some(remote) = self.bindings.remote_of(local) {
            return Ok(remote.clone());
        }
        let sequence = self.next_deed;
        self.next_deed = sequence.checked_add(1).ok_or(SyncError::Exhausted)?;
        let remote = DeedKey {
            install: self.install.clone(),
            sequence,
        };
        self.bindings.push(local, remote.clone());
        Ok(remote)
    }

    fn local_id(&mut self, remote: &DeedKey, records: &mut OwnerData) -> Result<DeedId, SyncError> {
        if let Some(local) = self.bindings.local_of(remote) {
            return Ok(local);
        }
        let candidate = records.next_deed_id();
        if candidate.0 <= records.last_deed_id
            || records.deleted_deeds.contains(&candidate)
            || records.deeds.iter().any(|deed| deed.id == candidate)
            || self.bindings.has_local(candidate)
        {
            return Err(SyncError::Exhausted);
        }
        records.last_deed_id = candidate.0;
        self.bindings.push(candidate, remote.clone());
        Ok(candidate)
    }
}

fn validate_accepted(accepted: &Accepted, cursor: u64) -> Result<(), SyncError> {
    rows::validate_pending(&accepted.pending)?;
    validate_stamp(accepted.stamp, cursor)
}

fn validate_stamp(stamp: Stamp, cursor: u64) -> Result<(), SyncError> {
    if stamp.sequence == 0 || stamp.sequence > cursor {
        return Err(invalid(StreamError::StampOutsideCursor));
    }
    Ok(())
}
