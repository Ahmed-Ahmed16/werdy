# Software factory: design and first version

Status: approved by the owner on 2026-12-24, including the rule changes in section 8. Section 9 lists the build steps.

## 1. What it is

A software factory is the path a change takes from idea to `main`: which checks run, who reviews, and when the owner must say yes. The same path serves every project. Each project only fills in its own settings.

The problem it fixes in werdy: the rules are good, but most live in prose. On 2026-12-24 `main` had no branch protection, so GitHub would accept a merge with red CI or with no review. In a sample of 22 recently merged pull requests, none carried a posted debate review. Some may have been reviewed without a record, and that is the point: nobody can tell.

The main idea: **a rule that matters gets a check that fails when the rule is skipped.**

## 2. Decisions from the interview

| # | Decision | Why |
| --- | --- | --- |
| 1 | Only the risky list waits for the owner. Other code merges after green CI and a review | Approving every wording fix teaches people to approve without reading |
| 2 | The owner's yes is recorded as an `owner-approved` label. A new commit cancels it | He approved one exact version, not whatever comes after it |
| 3 | Every code change gets one fresh Claude reviewer, and risky code also needs the owner. Docs need no review | The interview chose two models for risky code. The owner then decided on 2026-12-24 that only Claude models work on werdy, and the newer decision wins. Each project chooses with `risky_review` |
| 4 | An area becomes stricter at once, and looser only under the conditions in section 4 | Trusting too much can cost someone their data. Trusting too little costs minutes |
| 5 | The reusable parts live in their own repo, `software-factory` | CI and cloud sessions can not read a folder on the owner's PC. His own OS can build on the repo later |
| 6 | That repo is public and written fresh | A public repo can not use a shared action or workflow from a private one. No text from the owner's workplace goes into either repo |
| 7 | The factory is tied to no language, framework or tool | The next project may use any stack |

A separate GitHub account for agents is postponed. Until it exists, no risky area can move to Level 3.

## 3. The levels

The level follows from how bad a mistake is and whether it can be undone, never from the size of the diff. When a pull request touches several areas, the strictest level wins.

| Level | Used for | Checked automatically | What the owner does |
| --- | --- | --- | --- |
| **1. Read the code** | A project with no risk list yet, or a change the owner chooses to read | CI | Reads the diff |
| **2. Approve the evidence** | The risky list | CI, one fresh review, the approval label, the file cap | Reads a one page summary and says yes or no |
| **3. Agents merge** | All other code | CI, one fresh review, the file cap | After every 2 to 4 merges, opens one and checks the result in the app |
| **Docs** | Text files outside the risky list | CI, which skips the app checks | Nothing |

A path list can not see everything, so the reviewer also marks a pull request as risky, whatever its paths, when:

* its effect is unclear, or evidence is missing or contradicts itself;
* a test expectation changed and the owner did not ask for it.

### The summary the owner reads at Level 2

It uses the existing `pr` template plus four lines: what changes for a person using the app, what must stay the same, what was not tested, and how to undo it.

## 4. Moving between levels

**To Level 2, at once.** A bug reaches `main` and shows a wrong number, loses or changes someone's data, exposes something private, or breaks a main screen or the live site. The same applies when a pull request gets around a gate. The area stays at Level 2 until a new check exists that fails on the old bug and passes on the fix.

**To Level 3, only when all four are true:**

1. The last 10 pull requests in the area merged with no serious bug that the automatic checks had missed, found before or after the merge.
2. An automatic check covers the area's most likely serious mistake.
3. Agents have their own GitHub account.
4. The owner says yes.

The number 10 is a judgment, not a measurement. Review it once there is data.

**Never Level 3:** migrations, access rules, sign in and secrets, and the factory's own rules.

### The outer loop: retro, correct, prove

After every 2 to 4 merges, by hand at first:

1. **Retro.** Collect what went wrong from worker notes, review findings and failed checks. Keep what happened twice or was high risk.
2. **Correct.** Fix each kind of mistake as high on this list as possible: change the design so it can not happen, then types or lint, then a test, and only last a written rule.
3. **Prove.** Show that the new check fails on the old bug and passes on the fix.

