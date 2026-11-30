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
