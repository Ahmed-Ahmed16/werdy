# 2026-12-10: screenshot pairs in Arabic and English (#386)

## Asked

From the landing site orchestrator session: implement #386. Every screen the README and the landing site use must exist as an Arabic and an English PNG in `docs/readme/`, plus one dark shot per language. Take the missing ones from the live demo the way PR #372 did. Touch only `docs/readme/` and, if needed, `README.md`.

## Found and decided

* The ticket lists "Today, Week, a report". The Week shot is the Reports page on Week (`reports-*`, the name PR #372 used). The second report is the same page on 30 days, as `month-*`. The dark pair is `reports-*-dark`.
* No file was renamed. `scripts/build-site.ps1` copies six of these files by name for the download page, so a rename would break the next app build.
* The Today pair on `main` was kept. It was taken on 9 December with a day in progress. On 10 December the demo's today was still empty and showed the install card, which makes a weaker shot.
* The demo's dates move with the real date, so the report pair, its dark pair and both deeds shots were retaken on the same day to show the same week. `cohort-ar.png` came out identical to the copy on `main` and was kept.
* The demo cohorts keep their Arabic names (`الدفعة ١`) in the English interface. That is demo data, not a bug in the shot.
* Capture: headless Chrome with a scratch profile, driven over the DevTools protocol from a small Node script in the session scratchpad (not in the repo). `--window-size` did not hold in headless mode, so the viewport was set with `Emulation.setDeviceMetricsOverride` (390 x 844, scale 2, mobile). Headless Chrome here prefers dark, so light shots force `prefers-color-scheme: light`. The demo banner is hidden with injected CSS. Language was switched in Settings, Language and look. First run came from a second fresh profile without `?demo`.

## Changed

* New: `reports-ar.png`, `reports-en-dark.png`, `month-ar.png`, `month-en.png`, `deeds-ar.png`, `cohort-en.png`, `first-run-ar.png`.
* Retaken: `reports-en.png`, `reports-ar-dark.png`, `deeds-en.png`.
* `docs/readme/README.md`: a table of the full set, the name pattern, the size limit, and the rule to retake a pair on the same day.
* All files are 98 to 137 KB.

## Pending

* `README.md` still shows the same six shots; it may want the new pairs once the landing site settles which ones it uses (#388, #391).
* Automating screenshot refresh with `cargo xtask` stays out of scope (spec #382).
