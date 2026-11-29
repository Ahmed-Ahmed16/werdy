# 2026-11-30: Support screens for cohorts (#244 and the UI of #215)

## Asked

Build the Support side of cohorts in the app from the approved Design canvas, ahead of a mentor demo: the prayers and sunnah scores (#244), the Support tab with the cohort dashboard, one student view, the add deed sheet, and the Support card and lock on the student side.

## Done

* #244: `prayers_score`, `sunnah_score`, `pooled_score` and `PrayerPeriod` in `werdy-core`, with tests. The sunnah list is data (`[[sunnah_prayers]]` in `data/starter-sets.toml`), marked `___` for the owner to confirm. The add sheet's ready deeds are data too (`[[support_picks]]`).
* The screens read and write only through the `CohortSource` trait (`crates/werdy-app/src/cohort.rs`). The demo uses `FakeCohorts`. Real users get an empty source, so the Support tab stays hidden for them until the backend is wired.
* New texts are in `locales/<lang>/cohort.ftl`.

## Not done

* Wiring `CohortSource` to the Supabase tables and functions from `cohort-backend`.
* The student page tabs for reports and notes, the flag and warning (#236, #238), and the stats link. The space for flagged students is kept.
* The owner's own stats page still lists prayers where they were; moving prayers and sunnah to the top of it (the second half of #244) is not done.
* The student page edits a deed's name only, and archives. Schedule edits are not there.
