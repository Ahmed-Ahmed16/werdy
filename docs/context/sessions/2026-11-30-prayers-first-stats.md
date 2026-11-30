# 2026-11-30: prayers first on the student's Reports page (#244)

## Asked

Finish #244: the student's own Reports page shows a prayers score and a sunnah score first, as in the stats mockup (prayers first, period switch, prayer grid). Stay out of notes, the daily sheet and supabase.

## Found

* The pure functions (`prayers_score`, `sunnah_score`, `pooled_score`) and their core tests already landed with the cohort work. Only the Reports page was missing.
* The Reports period chips already look like the mockup's segmented switch, so they stay and drive the whole page.

## Decided

* One period switch for the whole page: the existing Reports periods (three days, week, month, six months, year), not the mockup's week, month, year, all. The cohort card keeps its own yesterday to month switch.
* The prayers score, each prayer's percent and its missed count now cover the whole period. The dots still show only the last seven days, with a caption naming those days.
* The sunnah block lists one line per prayer with its percent; it hides when the sheet has no sunnah deeds.
* The prayer icon moved from `ui/cohort.rs` to a shared `ui/prayer_icon.rs`; the cohort screens behave the same.

## Files

`crates/werdy-app/src/ui/reports.rs`, `ui/prayer_icon.rs` (new), `ui/cohort.rs`, `ui/mod.rs`, `assets/app.css`, `locales/{ar,en}/reports.ftl`.

## Pending

* Not checked on a phone or in the browser; only render tests.
* The sunnah list in the starter data is still `___` for the owner to confirm.

## Follow up: live check gaps (PR 273)

Asked: fix the Reports gaps from the live UI check (first week reads as failure, grid shape, percent direction, headline colour).

Decided:

* Days before the owner’s first mark show as not marked yet, in grey, and headlines say nothing is marked yet. Pure functions in `werdy-core/src/mark_split.rs`. Scores do not change.
* The prayers card follows the mockup: icon rail, dated columns (up to ten days), then a split bar per prayer. Prayed alone gets its own segment.
* The Sunnah heading stays the rawatib score of 0053; witr and duha are listed from a new `[[sunnah_others]]` data list and do not count in it.
* Three tiles for the rest of the deeds. The period switch is unchanged; "all" would need a new core period.
* `reports-percent` is one isolate, which also fixes Support. The Today slot chips ("4/2") are in the daily sheet and stay for another session.

Pending: no browser or phone check yet; the owner confirms the sunnah lists.
