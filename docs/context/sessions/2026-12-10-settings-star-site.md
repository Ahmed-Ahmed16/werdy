# 2026-12-10: Settings links to the GitHub star and the website

## Asked

The owner asked for two items at the end of the Settings home: a link to star werdy on GitHub, and a link to the werdy website (placeholder until the Vercel landing site has a URL).

## Done

* `crates/werdy-app/src/links.rs` holds both URLs (`REPO_URL`, `WEBSITE_URL`) and the pure `project_links` function. The website row shows only for a valid https URL, so an empty `WEBSITE_URL` hides it. Switching to the Vercel URL is a one line change.
* A new last group, "The project", on the Settings home, after the App updates card. Rows are anchors with `target=_blank` and `rel="noopener noreferrer"`. No network call, no counts.
* Android: `ExternalLinks.openUrl` (Kotlin, https only) through the single FFI block. The click is prevented in the WebView and the browser opens from a worker thread.
* English and Arabic texts, two new icons, small CSS for anchor rows.
* Codex wrote the first version. This session swapped the website row icon (it repeated the trailing arrow) and removed an RTL mirror of the leading icon.

## Pending

* Debate review, CodeRabbit wait, and the full gates run were not finished in this session (usage limit). Codex reported fmt, clippy, 526 app tests and wasm checks passing.
* The Android Kotlin and Rust bridge were never compiled locally (no NDK clang). Check the Android CI job.
* iPhone Safari and Home Screen check on a real device.
* The website row points at `/werdy/get/`, which must be live before merge.

## Review (resumed)

Debate review (Claude main, Codex second) ran on PR #380: no P0 or P1, one agreed P2. On Android a failed link open was dropped without a log. Fixed: `platform::open_external_url` now logs the error, and the worker spawn failure is logged too. Still to do: rebase on `main` after #377 merges (it also edits `locales/*/settings.ftl`), and the full gates once before the final push. CodeRabbit was skipped on purpose (rate limited).

## Owner change: two buttons (2026-12-10)

The owner replaced the "The project" rows with two equal width buttons side by side at the very bottom of Settings: "Star on GitHub" (GitHub mark plus a star, left) and "werdy website" (the werdy logo, right). They wrap to two full width rows on a narrow phone and mirror in Arabic. The brand marks are not mirrored.

* `links.rs` still holds both URLs. The website URL stays the download page (`/werdy/get/`) because `https://werdy.vercel.app` answered 404 on 2026-12-10. Switching is one line once it answers 200. An empty or non https `WEBSITE_URL` hides the button.
* GitHub mark: Octicons `mark-github` (MIT), used only to link to GitHub. The werdy logo is the app icon drawn with palette tokens.
* The Android click handler and the P2 logging fix are unchanged.
* Codex made the change; this session checked the diff, swapped in the canonical Octicons path, and ran the full gates (all 5 steps passed).
* Pending: debate review on the new head, real iPhone and Home Screen check, Android compile in CI.
