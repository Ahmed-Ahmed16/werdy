# 2026-12-10: cache purge fixes after the PR 366 review

## Asked

Pull request #366 (cache purge on update, update toast, Settings cache reset) merged without review. A two model debate review found 2 P1 and 4 P2 issues. The owner asked to fix whatever really holds. None of the findings touch saved records.

## Found

All six findings held against `main` (commit `2467f12`). None was dropped.

* **D1 (P1).** `purgeAndRecache` deleted every cache before reading bodies into the new one. A body or write failure left no offline copy. Now every body is read into memory first, then written into this release's own cache. If a later write fails, the earlier entries are put back.
* **D3 (P1).** After the 10 second install wait, Reset sent the purge to the old worker while the new worker was still filling its cache. Reset and Check now return `installing` in that case and send nothing. The reset message also never deletes another cache.
* **D2 (P2).** Activation deleted every cache on the `github.io` origin. It now deletes only names starting with `werdy-`. The old test expected `stray-cache` and `fonts-v1` to go. It now expects them to stay. Side effect: an old `fonts-v1` cache from before the `werdy-` naming is no longer cleaned up. It is small and harmless.
* **F1 (P2).** The toast listener only caught a future event. A new `wait` operation in `sw_update.js` returns at once when `window.werdyUpdateReady` is set, and clears it. The Rust listener loop uses it, so it cannot spin.
* **F2 (P2).** New `UpdateFeedback::Installing` with text `update-installing` in English and Arabic. It is not a busy state.
* **D4 (P2).** `controllerchange` reloaded every tab. Only the tab that clicked Reload now reloads. Other tabs show the toast again, and their Reload button reloads when no worker is waiting.

* **WebKit flake (from the orchestrator).** An update toast once covered the Settings palette radio in the WebKit CI job (PR #369, first run). I could not reproduce it locally (no Playwright or release web build here), and reading the worker and `sw_update.js` code found no path that shows the toast on a first visit with an identical worker. So no app change. `scripts/tests/webkit-layout.cjs` now registers a Playwright locator handler that dismisses `#update-toast` when it blocks a click and logs a warning, so the run is reliable and a toast on a first visit stays visible in the log. Still open: root cause, if it shows up again.

Review of the Codex diff: I replaced its dismiss and respawn wait with the plain loop, because the respawn could show the toast again right after a dismiss. I first removed its reset queue as unrequested. The debate review (P2, agreed by both) then showed the queue is needed: two overlapping resets plus a failed write could restore an old shell over a fresh one. The queue is back, with a test.

## Files changed

`scripts/service-worker.template.js`, `crates/werdy-app/src/platform/sw_update.js`, `crates/werdy-app/src/ui/update.rs`, `locales/en/settings.ftl`, `locales/ar/settings.ftl`, and the two Node tests `scripts/tests/service-worker.test.mjs` and `crates/werdy-app/tests/sw-update.test.mjs`. The `push` and `notificationclick` handlers were not touched.

## Verified and pending

* Failing tests were committed first. Then Codex (coding lane) wrote the fix, and I reviewed it.
* `cargo xtask gates` hit the known Windows `xtask.exe` lock at step 3 on the first run (after the xtask fix reached `main` it passed all 5 steps). I ran the steps directly: `cargo fmt --check`, workspace clippy, wasm32 clippy and `cargo test --workspace --exclude xtask` (1051 passed), plus both Node harnesses.
* Not tested on a real iPhone or as a Home Screen app. The reload behaviour in iOS Safari relies on the same `controllerchange` and `location.reload` path as before. Worth one manual pass on the deployed site.
* Debate review on the first head: 0 P0, 0 P1, 1 P2 (the overlapping resets above), fixed. On the second head: 0 P0, 0 P1, 1 P2 (activation of an older worker purged the cache of a newer worker still installing or waiting). Fixed: activation now refills its own release cache if it is missing, best effort and never blocking activation, with a test. CodeRabbit was rate limited and left no threads.
