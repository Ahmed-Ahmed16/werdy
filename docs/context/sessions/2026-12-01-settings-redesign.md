# 2026-12-01: Settings and Support screens, quick fix and redesign mockups

## Asked

The owner found the Support part of settings very confusing: six blocks in one long scroll, the same request offered twice, a flag warnings toggle in the middle, and settings reachable only through My deeds. Buttons in the sharing block looked broken (flat grey bars, thin empty fields), and the whole settings page had no icons. He asked for mockups first, then a quick fix, then the full redesign of every settings page and an icon bottom bar.

## Found

* There are only two features behind the six blocks: read only sharing and cohort Support, each in two directions (someone follows me, I follow someone). The Support card and the "Cohort Support" fieldset send the same request.
* About ten buttons and two text fields in `crates/werdy-app/src/ui/sharing.rs` had no class, so the browser drew its default look.
* Share codes and cohort invite codes are both ten base32 characters (`20261029000000_sharing.sql`, `20261201000100_cohort_invites.sql`), so the app cannot tell them apart by shape.

## Quick fix (this branch)

* Every button and text field in the sharing section now uses the shared button and field classes.
* A shared `LineIcon` component and a `line` set of paths moved into `ui/icons.rs` (it was `GlyphIcon` inside `cohort.rs`).
* Each settings section title and each setting label now leads with an icon: account, reminders, install, flag warnings, joining a cohort, sharing, language, digits, theme, Hijri offset, location.
* Test `every_settings_button_and_text_field_has_a_style_class` reads the source of every settings section and fails on a button or text field with no class. It fails on the old `sharing.rs` and passes now.

Files: `assets/app.css`, `ui/icons.rs`, `ui/settings.rs`, `ui/sharing.rs`, `ui/account.rs`, `ui/reminders.rs`, `ui/install.rs`, `ui/flag_warnings.rs`, `ui/cohort_live.rs`, `ui/cohort.rs`.

## Redesign mockups (design canvas, private to the owner)

Ten phone screens: icon bottom bar with five items (Today, Reports, My deeds, Support, Settings), settings as a short list of rows, Support split into "Following me" and "I follow" tabs, one add flow (what can they do, then how to invite), one code field, and new pages for Notifications, Language and theme, Location and date, and Account.

## Pending

* Owner feedback on the mockups, then a spec and tickets, then build test first.
* Decide how one code field tells a share code from an invite code: try both, or prefix new invite codes.
* The Account mockup shows a "Sync now" row. Check that a manual sync exists before building it.

## Handoff (later the same day)

* The owner asked for an install page too. Two more screens were added: desktop and Android with one Install button, and iPhone with three Safari steps.
* The twelve mockups and an implementation brief are now in `docs/design/settings-redesign/`. A new session was started to turn the brief into tickets and build them, so the work starts with a fresh context.
* No manual sync action was found, so the brief says to drop "Sync now" unless one exists.

## Implementation session, step 1 (2026-12-01)

Asked: build the redesign one step per pull request, after settling the open points with the owner.

