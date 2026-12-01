# 2026-12-01: web app freezes with "Saving…" stuck

## What was asked

The owner reported that the live web app froze on his phone: marks worked for a moment, then no tap did anything, and the "Saving…" pill stayed on screen. He asked for the cause to be proven and, if it was the recent save lock work, for that work to be reverted.

## What was found

The screen recording shows the pill stuck from the first frame, and taps on the bottom tabs also do nothing. Changing tabs never waits for the lock, so this is not a lock that is still waiting. The whole app stopped, which on the web means a Rust panic.

The panic chain, from the code on `main` after #280 and #285:

1. `Actions::save` hands the save to `WebLock::run`.
2. The browser calls the Web Locks callback later, as a plain browser callback outside the Dioxus runtime.
3. The job takes `state.write()` and calls `AppState::save_to`.
4. A save that writes calls `platform::reschedule_reminders`, then `web_reminders::enqueue`.
5. With push reminders on, `enqueue` calls Dioxus `spawn`, which calls `Runtime::current()` and panics with "Must be called from inside a Dioxus runtime".
6. The web build does not unwind, so the `state.write()` guard is never released. Every later render or tap then fails.

The unit tests did not catch it because `QueueLock` runs the job at once, inside the Dioxus runtime. It only happens for a user with push reminders turned on, which the owner has.

## What was decided

Reverted #285 and then #280, as the owner asked. Removed the 0.5.0 What's new item about safer saving, since that change is no longer in the app. The #280 session note is kept as history.

## Pending

* #206 (saving across tabs) is open again. If it comes back, the lock job must run inside the Dioxus runtime (for example, take the runtime when the job is queued and enter it in the callback). It also needs a test whose lock runs the job outside the runtime.
* A browser check after deploy: open the app with push reminders on, mark several deeds, and confirm the pill clears and taps keep working.
