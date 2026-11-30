# 2026-11-30: Support screens brought in line with the design canvas

## Asked

The orchestrator session asked for the four Support screens of the design canvas (cohort dashboard, one student, add deed, the Support card in settings) to be applied to the app, plus the cheap P2s from the cohort reviews. The owner was asleep, so decisions were made here and listed in the PR.

## Gaps found and closed

* Dashboard: the order is now summary tiles, prayers card, "needs follow up" list, all students, then a "manage the cohort" block. The invite card sat between the title and the cohort switch; it moved to the manage block with the add student form. Flagged students get their own red cards with an initial, the reason, yesterday's prayers and the last seven days. The tiles got icons and plain toned values. The add button got a plus icon.
* One student: a header with back, name, cohort and an alert pill when flagged; three tabs (sheet, reports, notes) instead of a toggle and a long page. The prayers card has an "all stats" link that opens the reports tab. The add button is an outlined button with a plus icon.
* Add deed: a grip, a round close button, the custom deed form behind a dashed button, and the ready deeds from `[[support_picks]]` in the data file, which the sheet did not show before. One tap adds a ready deed.
* Support card: a primary border, a person badge, one email field with one send button that asks for cohort Support, and the "after they accept" block as its own section.

## Not closed (no data, or another session's area)

* Tile deltas ("2 more than last month"): no pure function computes them yet.
* The sunnah line "6 of 12 rakaat": no count in `PrayerBlock`.
* The pending request row with Cancel on the Support card: outgoing requests live in the sharing section.
* A cohort level stats screen behind a header button: none exists.

## P2s

* Stale error after success: fixed (`settle_error`, tested).
* One student's failed pull: already handled on main (that student shows as unavailable). A failed candidates call still fails the whole load.
* Hard coded em dash and the digits in the add deed count: already gone on main (`support-no-score`, and `t_with` formats numbers with the digits setting).

## Review fix (debate review D1, P1)

A ready pick such as Quran reading gave a student who already tracks that starter deed a second copy, and both counted. Now `add_deed` (fake and live) refuses a ready pick with `AlreadyTracked` when any targeted student has an active deed with that starter key, and the live source refuses a ready pick for a cohort until every student's records have loaded. The sheet says why. Still open: a student who joins the cohort later gets the cohort's deeds replayed by the server, which this client check can not see; that needs a server side check (supabase/, out of this PR).
