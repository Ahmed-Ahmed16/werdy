# 2026-11-30: cross tab lock for the sync lease (#206)

## Asked

Fix #206 in one PR: guard the cross tab checkpoint and lease writes with a lock, test first, keep native builds unaffected, stay out of `ui/` and `supabase/`.

## Found and decided

* The lease race and the missing renewal are fixed. `claim_flight` now runs under the browser's Web Locks API (`navigator.locks`, lock name `werdy.account`) through a new `platform::tab_lock` module. Native builds, and browsers without Web Locks, run the job at once, which is the old behaviour. A copy that holds the lease renews it every background tick while its run goes on, so a run longer than two minutes no longer lets a second copy start.
* The checkpoint save race is not fixed here. `Store::save` is synchronous, and a Web Lock can only be acquired asynchronously; there is no synchronous cross tab lock on the web. A deferred save under the lock was considered and dropped: callers such as `change_note` in `ui/context.rs` need a synchronous `Saved`, and a deferred save that captures a snapshot taken before another copy's write would undo that copy's changes, a wider race than today's. Closing this half needs an async save path through `ui/`, so #206 stays open for it.

## Files changed

* `crates/werdy-app/src/platform/tab_lock.rs` (new): `TabLock`, `NoLock`, `WebLock`, a small oneshot.
* `crates/werdy-app/src/account/mod.rs`: `with_tab_lock`, `with_lock`, `locked`, `renew_lease`.
* `crates/werdy-app/src/account/runtime.rs`: claim under the lock, renew while running.
* `crates/werdy-app/src/account/tests.rs`: two copies claiming in the same instant, renewal.
* `crates/werdy-app/Cargo.toml`: `wasm-bindgen-futures` as a web dependency.

## Pending

* Not run in a real browser: the Web Locks path is only compiled for wasm, not exercised by a test.
* The save half of #206.
