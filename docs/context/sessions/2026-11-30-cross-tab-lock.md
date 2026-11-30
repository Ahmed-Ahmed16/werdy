# 2026-11-30: cross tab lock for the sync lease (#206)

## Asked

Fix #206 in one PR: guard the cross tab checkpoint and lease writes with a lock, test first, keep native builds unaffected, stay out of `ui/` and `supabase/`.

## Found and decided

* The lease race and the missing renewal are fixed. `claim_flight` now runs under the browser's Web Locks API (`navigator.locks`, lock name `werdy.account`) through a new `platform::tab_lock` module. Native builds, and browsers without Web Locks, run the job at once, which is the old behaviour. A copy that holds the lease renews it every background tick while its run goes on, so a run longer than two minutes no longer lets a second copy start.
* The checkpoint save race is not fixed here. `Store::save` is synchronous, and a Web Lock can only be acquired asynchronously; there is no synchronous cross tab lock on the web. A deferred save under the lock was considered and dropped: callers such as `change_note` in `ui/context.rs` need a synchronous `Saved`, and a deferred save that captures a snapshot taken before another copy's write would undo that copy's changes, a wider race than today's. Closing this half needs an async save path through `ui/`, so #206 stays open for it.

## Options for the checkpoint save race (owner decision)

Why it cannot be closed safely in this PR: every user save runs `AppState::save_to` (load, merge, `Store::save`) synchronously, inside UI handlers that need `Saved` at once (for example `change_note` in `ui/context.rs`). A Web Lock is only granted asynchronously, and the web has no synchronous lock shared by tabs. Browser storage also reaches other tabs with a delay, so a compare before write in plain storage cannot close the gap either.

1. **Async save path (recommended).** On the web, `save_to` waits for the lock, then loads, merges and writes in one locked stretch. Sync completion takes the same lock. Closes the race fully. Cost: callers in `ui/` that read `save_status` right after a save must await it, and the save status needs a short "saving" state. Its own ticket, since it touches `ui/`.
2. **One writer, side queues.** Only the copy holding the lock writes the checkpoint; other copies write their changes to a key of their own (one writer per key, no race), and the holder folds them in. Closes the race, but changes the stored layout and needs a records level fold, so it is close to a one way door.
3. **Detect and heal.** Add a revision and writer id to the checkpoint; a copy that finds its write replaced saves its state again on the next tick. Narrows the race but does not close it: a settings change can still be lost.
4. **Leave it.** The window is milliseconds and needs saves in two copies at once. Marks already heal through their revisions when the other tab reloads, and a reused operation number is caught by the server and handled by collision recovery. A lost settings change or new deed is the remaining harm.

## Files changed

* `crates/werdy-app/src/platform/tab_lock.rs` (new): `TabLock`, `NoLock`, `WebLock`, a small oneshot.
* `crates/werdy-app/src/account/mod.rs`: `with_tab_lock`, `with_lock`, `locked`, `renew_lease`.
* `crates/werdy-app/src/account/runtime.rs`: claim under the lock, renew while running.
* `crates/werdy-app/src/account/tests.rs`: two copies claiming in the same instant, renewal.
* `crates/werdy-app/Cargo.toml`: `wasm-bindgen-futures` as a web dependency.

## Pending

* Not run in a real browser: the Web Locks path is only compiled for wasm, not exercised by a test.
* The save half of #206: waits on the owner's choice among the options above.
