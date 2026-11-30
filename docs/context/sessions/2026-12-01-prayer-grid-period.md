# Prayer grid over the whole period, 2026-12-01

## Asked

The owner chose the month period on Reports and the prayer grid still showed only the last 10 days in big cells, with the caption "آخر الأيام". Goal: the grid shows the whole chosen period, with smaller cells as the period grows. Also check whether the red X for "صليت منفردًا" should be red.

## Decided

* Up to 31 days: a column per day. More than 10 columns switch to a dense grid (2px gaps). On a card under 40rem wide the cells drop their icons and become plain squares (7.5px at 375px width, no sideways scroll). Dates on every fifth column, counted back from the newest day.
* Six months: a column per week, ending on the last day. Year: a column per calendar month. Each cell takes the prayer's score band there. A year ending 29 November has 13 columns (a lone 30 November of the year before, then twelve months).
* Prayed alone stays a red X, by the owner's decision relayed by the orchestrator: an X means prayed at home (even with family), yellow the mosque but not the first congregation, green the first congregation, as in Werd. A first commit made it grey; that was reverted before merge.

## Files

`crates/werdy-core/src/prayer_columns.rs` (new: `grid_layout`, `prayer_column_scores`) and its tests, `crates/werdy-app/src/ui/reports.rs`, `assets/app.css`, `locales/*/reports.ftl`.

## Pending

PR #283: CI, CodeRabbit and the debate review before merge.
