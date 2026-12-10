# 2026-12-09: Friday Jumuah replaces Dhuhr (#356)

## Asked
Implement issue #356: on Friday, Jumuah replaces Dhuhr and its sunnahs for every user, in every starter set and for existing sheets. The owner's answers (2026-12-09): one Jumuah deed in congregation (prayed or missed), the sunnah after Jumuah is a 4 rakaat deed, every Friday deed is grouped under Jumuah, and hidden Dhuhr deeds count for nothing on Friday.

## Decided (decision 0059)
* A hidden Dhuhr deed is a plain Saturday to Thursday weekday schedule. Core needed no new scoring logic, because it already scores only due deeds.
* A new `jumuah` group sits right after Dhuhr on the sheet. Friday only deeds move into it. The two new deeds, `jumuah_prayer` and `sunnah_after_jumuah`, sit in the Dhuhr slot (request from the report views session, #359), so the Dhuhr row of the reports scores Jumuah on Fridays. A deed is in a slot or a group, never both, so these two are the one exception to "every Friday deed is in the group".
* Existing sheets: a once only deed edit from today, run next to the level group move (signed out on open, signed in after the first sync). No Supabase migration, so nothing touches the live database. Safe to rerun by checking the rule history: a deed that ever left out Friday, or ever sat in the Jumuah group, is left alone. The Jumuah deeds are added only in a run that hides a Dhuhr deed, so a deleted one never comes back.
* Not changed: deeds the owner made, `lv_dhuhr_makeup` (when it comes up), cohort locked deeds, Support deeds, held copies, archived deeds.
* A red X on the five daily congregation deeds still reads "prayed alone" (owner rule, 2026-12-01). Only Jumuah reads a red X as missed, driven by a new catalog field `binary_congregation` on the Dhuhr entry of `fard_prayers`. The sheet also hides the partial button for that deed.

## Changed
`data/starter-sets.toml` (group, deeds, `[friday]` block, set and level membership, fard and sunnah lists), `crates/werdy-data` (catalog fields and checks), `crates/werdy-app` (`starter.rs` migration, `state.rs` wrapper, sheet, icon), `crates/werdy-core/src/report.rs` (one public field, `PrayerSource::binary_congregation`) and tests, locale files (ar and en), `docs/decisions.md` (0059).

## Pending
* Debate review and CodeRabbit on the PR.
* iOS Safari and Home Screen check of the new sheet block: the Docker WebKit runner was not available when Codex ran, so CI's WebKit job is the check.
* Known limit: if the owner edits a deed on the same day the rule was changed, the earlier rule version is replaced and the migration may run again once on a later open.
* Not done: Dhuhr time slot reminders still exist on Fridays (not part of this change); What's New text.

## Later in the session (2026-12-10)
* Rebased on main (habits table of #376 kept). On the owner's 2026-12-10 decision the Jumuah deeds join the habits: two more Jumuah deeds (opening takbir, dua between adhan and iqama) in the Dhuhr slot, and the sunnah after Jumuah in the rawatib habit.
* Debate review round one: mosque set lacked Jumuah, same day marks, two tab duplicate. Round two: held duplicates, a late Friday Dhuhr mark, restoring an archived set on a Friday. Rules now: a run on a Friday starts Saturday, a held starter key blocks every copy, picking or restoring a set applies the rules from that day.
* No file under `supabase/` changes.
* Round three: a set toggled on a Friday before the first sync starts the Jumuah replacement on Saturday while its Dhuhr source is still due; a rename after the upgrade works; every successful sync retries the upgrade. Known limit: a real rule edit (days, target, slot) of an upgraded deed on the Friday of the upgrade shows the rule change error until Saturday.
* Round four: one start day rule for source and replacement in the upgrade, set toggles and restores (a 288 case table test over weekday, source state and path). Known limits: a Jumuah deed the owner deleted can come back once when a Dhuhr deed archived during the first run is restored later; a held source restored while its replacement is already live is paired after the hold clears.

* Round five and six: a marked Jumuah deed after a manual restore, stale holds on retry, a same day Friday edit marker, offline Friday marks and a stale tab. Fixed with a handled marker (`friday_upgrade_handled`) and held key checks.
* Mark copy (orchestrator, 2026-12-10): a mark made on a Dhuhr deed on the Friday of the upgrade is copied to Jumuah only along explicit data pairs (`mark_pairs` in `[friday]`): Dhuhr congregation to Jumuah (Done and Partial become Done, Missed stays Missed) and sunnah after Dhuhr to sunnah after Jumuah (Done and Missed only). The on time deed and every other deed are not copied. Never overwrites, never writes twice. Reasoning is in decision 0059.
* Round seven: see the PR for the result and the known limits.
* Round seven to nine found cross phone and stale tab holes caused by the local only handled marker. Owner decision (2026-12-10, via the orchestrator): sync it. `friday_upgraded` rides on the deed header; one migration, `supabase/migrations/20261210100000_friday_upgraded.sql`, with SQL tests in `supabase/tests/friday_upgraded_checks.sql`. This replaces the earlier 'no `supabase/` change' note, and the live database is touched on merge. The replacement exists guesses were removed. A stale rename keeps the stored rules.
* Known limits: a stale tab toggle can pass a fresh hold; an editor opened before the first sync can overwrite the upgrade on Save; a same day rerun.
