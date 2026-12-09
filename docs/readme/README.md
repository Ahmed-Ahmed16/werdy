# README images

The images here are shown in the repo's README.md. The download page (`site/`, built by `scripts/build-site.ps1`) also uses six of them: `today-en.png`, `today-ar.png`, `reports-en.png`, `reports-ar-dark.png`, `cohort-ar.png` and `deeds-en.png`.

CI treats a change to this folder as a docs only change, so it does not build the download page. Before you rename or remove one of those six files, update the list in `scripts/build-site.ps1` in the same pull request, or the next app build fails with `Missing site file`.

The screenshots come from the demo (`/werdy/?demo`) at 390 x 844 CSS pixels and scale 2, with the demo banner hidden. They show only demo data.
