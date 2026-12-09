# 2026-12-09: report views, a score per prayer slot (#359) and per habit (#358)

## Asked

An orchestrator session asked for two Reports views from friend requests, one pull request each, built now and before the weights work (the owner chose this on 2026-12-09): a score per prayer slot (#359) and a score per habit across the prayers (#358). Statistics are the product, so each new number is a pure, tested function in `werdy-core`, built test first, and it must agree with the headline and category scores.

## Decided

The orchestrator approved these defaults for the open questions on both issues.

* Slot score (#359, decision 0062): the pure `slot_scores` function scores every slot, and the UI shows only the five prayer slots. Groups (Quran, dua and so on) have no slot and stay out. A slot with no due deed is hidden, not 0 percent, and the block is hidden when no slot has one. The block is a separate card, "Deeds by prayer time", in the deeds card before the category split. The weakest slot gets a tag (the earliest wins a tie, only with two or more slots, only under 100). A tap opens that slot's deeds inline, weakest first, with missed counts.
* A deed counts in the slot of its rule version in force on that day, the way a category does, so a deed that moves slot keeps its earlier days where they were.
* Habit score (#358, decision 0063): habits are a `[[habits]]` table in `data/starter-sets.toml` (opening takbir, regular sunnahs, dua between the adhan and the iqama), resolved through the saved starter keys, the way `fard_prayers` and `sunnah_prayers` are. Existing sheets get it with no migration. Set and level deeds of one prayer both count. Fixed habits only: custom deeds cannot join a habit yet. The rawatib list copies the sunnah score list (#244) and a test checks they agree; its `___` owner confirmation still stands.
* Weights (#224) are not built. Slot and category totals share one accumulation helper, and habits use their own small one, so weights change one place each.
* Friday (#356 is parallel): no schedule or due logic changed. The slot scores only what is due that day by each deed's slot, so Jumuah deeds in the Dhuhr slot will count there. A test covers a Friday where a Dhuhr deed is not due. Jumuah keys go into the matching habit lines once #356 lands.
* Decision numbers 0062 and 0063 were given by the orchestrator, since 0059 to 0061 belong to parallel sessions.

## Done

* #359: pull request #369, merged. Codex built it on the `coding` lane, I reviewed the diff. Debate review: 0 findings from both lanes. CodeRabbit was rate limited (neutral, no threads). CI `webkit` failed once on an Arabic update toast covering a Settings radio in `checkPalette`, a flake unrelated to the change, and passed on rerun. It conflicted with `main` after #368 (logged on time) merged; I rebased, kept both blocks and both decisions (0062 above 0060).
* #358: pull request #376, based on #369's branch, retargeted to `main` by the orchestrator after #369 merged. Codex built it. Debate review: 0 findings from both lanes.

## Files changed

* #359: `crates/werdy-core/src/report.rs` (`slot_scores`, `Report::by_slot`, shared accumulation helper), `crates/werdy-core/tests/slot_scores.rs`, `crates/werdy-app/src/ui/reports.rs`, `crates/werdy-app/assets/app.css`, `locales/*/reports.ftl`, `scripts/tests/webkit-layout.cjs`, `docs/decisions.md`.
* #358: `data/starter-sets.toml`, `crates/werdy-data/src/lib.rs` (habit validation), `crates/werdy-core/src/habit_score.rs`, `crates/werdy-core/tests/habit_scores.rs`, `crates/werdy-app/src/starter.rs` (`habit_sources`), `crates/werdy-app/src/ui/reports.rs`, `locales/*/reports.ftl`, `scripts/tests/webkit-layout.cjs`, `docs/decisions.md`.

## Pending

* Two `xtask` tests (`gates::tests::merge_candidates_run_all_suites`, `pages_runs_when_merge_queue_jobs_are_skipped`) fail on CRLF in this Windows checkout, and `cargo xtask gates` hits a lock on `xtask.exe` at its test step here. Both are unrelated to these changes; the cargo steps were run directly.
* A physical iPhone check of the new rows in Safari and as a Home Screen app. WebKit CI ran the phone layout check for the slot rows; the habit rows' check ran only in CI.
* Questions for the owner: custom deeds joining a habit (a picker in the deed editor, or matching by slot and name); whether the rawatib habit should become one source with the sunnah score once the owner confirms the list; whether Jumuah deeds join `opening_takbir` and `dua_between`; whether to show morning and night slots.
* When #356 lands, add its Jumuah deed keys to the matching `[[habits.prayers]]` lines.
