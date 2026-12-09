# 2026-12-09: logged on time figure (#357)

## Asked

An orchestrator session asked for issue #357: a small figure in the Reports screen that shows whether marks are logged on their own werdy day or later, for the owner and, read only, for a watcher. Owner decisions of 2026-12-09: keep the werdy day of entry only, never a clock time; groups are same day, next day, 2 days or more; no end of day submit step; the figure never feeds the score; older marks with no value count as unknown, never as late.

## Found

* `MarkEntry.entered_on` already gives everything needed. It is required in the stored form, in the sync `Change::Mark` row and in the server validation since the late mark sign (0021), and watchers receive it. So there is no new field, no sync change and no migration, and nothing deploys to the live database.
* The model cannot hold a mark without an entry day, so "unknown" means an entry day before the marked day (not possible for a real entry). Those marks stay out of the share.
* The Reports screen is one component, `ReportsScreen`, used by the owner and by the read only family and Support views (`ReadOnlyRecords`). One block covers all of them.
* The entry day is the day of the latest edit of a mark, as in 0021. Changing a mark a day later makes it a next day entry. This is recorded in decision 0060.

## Done

* `crates/werdy-core/src/logged_on_time.rs`: `logged_on_time(&OwnerRecords, &[WerdyDay]) -> LoggedOnTime`, with `known`, `total` and `same_day_percent` (rounded down, `None` with no known marks). It counts present marks of deeds due on the given days, including explicit Missed marks. Excuse credits are not marks. Tests in `crates/werdy-core/tests/logged_on_time.rs`, written first.
* `crates/werdy-app/src/ui/logged_on_time.rs`: a small block after the days block in the overview. Title, share, counts, an unknown count only when above zero, and a note that it does not change the score. Hidden when no mark has a known entry day. Three rendered tests, in English and Arabic.
* Texts in `locales/en/reports.ftl` and `locales/ar/reports.ftl`.
* Decision 0060 in `docs/decisions.md` (numbers 0059 to 0063 were assigned across the parallel sessions).
* Touched `ui/reports.rs` by one import and one line, to keep the merge with the report views session (#358, #359) clean.
* Codex wrote the first version (coding lane). This session changed the count text to plain numbers, and the Arabic title.

## Pending

* WebKit, iPhone Safari and Home Screen check of the block (it is plain text in an existing block class, no new CSS or inputs).
* Per deed view of the figure, if people ask (#357 stays scoped to the overview).
