# README images

The images here are shown in the repo's README.md. The download page (`site/`, built by `scripts/build-site.ps1`) also uses six of them: `today-en.png`, `today-ar.png`, `reports-en.png`, `reports-ar-dark.png`, `cohort-ar.png` and `deeds-en.png`.

CI treats a change to this folder as a docs only change, so it does not build the download page. Before you rename or remove one of those six files, update the list in `scripts/build-site.ps1` in the same pull request, or the next app build fails with `Missing site file`.

The screenshots come from the demo (`/werdy/?demo`) at 390 x 844 CSS pixels and scale 2, with the demo banner hidden. They show only demo data. The first run shots come from a fresh browser profile without `?demo`.

Every screen exists in Arabic and English, because the landing site shows each language page only shots in its own language. Names follow `<screen>-<ar|en>[-dark].png`. Keep each file under about 150 KB.

| Screen | Arabic | English |
| --- | --- | --- |
| Today | `today-ar.png` | `today-en.png` |
| Reports, Week | `reports-ar.png` | `reports-en.png` |
| Reports, 30 days | `month-ar.png` | `month-en.png` |
| My deeds | `deeds-ar.png` | `deeds-en.png` |
| Support, a cohort | `cohort-ar.png` | `cohort-en.png` |
| First run, step 1 (old level screen, out of the README since #424 until retaken) | `first-run-ar.png` | `first-run-en.png` |
| Reports, Week, dark | `reports-ar-dark.png` | `reports-en-dark.png` |

When you retake a shot, retake its pair on the same day, so both show the same dates.
