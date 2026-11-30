# 2026-11-30: flag scan checkpoints and scan gaps (#260, #261)

## Asked

The orchestrator session asked for one PR that fixes #260 (resume flag scans from a checkpoint) and #261 (keep one warning after a late note during a scan gap), test first, with a new migration only.

## Decided

* **Checkpoint.** The worker saves the watch view's sync engine as JSON text in `flag_scan_progress.checkpoint`, with its cursor. The stream is append only, so a saved point stays valid when the plan changes. Records are rebuilt from the engine on restore (`WatchView::save` and `WatchView::restore`). A checkpoint this build cannot read, or one past the head, starts over from the first change.
* **Bounded work.** Each tick reads at most 40 pages, 20 per student, 30 seconds of wall time and 1 second of scanner CPU time. A paused scan saves its place with `werdy_flag_scan_save`. A failed page saves the pages read before it.
* **Scan gaps.** After a completed scan, `base_day` is the latest day it judged. On the next scan, the scanner splits each page where a day ended between two changes and judges each missed day with the records as they stood then (`flag_progress_through`, `DayBoundaryPlan::finished_by`). The server applies these steps in order with the #259 rule, so a run that was flagged before a late note does not warn again, and a run that started after a note warns once. Days before the uploaded window are taken as 24 hours long. Only the latest 62 days of a gap are replayed.
* **Stale results.** A result for an old head or plan warns nobody but keeps its checkpoint. Days already judged stay when the plan changes: each one records what a scan at its end saw (debate review F1, a P1: dropping them warned twice).
* **Students warned before this PR.** They have no checkpoint, so `werdy_flag_scan_resume` gives `last_flagged_day` as the base day and the first scan replays from the first change, judging the days after it (debate review D2).
* **Speed.** `Sync::accept_pull` now looks rows up by key, so a page costs time in its own size, not in the whole stream. A 16,100 change first scan took two ticks of 0.26 s and 0.38 s locally (before: 2.8 s and 5.6 s with the checkpoint, and the old worker replayed everything on every scan). An unchanged rescan took 82 ms with no page reads.

## Files

* `crates/werdy-core`: `flag_progress_through`, `DayBoundaryPlan::finished_by`.
* `crates/werdy-sync`: `WatchView::save`, `WatchView::restore`, indexed `accept_pull`.
* `crates/werdy-flag-scan`: `FlagScan::resume`, `checkpoint`, `progress`, `finish`, day replay.
* `supabase/migrations/20261202050000_flag_scan_checkpoints.sql`, `supabase/tests/flag_scan_gap_checks.sql`.
* `supabase/functions/flag-scan/work.mjs`, `index.ts`, `scan.test.mjs`.

## Pending

* SQL checks were not run locally (Docker was off). CI runs them.
* Runtime numbers are local Node timings, not measured on the Edge runtime.
* The #259 eight argument `werdy_flag_scan_finish` stays as a wrapper for the deploy window; it can go in a later cleanup.