Decided with the owner: one code field that tries share code then invite code; no Sync now row (#291); the Support tab is for every signed in user, with Following me and I follow; the Settings home has no Support row. The brief now says so (#293).

Done: step 1, the icon bottom bar and rail with a Settings item, in #292. One list, `nav_items`, feeds both navs. Settings left My deeds, with its back button, flag and string. Gates pass; checked right to left in dark and light at 360 px.

Pending: debate review of #292, then merge once #289 is on `main` (both PRs target the #289 branch for now). Next is step 2, the Settings home as a list of rows. The Support item opens for everyone in step 5, not earlier, so no one lands on an empty cohort dashboard.

## Implementation session, overnight (2026-12-01)

Asked: settle the design with the owner (second and third question rounds), redraw the mockups, map the codebase, then keep building overnight without merging.

Decided with the owner: one personal code per person that never expires, entering it only sends a request, the follower chooses (view, student of a cohort they run, co mentor), the mentor stays in control, a student can leave a cohort but cannot remove the mentor, old codes are dropped, What's new ships as 0.6.0 and keeps the 0.5.0 notes. The full list is in the brief.

Done:
* Mockups redrawn on the design canvas and copied into `docs/design/settings-redesign/` (screens 2 to 6, new 14 and 15).
* `docs/context/codebase-map.md`, written by a subagent: where everything lives and which tests guard it.
* #295, server: `20261203000000_personal_codes.sql` and `supabase/tests/personal_code_checks.sql`. Red before, green after, nine deliberate breaks each caught, old codes shown dropped with links kept, and CI's real Supabase run passed.
* #296, step 2: Settings home as rows, one page per row, stacked on #292.

Found: the container cannot pull the Supabase image (network rule), so SQL checks ran on local Postgres 16 with a small `auth` stand in, and CI ran the real image. The debate review cannot run here (no delegate skills or Codex); it needs the owner's machine. `rm` is the owner's: `supabase/config.toml` and `supabase/.gitignore` are untracked leftovers from `supabase init` in this checkout.

Pending for the owner: read and merge #295 (it deploys live), with its three open points (deploy timing, a student already in a cohort, no crossing requests); debate reviews of #292 and #296; then steps 3 and 4, the phone Back button, and the Support steps after #295.

## Implementation session, afternoon: Support overhaul and handoff (2026-12-01)

Asked: build the Support overhaul; no merge before a review (debate review, or `/code-review` from the Claude CLI when it cannot run). Rule added to `CLAUDE.md` in #297.

Merged today: #289, #292, #293, #294, #295 (personal codes server, live), #296, #297, #298 (hotfix: the request lists failed to parse after #295 added fields; three review rounds).

Open: **#299, Support tab for everyone** (branch `support-plumbing`). Contents:
* `ui/support.rs`: the tab, the two sheets, and the pure logic with tests.
* App plumbing for the code functions.
* `LiveCohorts.loaded`.
* `cohort_live::try_run`.
* Migration `20261203010000_request_send_role.sql` with `supabase/tests/request_crossing_role_checks.sql`.

Six `/code-review high` rounds ran; every finding was fixed or explained in the commits. Round 6 had one important finding, fixed in commit `52d8e76`. Round 7, which checks that fix, did not run: the CLI hit its 5 hour limit (resets 15:00 UTC). Next step: run round 7, fix anything important, merge only with no P0 or P1, then remove the review worktree.

How reviews ran here: a detached worktree per PR under the scratchpad, then `claude -p "/code-review high origin/main...HEAD. Context: ..." --permission-mode plan`, findings read from the JSON. The SQL checks ran on a local Postgres 16 (`/var/lib/pgtest`, port 54329) with a small `auth` stand in, because the container cannot pull the Supabase image. CI runs the real image.

Pending after #299, in order:
1. Cleanup: remove `SupportCard`, `RedeemCard`, `SharingSection` and the temporary Settings "Sharing and Support" row and page, the old request cards and prompt for role requests, and their unused strings in both locales (`sharing-create` and the rest).
2. Issue #300: a server function for a student to leave a cohort, then a "Leave the cohort" button.
3. Step 3: the Language, Location, Account and Install pages in the new layout. Account shows Sync now (manual sync merged in #294): wire it to `sync_now`, disable it while busy, show the last sync time, signed in only, and drop #294's temporary button.
4. Step 4: the Notifications page, with the flag warnings switch moved in and shown only to people in a cohort.
5. The phone and browser Back button.
6. The What's new redesign, release 0.6.0. It keeps the 0.5.0 notes, drops the saving note, and adds the settings redesign and manual sync. Mockup: `WhatsNew.dc.html`.

Remote merged branches still to delete on the owner's machine (`cargo xtask clean merged --yes`): `settings-nav-bar`, `settings-brief-answers`, `personal-codes`, `settings-pages`, `hotfix-request-fields`, `review-fallback-rule`, `ccr-d6f3a6c8-twthd4`, `ccr-378113ac-doegub`.
