# 2026-12-10: link preview cards (#391)

**Asked:** make the two link preview card images for the landing site (spec #382, ticket #391), and later add the Open Graph tags and checker rule.

**Done (part 1):** two 1200 by 630 PNG cards in `landing/public/og/`: `werdy-card-ar.png` and `werdy-card-en.png` (about 68 KB each). Each has the werdy logo, one line, and the Today screenshot in that language, on Golden horizon colours, set in IBM Plex Sans Arabic. Rendered with headless Chrome from a scratchpad HTML file and reduced to 256 colours with Pillow; no script is kept in the repo.

**Done (part 2, after #385 merged as PR #400):** the cards were remade with the hero lines from `ar.json` and `en.json` (the first drafts differed). `Base.astro` writes Open Graph and Twitter tags on every page from the language files (new key `meta.card_alt`; locale and card path in `i18n/index.ts`). Image URLs are absolute on `werdy-app.vercel.app`. `cargo xtask site check` now fails a page that misses any of nine preview tags, whose card is not absolute https or not in the page's language, or whose card file was not built. Tests are in `crates/xtask/src/site.rs`.

**Decision:** `og:locale` is `ar_AR` and `en_US`, the form Open Graph documents, with the other language as `og:locale:alternate`.

**Pending:** debate review, merge, WhatsApp preview check on the live site (screenshot in the PR, or ask the owner).
