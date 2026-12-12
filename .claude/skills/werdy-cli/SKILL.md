---
name: werdy-cli
description: werdy's shared task runner, `cargo xtask`. Use it for every recurring job in this repo instead of writing a one off script, temp file or inline loop: running the CI gates locally, building and checking the landing site, inspecting an APK (SDK levels, CPU types, signer), reading a PR's review threads, waiting for CodeRabbit to finish on a PR, removing worktrees and branches of merged pull requests, writing the colour palette files from `data/palettes.toml`, or checking free disk space before a large build.
---

# werdy CLI (`cargo xtask`)

The code lives in `crates/xtask`. Run every command from the repo root (or a worktree root). `cargo xtask help` prints the same list.

## Rule

Use these commands for the jobs below. Do not write a `.ps1`, `.sh` or Python script, a temp file in the repo, or a polling loop for them. If a recurring job is missing, propose a new subcommand in an issue (golden rule 6), with tests, instead of a script.

## Commands

| Job | Command | Exit code |
| --- | --- | --- |
| Run the CI gates before a commit or PR | `cargo xtask gates` | 1 at the first failed step |
| Also the Android clippy and debug APK build | `cargo xtask gates --android` | same |
| See the gate commands without running them | `cargo xtask gates --dry-run` | 0 |
| Decide whether a PR or push needs app checks | `cargo xtask ci-scope <base> [pr-head]` | 0 after comparing paths or falling back to all checks |
| Check a tested Pages build under the deployment lock | `cargo xtask pages can-publish <candidate> <main> <live>` | 1 when Git cannot compare the commits |
| Build and check the landing site in `landing/` | `cargo xtask site check` | 1 when npm fails or the built site has a problem |
| Check an APK before sharing it | `cargo xtask apk inspect <file.apk>` | 1 when there is a problem |
| Redraw every app icon after a palette or default palette change | `cargo xtask icons` | 1 when tokens.css lacks a palette colour |
| Read unresolved review threads on a PR | `cargo xtask pr comments <n>` | 1 when gh fails |
| Same, with resolved threads and whole bodies | `cargo xtask pr comments <n> --all --full` | same |
| Wait for CodeRabbit on the PR's newest commit | `cargo xtask pr wait-review <n> [--timeout-mins N]` | 1 on timeout |
| List cohorts with mentors and student counts | `cargo xtask cohort list` | 1 when psql or the database fails |
| Create a cohort | `cargo xtask cohort create "Cohort 3"` | 1 on a duplicate or bad name |
| Appoint or remove a mentor by Google email | `cargo xtask cohort add-mentor "Cohort 1" a@gmail.com` and `cohort remove-mentor ...` | 1 over the limit, unknown cohort or bad email |
| Write the palette files after editing `data/palettes.toml` | `cargo xtask palettes` | 1 when the data file has a mistake |
| Check that the palette files match the data file (CI runs this as a test) | `cargo xtask palettes --check` | 1 when a file is out of date |
| Check a release tag against the app version | `cargo xtask release check-tag <tag>` | 1 when they differ |
| See which merged worktrees and branches would go, with sizes | `cargo xtask clean merged` | 1 when git or gh fails |
| Remove them (orchestrators, after merging) | `cargo xtask clean merged --yes` | 1 when any removal failed |
| Free space and the biggest worktrees, before a large build | `cargo xtask disk` | 0, with a warning under 20 GB |

## What the output means

