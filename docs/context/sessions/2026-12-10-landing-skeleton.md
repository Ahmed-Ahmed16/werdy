# 2026-12-10: landing site skeleton (#385)

A side session of the landing site orchestration (`2026-12-09-landing-site.md`).

## Asked

Implement #385 from spec #382: the thinnest live landing site in `landing/`, a `cargo xtask` site check, a CI `site` job, `ci-scope` learning that `landing/` is not app code, and the Vercel project `werdy` set up and deployed.

## Done

* **Site.** Astro 7.4.14 (exact version, `package-lock.json` committed), static output, no JavaScript. Arabic hero at `/` (`lang="ar" dir="rtl"`), English at `/en/`, header with logo, language switch and GitHub link, Open werdy and Try the demo buttons, a small Android link and the meta line. Every word is in `src/i18n/ar.json` or `en.json`. The hero copy reuses the wording of the light page at `/werdy/get/`; the owner approves the Arabic in #388.
* **One source for the look.** `tokens.css` is imported from `crates/werdy-app/assets/`, so its `@font-face` rules bring the four IBM Plex Sans Arabic files along. The logo is the app's `assets/icon/icon.svg`, the home screen icon is the app's `apple-touch-icon.png`, and `theme-color` is read from `--bg` in `tokens.css` at build time. No value is copied.
* **Get werdy placeholder.** `/get/` and `/en/get/` exist as a short "coming soon" page with Open werdy, so the hero's Android link is never broken. #389 replaces them.
* **Checker.** `cargo xtask site check` runs `npm ci`, `npm run build`, then checks `landing/dist` in Rust (`crates/xtask/src/site.rs`, with a small tag reader in `html.rs`): same keys and no empty text in both text files, `lang` and `dir` per page, title and description per page, no resource (src, srcset, stylesheet, icon, preload, CSS `url()`, `@import`, svg `use`) from another host. Each failure case has a unit test.
* **CI.** The `scope` job gains a `site` output (true when `landing/`, `docs/readme/`, the app's tokens, fonts or icons, `crates/xtask` or `ci.yml` change; always true in the merge queue). A new `site` job runs `cargo xtask site check`; the `check` job requires it when needed and skipped otherwise. `ci-scope` treats `landing/` like documentation, and the shell prefilter excludes `landing` too, so site only changes skip the app jobs.
* **Vercel.** Project `werdy` in the owner's Hobby team, root directory `landing`, framework Astro, Node 24, files outside the root directory allowed. `werdy.vercel.app` belongs to a project on another team, so the project got `werdy-app.vercel.app` (Vercel also gave it `werdy-ivory.vercel.app`). `landing/vercel.json` sets the install and build commands, an ignored build step that skips a build only when an earlier deployment is known and nothing the site reads changed since it (the debate review found that falling back to `HEAD^` could skip a branch whose earlier commits changed the site), trailing slashes, a strict Content Security Policy (no scripts, nothing from other hosts) and long caching for `/_astro/`. Decision 0064 has a one line update about the address.
* **Deployed** to production at <https://werdy-app.vercel.app> from the CLI. `vercel build` fails on Windows (it cannot make symlinks), so the deploy uploaded a scratch copy holding only the site's inputs and Vercel built it remotely.
* **Checked** at 375 by 812 in light and dark, both languages: right to left layout, the app's font loaded, body text 16px, only the site's own host requested, switch moves between `/` and `/en/`, `/en` redirects to `/en/`.

## Not done

* Connecting the GitHub repo to the Vercel project (`vercel git connect`) was refused by the session's permission check. The owner does it once: in the Vercel dashboard, project `werdy`, Settings, Git, connect `Ahmed-Ahmed16/werdy`, or `vercel git connect` from a linked checkout. Until then pushes to `main` do not deploy.
* A real iPhone check in Safari and as a home screen page is the owner's (rule 7). Safe areas, `viewport-fit=cover`, `dvh`, 16px text, `touch-action: manipulation` and `theme-color` in both themes are in place.

## Review

Debate review (Claude main, Codex debate) on `eff713d`: no P0 or P1, one P2 on the ignored build step, fixed.

## Files changed

`landing/` (new), `crates/xtask/src/{site.rs,html.rs,cli.rs,main.rs,ci_scope.rs}`, `.github/workflows/ci.yml`, `.claude/skills/werdy-cli/SKILL.md`, `AGENTS.md`, `docs/decisions.md`, `.gitignore`, this note.
