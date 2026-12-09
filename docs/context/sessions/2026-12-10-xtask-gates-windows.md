# 2026-12-10: `cargo xtask gates` on Windows (#371)

## Asked

The orchestrator asked for a fix: on Windows, `cargo xtask gates` failed at the workspace test step while rebuilding `xtask.exe`, which was running. Two sessions hit it on 2026-12-09 and 2026-12-10 and ran the steps by hand.

## Found

* `cargo xtask` is `cargo run --package xtask`, so `target/debug/xtask.exe` runs for the whole gates run. `cargo test --workspace` also builds that exe (the xtask integration tests use `CARGO_BIN_EXE_xtask`).
* Measured on this PC: after `cargo build -p xtask`, `cargo test --workspace --no-run` printed `Dirty xtask ... info of dependency serde_json changed` and relinked `xtask.exe`. Building the whole workspace resolves dependency features differently than building xtask alone. Windows refuses to overwrite a running exe, so the step fails. The retry added in #96 cannot help, since the exe is still running.
* `cargo test --workspace --exclude xtask`, then `cargo test -p xtask`, left `xtask.exe` untouched.
* A second problem showed once the first was fixed. The owner's checkouts use `core.autocrlf=true`, so `ci.yml` has CRLF line endings, and two tests in `gates.rs` that search it for text with `\n` failed (`merge_candidates_run_all_suites`, `pages_runs_when_merge_queue_jobs_are_skipped`). They now normalise line endings first.

## Decided

Split the test gate in two, in `gates.rs` and `ci.yml` alike, so the test tying gates to CI still holds and xtask keeps its coverage. A new test fails when a gate builds the whole workspace without `--exclude xtask`.

## Files changed

`crates/xtask/src/gates.rs`, `.github/workflows/ci.yml`, `.claude/skills/werdy-cli/SKILL.md`, `docs/context/codebase-map.md`, this note.

## Verified

`cargo xtask gates` ran all 5 steps and passed on Windows (exit 0).

## Pending

Debate review, then the orchestrator merges.
