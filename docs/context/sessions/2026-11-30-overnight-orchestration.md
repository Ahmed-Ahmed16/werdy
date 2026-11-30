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

## Update, 2026-11-30 afternoon

The owner had ChatGPT (Codex) finish work while Claude usage was out. ChatGPT pushed fixes to #263 to #266 and merged them, #264 at 4759fe9 before its last debate review finished. That review found one P1 in the now live `20261202060000_cohort_starter_skips.sql`.

The owner then asked for: a live check of the new screens, #206, the review P2 follow ups, closing finished tickets, and finishing #264.

| PR | What | State |
| --- | --- | --- |
| #268 | Support keeps one note draft per student | merged, review clean |
| #270 | Only one open tab syncs at a time (lease half of #206) | merged, review clean |
| #271 | Same day Support copies of a starter keep their order of arrival, so a marked copy keeps its days (the #264 P1). No repair of old pairs: live had 0 cohort students | merged, migration `20261202080000` |
| #272 | The 9 sheet and notes gaps from the live check: a yellow row no longer folds its section away, styled yellow deed prompt, one note sign in the header, prayer first in its slot | merged, review clean |
| #273 | The 4 Reports gaps: grey "not marked yet" first week, prayer grid and Sunnah card like the mockup, percent direction, headline color | merged, one P2 |
| #269 | The four flag scan P2s from #266 and two P1s found on the way | merged, migration renamed to `20261202090000` |

Closed #217 and #220. #222 and #215 stay open until #238 native push is decided.

### Pending

* #206, the checkpoint save race between two tabs: owner decision. Options in PR #270: async save path on the web (recommended), one writer with side queues, detect and heal, or leave it.
* #238: native Android push transport for warnings.
* P2s: #271 a restore can pass when an archived Support copy comes back later (past archives); #273 the rest tiles add to less than 100 in a period that straddles the first mark; #269 an old worker can not read the new `boundaries` key, and the claim array has no order.
* The Support tab screens still need a check signed in, and nothing has been checked on a real phone. The APK needs a release build to get any of this.

### Lessons

* Two PRs picked the same migration version. Before merging a migration, check its version is newer than every migration already on main.
* When another agent merges, check the debate review of the exact merged head and fix what it finds in a new migration.
