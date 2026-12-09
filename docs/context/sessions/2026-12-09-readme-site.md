# 2026-12-09: README, download page and iPhone options

## Asked

From the orchestrator session, on the owner's request: give werdy a public face like a friend's project (yeagx/spotter and its site), without copying its text, images or code. Three parts: a README with screenshots and guides, a download page, and research on iPhone install options. Stay out of app code; do not merge.

## Found and decided

* spotter's structure: badges, an install table per platform, screenshots, feature sections, install steps, build notes. Its site has per platform download cards and no language switch. werdy took the install table, screenshot grid and per platform cards, in its own words and look.
* This repo's Pages site lives at `/werdy/`. The bare `ahmed-ahmed16.github.io` root would need a separate repo. The owner chose option A: the download page at `/werdy/get/`, built with the app. He is starting a separate Vercel landing site project; `SITE.movedTo` in `site/site.js` forwards this page there with one change.
* The page is added after `scripts/prepare-pages.ps1`, so it stays out of the service worker precache and never changes the app's version. CI fails if `/werdy/get/` appears in the precache.
* Screenshots went to `docs/readme/` (not a new `docs/images/`), because `cargo xtask ci-scope` already treats PNGs there as docs.
* The Android APK shows "coming soon"; the October test releases (v0.1.0 to v0.1.2) are not linked.
* iPhone: the home screen web app is the path. A sideloaded IPA needs a Mac with Xcode, expires every 7 days on a free Apple ID (3 apps), and would lose web push and need native Google sign in. EU, Japan and Brazil stores still need the 99 USD membership and Apple's notarization. Not worth doing now.

## Changed

* PR #372 (text only): `README.md` rewritten; seven screenshots in `docs/readme/` (`week-en.png` removed); `docs/context/ios-install-options.md`.
* PR #374 (stacked on #372): `site/` (page, strings, styles, README), `scripts/build-site.ps1`, a step in the `webkit` job of `.github/workflows/ci.yml`, a README link, `docs/readme/README.md`, this note.
* Checks: `docs-guard` on the README; the page in Chrome and Playwright WebKit at 390 x 844 and 1280 x 800, English and Arabic, light and dark; debate review on #374 found one P2 and no P0 or P1. The P2 (a docs only rename of a screenshot skips the site build) got a note in `docs/readme/README.md`.

## Pending

* Merge #372 first, then #374 (GitHub retargets it to `main`). #374 needs green CI.
* Not checked on a real iPhone.
* Set `RELEASE.apkUrl` in `site/site.js` and update the README Android row when there is a stable APK.
* Three facts in `ios-install-options.md` are marked `___` (Dioxus iOS `.ipa` output, paid account sideload lifetime, weekly App ID limit).
