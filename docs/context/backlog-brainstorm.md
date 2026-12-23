# Backlog brainstorm, 2026-10-30

A list to plan from with Ahmed. Nothing here is decided. Each item that survives planning becomes its own issue (one ticket at a time). Unknowns are `___`.

## 1. Finish MVP 2 Android (do first)

| # | Item | Why | Size |
| --- | --- | --- | --- |
| 1.1 | Merge #80, #81, #87 (owner) | The auto mode check blocks merges without a CodeRabbit review | owner, minutes |
| 1.2 | Privacy and delete pages live | `privacy.html` is 404 until #80 merges; Google consent screen and Play need the link | after 1.1 |
| 1.3 | Google consent screen: name werdy, privacy link, Publish app (owner) | In Testing mode only listed test users can sign in, so friends cannot sign in yet: `___` (check the user cap and status) | owner, 10 min |
| 1.4 | Confirm v0.1.1 on a real phone (#84) | Only checked by file inspection so far | friend test |
| 1.5 | Version in the app reads 0.1.0 in the 0.1.1 APK | Set `version` in `crates/werdy-app/Cargo.toml` per release; check how dx sets `versionCode` (`___`), since Android refuses a lower code as an update | small |
| 1.6 | 32 bit ARM (`armeabi-v7a`) | Old and very cheap phones. dx builds one CPU per bundle, so it needs two builds and merged `lib/` folders, or two APKs. Worth it only if a friend hits it | medium, maybe skip |
| 1.7 | Owner tasks still open | Run the backup workflow once and test a restore; back up the keystore; test delete account with a second account; retype `exchange` | owner |
| 1.8 | Clean the repo root | Untracked `s1.png` to `s11.png`, `app.png`, `release*.png`, `*.log` in `D:\werdy` from earlier checks | tiny |
| 1.9 | Clean old worktrees | `t67`, `t71`, `t79` and others once their PRs merge | tiny |

## 2. Reach more people

| # | Item | Notes |
| --- | --- | --- |
| 2.1 | Huawei and Honor (#85) | First a real test of v0.1.1 on a phone without Google services. Expected: the app works offline, Google sign in fails. Fix options: browser sign in through Supabase OAuth with a deep link back (works with no Google services), GBox as a user workaround, AppGallery listing for reach |
| 2.2 | Clear message when sign in is not possible | Today a failure shows a general error. Say "Sign in needs Google services on this phone; the app still works without an account" |
| 2.3 | PWA (#86) | Mostly done already in closed #26: manifest, icons, service worker are live on Pages. What is left: an "Add to Home Screen" hint for iPhone (Safari has no install prompt) and an Install button on Android Chrome. Shrink #86 to that |
| 2.4 | Share link page | One page on Pages with three buttons: Android APK (latest release), install the web app, iPhone steps. Friends get one link instead of three |
| 2.5 | Play Store (#71) | Waits on the $25 account. Needs the AAB (#81 builds it), screenshots, Data safety form from `docs/store/` |
| 2.6 | In app update notice for the APK | Sideloaded APKs do not update by themselves. Check the latest GitHub release on start and show "a new version is ready" with the link. Small, but it calls GitHub, so it needs a privacy note |

## 3. Product features (from the v1 spec and v2 notes)

| # | Item | Source |
| --- | --- | --- |
| 3.1 | Less scrolling on the daily sheet (#73) | Options: fold finished deeds, open deeds first, collapsible time slot groups, jump to the current prayer, compact rows. Needs a decision first |
| 3.2 | Share code as a QR | Spec story 72 says "share code or QR". No QR code in the app (only matches are PNG icons), so it did not ship |
| 3.3 | Watcher of several people | Spec story 78 is marked `___` (confirm). A parent following each child |
| 3.4 | Teacher role, assigning deeds, owner and watcher chat | Out of scope for v1 (ADR 0018); v1.5 or v2 candidate |
| 3.5 | Home screen widget (Android) | Mark the five prayers without opening the app. Big win for daily use; needs Kotlin |
| 3.6 | Export my data (CSV or JSON) | Good for trust and for the privacy policy; small |
| 3.7 | Prayer time source data | Spec "smaller unknowns": reference table for Hijri dates and prayer times is still `___` |

Not on the list on purpose (spec Out of Scope): streaks and badges, points and weights, leaderboards, custom categories, "N times a week", payments, a third language.

## 4. Engineering health

| # | Item | Notes |
| --- | --- | --- |
| 4.1 | Adopt `cargo xtask` (#87) | See section 5 |
| 4.2 | Release from CI | A GitHub Actions job that builds the signed APK on a tag, with the keystore as an encrypted secret. Removes the manual build. Risk: the key lives in GitHub secrets; owner decides |
| 4.3 | Debate review for #87 | Memory rule: major PRs get a debate review; #87 adds about 1200 lines |
| 4.4 | Review backlog | PRs merged without Greptile; CodeRabbit by hand meanwhile |
| 4.5 | Crash reports on Android | Today a crash on a friend's phone tells us nothing. Options: none (privacy first), or an opt in "send report" email with the log |

## 5. The `cargo xtask` CLI (#87): does it help?

Yes. It covers exactly the jobs that kept being rewritten in this session:

* `gates` runs the CI list locally, and a test keeps it in step with `ci.yml`.
* `apk inspect` would have caught the x86_64 only APK (#84) in one command, before v0.1.0 shipped.
* `pr comments` and `pr wait-review` replace the inline polling loops and HTML stripping used for every CodeRabbit round.
* A skill (`werdy-cli`) tells every agent to use it, and `AGENTS.md` points Codex to it.

Points to check before or right after merging:

1. `pr wait-review` watches CodeRabbit's check run. On this repo CodeRabbit often skips automatic review (fewer than 10 stars) and reviews only when asked, and the useful signal was the review or comment text ("Actionable comments posted" or "No actionable comments"). Check that the command handles a review asked for by hand.
2. `gates` does not set the Windows quirks used here (`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`, a separate `CARGO_TARGET_DIR`, and `-C debuginfo=1` when Windows blocks a fresh test exe). Decide whether they belong in the tool or in the owner's shell profile.
3. `gates --android` runs the Android clippy on `x86_64-linux-android` and the dx build on `aarch64`. Fine, but the next step, `apk release`, should reuse the ARM check from #81.
4. `cargo test --workspace` now includes xtask's 22 tests in CI. Good, no action.
5. Next commands worth adding: `apk release` (after #81), `release publish <version>` (GitHub release plus notes), and `pr merge-ready <n>` (checks plus review state in one line).

## Suggested order

1. Section 1 (finish MVP 2), mostly owner steps.
2. 2.1 test plus 2.2 message (Huawei), and 2.3 shrink #86.
3. 2.4 share page and 2.6 update notice, so friends stay current.
4. 3.1 decision on less scrolling, then 3.5 widget.
