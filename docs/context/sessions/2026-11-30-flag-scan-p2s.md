# 2026-11-30: flag scan follow ups from PR #266

## Asked

Fix the four P2 findings the debate review left on PR #266 (commit a5c104c), tests first, and open a PR without merging.

## Done

1. **Replay steps and settings.** A paused replay now stores the flag settings it judged its days with (`settings` in the replay state). When a resume sees other settings, or a replay saved before this change with none, it drops the stored days and the checkpoint, and reads the stream again from the first change, so each day is judged as a scan at its end would have judged it under the new settings.
2. **Restore that uses the whole CPU budget.** The worker now always reads one page after a restore, so a heavy checkpoint moves forward each tick. A tick that has already spent its CPU budget pauses the next students before restoring them, so that one page is the only overrun.
3. **Unchanged checkpoint.** `FlagScan::checkpoint_changed()` is false while the view is the restored checkpoint. The worker then sends `scan_checkpoint: null`, and `flag_scan_keep` keeps the stored text and updates only the progress, and only when the stored checkpoint sits at the same cursor.
4. **Days before the uploaded window.** `DayBoundaryPlan::finished_by` takes the day ends kept from earlier uploads. The scanner stores the boundary rows a later replay may need (`boundaries` in the progress, a new column), so a change late on a day just before a 23 hour day is placed on the right side of the day end. Days no upload covered still use 24 hour steps.

Migration: `20261202070000_flag_scan_checkpoint_reuse.sql`. The resume output adds `boundaries` only when a newer worker stored some, so the worker deployed before it keeps working until the function deploy replaces it.

## Review round 1 (two P1s)

* **D1:** the stored day ends now cover every day after `base_day`, not only those after the replay's `through`, because a settings change restarts the replay from `base_day`. The list is capped at the newest 450 rows, under the server limit of 500.
* **D2:** a claimed student skipped before its restore now calls `werdy_flag_scan_release`, which sets `picked_at` to 0 and replaces the lease. The next claim then takes that student first, so no student waits behind the same heavy one every tick.

## Files

* `crates/werdy-core/src/day_boundaries.rs`, `crates/werdy-core/tests/flag_progress.rs`
* `crates/werdy-flag-scan/src/lib.rs`, `crates/werdy-flag-scan/tests/scan.rs`
* `supabase/functions/flag-scan/work.mjs`, `supabase/functions/flag-scan/scan.test.mjs`
* `supabase/migrations/20261202070000_flag_scan_checkpoint_reuse.sql` (also adds `werdy_flag_scan_release`), `supabase/tests/flag_scan_gap_checks.sql`

## Pending

* The SQL checks run only in CI; no local database was available.
* The debate review and the merge are for the orchestrator session.
* Not done: the review's further idea of skipping a scan whose head, plan and latest day all match the last one.
