# 2026-12-10: Stable release flow (#390)

## Asked

Ticket #390, a part of the landing site spec (#382): implement decision 0065 in the release flow. Every tag is published as a pre release, and marking one stable rebuilds the landing site.

## Found

* `release.yml` ends in one `gh release create`. Adding `--prerelease` there is the whole change for the first rule.
* The `release` event type `released` fires when a release is published (not a pre release) and when a pre release is changed to a release. It does not fire for later edits of a stable release, so one change gives one rebuild.
* A release created with `--prerelease` does not fire `released`, so tagging never rebuilds the site by accident.
* A Vercel deploy hook is a URL that carries its own token. Anyone with it can start a build, so it lives only in the repo secret `VERCEL_LANDING_DEPLOY_HOOK`.
* `actionlint` is not installed on this PC and the sandbox refused a Docker run of it, so the workflows were checked by parsing the YAML, `bash -n` on the step, and running the step three ways against local stand ins.

## Decided

* New workflow `.github/workflows/landing-rebuild.yml`, with `permissions: {}` (it needs no GitHub token), a concurrency group, and a `workflow_dispatch` trigger so the owner can rebuild by hand.
* With no secret it prints a notice and exits 0. With a bad hook it fails with a message that does not include the URL. curl reads the URL from stdin, and the answer body is dropped.
* The release notes link the Get werdy page in both languages at `werdy.vercel.app` (`/get/` and `/en/get/`). If #385 ends up at `werdy-app.vercel.app`, change the two links.

## Files changed

`.github/workflows/release.yml`, `.github/workflows/landing-rebuild.yml`, `.github/release-notes.md`, `crates/werdy-app/README.md`, `docs/context/codebase-map.md`, `.claude/skills/werdy-cli/SKILL.md`, this note.

## Verified

* Both workflows parse as YAML with the expected triggers.
* The rebuild step passes `bash -n`.
* After the review fix, a secret that is blank or holds only whitespace also skips, and a URL with a trailing newline still works.
* Empty secret: notice, exit 0. Dead hook URL: exit 1, URL not in the output. Local server answering 201: exit 0, URL not in the output.

## Pending

* Owner: mark v0.1.2 as a pre release; save the deploy hook as the repo secret `VERCEL_LANDING_DEPLOY_HOOK`.
* The Vercel project did not exist yet when this was written (#385 owns it), so no deploy hook was created.
* A real end to end test needs a real tag and the owner unticking pre release. Not done.
* The debate review ran on `40cea92` (main `claude`, second `codex`): no P0, P1 or P2, verdict Ship. `/code-review high` had run first and found four nits: a secret with a trailing newline and three docs that still said tags publish a stable release (both fixed), curl retrying a POST (harmless), and release note links that depend on the final Vercel address (wait on #385 and #389). Demoting a stable release back to a pre release does not rebuild the site; the manual `workflow_dispatch` covers that.
