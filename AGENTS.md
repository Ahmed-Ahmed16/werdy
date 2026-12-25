# AGENTS.md: guide for AI agents and contributors

werdy is an open source, clean room tracker for daily Islamic deeds (and life work), written in Rust. Think of a budget tracker, but for deeds: every day, week and month you can see what you did, what you half did, and what you missed. Read this file first, then `docs/`.

**Status: pre code.** The design and the v1 spec are done (issue #1). Next: the skeleton ticket, then the Google sign in spike that picks the UI stack.

## 1. Orientation

| Read | Why |
| --- | --- |
| `docs/context/werd-behaviour.md` | What the existing Werd app does, and the measured statistics bug that werdy exists to fix |
| `docs/decisions.md` | Decisions already made, and why. Do not reopen one without a new reason |
| `docs/context/owner.md` | Who owns this repo and how he wants agents to work with him |

## 2. Golden rules

1. **Clean room.** We study the Werd app (and others) for *behaviour and look only*: what a person sees and does. Never copy its code, assets or text, never call its backend, never use its data. Implement from observation and our own design.
2. **Statistics are the product.** Every number shown must come from a pure, tested function. A wrong number is a bug that blocks a release. The five scoring rules in `docs/context/werd-behaviour.md` are the first tests.
3. **Tests are the gate.** Every change comes with tests. A bug fix starts with a failing test.
4. **Never panic on input.** Code returns errors; it does not crash on bad data.
5. **Never fabricate.** An unknown fact is written as `___` and flagged, never guessed.
6. **One ticket at a time.** New ideas go to an issue, not into the current change.
7. **Check iPhone and iOS Safari.** On every UI, CSS, font, input, viewport, or notification change, verify how it behaves in iOS Safari and as a Home Screen web app. Check safe areas, `dvh` viewport units, `touch-action: manipulation`, input font sizes of at least `16px`, `-webkit-` prefixes where WebKit needs them, iOS Focus and Do Not Disturb copy, dynamic `theme-color`, and WebKit CI.

## 3. Writing rules (all prose: docs, comments, commits, PRs, UI copy)

* No em dashes, no en dashes, no hyphens joining words in prose ("local first", not the hyphenated form). Hyphens stay only where syntax needs them: paths, code, flags, crate names, ISO dates.
* Plain words, short sentences. No buzzwords, no polished filler.

## 4. Working with the owner (learning first)

The owner is learning Rust and AI assisted engineering through this project.
* Before anything nontrivial, explain the approach and the why in plain language.
* The agent writes all the code and then explains it in plain words. Do not ask him to type parts of it (owner, 2026-12-24).
* After a task, he should be able to explain every change in the diff.
* End every task with a short summary: what was done, files changed, what is verified versus pending, the next action.

## 5. Workflow (planned)

Align (`grill-with-docs`) → design → spec (`to-spec`) → tickets (`to-tickets`) → implement one ticket (`tdd`) → guards (`clean-code-guard`, `test-guard`, `docs-guard`) → one independent Claude review as the final step → merge. Automation grows only as trust in the tests grows.

### Merging

The [software factory](https://github.com/Ahmed-Ahmed16/software-factory) decides what each pull request needs. `factory.toml` lists the risky paths, and the `factory/gate` status on the pull request says what is still missing. Its [levels](https://github.com/Ahmed-Ahmed16/software-factory/blob/main/LEVELS.md) explain why.

| The change touches | Review | Who decides |
| --- | --- | --- |
| A risky path in `factory.toml` (Level 2) | One fresh Claude reviewer who did not write it | The owner, with the `owner-approved` label |
| Any other code (Level 3) | One fresh Claude reviewer who did not write it | An agent may merge |
| Only docs listed in `factory.toml` | None | An agent may merge |

* Every change reaches `main` through a pull request, with every GitHub Actions check that ran finished and green, and `factory/gate` green. CodeRabbit is not one of them. Docs wait for them too. The gate does not read CI, and `check` does not include the SQL tests: a change in `supabase/**` also needs `SQL tests / sql` green.
* No change merges with an open P0 or P1.
* The gate only reports until `main` is protected. Until the owner has opened its trigger here (see decision 0079), it can not see his approval. A risky change then merges when his approval is the only thing `factory/gate` still lacks, with green CI and his yes in chat for that commit, and the pull request says so.
* The reviewer posts a review record for the exact commit, written with `python -m gate.record` from a clone of the software factory repo. A new commit needs a new review, and a new yes at Level 2.
* Only Claude models review (owner, 2026-12-24), so `factory.toml` sets `risky_review = "fresh"`. When a review agent can not be started, run `/code-review` from the Claude CLI and post its record with `--kind fresh`.
* A reviewer who is unsure about the effect adds `--risky`, and the owner decides.
* A serious bug that reaches `main` moves its area to Level 2 at once. Only the owner moves an area to Level 3.

CodeRabbit reviews every PR automatically and reads `.coderabbit.yaml`, which repeats the rules of this file for it. It is an extra reviewer and does not replace the review record. When a rule here changes, update `.coderabbit.yaml` too.

## 6. Tool kit

Agent skills installed on 2026-10-27 with `npx skills@latest add <repo> -a claude-code --copy`, into this project only (`.claude/skills/`, pinned in `skills-lock.json`). They are plain copies: update them by hand with `npx skills@latest update -p`, and review a skill before using it, since it runs with full agent permissions.

| Source | Skills | Used for |
| --- | --- | --- |
| [mattpocock/skills](https://github.com/mattpocock/skills) | `grill-with-docs`, `grilling`, `domain-modeling`, `wayfinder`, `to-spec`, `to-tickets`, `triage`, `implement-spec`, `implement`, `tdd`, `codebase-design`, `pr`, `prototype`, `research`, `setup-matt-pocock-skills` | Align, spec, tickets, test first implementation. `pr`, `prototype` and `research` are installed because the others call them |
| [amElnagdy/guard-skills](https://github.com/amElnagdy/guard-skills) | `clean-code-guard`, `test-guard`, `docs-guard` | Review gates after code, tests or docs change |
| [amElnagdy/review-skills](https://github.com/amElnagdy/review-skills) | `debate-review`, `babysit-pr` | Following a PR through bot reviews. `debate-review` is not used since 2026-12-24: only Claude models work on this project |
| [amElnagdy/delegate-skills](https://github.com/amElnagdy/delegate-skills) | `delegate-setup` and the `*-delegate` skills for each supported CLI | Required by `review-skills`. Lanes set globally on 2026-10-27 (Codex: `coding`, `fast`, `plan-debate`, `review-debate`; Claude: `review-main`). Not used since 2026-12-24: only Claude models work on this project |
| [emilkowalski/skills](https://github.com/emilkowalski/skills) | `ui-research` | Research how good products solve a UI problem before a UI prototype. Installed on 2026-12-23. The install command on its page is `npx skills@latest add emilkowalski/skills --skill ui-research`. Our copy was placed by hand, so that the lock file keeps its format, and is the file at commit `82d613b20ae1ef6e8c1951232d8f8edabf784f95` (MIT) |

Local change: in our copies of eight Pocock skills (`grill-with-docs`, `to-spec`, `to-tickets`, `implement`, `implement-spec`, `triage`, `wayfinder`, `setup-matt-pocock-skills`) the `disable-model-invocation: true` line was removed on 2026-10-27, so the agent can start them when the owner asks. Rule: the agent starts these only on the owner's request, never on its own. `npx skills update` restores the line; remove it again after an update.

Local change (owner, 2026-12-24): `debate-review` has `disable-model-invocation: true`, so no agent starts it on its own, and `babysit-pr` has a note at the top that forbids the debate review and Codex. Add both again after an update.

Not installed: Pocock's `code-review` (its name clashes with Claude Code's own `/code-review`).

**REA (morluto/rea), owner runs it.** Its setup is interactive, so the owner runs `npx rea-agents setup` himself in a terminal and declines the Hopper install: Werd's web app is plain JavaScript, so no native disassembler is needed. Clean room limit: use REA to observe behaviour (screens, flows, what a request does), never to copy code or text into werdy. Whoever reads Werd's code does not write the matching werdy code from it.

## 7. Recurring jobs: `cargo xtask`

Every agent (Claude, Codex, any other) and the owner run recurring jobs through one CLI, `cargo xtask`, in `crates/xtask`. Do not write a one off script, temp file or polling loop for these jobs. `cargo xtask help` lists the commands; `.claude/skills/werdy-cli/SKILL.md` says when to use each one and what its output means.

* `cargo xtask gates [--android]`: the CI gates, locally.
* `cargo xtask site check`: build the landing site in `landing/` and check the result.
* `cargo xtask apk inspect <file.apk>`: SDK levels, CPU types, signer, and whether phones would refuse it.
* `cargo xtask icons`: draw every app icon from the default palette in `tokens.css`.
* `cargo xtask pr comments <n>`: unresolved review threads.
* `cargo xtask pr wait-review <n>`: wait for CodeRabbit on the newest commit.
* `cargo xtask clean merged [--yes]`: list (or with `--yes` remove) worktrees and branches whose pull request is merged or closed.
* `cargo xtask disk`: free space on the drive and the biggest worktrees.
* `cargo xtask palettes [--check]`: write the colour palette files from `data/palettes.toml` (issue #443). A new palette is one entry there plus its two locale labels.

Disk space: each worktree builds its own `target` folder of 7 to 12 GB, and on 2026-12-01 drive D: filled up with worktrees of merged pull requests. So an orchestrator runs `cargo xtask clean merged --yes` after it merges pull requests, and every session runs `cargo xtask disk` before a large build (gates, an APK, a release build). Under 20 GB free, clean first. `clean merged` never removes a worktree with uncommitted or untracked changes, the main checkout, `main`, or a worktree whose branch has no pull request yet; the owner has approved this job, so it does not need his word each time.

A missing recurring job becomes a new subcommand with tests, through an issue. Why: see `docs/context/agent-cli-proposal.md`.

Migrations and Edge Functions deploy to the live project on merge to `main` through `.github/workflows/supabase-deploy.yml`. Never edit a migration file that is already on `main`; add a new one. Every migration must be safe to rerun.

## Agent skills

### Issue tracker

GitHub issues on `Ahmed-Ahmed16/werdy` (public). The v1 spec is issue #1 and its tickets are sub issues. See `docs/agents/issue-tracker.md`.

### Triage labels

The five default labels: `needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`. See `docs/agents/triage-labels.md`.

### Domain docs

Single context: glossary in `CONTEXT.md`, ADRs in `docs/decisions.md`. See `docs/agents/domain.md`.
