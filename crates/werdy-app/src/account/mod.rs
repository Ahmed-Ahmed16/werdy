//! Account state owns the durable outbox. UI edits use the same store wrapper
//! as background completion, so neither can overwrite the other's snapshot.

pub mod cohort;
pub mod config;
pub mod runtime;
pub mod sharing;
pub mod signin;
pub mod storage;

use crate::platform::tab_lock::{self, TabLock};
use serde::{Deserialize, Serialize};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    rc::Rc,
};
use storage::{File, Vault};
use werdy_core::DeedId;
use werdy_store::{OwnerData, Store, StoreError, from_json, to_json};
use werdy_sync::{Session, Sync, SyncError};

#[derive(Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub owner_id: String,
    pub install_id: String,
    pub engine: Sync,
    /// Write ahead copy: engine and records commit in one file or storage key.
    /// Holds the records' JSON text; see [`records_field`] for how it is saved.
    #[serde(with = "records_field")]
    pub records: String,
    pub last_sync: Option<u64>,
}

/// Turns on saving the records as nested JSON inside the checkpoint, instead
/// of as one escaped JSON string (#447). Nested JSON skips escaping and
/// unescaping the whole history on every write and read.
///
/// Every build from this one on reads both forms, but builds before it read
/// only the string. So this stays off until no build older than this one is
/// in use, including one a release could be rolled back to. Then the owner
/// turns it on.
pub(crate) const SAVE_NESTED_RECORDS: bool = false;

/// How the checkpoint saves its records: as nested JSON when
/// [`SAVE_NESTED_RECORDS`] is on, else as a JSON string. Reading takes either.
pub(crate) mod records_field {
    use serde::{
        Deserialize, Deserializer, Serialize, Serializer, de::Error as _, ser::Error as _,
    };
    use serde_json::value::RawValue;

    pub fn serialize<S: Serializer>(records: &str, output: S) -> Result<S::Ok, S::Error> {
        write(records, super::SAVE_NESTED_RECORDS, output)
    }

