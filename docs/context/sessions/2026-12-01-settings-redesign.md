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
