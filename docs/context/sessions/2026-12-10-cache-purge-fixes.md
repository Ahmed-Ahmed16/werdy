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

Review of the Codex diff: I removed a reset queue (`pendingReset`) it added without being asked, and replaced its dismiss and respawn wait with the plain loop. The respawn could show the toast again right after a dismiss.

## Files changed

`scripts/service-worker.template.js`, `crates/werdy-app/src/platform/sw_update.js`, `crates/werdy-app/src/ui/update.rs`, `locales/en/settings.ftl`, `locales/ar/settings.ftl`, and the two Node tests `scripts/tests/service-worker.test.mjs` and `crates/werdy-app/tests/sw-update.test.mjs`. The `push` and `notificationclick` handlers were not touched.

## Verified and pending

* Failing tests were committed first. Then Codex (coding lane) wrote the fix, and I reviewed it.
* `cargo xtask gates` hit the known Windows `xtask.exe` lock at step 3. I ran the steps directly: `cargo fmt --check`, workspace clippy, wasm32 clippy and `cargo test --workspace --exclude xtask` (1051 passed), plus both Node harnesses.
* Not tested on a real iPhone or as a Home Screen app. The reload behaviour in iOS Safari relies on the same `controllerchange` and `location.reload` path as before. Worth one manual pass on the deployed site.
* Debate review and CodeRabbit: see the pull request.