    pub(crate) fn write<S: Serializer>(
        records: &str,
        nested: bool,
        output: S,
    ) -> Result<S::Ok, S::Error> {
        if nested {
            RawValue::from_string(records.to_owned())
                .map_err(S::Error::custom)?
                .serialize(output)
        } else {
            records.serialize(output)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<String, D::Error> {
        let raw = <Box<RawValue>>::deserialize(input)?;
        let text = raw.get();
        match text.as_bytes().first() {
            // Saved as a string: the records' JSON, escaped.
            Some(b'"') => serde_json::from_str(text).map_err(D::Error::custom),
            Some(b'{') => Ok(text.to_owned()),
            _ => Err(D::Error::custom("records must be an object or a string")),
        }
    }
}

/// Times use monotonic elapsed milliseconds, so a wrong wall clock cannot
/// postpone a retry or a periodic sync for years.
#[derive(Default)]
pub struct Schedule {
    due: Option<u64>,
    periodic: Option<u64>,
    running: bool,
    dirty: bool,
    /// Sync now was tapped. Kept apart from `due`, so a save's debounce
    /// cannot push it back.
    requested: bool,
}

/// How long a save waits before it syncs, so quick taps share one sync.
pub(crate) const SYNC_AFTER_SAVE_MS: u64 = 3_000;
/// How long after a good sync the next one runs on its own.
pub(crate) const SYNC_EVERY_MS: u64 = 300_000;
/// How long after a failed sync it tries again.
pub(crate) const SYNC_RETRY_MS: u64 = 30_000;

impl Schedule {
    pub fn is_running(&self) -> bool {
        self.running
    }
    pub fn saved(&mut self, now: u64) {
        self.due = Some(now.saturating_add(SYNC_AFTER_SAVE_MS));
        self.dirty = true;
    }
    pub fn start(&mut self, now: u64) -> bool {
        let requested = self.requested.then_some(0);
        let due = self
            .due
            .into_iter()
            .chain(self.periodic)
            .chain(requested)
            .min();
        if self.running || due.is_none_or(|due| now < due) {
            return false;
        }
        self.running = true;
        self.requested = false;
        self.dirty = false;
        true
    }
    pub fn finish(&mut self, now: u64, success: bool) {
        self.running = false;
        self.periodic = success.then(|| now.saturating_add(SYNC_EVERY_MS));
        if !self.dirty {
            self.due = (!success).then(|| now.saturating_add(SYNC_RETRY_MS));
        }
    }
    pub fn immediate(&mut self) {
        self.periodic = Some(0);
    }
    /// The person asked to sync now. A run already going finishes first,
    /// then one more starts, so changes made during it are sent too.
    pub fn sync_now(&mut self) {
        self.requested = true;
    }
}

/// Kept alongside the credentials in the same atomic vault write. Older
/// installations have no sign in ID until their next explicit sign in.
#[derive(Serialize, Deserialize)]
struct SavedSession {
    #[serde(flatten)]
    session: Session,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sign_in_id: Option<String>,
}

#[derive(Default)]
pub struct Account {
    pub sharing_busy: bool,
    pub session: Option<Session>,
    session_write_pending: bool,
    sign_in_id: Option<String>,
    pub checkpoint: Option<Checkpoint>,
    pub schedule: Schedule,
    pub generation: u64,
    pub error: Option<&'static str>,
    pub signing_in: bool,
    pub signing_out: bool,
    pub flag_warnings: Option<werdy_sync::FlagWarnings>,
}

impl Account {
    /// A read of the server head is useful only between successful full runs.
    /// A pending save, manual request or error retry already has its own deadline.
    fn probe_generation(&self) -> Option<u64> {
        (self.session.is_some()
            && self.checkpoint.is_some()
            && self.schedule.periodic.is_some()
            && !self.schedule.running
            && !self.schedule.requested
            && self.schedule.due.is_none()
            && !self.sharing_busy)
            .then_some(self.generation)
    }

    fn observed_remote_head(&mut self, generation: u64, cursor: u64) {
        if self.probe_generation() == Some(generation)
            && self
                .checkpoint
                .as_ref()
                .is_some_and(|c| c.engine.cursor() < cursor)
        {
            self.schedule.sync_now();
        }
    }

    fn reset(&mut self) {
        *self = Self {
            generation: self.generation.wrapping_add(1),
            ..Self::default()
        };
    }
}

pub struct AccountStore {
    pub active_task: RefCell<Option<dioxus::dioxus_core::Task>>,
    pub inner: Rc<dyn Store>,
    pub vault: Rc<dyn Vault>,
    pub account: RefCell<Account>,
    pub enabled: bool,
    /// Identifies this copy of the app for the sync lease.
    tab: String,
    /// The checkpoint JSON this copy last read or wrote, so an unchanged
    /// checkpoint is not parsed again.
    seen: RefCell<Seen>,
    /// Moves each time the checkpoint in memory is replaced, by a write here
    /// or a read of another copy's write (#447).
    checkpoint_token: Cell<u64>,
    /// The records token of the most recent save, while the store holds
    /// exactly the records that save was given.
    saved_token: Cell<Option<u64>>,
    /// Lets one copy of the app at a time read and rewrite the lease.
    lock: Rc<dyn TabLock>,
}

/// The checkpoint JSON this copy last read or wrote, as a fingerprint (a
/// hash and a length), not the text (#447). When reading it already parsed
/// the records inside, they wait here for the next `load`, so a cold start
/// parses the saved history once, not twice (#444).
#[derive(Default)]
struct Seen {
    json: Option<(u64, usize)>,
    records: Option<OwnerData>,
}

impl Seen {
    fn new(json: &str) -> Self {
        Self {
            json: Some(werdy_store::fingerprint(json)),
            records: None,
        }
    }

    /// Whether `json` is the text seen last. A different length answers
    /// at once; only the same length pays for a hash. Two different texts of
    /// the same length match by chance about once in 2^64 compares, the
    /// same odds the plain store's `TextWatch` accepts.
    fn is(&self, json: &str) -> bool {
        self.json.is_some_and(|(_, len)| len == json.len())
            && self.json == Some(werdy_store::fingerprint(json))
    }
}

pub const LEASE_MS: u64 = 120_000;
pub type Flight = (Session, Checkpoint, u64);

#[derive(Serialize, Deserialize)]
struct Lease {
    holder: String,
    /// Wall clock milliseconds, shared by every copy on the device.
    until: u64,
}

fn storage_error() -> StoreError {
    StoreError::Backend("could not save account state".into())
}

impl AccountStore {
    pub fn open(inner: Rc<dyn Store>, vault: Rc<dyn Vault>, enabled: bool) -> Self {
        let mut account = Account::default();
        let mut seen = Seen::default();
        if enabled {
            match restore_parsed(vault.as_ref()) {
                Ok((session, checkpoint)) => {
                    if let Some(saved) = session {
                        account.sign_in_id = saved.sign_in_id;
                        account.session = Some(saved.session);
                    }
                    account.checkpoint = checkpoint.map(|(checkpoint, json, records)| {
                        seen = Seen {
                            records: Some(records),
                            ..Seen::new(&json)
                        };
                        checkpoint
                    });
                    if account.session.is_some() {
                        account.schedule.immediate();
                    }
                }
                Err(_) => account.error = Some("account-storage-error"),
            }
        }
        Self {
            inner,
            vault,
            account: RefCell::new(account),
            enabled,
            active_task: RefCell::new(None),
            tab: signin::random_hex::<16>().unwrap_or_else(|()| runtime::elapsed_ms().to_string()),
            seen: RefCell::new(seen),
            checkpoint_token: Cell::new(0),
            saved_token: Cell::new(None),
            lock: tab_lock::open(),
        }
    }

    /// Replaces the lock this copy shares with other copies of the app.
    #[cfg(test)]
    #[must_use]
    pub fn with_tab_lock(mut self, lock: Rc<dyn TabLock>) -> Self {
        self.lock = lock;
        self
    }

    /// Runs `job` while no other copy of the app runs a locked job: at once,
    /// or after the copy that holds the lock finishes.
    pub fn with_lock(self: &Rc<Self>, job: impl FnOnce(&Self) + 'static) {
        let store = Rc::clone(self);
        self.lock.run(Box::new(move || job(&store)));
    }

    /// Like `with_lock`, for async code that needs the job's result. `None`
    /// means the job was dropped without running.
    pub async fn locked<T: 'static>(
        self: &Rc<Self>,
        job: impl FnOnce(&Self) -> T + 'static,
    ) -> Option<T> {
        let (sender, receiver) = tab_lock::oneshot();
        self.with_lock(move |store| sender.send(job(store)));
        receiver.await
    }

    /// Starts a sync run if no other copy of the app on this device holds
    /// the sync lease. Reads what another copy saved before starting the run.
    pub fn claim_flight(&self, now: u64) -> Result<Option<Flight>, StoreError> {
        if !self.take_lease(now)? {
            return Ok(None);
        }
        let claimed = {
            let mut account = self.account.borrow_mut();
            self.reread_checkpoint(&mut account).map(|()| {
                account
                    .session
                    .clone()
                    .zip(account.checkpoint.clone())
                    .map(|(session, checkpoint)| (session, checkpoint, account.generation))
            })
        };
        if !matches!(claimed, Ok(Some(_))) {
            self.release_flight();
        }
        claimed
    }

    /// Gives the sync lease back so another copy can sync. A copy that
    /// closes mid run never calls this; its lease runs out after `LEASE_MS`.
    /// Starts a sync at the background loop's next check, within about a
    /// second. Does nothing while signed out.
    pub fn sync_now(&self) {
        let mut account = self.account.borrow_mut();
        if account.session.is_some() {
            account.schedule.sync_now();
        }
    }

    pub fn release_flight(&self) {
        let ours = self
            .vault
            .read(File::Lease)
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str::<Lease>(&json).ok())
            .is_some_and(|lease| lease.holder == self.tab);
        if ours && self.vault.remove(File::Lease).is_err() {
            dioxus::prelude::warn!("Sync lease release failed; it runs out by itself");
        }
    }