## 5. How the gate works

One required status on GitHub, `factory/gate`, is green only when everything the level needs is in place.

```text
gate(pull request)
  settings = factory.toml from main, never from the pull request
  files    = changed files from the GitHub API, old names of renamed files included
  reviews  = every review record written by the owner's account for this exact commit

  if every file is docs and none is risky       -> green
  if counted files > 35                         -> red: split it
  if a record can not be read                   -> red: correct that comment
  if there is no review record                  -> red: review missing or out of date
  if any record lists an open P0 or P1          -> red: fix it first
  if no file is risky and every reviewer agrees -> green (Level 3)
  if the project asks for a debate review       -> red without one, or a fallback with a reason
  if the owner has not approved this commit     -> red: waiting for the owner
  otherwise                                     -> green (Level 2)
```

**A review record** is a pull request comment with a fixed block: the commit, the kind of review, the number of open P0 and P1 findings, whether the reviewer calls it risky, and the reason if a fallback was used. No record cancels a problem that another one reports.

**An approval:** when the label is added, the gate writes a comment with the commit it covers. The owner adds the label himself, or says yes in chat and the agent adds it. A new commit removes the label.

**Safety choices:**

| Choice | Why |
| --- | --- |
| Settings and workflow come from `main` | A pull request can not loosen the rules that judge it |
| The gate never checks out or runs the pull request's code | GitHub warns that doing so with this kind of trigger can expose secrets. The gate only needs file names, comments and labels |
| Only comments from the owner's account count | werdy is public, so anyone can comment |
| The trigger is open for one file only | GitHub blocks `pull_request_target` on public repos. A policy opens it for `factory-gate.yml`, and a second one keeps it closed for every other workflow |
| GitHub accepts the status only from GitHub Actions | A status posted by hand does not count |
| Projects pin the shared action to an exact commit | A change in `software-factory` can not silently change a project's gate |

**What it does not stop.** Agents use the owner's GitHub account, so an agent could write a false review record, add the label without a yes, or change the protection settings. The gate catches skipped steps and leaves a record. Stopping a false approval needs the separate account.

## 6. What lives where

| `software-factory` repo (same for every project) | werdy (its own settings) |
| --- | --- |
| `LEVELS.md`: sections 3 and 4 | `factory.toml`: risky paths, docs paths, file cap, generated files |
| `gate/`: the gate and its tests, in Python with no packages to install | `.github/workflows/factory-gate.yml`: a few lines that call the shared gate |
| `action.yml`: the shared action, and the small workflow a project copies | `cargo xtask gates` and `ci.yml`, unchanged |
| `templates/`: worker brief, reviewer brief, review record, owner summary, `factory.toml` | Updated rules in `CLAUDE.md`, `AGENTS.md` and `.coderabbit.yaml` |
| `README.md` and `examples/`: how to add the factory to a project, with settings for two different stacks | A decision entry in `docs/decisions.md` |

The factory knows three things about a project, all from its `factory.toml`: the command that runs its checks, the CI checks that must be green, and its risky paths. It never knows the language. A new stack needs new settings, not new factory code.

Test for the split: if a file in `software-factory` names a project, a language, a framework or a database outside `examples/`, it is in the wrong repo. The gate itself has to be written in some language, but that language never matters to the project using it. Step 2 adds a check for this rule.

The worker brief has five parts: the goal, the files it may and may not touch, the commands that must pass, when to stop and hand back, and the evidence to return. That evidence includes the test failing before the change and passing after it.

## 7. werdy's risky list

