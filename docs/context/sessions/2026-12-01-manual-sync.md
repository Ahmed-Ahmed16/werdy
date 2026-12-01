# 2026-12-01: manual sync (#291)

## What was asked

After the save lock freeze was fixed, the owner asked for a manual "Sync now" action. He saw it as a safer route than auto sync. The settings redesign had drawn a "Sync now" row but hid it, because no manual sync existed, and filed #291.

## What was found or decided

* Auto sync did not cause the freeze: the save lock did (see `2026-12-01-save-lock-freeze.md`). Auto sync stays on, and "Sync now" is added next to it.
* The background loop already checks every second whether a sync is due, so a manual sync only moves the next sync to now. `Schedule::sync_now` sets it due now. If a run is already going, one more runs right after it, so changes made during that run are sent too. `AccountStore::sync_now` does this only while signed in.
* The current Account card gets a "Sync now" button under "Last sync". It reads "Syncing…" and is disabled while a sync runs.
* The settings redesign implementation session was told to wire its Account row to `sync_now` instead of hiding it, and to drop this temporary button when its Account page lands.

## Files changed

* `crates/werdy-app/src/account/mod.rs`, `crates/werdy-app/src/account/tests.rs`
* `crates/werdy-app/src/ui/account.rs`
* `locales/en/settings.ftl`, `locales/ar/settings.ftl`

## Verified

`cargo test -p werdy-app` passes (395 tests). With `Schedule::sync_now` emptied, the two schedule tests fail. `cargo fmt` and clippy (native and wasm32) are clean.

End to end in headless Chrome, with a release web build (`dx build --platform web --release --base-path werdy`). Google sign in and the Supabase endpoints were stand-ins inside the browser; the app code was real. Results:

* Signing in ran the token exchange and the first automatic sync.
* No other sync ran on its own in the next 4 s.
* Tapping Sync now started a sync about 1 s later. The label read "جارٍ المزامنة…" during the run.
* 5 new deed marks went out with the next Sync now. A later tap synced again.
* Taps on Today and Reports kept working. No "Saving" pill got stuck.
* A reload kept the marks and the sign in.
* The browser logged no panics or errors.

The test script lived in the session scratchpad and is not committed. Push reminders were off in that browser, so the reminder code path ran with reminders off.

## Pending

* Debate review, then merge.
* The owner's own check on his phone after deploy, with his real account.
* The Watcher UI redesign session was asked to show the Sync now row on the new Account page, wired to `sync_now`.