    /// Pushes this copy's lease forward while its sync runs, so a run longer
    /// than `LEASE_MS` does not let a second copy start. A lease another copy
    /// holds, or none, is left alone.
    pub fn renew_lease(&self, now: u64) -> Result<(), StoreError> {
        let ours = self
            .vault
            .read(File::Lease)?
            .and_then(|json| serde_json::from_str::<Lease>(&json).ok())
            .is_some_and(|lease| lease.holder == self.tab);
        if ours {
            self.write_lease(now)?;
        }
        Ok(())
    }

    fn take_lease(&self, now: u64) -> Result<bool, StoreError> {
        let held = self
            .vault
            .read(File::Lease)?
            .and_then(|json| serde_json::from_str::<Lease>(&json).ok());
        // A lease that ends further ahead than one full lease comes from a
        // clock that moved backwards, so it does not count.
        if held.is_some_and(|lease| {
            lease.holder != self.tab
                && now < lease.until
                && lease.until <= now.saturating_add(LEASE_MS)
        }) {
            return Ok(false);
        }
        self.write_lease(now)?;
        Ok(true)
    }

    fn write_lease(&self, now: u64) -> Result<(), StoreError> {
        let lease = Lease {
            holder: self.tab.clone(),
            until: now.saturating_add(LEASE_MS),
        };
        let json = serde_json::to_string(&lease).map_err(|_| storage_error())?;
        self.vault.write(File::Lease, &json)
    }

