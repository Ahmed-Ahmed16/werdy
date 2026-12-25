# 2026-12-25: adhkar check against hisnmuslim.com, and a Quran card switch

## Asked

- The owner asked to add the short morning أصبحنا dhikr from his screenshot, to keep أعوذ بكلمات الله التامات in the evening list only, and to check every morning and evening text against hisnmuslim.com.
- He asked whether the site's API could feed the app.
- He asked for a way to hide the Quran tracking card from Today, since Quran tracking is optional.

## Found and decided

- The site's page for the morning and evening adhkar had three real wording differences from ours. We took the site's wording for those, and kept two words where the site's marks look like typos. The details are in `docs/context/adhkar-texts.md`.
- The site's API is free and works, but it gives one mixed list, has no tashkeel on the evening wording, has some wrong counts, and states no license. The suggestion to the owner: keep the text bundled, and later add a check command that compares it with the API and lists differences. Nothing is built for this.
- The Quran card switch is kept on the device only, like the glass look, so it needs no sync change and no migration.

## Files changed

- PR #557: `data/adhkar.toml`, `docs/context/adhkar-texts.md`, `crates/werdy-data/tests/adhkar.rs`.
- PR #558: `crates/werdy-app/src/ui/today_quran.rs` (new), `crates/werdy-app/src/ui/quran.rs`, `crates/werdy-app/src/ui/quran/tests.rs`, `crates/werdy-app/src/ui/mod.rs`, `locales/en/quran.ftl`, `locales/ar/quran.ftl`.

Both merged on the owner's word, with main CI green and the web app deployed.

## Pending

- The evening version of the short أصبحنا dhikr is not added: the site gives it only as a note without tashkeel. The owner can decide.
- The API check command, if the owner wants it.
- Remote branches `claude/adhkar-hisn-check` and `claude/quran-card-switch` still exist; the agent could not delete them.
