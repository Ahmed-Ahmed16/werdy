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

A ready pick such as Quran reading could give a student a second scored copy. The owner decided to keep the student's existing deed and marks. The server checks for overlapping active days with the same starter key while it holds the student's stream lock. A cohort pick still reaches other students. A skipped template stays skipped when its rules change or the student rejoins. For a single student, the sheet shows that the deed is already tracked.

A starter deed created offline can sync after Support created its copy, even after the student leaves. The server accepts the personal deed and marks, then archives only the overlapping days on the Support copy. The Support copy keeps its marks and days outside the overlap. Rejoining and later edits recheck the overlap. Both the student's and Support's reports read the archive from the same stream. The local Restore button refuses an unlocked Support starter while another copy is active on the device.

When several Support copies share a starter key, earlier copies get the days the personal deed leaves free. A mentor editing a ready deed must refresh if the student's stream changed after it was opened.

An owner can rename, archive or restore a Support starter after leaving. When the phone is offline, it saves which fields the owner changed. A rename leaves later changes to archived days intact. An archive or restore leaves a newer name alone.