    /// Another copy of the app may have saved since this one last read or
    /// wrote the checkpoint. Its counters must be the base for the next
    /// write, or both copies hand out the same operation number.
    fn reread_checkpoint(&self, account: &mut Account) -> Result<(), StoreError> {
        self.reread_session(account)?;
        let Some(current) = account.checkpoint.as_ref() else {
            return Ok(());
        };
        let Some(json) = self.vault.read(File::Sync)? else {
            return Ok(());
        };
        if self.seen.borrow().is(&json) {
            return Ok(());
        }
        let saved = parse_checkpoint(&json)?;
        if saved.owner_id == current.owner_id {
            account.checkpoint = Some(saved);
            self.saw_checkpoint(Seen::new(&json));
        }
        Ok(())
    }

    /// Follow sign in and sign out in another copy.
    fn reread_session(&self, account: &mut Account) -> Result<(), StoreError> {
        if !self.enabled {
            return Ok(());
        }
        let Some(json) = self.vault.read(File::Session)? else {
            if account.session.is_some() {
                account.reset();
            }
            return Ok(());
        };
        if let Ok(saved) = serde_json::from_str::<SavedSession>(&json)
            && saved.session.validate().is_ok()
        {
            if account.session.as_ref().is_some_and(|current| {
                current.user_id != saved.session.user_id || account.sign_in_id != saved.sign_in_id
            }) {
                account.reset();
            }
            if account.session.is_some() {
                if !account.session_write_pending {
                    account.session = Some(saved.session);
                }
            } else if let Some((checkpoint, json, records)) =
                read_checkpoint(self.vault.as_ref(), &saved.session)?
            {
                account.generation = account.generation.wrapping_add(1);
                account.sign_in_id = saved.sign_in_id;
                account.session = Some(saved.session);
                account.session_write_pending = false;
                account.checkpoint = Some(checkpoint);
                account.error = None;
                account.schedule.immediate();
                self.saw_checkpoint(Seen {
                    records: Some(records),
                    ..Seen::new(&json)
                });
            }
        }
        Ok(())
    }

    pub fn sign_in(&self, session: Session, records: &OwnerData) -> Result<(), StoreError> {
        if !self.enabled {
            return Err(storage_error());
        }
        session.validate().map_err(|_| storage_error())?;
        let mut records = records.clone();
        let install_id = signin::random_hex::<16>().map_err(|_| storage_error())?;
        let mut engine = Sync::new(&install_id).map_err(|_| storage_error())?;
        engine.capture(&records).map_err(|_| storage_error())?;
        engine.remember_deed_keys(&mut records);
        let checkpoint = Checkpoint {
            owner_id: session.user_id.clone(),
            install_id,
            engine,
            records: to_json(&records)?,
            last_sync: None,
        };
        // install_id is newly generated for every explicit sign in. Keep
        // that initial value even if sync later repairs an install collision.
        let sign_in_id = Some(checkpoint.install_id.clone());
        self.write_checkpoint(&checkpoint)?;
        self.persist_session(&session, &sign_in_id)?;
        if self.inner.save_json(&records, &checkpoint.records).is_err() {
            dioxus::prelude::warn!("Records mirror save failed; sync checkpoint keeps the records");
        }
        let mut account = self.account.borrow_mut();
        account.generation = account.generation.wrapping_add(1);
        account.session = Some(session);
        account.signing_out = false;
        account.sign_in_id = sign_in_id;
        account.session_write_pending = false;
        account.checkpoint = Some(checkpoint);
        account.error = None;
        account.signing_in = false;
        account.schedule.immediate();
        Ok(())
    }

