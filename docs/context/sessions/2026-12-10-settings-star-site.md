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
