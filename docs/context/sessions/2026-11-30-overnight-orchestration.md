# 2026-11-30: overnight orchestration of notes, mockups and prayers first stats

## Asked

The owner could not see notes per deed, the mockup UI (claude.ai artifact `YFyoRhVrtdqm2BWQiVfZQU`) or a prayers first dashboard in the app, although earlier sessions said they shipped. He asked this session to orchestrate sub sessions overnight, without asking him anything, and to pick up open issues from 2026-11-29 that can be done quickly. Weights stay on hold.

## Found

* Notes per deed (#255, #257, #258), flags (#254, #256, #259) and the Support UI (#249) were merged and deployed to Pages. The note picker sat only inside the day note dialog and listed yellow deeds only, so it was hard to find.
* The mockups had not been applied to any screen. Prayers first existed on the Support dashboard only, not on the student's own Reports page (second half of #244).

## Done

| PR | What | State |
| --- | --- | --- |
| #263 | Prayers and Sunnah first on the student's Reports page, closes #244 | merged at `24c6931`, debate review clear |
| #265 | Note button on each yellow deed row, day notes and picker matching the mockups, #257 and #258 follow ups | merged at `dd01b79`, no P0 or P1 |
| #266 | Flag scan checkpoints and one warning after a scan gap, closes #260 and #261 | merged at `a5c104c`, no P0 or P1 |
| #264 | Support screens matching the mockups, plus a server rule for starter deeds Support adds | open, 4 P1s at `b02c59b` |

Each PR came from a Claude sub session and had a two model debate review. After 09:24, further commits and the merges were made by another agent (no Claude attribution); this session did not merge any of them.

## Pending

* #264: four P1s in `supabase/migrations/20261202060000_cohort_starter_skips.sql` (rejoin loses exclusions, later personal archive, restoring an unlocked Support copy, one push versus two). The PR body still says there is no migration. A simpler design may be to score one deed per starter key per day in `werdy-core` instead of rewriting headers on the server.
* P2 follow ups: #265 keeps one Support note draft for all students; #266 reuses replay steps after a settings change, can pause on every tick when restoring a checkpoint uses the whole CPU budget, and assumes 24 hour days before the uploaded window.
* Nobody has checked the new screens on a real phone or in a browser yet.