    pub fn begin_sign_out(&self, generation: u64) -> bool {
        let mut account = self.account.borrow_mut();
        if self.reread_session(&mut account).is_err() {
            account.error = Some("account-storage-error");
            return false;
        }
        if account.session.is_none() || account.generation != generation || account.signing_out {
            return false;
        }
        account.signing_out = true;
        true
    }

    pub fn finish_sign_out(&self, generation: u64, records: &OwnerData) {
        {
            let mut account = self.account.borrow_mut();
            if self.reread_session(&mut account).is_err() {
                account.signing_out = false;
                account.error = Some("account-storage-error");
                return;
            }
            if account.generation != generation || !account.signing_out {
                return;
            }
            account.signing_out = false;
        }
        if self.sign_out(records).is_err() {
            self.account.borrow_mut().error = Some("account-storage-error");
        }
    }

    pub fn sign_out(&self, records: &OwnerData) -> Result<(), StoreError> {
        let mut kept = records.clone();
        if let Some(checkpoint) = &self.account.borrow().checkpoint {
            checkpoint.engine.remember_deed_keys(&mut kept);
        }
        self.inner.save(&kept)?;
        // Removing the session first also stops startup from reviving a leftover
        // sync file if deleting that second file fails.
        self.vault.remove(File::Session)?;
        crate::platform::stop_phone_warnings_on_sign_out();
        if let Some(task) = self.active_task.borrow_mut().take() {
            task.cancel();
        }
        self.release_flight();
        let removed = self.vault.remove(File::Sync);
        self.account.borrow_mut().reset();
        removed
    }

