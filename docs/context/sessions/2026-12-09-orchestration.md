# Orchestration, 2026-12-09

## What was asked

The owner asked for an orchestrator session he can drive from his phone. The main feature in mind is a way to purge the cache. The open issues also need a discussion before anything is assigned.

## Setup

* Session runs on Opus 5.5 with Remote Control on. It is titled "werdy orch: cache purge and backlog (Dec 9)".
* `main` was 197 commits behind `origin/main` and was fast forwarded. The local changes (`skills-lock.json`, new skills under `.claude/skills/`, `err.txt` and two context drafts) were left alone.
* Delegate lanes are the global ones in `~/.config/delegate-skills/config.json`: `coding` is Codex gpt-6.2-astra at medium effort, `review-debate` is Codex at high effort and `review-main` is Claude. `codex-cli` is 0.170.0.
* `debate-review --check` passed for both models on 2026-12-09, run with `DELEGATE_SKILLS_DIR=D:/werdy/.claude/skills`.
* Disk: 234.5 GB free. Four worktrees remain. Three have no pull request, and `whats-new-0-5-0-925a42` (7 GB) has uncommitted changes. `clean merged` keeps all four.

## How work runs here

This session briefs, reviews, merges and reports. Specs, code and designs go to sub sessions, and implementation goes to Codex through the `coding` lane. A feature pull request needs a debate review with no P0 or P1 and green CI before it merges.

## Cache purge: starting point

No issue exists yet. The closest are #179 (slow web app on iOS) and #180 (offline on iOS, closed).

`scripts/service-worker.template.js` names its cache `werdy-<version>` and deletes older `werdy-` caches when a new worker activates. Navigation serves the cached `index.html` first, so a phone keeps the old app until the new worker takes over. Fonts sit in a separate `fonts-v1` cache that is never cleared.

Questions for the owner before a spec:

1. Who uses it: every user from Settings or Support, or only the owner and Support for debugging?
2. What it clears: the app caches only, or also the service worker registration? Local deeds and unsynced marks must never be cleared without a clear warning.
3. Is the trigger a stale app after a release? If so, an automatic "new version ready, reload" prompt may serve better than a manual button.

## Open backlog (2026-12-09)

* Weights are ready for an agent: #221 is the spec, then #224 (pure function), #225 (storage and migration), #227 (editor), #228 (catch up) and #230 (watcher edits). Five questions for the owner are listed in `2026-12-02-weighted-score.md`.
* Friend requests waiting for triage: #355 (prayer reminders), #356 (Friday Jumuah), #357 (how late a mark was entered), #358 (score per habit) and #359 (score per prayer slot).
* Bug: #353 (typing a count, then tapping done or missed on the same row, undoes the mark). It has no label yet.
* Cleanup: #303 (remove cohort invite code plumbing). #301 (view the app as another role).
* Older triage items: #105, #171, #172, #173, #179, #214, #215, #216 and #218.
* Waiting on the owner: #71 (Play Store listing) and #95 (checks on real phones).
* Open pull request: #364, a Cargo.lock bump for five advisories.

## Backlog decisions (owner, 2026-12-09)

* #364 merged (lock files only, CI green).
* #353 waits. The owner chose not to start it today.
* #303, app and sync part: already done on `main` by #311 and #315. The sub session `invite-cleanup-303` found nothing left, so it opened no pull request. A search of `crates/` confirmed none of the removed names remain. Only the server side of #303 (revoking the functions with a migration) is still open.
* Weights, posted on #224: a full excuse on a half done deed earns the whole weight. A final 62.5 percent shows as 63, with sums kept exact and one round half up at display. Weights stay whole numbers from 1 to 5, and every number shown is whole. The order of "What did I miss" is still open.
* Friday, posted on #356: do it for every user, starter set and template, existing users included. Jumuah replaces Dhuhr and its sunnahs on Friday. The exact deeds, the choices for the sunnah after Jumuah, and how hidden deeds score still need a spec.
* #358 and #359 (report views) wait until the weights land.
* #355 and #357 are separate topics, to discuss next.

## Later the same day

* #224: the owner chose biggest lost weight first for "What did I miss", with ties going to the earlier time slot. All three questions for #224 are answered.
* #356: Jumuah is one deed, in congregation (prayed or missed). The sunnah after Jumuah is 4 rakaat. Every Friday deed, the night ones included, sits under Jumuah. Hidden Dhuhr deeds count for nothing on Friday. A sub session (`friday-jumuah-356`) is building it.
* #359 and #358: the owner wants them now, ahead of weights, because he likes the new report UI. A sub session (`report-views-359-358`) builds #359 first, then #358.
* #367 (the #303 session note) merged. Its worktree and branch were removed, and so were the empty `test-0939b2` worktree and branch.
* Not removed, because each needs a forced removal, which the permission guard refused:
  * `whats-new-0-5-0-925a42`, 7 GB. PR #286 merged, and the only untracked file is a throwaway `launch.json`.
  * The `diag/chrome-start-on-runner` worktree in an old session's scratchpad, a throwaway with 3 commits.
