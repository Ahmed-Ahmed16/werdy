# 2026-11-30: reviewing and merging the flags and deed notes PRs

## Asked

The owner set up a split for the night: Codex implements the flags tickets (#235, #237, #238) and the deed notes tickets (#226, #229, #231). This Claude session runs the two model debate review on each PR head Codex sends, sends findings back to Codex, and merges into main when there is no P0 or P1 and the required CI is green. Codex watches CI and the deploys. Weights (#224 to #230) stay on hold.

## Merged

| PR | Ticket | Merge commit | Notes |
| --- | --- | --- | --- |
| #252 | 0.4.0 What's new | `7a8c8ad` | Merged as text only, but it also changed `Cargo.toml`, `Cargo.lock` and data. CI was green. The owner said that was fine |
| #254 | #235 day boundaries upload | `35786dd` | Two P2s fixed in #256 |
| #255 | #226 deed notes storage and sync | `538c238` | Three P2s fixed in #257 |
| #256 | #237 cohort dashboard with flags | `2274525` | A P1 on the first review: a Fajr switch before dawn threw away the new plan. Fixed with an upload order reserved from the server |
| #257 | #229 deed note picker | `e000f6ec` | A P1 on the first review: Support's Save with no edits marked an on time note as added late. Fixed. Support saves now check the student's stream cursor under the lock |
| #258 | #231 yellow deed note prompt | `02f92c14` | Patch identical to the head approved while stacked, so the earlier debate review stood |
| #259 | #238 flag warnings and push | `df74ea2f` | Two P1s across reviews: a late note blocked later warnings, and trimming a still flagged run warned again. Both fixed with `qualified_day` and `last_flagged_day` |

## Open follow ups (all P2, none blocking)

* #256 D1 and D3 were fixed in #259.
* #257: a stream cursor conflict throws away Support's typed draft. `docs/context/cohorts-backend.md` still says nothing reads the flag settings rows.
* #259: a scan gap of several days followed by a late note at the front of a warned run can warn twice. Full history checkpointing for the scanner is #260.
* #258: the prompt is not cleared when the owner changes day or screen.
* Native Android remote push for warnings is still an open transport decision under #238. Android shows warnings in the app, and the web or PWA uses the existing VAPID path.

## Lessons

* Before calling a PR text only, list its files.
* Codex sometimes pushed a new head during a review. Merge only the exact head that was reviewed (`gh pr merge --match-head-commit`), and ask for a fresh review when the head moves.
* Once the debate reviewer replied with JSON that would not parse, and the script stopped without posting. A rerun with `--force` fixed it.
