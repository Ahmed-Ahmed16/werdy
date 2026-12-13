# 2026-12-13: refactor follow ups for #442 to #452 (tracking #453)

## Asked

Handle what the merged refactor PRs left for later on #442, #443, #445, #447, #448, #449, #450, #451 and #452. Fixes tested and CI green before merging; no UI change merges before the owner checks the visuals.

## Done and merged

Each PR ran `/code-review` from Claude Code (no Codex in a cloud session), had no P0 or P1 left, and merged on green CI. One branch (`claude/happy-curie-29lz5y`) was used for all of them, reset from `main` after each merge.

* #478 (#442): one `ui::js_string` quotes every value put into a JavaScript string (theme script, service worker look, route writer, report jump, push header, count input, update helper, Android dialog and focus scripts). Node tests run the scripts with a hostile value.
* #479 (#445): the watch view and the flag scan apply a page in place. `werdy-sync/src/undo.rs` keeps an undo log (savepoints nest); a failed page rolls the engine back and projects the records again. Bench row "watch: read the stream in pages of 1000": 1962 ms to 1474 ms.
* #481 (#452): `SyncError::Invalid(InvalidReason)`, one enum per area in `werdy-sync/src/reasons.rs`, each printing its old text; named sync timings and reminder horizon.
* #483 (#447): checkpoint records read nested or as a string; writing stays a string behind `SAVE_NESTED_RECORDS = false`. The account store keeps a fingerprint of the checkpoint, not the text.
* #485 (#451): dropped `share_codes`, `cohort_invites`, `cohort_invite_attempts` and `werdy_share_create`; `werdy_account_delete` recreated without `share_codes`; a SQL check that every foreign key from our schemas to `auth.users` cascades or sets null. Deployed (the `migrations` check passed on the merge commit).
* #486 (#443): badge colours moved from `werdy-core` to `ui/badges.rs`.
* #488 (#450): `platform/clock.rs`, `platform/dom.rs` and `starter/migrations.rs` split out and exported again from the parent, so no caller changed.
* #489 (#449): `werdy_sync_pull_page` and a paged client pull with a 404 fallback.

## How things were checked here

* SQL: local Postgres 16 in `/var/lib/pgtest` (port 54329, run as the `postgres` user) with stand ins for `auth`, `cron`, `net` and `vault`. Every migration, then every file in `supabase/tests`; each new check was shown to fail without its migration. CI runs the real Supabase image.
* Android: `cargo clippy -p werdy-app --target aarch64-linux-android -- -D warnings` works without the NDK if `ring` is built with clang's own headers plus stub `assert.h` and `string.h` (`CC_aarch64_linux_android=clang`, `CFLAGS_aarch64_linux_android="--target=aarch64-linux-android21 -ffreestanding -nostdinc -isystem <clang resource dir>/include -isystem <stub dir>"`, `AR_aarch64_linux_android=llvm-ar`). Type check only, no link. Worth doing for any PR that touches Android code, since direct merges skip the merge queue's Android job.
* The workspace needs Rust 1.99.1 or later; this container started on 1.97.

## Decided

* Checkpoint format in two steps, because an older build (an open tab during an update, or a rollback) cannot read nested records. The owner turns `SAVE_NESTED_RECORDS` on once no older build is in use; a test fails then as a reminder.
* Flame CSS (#443) not changed: moving the flame values into root tokens would read `--primary` at the root instead of at the flame. The clean fix is CSS `light-dark()`, which needs iOS Safari 17.5.
* `last_saved_data` (#447) stays: it is the base of the three way merge, so replacing it changes the merge itself.

## Pending

* Owner: add the repository variable `SUPABASE_PROJECT_REF` (Actions settings are not reachable from a cloud session).
* #490, UI, open for the owner's visual check: a student whose dashboard row fails is listed with "Could not work out this student's numbers" instead of dropped (#449). Its review flagged a pre existing gap: the dashboard rows memo is not keyed on the flag context; look at it with #448.
* Not started: #448 (split the `AppState` signal, revision keyed caches); #450 `OwnerData` split and `ui/sharing.rs` split; #451 SQL helpers, `werdy_sync_push` through `append_change`, limits table; #452 catalog validated once at startup; #449 cohort ops written once and flag context paging; #445 projection of only the rows a page changed.