    /// Settles an account delete request. Only a confirmed server delete
    /// forgets the session; the records stay on this device either way.
    /// A reply for an older session leaves a newer sign in alone.
    pub fn settle_delete(
        &self,
        result: Result<(), werdy_sync::SyncError>,
        records: &OwnerData,
        generation: u64,
    ) -> Result<(), &'static str> {
        result.map_err(|_| "account-delete-error")?;
        self.reread_session(&mut self.account.borrow_mut())
            .map_err(|_| "account-storage-error")?;
        if self.account.borrow().generation != generation {
            return Ok(());
        }
        self.sign_out(records).map_err(|_| "account-storage-error")
    }

    fn current_session(&self, generation: u64) -> Result<Session, SyncError> {
        let mut account = self.account.borrow_mut();
        self.reread_session(&mut account)
            .map_err(|_| SyncError::Backend("account storage failed".into()))?;
        if account.generation != generation {
            return Err(SyncError::Invalid(
                werdy_sync::LocalError::AccountChanged.into(),
            ));
        }
        let session = account.session.clone().ok_or(SyncError::Http(401))?;
        if account.session_write_pending {
            self.persist_session(&session, &account.sign_in_id)
                .map_err(|_| SyncError::Backend("account storage failed".into()))?;
            account.session_write_pending = false;
        }
        Ok(session)
    }

    fn persist_session(
        &self,
        session: &Session,
        sign_in_id: &Option<String>,
    ) -> Result<(), StoreError> {
        let json = serde_json::to_string(&SavedSession {
            session: session.clone(),
            sign_in_id: sign_in_id.clone(),
        })
        .map_err(|_| storage_error())?;
        self.vault.write(File::Session, &json)
    }

    fn write_checkpoint(&self, checkpoint: &Checkpoint) -> Result<(), StoreError> {
        let json = serde_json::to_string(checkpoint).map_err(|_| storage_error())?;
        self.vault.write(File::Sync, &json)?;
        self.saw_checkpoint(Seen::new(&json));
        Ok(())
    }

    /// Notes the checkpoint JSON now in memory, so an unchanged checkpoint
    /// is not parsed again and a screen can tell its save still stands.
    fn saw_checkpoint(&self, seen: Seen) {
        *self.seen.borrow_mut() = seen;
        self.checkpoint_token
            .set(self.checkpoint_token.get().wrapping_add(1));
    }

    pub fn complete(
        &self,
        completed: &Checkpoint,
        generation: u64,
        now: u64,
    ) -> Result<Option<OwnerData>, StoreError> {
        self.finish_attempt(generation, |current, records| {
            current
                .engine
                .finish_from(&completed.engine, records)
                .map_err(|_| storage_error())?;
            current.last_sync = Some(now);
            Ok(())
        })
    }

    fn recover_collision(
        &self,
        collision: &werdy_sync::Collision,
        generation: u64,
    ) -> Result<Option<OwnerData>, StoreError> {
        self.finish_attempt(generation, |current, records| {
            let install = signin::random_hex::<16>().map_err(|_| storage_error())?;
            current
                .engine
                .recover_collision(collision, &install, records)
                .map_err(|_| storage_error())?;
            current.install_id = install;
            Ok(())
        })
    }

    fn finish_attempt(
        &self,
        generation: u64,
        merge: impl FnOnce(&mut Checkpoint, &mut OwnerData) -> Result<(), StoreError>,
    ) -> Result<Option<OwnerData>, StoreError> {
        let mut account = self.account.borrow_mut();
        if account.generation != generation || account.session.is_none() {
            return Ok(None);
        }
        self.reread_checkpoint(&mut account)?;
        if account.generation != generation {
            return Ok(None);
        }
        let mut current = account.checkpoint.clone().ok_or_else(storage_error)?;
        let mut records = parse_records(&current.records)?;
        merge(&mut current, &mut records)?;
        // The first sync after sign in can bring the account's copy of each
        // starter deed next to this device's copy. Merge them and queue the
        // repair, so every device and the account end with one copy.
        current.engine.remember_deed_keys(&mut records);
        let unsent = current.engine.unsent_marks();
        let held = current.engine.held_deed_ids();
        if records.merge_duplicate_starters(&unsent, &held) {
            current
                .engine
                .capture(&records)
                .map_err(|_| storage_error())?;
            current.engine.remember_deed_keys(&mut records);
            account.schedule.saved(runtime::elapsed_ms());
        }
        current.records = to_json(&records)?;
        self.write_checkpoint(&current)?;
        let mirrored = self.inner.save_json(&records, &current.records);
        account.checkpoint = Some(current);
        if mirrored.is_err() {
            dioxus::prelude::warn!("Records mirror save failed; sync checkpoint keeps the records");
        }
        Ok(Some(records))
    }
}

impl Store for AccountStore {
    fn owner_generation(&self) -> u64 {
        self.account.borrow().generation
    }

    fn held_deed_ids(&self) -> BTreeSet<DeedId> {
        self.account
            .borrow()
            .checkpoint
            .as_ref()
            .map(|checkpoint| checkpoint.engine.held_deed_ids())
            .unwrap_or_default()
    }

    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        let mut account = self.account.borrow_mut();
        self.reread_checkpoint(&mut account)?;
        if let Some(checkpoint) = &account.checkpoint {
            // The records parsed when this checkpoint was read, if no
            // newer checkpoint replaced it since.
            if let Some(records) = self.seen.borrow_mut().records.take() {
                return Ok(Some(records));
            }
            return parse_records(&checkpoint.records).map(Some);
        }
        self.inner.load()
    }
    fn save(&self, records: &OwnerData) -> Result<(), StoreError> {
        let account = self.account.borrow();
        let expected = account.session.as_ref().map(|_| account.generation);
        drop(account);
        self.save_records(records, expected)
    }

    fn save_for_owner(&self, records: &OwnerData, generation: u64) -> Result<(), StoreError> {
        self.save_records(records, Some(generation))
    }

    /// Odd tokens name a checkpoint and even ones the records of a signed
    /// out device, so the two never match each other.
    fn records_token(&self) -> Option<u64> {
        let mut account = self.account.borrow_mut();
        self.reread_checkpoint(&mut account).ok()?;
        if account.checkpoint.is_some() {
            return Some(checkpoint_token(self.checkpoint_token.get()));
        }
        drop(account);
        self.inner.records_token().map(inner_token)
    }

    fn saved_token(&self) -> Option<u64> {
        self.saved_token.get()
    }
}

fn checkpoint_token(token: u64) -> u64 {
    token.wrapping_mul(2).wrapping_add(1)
}

