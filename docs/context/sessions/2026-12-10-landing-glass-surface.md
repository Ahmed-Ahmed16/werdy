# 2026-12-10: Landing site glass surface (#387)

**Asked.** Build the landing site's surface style: frosted glass for everyone, a hidden solid style, calm motion (spec #382, decision 0064).

**Done.**
* `landing/src/styles/surface.css`: solid is the base, read from the app tokens. Glass is added only where `backdrop-filter` (and the `-webkit-` form) and `color-mix` work, and not when `data-surface="solid"`. Motion only under `prefers-reduced-motion: no-preference`.
* `Base.astro` sets `data-surface` on `<html>` from one constant. Changing `"glass"` to `"solid"` there flips the default. The header and the two hero buttons use the surface classes.
* Glass keeps 90% opacity. At 80%, muted text over a white backdrop in dark mode drops to 3.35 (needs 4.5). Worst case numbers are in the PR.

**Checked.** `cargo xtask site check` passes. Chromium at 390 by 844, light and dark, glass and solid. 

**Pending.** A real iPhone (Safari and Home Screen) and an Android phone in Chrome: the owner's check before the site goes live. The sky shape in dark mode has no token of its own, so dark glass shows only the gold shapes plus a faint primary tint. Other pages (Get page, cards) should use the surface classes too.
