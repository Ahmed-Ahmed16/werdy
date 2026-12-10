# 2026-12-10: landing site Home page (#388)

**Asked:** build the full Home page after the hero, in Arabic and English (ticket #388, spec #382, decisions 0064 and 0065).

**Done:** five sections after the hero, all text in `landing/src/i18n/ar.json` and `en.json` (same keys): screenshots (Today, Week, 30 days; swipeable strip with scroll snap; only the page's language; dark Week shot for dark mode; built to WebP at 240 and 480 wide with explicit sizes), five feature blocks, privacy (four points and a link to the app's privacy page), contributors (repo, how to start, license, one thank you line with no name), and a footer on every page (QR code to the current page for visitors with a mouse, Report a problem, mail, license, privacy policy). The QR code is made at build time by the `qrcode-generator` package (`landing/src/lib/qr.mjs`, unit tested) as inline SVG. `cargo xtask site check` now also fails on a dash joining words in a text value, a broken internal link or `#fragment`, and a screenshot named for the other language, each with a test in `crates/xtask/src/site.rs`.

**Decisions:** the thank you line says the app inspired werdy by how it behaves and that werdy was built independently; no name, no comparison. The QR code stays black on white in dark mode so cameras can read it. The "how to start" link points at `AGENTS.md` in the repo.

**Pending:** the owner approves the Arabic copy in the PR; debate review; iPhone check by the owner (Safari and Home Screen). The `LICENSE_URL` anchor `#license` relies on the README heading "License".
