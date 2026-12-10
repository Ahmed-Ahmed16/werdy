# 2026-12-09: landing site plan (grilling, spec, tickets)

Started 2026-12-09 by the orchestrator; the grilling with the owner ran on 2026-12-10.

## Asked

Plan a proper landing website for werdy with the owner through `grill-with-docs`, `to-spec` and `to-tickets`: a page for sharing and onboarding, and later the place to download the Android APK and an iPhone build, hosted on Vercel. Do not implement it. Midway the owner also asked this session to set up Vercel by following `https://vercel.com/get-started.md`.

## Found before grilling

* The friend's project `yeagx/spotter` (studied for structure only): top bar, hero with Android and iPhone buttons and a meta line, a screenshot strip, numbered feature blocks, a privacy section, per platform install steps, and a QR code for computer visitors. Its downloads link GitHub `releases/latest`; English only; dark with one accent.
* The release workflow already attaches `werdy-<version>.apk` and writes its SHA-256 into the release notes. The last release, v0.1.2 from October, is marked Latest on GitHub although it is far behind the web app.
* PR #372 rewrote the README with seven demo screenshots in `docs/readme/` and added `docs/context/ios-install-options.md`. PR #374 added the light page at `/werdy/get/` with a `SITE.movedTo` setting for forwarding later. PR #380 added a website link in Settings, driven by `WEBSITE_URL`.

## Decided with the owner

Each answer was the recommended option unless noted.

1. Audience: people the owner shares the link with, mostly on phones from WhatsApp. Main actions **Open werdy** and **Try the demo**; the Android download is second until a stable APK exists.
2. Arabic at `/`, English at `/en/`, a header switch, no redirect by browser language; copy written per language.
3. The app's look: Golden horizon tokens from their one source, IBM Plex Sans Arabic, real demo screenshots in phone frames.
4. Astro, static, in `landing/` in this repo. The owner asked whether a separate repo would be more efficient; after the trade off (one source for tokens and screenshots versus Node in the repo), he chose the same repo.
5. Vercel project `werdy`, address `werdy.vercel.app`, no custom domain yet.
6. Two pages per language: Home and Get werdy.
7. The APK button reads the newest stable release at build time, with version, size and checksum; the site rebuilds through a deploy hook; a GitHub error falls back to the releases page.
8. Stable release: every tag publishes as a pre release; the owner alone marks one stable; until then "coming soon". He marks v0.1.2 as a pre release once (0065).
9. iPhone: home screen web app only for now; the IPA is its own issue.
10. No analytics, no cookies, no third party requests.
11. One short thank you to the app that inspired werdy, no comparison.
12. Screenshots in each page's language only; missing pairs to be taken; one source in `docs/readme/`.
13. One text file per language and a CI `site` job with checks.
14. Glass: the owner asked for an iPhone style glass effect. Explained that frosted glass (`backdrop-filter`) works in every browser while true Liquid Glass refraction is native only, and showed a mockup. He chose glass for everyone on the site, with a solid style built in but hidden for later. Glass inside the app for Safari users became its own issue.
15. The web app stays on GitHub Pages; at launch `/werdy/get/`, `WEBSITE_URL` and the README point to the landing site.
16. A link preview card per language.
17. An agent drafts the copy; the owner approves the Arabic.
18. Contact: the owner chose a mail link to his Gmail address in the footer (public on purpose), plus Report a problem on GitHub issues.
19. Live when CI is green, the Arabic is approved, he checked both languages in light and dark on his iPhone and an Android phone, and Vercel serves the address.

## Vercel setup

The owner had the account ready. The Vercel CLI was already installed (54.20.0) and was updated to 68.9.0; the owner logged it in himself, to his Hobby team "Ahmad Hossam's projects". He also set up the Vercel MCP himself. The guide's optional global plugin and skills install was skipped, because this repo keeps its skills per project and reviews them before use. No project was created yet: `werdy` is created and linked by the skeleton ticket (#385), once `landing/` exists. Giving the Vercel GitHub app access to the repo stays the owner's step.

## Published

* Spec #382, labelled `spec` and `ready-for-agent`.
* Tickets as sub issues of #382, with native blocked by links:
  * #385 skeleton, bilingual hero live on Vercel, site check in CI (no blockers)
  * #386 screenshot pairs (no blockers)
  * #387 glass surface, hidden solid style, motion (after #385)
  * #388 full Home page (after #385, #386)
  * #389 Get werdy page and release resolver (after #385)
  * #390 stable release flow and deploy hook (after #385)
  * #391 link preview cards (after #385, #386)
  * #392 launch, `ready-for-human` (after #387 to #391)
* Separate issues, `needs-triage`: #383 glass look in the app for iPhone and Safari, #384 sideloaded iPhone IPA.

## Files changed

* `docs/decisions.md`: 0064 (landing site on Vercel with Astro in this repo) and 0065 (stable Android release is one the owner marks stable)
* `CONTEXT.md`: new section "Getting werdy" with **Web app**, **Landing site**, **Get werdy page** and **Stable release**
* This note

## Pending

* Owner: mark v0.1.2 as a pre release (part of #390), allow the Vercel GitHub app on the repo (#385), save the deploy hook secret (#390), approve the Arabic copy (#388) and do the device checks before #392.
* Start #385 and #386 first; #389 and #390 can follow in parallel after #385.
* Decision numbers 0059 and 0061 are taken by open PRs #373 and #370; this PR uses 0064 and 0065.

## Later on 2026-12-10: tickets started and merged

The owner asked this session to start the tickets in their own sessions. He also set a rule that implementation sessions run on Sonnet 5.5 at medium effort; the first four had started on Opus and were left as they were. Tickets still blocked by #385 did the part they could do alone first, then waited for a message.

* Merged: #385 skeleton (PR #400), #386 screenshot pairs (PR #398), #387 glass with the hidden solid style (PR #401), #389 Get werdy page and release resolver (PR #403, which also points the release notes at the new address), #390 stable release flow (PR #397, merged by this session after reading the workflows), #391 link preview cards (PR #402, reviewed with `/code-review` because the debate review could not run in that session).
* The site is at `https://werdy-app.vercel.app`: `werdy.vercel.app` belongs to another Vercel team. Decision 0064 records the fallback.
* The #385 session declined to create the Vercel deploy hook, because it is a credential and only the owner can approve one. The owner makes it himself when he connects the repo.
* The orchestrator asked to switch the app's `WEBSITE_URL` early. This session declined, because the spec ties that switch to launch (#392).
* #388 (full Home) was started by the orchestrator from the owner's message; its PR waits for his approval of the Arabic copy.
* `cargo xtask clean merged --yes` failed with "Permission denied" on four merged worktrees that were still open in sessions.

## Still pending

* Owner: connect the repo to the Vercel project (Settings, Git), since merges do not deploy until then; create the deploy hook and save it as `VERCEL_LANDING_DEPLOY_HOOK`; mark v0.1.2 as a pre release; check the WhatsApp preview; approve the Arabic in #388's PR.
* #392 launch, after #388 and the owner's device checks.
* Rerun `cargo xtask clean merged --yes` once those sessions are archived.
