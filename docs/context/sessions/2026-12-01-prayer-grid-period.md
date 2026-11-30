# Prayer grid over the whole period, 2026-12-01

## Asked

The owner chose the month period on Reports and the prayer grid still showed only the last 10 days in big cells, with the caption "آخر الأيام". Goal: the grid shows the whole chosen period, with smaller cells as the period grows. Also check whether the red X for "صليت منفردًا" should be red.

## Decided

* Up to 31 days: a column per day. More than 10 columns switch to a dense grid (2px gaps). On a card under 40rem wide the cells drop their icons and become plain squares (7.5px at 375px width, no sideways scroll). Dates on every fifth column, counted back from the newest day.
* Six months: a column per week, ending on the last day. Year: a column per calendar month. Each cell takes the prayer's score band there. A year ending 29 November has 13 columns (a lone 30 November of the year before, then twelve months).
* Prayed alone was red only in the grid; core counts it apart from missed and the split bar already drew it grey. The grid now draws it grey too (`mark-open`, new `on-mark-open` token).

## Files

`crates/werdy-core/src/prayer_columns.rs` (new: `grid_layout`, `prayer_column_scores`) and its tests, `crates/werdy-app/src/ui/reports.rs`, `assets/app.css`, `assets/tokens.css`, `style_check.rs`, `docs/design/tokens.md`, `locales/*/reports.ftl`.

## Pending

PR #283: CI, CodeRabbit and the debate review before merge. The prayed alone colour was not seen in the browser, since the demo data has no congregation deeds; it is covered by a unit test.
