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

## In flight at handoff

| Session | Work | State |
| --- | --- | --- |
| cohort-backend | #232, #233, #234, #242: tables, row level security, sync, `cargo xtask cohort` | working, PR not open yet |
| cohort-ui | #244, #237 (no flags): Support tab, dashboard, student view, add deed, settings card | working, PR not open yet |
| ar-wording-audit | Audit and fix Arabic strings, `docs/context/arabic-wording-audit.md` | working |
| spec-217-notes | PR #239: resolve conflict with main, then auto merge on green | asked |
| spec-105-weights | PR #240: resolve conflict with main, then auto merge on green | asked |

## Pending

* Before merging the cohort backend PR: read its migration and SQL tests closely (it deploys to the live database on merge), run the debate review, then merge on green.
* After merge: create the two cohorts with `cargo xtask cohort`, watch the Supabase deploy and Pages runs, check the app live before the demo.
* Later: #235, #236, #238 (day boundaries, flags, push warnings), notes per deed tickets, weights tickets, the wider UI and theme overhaul.
* Owner to decide: `___` items in 0053 and 0055, and anything the Arabic audit flags.