* **gates**: prints `[k/total] command` before each step, then `All N steps passed.` The steps are the ones in `.github/workflows/ci.yml`. A unit test keeps the two the same. The headless Chrome tests are not included. The tests run in two steps, `cargo test --workspace --exclude xtask` and `cargo test -p xtask`, because Windows will not overwrite `xtask.exe` while `cargo xtask` is running it, and a build of the whole workspace can try to (#371). Do not run `cargo test --workspace` or `cargo build --workspace` while `cargo xtask` is running; a test in `gates.rs` keeps the gates free of such a step. On Windows, gates reports os error 5 (access denied) or 32 (file in use by another process) and runs the failed step once more. If either code appears again, gates reports that the step failed twice. Set the Windows toolchain and target folder in the owner's shell (`RUSTUP_TOOLCHAIN`, `CARGO_TARGET_DIR`) before `cargo xtask` starts.
* **ci-scope** compares the before commit to HEAD on a push. On a PR it compares the submitted head to its common ancestor with the event base. It prints `false` for README, documentation and the landing site (`landing/`) alone, and `true` for app changes, mixed changes, or a failed Git comparison. The design tokens document is an input to a Rust test and runs the full suite.
* **pages can-publish** prints `true` when the candidate is still on main and can advance the live site. A later documentation commit or a failed build does not block it. An empty live commit means the site has no active deployment yet.
* **site check**: runs `npm ci`, `npm test` (the resolver and format unit tests) and `npm run build` in `landing/`, then checks `landing/dist` and prints one `PROBLEM:` line per finding, or `The built site passed every check.` It finds a key that is in only one of `src/i18n/ar.json` and `src/i18n/en.json` (or has no text), a page whose `<html>` lacks `lang="ar" dir="rtl"` (or `lang="en" dir="ltr"` under `en/`), a page with no title or description, a text value with an em dash, an en dash or a hyphen joining two words, an internal link (or `#fragment`) that reaches no built page, file or id, a page that shows a screenshot named for the other language, and any image, font, stylesheet, script or CSS `url()` that loads from another host. Plain links to other sites are fine. Run it after any change to `landing/`, `docs/readme/` or the app's tokens, fonts or icons; CI's `site` job runs it on those changes. Needs Node 24 and npm. For a live preview while you edit, see `landing/README.md`.
* **apk inspect**: prints package, version, SDK levels, CPU types, signer and certificate SHA-256, then one `PROBLEM:` line for each of: no `arm64-v8a` code (phones refuse it, #84), a signature that does not verify, the debug key, or any other key than the release key (its SHA-256 is a constant in `crates/xtask/src/apk.rs`). Needs `ANDROID_HOME`; uses the newest build tools there.
* **pr comments**: one block per thread, `path:line`, marked `[resolved]` or `[outdated]`, with each comment's author, a three line summary and its link. The summary drops HTML and CodeRabbit's `<details>` logs; use `--full` before replying to a comment.
* **release check-tag**: prints the version when the tag is `v` + the version in `crates/werdy-app/Cargo.toml`. The release workflow runs it first. To release, raise the version, merge, then push the tag (ask the owner first).
* **pr wait-review**: checks CodeRabbit's check run every 30 seconds and prints a line when its state changes. `pr comments` shows only inline review threads. Read the debate review's round summary in the review body on the PR page. "Skipped" means CodeRabbit did not review this commit. Ask the owner before posting `@coderabbitai review`.

* **clean merged**: fetches `origin` first, then prints the worktrees to remove (size, path, branch, pull request state), the worktrees kept with the reason, and the local and remote branches to delete. A worktree under `.claude/worktrees` goes only when its branch has a merged or closed pull request, it has no uncommitted or untracked changes (whatever `status.showUntrackedFiles` says), it holds no ignored file outside build output (`target`, `target-android`, `node_modules`, the generated flag scan folder; so a `.env`, a keystore, `.android-signing/` or `target-release-signing/` keeps it), and its HEAD is in `origin/main` or is the head of a pull request from this repository. A worktree with no pull request stays, since a new session looks the same. A branch goes when its tip is in `origin/main` or is the head of a merged or closed pull request, no open pull request comes from it or merges into it, and no kept worktree has it checked out. A pull request list of 1,000 or more stops the command, since it may be cut off. Never touched: the main checkout, `main`, the folder the command runs in, locked worktrees, and worktrees outside `.claude/worktrees` (such as the debate review's temporary ones). Without `--yes` nothing changes. With `--yes` it checks each worktree's HEAD and status again, then runs `git worktree remove` (never `--force`), `git worktree prune` for entries whose folder is gone, `git update-ref -d` with the checked tip for local branches, and one `git push` with `--force-with-lease` per remote branch, so a branch that moved after the plan stays. A failed step is reported and the rest goes on. Run it from the main checkout so your own worktree can go too.
* **disk**: free space on the drive of the main checkout, the biggest worktrees under `.claude/worktrees`, and the main checkout's `target` folder. Prints a `WARNING:` line under 20 GB free; then run `clean merged` before building. Sizes are found by walking each folder, so it takes a few seconds per large worktree.

* **cohort**: owner only, about once a year (decision 0053). Needs `psql` and `SUPABASE_DB_URL` (the database connection string, never printed). `add-mentor` reads the `cohort_watcher_limit` setting and refuses a mentor over it; a mentor must have signed in once so an account exists. Agents do not run it against the live database without the owner's word.

## SQL tests

`.github/workflows/sql-tests.yml` runs on every pull request that touches `supabase/**`. It starts the real Supabase Postgres image with the CLI (only the database and auth, on a GitHub runner), applies every migration in file name order, reruns every migration the pull request adds or changes to prove it is safe to rerun, then runs each `supabase/tests/*.sql` with psql and `ON_ERROR_STOP`. A failed check fails the job. Nothing touches the live project. Docker is not usable on the owner's PC, so do not try to run these locally: push and read the job.

## Releases

Releases are built by `.github/workflows/release.yml` when a `v*` tag is pushed (#93), using `scripts/build-android-release.ps1` and the keystore from repository secrets. Never ask for or print a keystore password. Pushing a tag publishes a pre release (a test build; only the owner marks one stable, decision 0065), so ask the owner first.
