# Handoff: one agent CLI for every project

Written 2026-11-01 from the werdy repo. This is a brief for a new session (on this PC or on the owner's work laptop) that will turn werdy's `cargo xtask` into one tool used across all of the owner's projects. Unknown facts are written as `___` and must be asked, not guessed.

## 1. The goal in one paragraph

Agents keep writing throwaway scripts for jobs that come back every week: run the checks before a commit, read the review comments on a PR, wait for a review bot, build and inspect a release. Each session learns the steps again and each copy is a little different. werdy fixed this inside one repo with a tested CLI plus a skill that tells agents "use this, do not write a script". The owner wants the same thing on every project, on both laptops, for Claude, Codex and himself.

## 2. What already works in werdy (the proof)

Read these first. They are in the public repo `Ahmed-Ahmed16/werdy`:

| File | What it holds |
| --- | --- |
| `docs/context/agent-cli-proposal.md` | The problem, where the idea came from (poteto's "build the lever" and "encode lessons in structure"), the design and how it is tested |
| `crates/xtask/src/` | About 1,160 lines of Rust: `cli.rs` (argument parser), `process.rs` (runs outside programs, prints each command first), `gates.rs`, `pr.rs`, `apk.rs`, `release.rs` |
| `.claude/skills/werdy-cli/SKILL.md` | The skill: the rule, the command table, what each output means |
| `AGENTS.md` section 7 | The same rule for Codex and any other agent |
| `.cargo/config.toml` | The `cargo xtask` alias |

Commands in werdy today:

| Command | Job | General or werdy only |
| --- | --- | --- |
| `gates [--android] [--dry-run]` | Runs the steps in CI locally; a test keeps the list equal to `ci.yml` | General idea, werdy step list |
| `pr comments <n> [--all] [--full]` | Review threads, unresolved first, short summaries | General |
| `pr wait-review <n> [--timeout-mins N]` | Waits for CodeRabbit's check run on the newest commit | General, bot name is werdy's |
| `apk inspect <file>` | SDK levels, CPU types, signer, and whether phones refuse it | Android projects only |
| `release check-tag <tag>` | Tag matches the app version | General idea, werdy file path |

Rules every command follows, and the new tool must keep: print each outside command before running it; return a plain error, never panic; never print a secret; write nothing into the repo unless that is the command's job; pure parsing and deciding in unit tested functions, a thin layer that calls `gh`, `cargo` and friends.

What worked well: agents actually use it once the skill and `AGENTS.md` say so; `help` makes it self documenting; tests on saved real output (GitHub JSON, `aapt2` text) caught parser bugs early.

## 3. Proposed shape of the global tool

Recommendation, open to change in the grilling step (section 6):

**A standalone repo and one binary on PATH.** Name: `___` (owner picks). Rust, so it builds to one file on Windows, macOS and Linux with no runtime. Install on any machine with:

```bash
cargo install --git https://github.com/Ahmed-Ahmed16/___ --locked
```

Then the command is `<name> <job>` from any folder.

**Three layers:**

1. **Core commands, the same in every repo.** Starting set: `pr comments`, `pr wait-review --bot <name>`, `gates`, `doctor` (checks that `gh`, `git` and the tools a project lists are installed and signed in), `init` (writes the project config and the agent instructions below). Every core command has tests.
2. **A project config file at the repo root**, for example `.agentcli.toml` (name `___`). It holds what differs per project: the gate steps, the review bot name, the release tag rule, and short named tasks (a list of commands, like `just` recipes). This replaces werdy's hard coded step list. Tests on the config parser, and a check that warns when the gate steps no longer match the CI file.
3. **Project only code stays in the project.** Deep, domain specific jobs such as `apk inspect` stay in that project's own `xtask` (or become an optional feature of the tool later, if a second Android project needs them). The core tool can list them so agents still find one entry point: `___` (decide how, for example a `[external]` section in the config that maps a name to `cargo xtask apk inspect`).

**Agent wiring, done once per machine and once per repo:**

| Where | What | Who reads it |
| --- | --- | --- |
| `~/.claude/skills/<name>/SKILL.md` | Global skill: the rule ("use `<name>`, never a throwaway script"), the core command table, output meanings | Claude Code, every project |
| `~/.codex/AGENTS.md` | A short section with the same rule and table | Codex, every project |
| Repo `AGENTS.md` | Two lines: this repo uses `<name>`, see `.agentcli.toml` for its tasks | Every agent in that repo |

`<name> init` should print or write the repo lines, so a new project is set up in one command. The skill text should live in the tool's repo and be installed from there (for example `<name> install-skill`), so both laptops get the same version and an update is one command.

**Alternatives to weigh before building:** `just`, `mise` tasks or `task` already cover "named lists of commands" and are installed with one command. They do not cover the tested parts (review thread parsing, waiting for a bot, `doctor`). One honest option is `just` for task lists plus a much smaller tool for the GitHub jobs. The grilling step should decide this with the owner.

## 4. The work laptop

Unknown, ask the owner:

* Operating system: `___`
* Is Rust installed, and may he install it (company policy)? `___`. If not, the tool needs a prebuilt binary from GitHub releases instead of `cargo install`.
* Is installing a tool from his personal GitHub allowed there? `___`
* Git host at work (GitHub, GitLab, Azure DevOps): `___`. The PR commands assume GitHub through `gh`; another host means a second backend.
* Which review bots run on work repos: `___`
* Which agents he uses there (Claude Code, Codex, others): `___`

Rule for the tool repo: nothing from work projects (names, code, paths, tokens) goes into the public tool repo or its tests. Work specific settings live only in each work repo's config file.

## 5. Moving werdy onto it later

Once the tool has `pr comments`, `pr wait-review` and `gates` with config, werdy:

1. adds `.agentcli.toml` with its gate steps and `coderabbitai` as the bot,
2. deletes those three commands from `crates/xtask`, keeping `apk` and `release`,
3. updates `.claude/skills/werdy-cli/SKILL.md` and `AGENTS.md` section 7 to point at the global tool for the general jobs.

This is a werdy issue of its own, done after the tool's first release, not before.

## 6. How the new session should start

1. Do not write code first. Run `grill-with-docs` (or `grilling`) with the owner on the open questions: name, `just` versus custom tasks, config format, how project only jobs are listed, work laptop facts from section 4.
2. Write the decisions down in the new repo (`docs/decisions.md`) and a spec, then tickets, one at a time, test first, the same workflow as werdy.
3. First ticket, as a tracer bullet: the repo, `cargo install --git` working on Windows, `help`, `doctor`, and `pr comments` ported from werdy's `pr.rs` with its tests. Clean room does not apply here: werdy is the owner's own code under `MIT OR Apache-2.0`, so copying it is fine.
4. Second: the global skill and `~/.codex/AGENTS.md` section, plus `init`.
5. Then config driven `gates` and `pr wait-review --bot`.

The owner is learning Rust. Explain each step before doing it, and flag small pieces he should type himself (the config parser is a good one).

## 7. Open questions

* Tool name: `___`
* Config file name and format (TOML is the Rust default): `___`
* Custom task runner or `just` underneath: `___`
* Public or private repo for the tool: `___`
* Does Codex load skills from `~/.claude/skills/`, or only `AGENTS.md`? `___` (werdy never confirmed this)