* Kept on purpose: `research-web-push`. Its research doc (`docs/context/web-push-research.md`, issue #118, closed) was never merged to `main`.

## Reminders and late entry (owner, 2026-12-09)

* #355: the owner agreed to all three changes. Tapping a reminder opens that prayer. A one time card on today's sheet turns reminders on, and first run stays as it is. The push asks a short question that names only the prayer. A sub session (`reminders-355`) is building it.
* #357: the day of entry only, no clock time. No end of day submit, and the figure never feeds the score. A sub session (`logged-on-time-357`) is building it, and was told to keep away from `report.rs` where it can.
* #356: Jumuah and the sunnah after Jumuah sit in the Dhuhr slot. The other Friday deeds sit in a new `jumuah` group right after (decision 0059 on the branch).

## Cache purge review (#366)

#366 ("Purge old caches on web updates and add Settings cache reset") was written with Antigravity and merged on 2026-12-09 with no review. A debate review in dry run mode (Claude and Codex, nothing posted) found 0 P0, 2 P1 and 4 P2 issues. Saved deeds and marks are never touched.
* P1: "Reset app cache" deletes every cache before it writes the new files, so a write that fails leaves no offline copy. The message still says the cache was kept.
* P1: if an install takes longer than 10 seconds, a reset makes the old worker delete the new release's cache, and the new release can activate with no offline copy.
* P2:
  * Every cache on the shared GitHub Pages address is deleted, not only `werdy-` caches.
  * An update can become ready before the app starts listening, and then no toast shows.
  * "Check for updates" says the app is up to date while an install is still running.
  * Reloading in one tab reloads other tabs and loses a note typed there but not yet saved.
Artifacts: `C:\Users\ahmad\.cache\debate-review\Ahmed-Ahmed16__werdy\366\5b2af573dac1`.

## 2026-12-10

* Merged: #368 (logged on time), #369 (score per prayer slot), #376 (score per habit), #375 (`cargo xtask gates` on Windows), #372 (README) and #374 (download page at `/werdy/get/`). The report views are live, in the Pages deploy of `5627b4b`.
* The habit answers recorded:
  * One rawatib list for report data only. On the daily sheet, every sunnah stays with its prayer (#378).
  * Jumuah joins the opening takbir and dua habits on Friday, added in #373.
  * Custom deeds joining a habit is still open (#379).
* Weights: the owner wants them fully built and green, but not live until he decides. A `feature/weights` branch was made from `main`. The `weights-held` session builds #224, #225, #227, #228 and #230 in pull requests to that branch. CI runs on them, while Pages and the Supabase deploy run only on `main`. Q4 (#228) and Q5 (#230) are still open.
* Open pull requests and their merge order:
  1. #377 (cache fixes).
  2. #380 (Settings links).
  3. #370 (reminders).
  4. #373 (Friday), after checking whether its sheet migration touches Supabase.
* Why sessions are slow:
  * Each worktree builds its own target folder from scratch.
  * Several gates runs compete on one PC.
  * Every pull request waits for a two model debate review that takes minutes.
  * Sessions waited on CodeRabbit, which is rate limited.
  * The `xtask` self lock forced reruns until #375.
  * All of them hit the usage limit at once.
  Sessions were told to skip the CodeRabbit wait, run only the affected tests while iterating, and run the full gates once.
* Landing site grilling waits on the owner's answer to Q18 (contact line).

## 2026-12-10, later, and 2026-12-11

### Merged into `main`

* #377 (cache fixes), #370 (reminders: a tap opens that prayer, a one time card, a short push question) and #380 (Settings: "Star on GitHub" and "werdy website" at the bottom).
* #373 (Friday, #356). It took ten debate review rounds. Its "upgrade already ran" marker started local only, and two P1s came from that. The owner chose a synced marker over known limits: "Do this and light review rerun only then merge". It adds one migration, `20261210100000_friday_upgraded.sql`. The file was first dated `20261210000000`, the same version as `deed_weight.sql` on `feature/weights`, and was renamed before merge. The round 10 P1 (a duplicate starter merge replayed a whole rule over the kept deed) was fixed without another round; the orchestrator read the fix. The Supabase deploy succeeded. Known limits are in the PR body.
* #409 (release 0.8.0): app version 0.8.0, the in-app What's new for 0.8.0 in both languages (no weights), and `landing/ignore-build.sh`. Vercel's `ignoreCommand` failed with `fatal: bad object` on shallow clones of app pull requests; the script now builds when the previous commit is missing.
* Landing site, all merged: #400 skeleton, #398 screenshots, #397 stable release flow, #401 glass surface (default), #403 Get werdy page, #402 link preview cards, #407 full Home page. The owner approved the Arabic copy of #407 in this session.

### Landing site on Vercel

* The project is `werdy` in the team `ahmad-hossams-projects`. `werdy.vercel.app` belongs to another team, so the site is `https://werdy-app.vercel.app`.
* The owner connected the repo in Vercel. A "Redeploy" only rebuilt the first upload made by hand; a deployment created from `main` brought the real site. Root Directory must be `landing`, with files outside it included, because the layout imports tokens and icons from `crates/werdy-app`.
* `WEBSITE_URL` in `crates/werdy-app/src/links.rs` still points to `/werdy/get/`. It switches at launch (#392), together with the README and `/werdy/get/`.

### Weights, held on `feature/weights`

* All five tickets are merged into `feature/weights`: #394 (#224), #395 (#225), #396 (#227), #399 (#228), #404 (#230), plus #408 ("Set by a mentor" wording) and the `main` merges #406 and #410.
* Owner rules recorded: Q4, catch up starts off for moment bound starter deeds and for all adhkar ("azkar cant carry on to next day"); Q5, "mentor wins and student cant adjust what mentor does". A departed mentor's pins stay until a current mentor releases them.
* Before `feature/weights` merges into `main`, the three migrations `20261210000000_deed_weight.sql`, `20261210010000_catch_up.sql` and `20261210020000_deed_tune.sql` must get timestamps newer than `20261210100000_friday_upgraded.sql`. `supabase db push` runs without `--include-all` and would refuse them. The SQL tests already pass in that future order.
* Known limits are in `docs/context/sessions/2026-12-10-weights.md` on `feature/weights`.

### Release 0.8.0 halted

* Tag `v0.8.0` was pushed on `89dac6f`. The release workflow failed at "Check the APK": "the signer's SHA-256 could not be read" (run 48563643716). No GitHub release was created and no APK was published.
* The owner then said "Halt the production". Nothing was retried. The tag stays on GitHub. The web app on Pages already runs everything merged above.
* The changelog for the release, Arabic then English, is in the body of #409 under "Release notes".

### Other

* New issues: #378 (one rawatib list for reports), #379 (custom deeds joining a habit, undecided), #411 (stale edits can overwrite a newer rule change; found by the reviews of #373 and #410, already on `main`).
* Process rules from the owner: implementation sessions run on Sonnet 5.5 at medium effort; never change a running session's model; CodeRabbit is no longer a wait or a requirement.
* The app refuses to start a session from a turn that did not begin with the owner's message over Remote Control. Work then went to an existing session by message, or waited for the owner.
* All finished sessions were archived. `clean merged` left 200 GB free on D:.

## Pending

* The owner decides what "halt" covers. The APK release is stopped; rolling back the web app was offered and not answered.
* Fix the APK signer check failure before any new tag. Check the signing secrets and `cargo xtask apk inspect` on the release APK.
* Launch (#392) after the owner checks the site on an iPhone and an Android phone.
* Mark v0.1.2 as a pre-release on GitHub, and add the repo secret `VERCEL_LANDING_DEPLOY_HOOK` (owner).
* Real device checks for reminders (#370), the Settings buttons (#380) and Friday (#373).
* Weights go live only on the owner's word, after the migration rename above.

## 2026-12-11, release 0.8.1

* Cause of the failed `v0.8.0` build: the runner image has build-tools 34.0.0 to 37.0.0, and `cargo xtask apk inspect` picked the newest. apksigner 37.0.0 prints `V2 Signer: certificate DN: ...` instead of `Signer #1 certificate DN: ...`, so the signer was not read.
* #416 reads both layouts, reports an APK with more than one signer digest, and prefers build-tools 35.0.0, the version the release installs.
* The owner chose to bump to 0.8.1 rather than move the `v0.8.0` tag. #417 bumps the version. The What's new test now needs the newest entry to share major and minor with the app version, so a patch release reuses the 0.8.0 notes and a new minor without notes still fails.
* `v0.8.1` was tagged on `106addb`. The release built, passed the APK check, and is published as a pre-release with `werdy-0.8.1.apk` and the 0.8 changelog in Arabic and English. The owner unticks pre-release to make it stable. `v0.8.0` stays as a tag with no release.
