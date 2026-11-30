# 2026-12-01: cargo xtask clean merged and disk (#278)

## Asked

An orchestrator session asked for #278 in one pull request: `cargo xtask clean merged` (dry run by default, `--yes` removes) and `cargo xtask disk`, with the selection logic as pure tested functions, plus AGENTS.md and werdy-cli skill updates. Only the dry run was to be run against the repo; no merge.

## Found and decided

* A clean worktree whose HEAD is already in `origin/main` is not enough to remove it: a session that just started from main looks exactly the same. So a worktree goes only when its branch has a merged or closed pull request and HEAD is in `origin/main` or equals the pull request head (the second case covers squash merges).
* Worktrees outside `.claude/worktrees` (the debate review's temporary ones, scratchpad worktrees) and locked agent worktrees are always kept.
* A branch goes when its tip is in `origin/main` or is the head of a merged or closed pull request, it has no open pull request, and no kept worktree has it checked out.
* `--yes` never passes `--force` to `git worktree remove`, so git itself refuses a worktree with changes as a second guard.
* `.coderabbit.yaml` does not repeat the xtask command list, so it was left unchanged.

* Debate review at 47d7315 found one P1: ignored files such as `.env` or a keystore did not count as dirty, and `git worktree remove` deletes them. Fixed in 919e912 with five P2s (untracked files config, stacked pull request bases, tip checked deletes, fork pull requests, the 1,000 pull request limit). `target-release-signing/` is treated as not build output, to be safe.
* A worktree with an untracked `.claude/launch.json` counts as dirty and stays. If that keeps many merged worktrees around, ignoring that file is a separate decision.

## Files

* `crates/xtask/src/clean.rs`, `crates/xtask/src/disk.rs` (new), `cli.rs`, `main.rs`
* `AGENTS.md` section 7, `.claude/skills/werdy-cli/SKILL.md`

## Pending

* PR #281 waits for CI and the orchestrator's review and merge.
* After merge, the orchestrator runs `cargo xtask clean merged --yes` from the main checkout for the first time.
