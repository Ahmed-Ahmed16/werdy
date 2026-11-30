# 2026-11-29 to 2026-11-30: orchestrating cohorts, notes and weights

## Asked

The owner asked this session to orchestrate: get #215 (cohorts, Support as admin), #217 (notes per deed) and #105 with #214 (weights) specced, then build cohorts and the Support screens in time for a mentor demo on 2026-12-01. Work goes to Sonnet sub sessions; this session briefs, reviews and relays.

## Decided

* Decisions 0053 (cohorts, #241, merged), 0054 (notes per deed, #239) and 0055 (weights, replaces 0008, #240). Specs are issues #222, #220 and #221 with tickets.
* Support (دعم) for a cohort student: reads everything, writes deeds and notes, never marks, only archives. The student can not remove Support. Up to 3 per cohort, a setting. Owner creates cohorts by hand about once a year (2 today, same mentors). Connection reuses watch requests either way.
* A student who stops opening the app is flagged: the phone uploads the next 7 days of day boundaries, then the server assumes 24 hour days.
* Notes: owner picks each note's credit; a note keeps its deeds when marks change; any note stops a day counting as under logged; several notes per day, each for chosen yellow deeds.
* Weights: partial marks earn a fraction, only shown numbers round; a late mark uses that day's weight.
* Prayers and Sunnah come first everywhere in stats and dashboards.
* Richer prayer marks (jamaah, on time, late) parked as #243.
* Merge rule (2026-11-30, replaces "owner says so per PR"): green CI merges; feature PRs need a debate review with no P0 or P1 first; docs only PRs auto merge on green CI. `CLAUDE.md` still has the old rule and should be updated.
* Orchestrator sessions delegate all work to sub sessions.

## Design

Mockups (8 screens, RTL Arabic, werdy dark tokens): https://claude.ai/artifact/YFyoRhVrtdqm2BWQiVfZQU. Cohort dashboard, one student, add deed, stats (prayers first, period switch, prayer grid), Support card in settings, sheet with warning and locked deed, day notes, note picker.

## Update at handoff (2026-11-30, about 04:30)

The merge rule in `CLAUDE.md` was updated (PRs #245, #247): text only PRs merge at once without CI; feature PRs need green CI and a review with no P0 or P1.

### Shipped and live

| PR | What | State |
| --- | --- | --- |
| #239, #240, #241 | Decisions 0054 (notes per deed), 0055 (weights), 0053 (cohorts) | merged |
| #246 | Arabic wording audit and fixes (وِردي as the Arabic app name, سجلك for the record) | merged |
| #248 | Cohort backend: tables, row level security, invite codes, consent, provenance, `cargo xtask cohort`, SQL tests in CI (`.github/workflows/sql-tests.yml`) | merged; migrations `20261201000000` and `20261201000100` live |
| #249 | Support UI: Support tab, prayers first dashboard, student view, add deed, invite create and redeem, Support card in settings, locked deeds | merged; Pages deployed |
| #250 | Notes per deed scoring (#223, pure functions only) | merged |
| #251 | Flag rules (#236): `is_under_logged`, `is_flagged`, `estimated_finished_days`, `has_note` in `crates/werdy-core/src/flags.rs` | merged |

* Live database: Cohort 1 and Cohort 2 exist; the owner is the watcher (Support) of both; 0 students. Mentors join with an invite code from the owner's Support tab.
* The GitHub secret `SUPABASE_ACCESS_TOKEN` expired; the owner replaced it and the Edge Functions deploy reran green.
* Reviews were multi agent adversarial reviews run from this session; the implementation was done by Codex (desktop app plus CLI) and Sonnet sub sessions. Coordination notes with Codex live outside the repo in the owner's side session notes folder (`claude-cohort-review.md`, `codex-cohort-coordination.md`).

### Open right now

* **PR #252**: 0.4.0 "What's new" card in Arabic and English plus the version bump to 0.4.0. Waiting for CI, then merge; it shows once on the next open.
* **Android**: merges update only the web app. The installed APK needs a release build (`release.yml`) to get 0.4.0.
* **Owner check**: the owner did not see the Support tab right after the deploy. The live build does contain the cohort code, so it was most likely the cached offline copy (close and reopen) or the Android app. Confirm with the owner.

### Next work (in this order)

1. Notes per deed screens: #226 (storage, sync migration, watcher view), then #229 (picker UI, several notes per day), then #231 (prompt after a deed turns yellow). Mockups `DayNotes` and `NotePicker` on the canvas above.
2. Flags shown: #235 (phone uploads day boundaries), #237 (flags on the Support dashboard, using `flags.rs`), #238 (warnings; in app first, push needs a server job like 0042).
3. Prayers first on the student's own Reports page (second half of #244).
4. Weights (#224 to #230) wait: decision 0055 has "to confirm by the owner" items (Q3 excuse credit with weights, Q8 order of what did I miss, Q10 rounding), the `___` on whether the owner can edit a weight Support set, and how the sheets' 1, 2, 5, 10 points map to 1 to 5. Needs a short grilling first.

### Follow ups (P2, not blocking)

* `#248`: assert the exact error text in the unallocated `cohort_` id SQL tests; a fresh watcher edit relocks an unlocked copy from an old cohort (owner policy question); `cargo xtask cohort` hides the database's refusal reason (keep psql stderr for exit 3); doubled backslashes in the pgpass path in `docs/context/cohorts-backend.md`; xtask refuses multi host URLs; a legacy accept consumes a Support upgrade request; rejoin republishes a renamed copy as locked; deadlock edge through the `cohort_locks` foreign key; one student's failed pull fails the whole Support load.
* `#250`: report note signs and "added later" ignore new deed notes; a test for legacy credit beating a covering credit; a test for count deeds below target in the picker. These belong with #226 and #229.
* `#251`: `estimated_finished_days` returns `u64` (callers need `usize`); one test only checks `Fraction::from_ratio`.

### Cleanup to do

After #252 merges: delete merged branches (local and GitHub) and remove worktrees of merged work: `cohort-backend-b32cab`, `cohort-ui-71835c`, `spec-215-cohorts-8f5048`, `spec-105-weights-32ee33`, `spec-217-notes-12a98e`, `ticket-236-flags`, `merge-249`, `whats-new-0-4-0`, `session-note-1130`, and the Codex trees `codex-cohort-ui`, `codex-cohort-sync-lock`, `codex-cohort-dashboard`, `codex-cohort-enrollment` once Codex says it is done with them. Leave any tree with uncommitted work and list it for the owner. Close the tickets the merged PRs finished (#223, #232, #233, #234, #236, #242, #244 in part, #215 when the owner agrees).

### Setup notes for the next session

* Database access for setup and checks: the owner keeps the database password in Windows Credential Manager (generic credential `werdy-supabase-db`, user `postgres.ysrvszrhkwgsqrrvvdhj`); psql is at `C:\Program Files\PostgreSQL\19\bin\psql.exe`; host `aws-0-eu-north-1.pooler.supabase.com`, port 5432. Read the password into the one command that needs it; never print it. The Supabase MCP is read only.
* The owner asked that review and orchestration sessions delegate work, and that sessions never set background timers (a Sonnet session burned usage that way on 2026-11-30).
* The owner's status line is set (`~/.claude/statusline.ps1`).