fn inner_token(token: u64) -> u64 {
    token.wrapping_mul(2)
}

impl AccountStore {
    fn save_records(&self, records: &OwnerData, expected: Option<u64>) -> Result<(), StoreError> {
        self.saved_token.set(None);
        let mut account = self.account.borrow_mut();
        self.reread_checkpoint(&mut account)?;
        if expected.is_some_and(|generation| generation != account.generation) {
            return Err(StoreError::Backend("account changed".into()));
        }
        let Some(current) = account.checkpoint.as_ref() else {
            drop(account);
            self.inner.save(records)?;
            self.saved_token
                .set(self.inner.saved_token().map(inner_token));
            return Ok(());
        };
        // The checkpoint in memory changes only once the new one is written.
        let mut engine = current.engine.clone();
        engine.capture(records).map_err(|_| storage_error())?;
        // Most saves keep the deed keys as they are, so the records are
        // copied only when sync adds or drops one.
        let deed_keys = engine.remembered_deed_keys(records);
        let saved_as_given = deed_keys == records.sync.deed_keys;
        let with_keys;
        let records = if saved_as_given {
            records
        } else {
            with_keys = OwnerData {
                sync: werdy_store::SyncMeta {
                    deed_keys,
                    ..records.clone().sync
                },
                ..records.clone()
            };
            &with_keys
        };
        let checkpoint = Checkpoint {
            owner_id: current.owner_id.clone(),
            install_id: current.install_id.clone(),
            engine,
            records: to_json(records)?,
            last_sync: current.last_sync,
        };
        self.write_checkpoint(&checkpoint)?;
        let mirrored = self.inner.save_json(records, &checkpoint.records);
        account.checkpoint = Some(checkpoint);
        account.schedule.saved(runtime::elapsed_ms());
        if saved_as_given {
            self.saved_token
                .set(Some(checkpoint_token(self.checkpoint_token.get())));
        }
        if mirrored.is_err() {
            dioxus::prelude::warn!("Records mirror save failed; sync checkpoint keeps the records");
        }
        Ok(())
    }
}

/// A checkpoint as read from the vault: the checkpoint, its JSON and the
/// records inside it, parsed once.
type ReadCheckpoint = (Checkpoint, String, OwnerData);

#[cfg(test)]
fn restore(vault: &dyn Vault) -> Result<(Option<SavedSession>, Option<Checkpoint>), StoreError> {
    let (session, checkpoint) = restore_parsed(vault)?;
    Ok((session, checkpoint.map(|(checkpoint, _, _)| checkpoint)))
}

fn restore_parsed(
    vault: &dyn Vault,
) -> Result<(Option<SavedSession>, Option<ReadCheckpoint>), StoreError> {
    let Some(json) = vault.read(File::Session)? else {
        return Ok((None, None));
    };
    let session: SavedSession = serde_json::from_str(&json).map_err(|_| storage_error())?;
    session.session.validate().map_err(|_| storage_error())?;
    let checkpoint = read_checkpoint(vault, &session.session)?.ok_or_else(storage_error)?;
    Ok((Some(session), Some(checkpoint)))
}

/// Reads the checkpoint of `session`. Its records are parsed here, so a
/// broken checkpoint fails now, and the caller keeps them for `load`.
fn read_checkpoint(
    vault: &dyn Vault,
    session: &Session,
) -> Result<Option<ReadCheckpoint>, StoreError> {
    let Some(json) = vault.read(File::Sync)? else {
        return Ok(None);
    };
    let checkpoint = parse_checkpoint(&json)?;
    if checkpoint.owner_id != session.user_id {
        return Ok(None);
    }
    let records = parse_records(&checkpoint.records)?;
    Ok(Some((checkpoint, json, records)))
}

fn parse_checkpoint(json: &str) -> Result<Checkpoint, StoreError> {
    #[cfg(test)]
    tests::count_parse(|parses| parses.checkpoints += 1);
    serde_json::from_str(json).map_err(|_| storage_error())
}

fn parse_records(json: &str) -> Result<OwnerData, StoreError> {
    #[cfg(test)]
    tests::count_parse(|parses| parses.records += 1);
    from_json(json)
}

#[cfg(test)]
mod tests;