| Area | Paths |
| --- | --- |
| Database and access rules | `supabase/**` |
| Sign in, accounts and secrets | `crates/werdy-app/src/account/**`, `crates/werdy-app/src/cohort/live.rs` |
| Sync | `crates/werdy-sync/**`, `crates/werdy-flag-scan/**` |
| Saved data and import | `crates/werdy-store/**`, `crates/werdy-app/src/starter/migrations.rs`, and in `crates/werdy-app/src/state/`: `persistence.rs`, `import.rs`, `marks.rs`, `editor.rs`, `quran_log.rs`, `sign_up_window.rs` |
| Scores, statistics and day boundaries | `crates/werdy-core/**`, `crates/werdy-calendar/**` |
| Approved adhkar text | `docs/context/adhkar-texts.md`, `data/adhkar.toml` |
| CI, deploys and scripts | `.github/workflows/**`, `.github/actions/**`, `scripts/**`, and in `crates/xtask/src/`: `gates.rs`, `ci_scope.rs`, `workflows.rs`, `release.rs`, `clean.rs` |
| The factory's own rules | `factory.toml`, `AGENTS.md`, `CLAUDE.md`, `.claude/**`, `.coderabbit.yaml` |

**What this list would cost.** Run against the last 40 merged pull requests (2026-12-12 to 2026-12-23), it puts 20 of them at Level 2, a bit under two a day. That period held the import feature and a large sync refactor, so a normal week may be lower. Listing only the scoring files of `werdy-core` saves just one of the 20, so the whole crate stays on the list.

**File cap.** One of the 40 went over 35 files: #476, with 53. Of those, 44 were images and Android XML files for the app icon. Generated files are listed in `factory.toml` and do not count.

## 8. Existing rules that change

Each of these needs the owner's yes, because it changes a rule he wrote.

| Rule today | New rule | Stricter or looser |
| --- | --- | --- |
| Agents merge migrations and other risky changes after CI and a review | They also wait for the owner | Stricter |
| Every feature needs one fresh Claude review | The same, and the review leaves a record for the exact commit | Stricter |
| Text only pull requests merge without waiting for CI | They wait for the two required checks. On #521 the CI part took about 35 seconds | Stricter |
| `CLAUDE.md` and `AGENTS.md` count as text only | They are the factory's rules, so they are Level 2 | Stricter |
| Direct pushes to `main` are possible, for the owner too | Every change goes through a pull request | Stricter |

## 9. The first version

| Step | Where | What | Done when |
| --- | --- | --- | --- |
| 1 (done) | `software-factory` | Create the public repo with the README, levels and templates | A new project could follow the README |
| 2 (done) | `software-factory` | The gate with its tests, and the shared action | Every line of the gate in section 5 has a test, and breaking a rule on purpose turns a test red |
| 3 | werdy | `factory.toml`, the calling workflow and the rule changes. The gate reports but does not block | It gives the right level on real pull requests |
| 4 | GitHub settings | Protect `main`: pull requests only, with `check` and `factory/gate` required | A test pull request with no review can not be merged |
| 5 | werdy | One small Level 3 issue goes through the whole path | It is merged, and the owner has a list of what he still checked by hand |

Step 3 reports before it blocks because a mistake in the gate would otherwise stop the other sessions working on werdy. If the gate breaks after step 4, the owner removes it from the required checks in the GitHub settings.

The owner writes no code here. The agent writes it and explains it (owner, 2026-12-24).

**The trial issue.** No open issue fits today. #506 is small, but another session has started it. The others are parked, wait for a prototype, need a migration or a phone, or touch risky paths. The trial should be a visible change of one or two files with no risky path, picked when step 5 starts.

## 10. Left out on purpose

| Part | Why it waits |
| --- | --- |
| A secret scan in CI | GitHub secret scanning and push protection are already on for werdy |
| Replacing `cargo xtask` | It already does the job of a shared list of commands |
| Integration branches | werdy merges small pull requests to `main`. Worth another look for a feature of many parts, such as the parked weights work |
| Local hooks | The gate on GitHub covers every session, cloud ones included. Add a hook when a mistake repeats that the gate can not see |
| A list of features with their checks, and a reviewer checklist | Useful, but each should grow from real misses |
| A review that runs in CI | It needs a model key stored in a public repo's CI. Decide that on its own |
| Automatic retros | The outer loop in section 4 starts by hand, with the existing `retro` skill |

## 11. Not verified yet

* That required checks work on a free personal account's public repo. The GitHub pages read for this design do not say so directly. Step 4 proves it.
* That protection also binds the owner's admin account when nobody is listed as an exception. Step 4 proves it.
* How often the reviewer will mark a pull request as risky when its paths are not. Unknown until it runs.
