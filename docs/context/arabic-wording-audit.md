# Arabic wording audit (2026-11-30)

The owner said some Arabic wording does not make sense or is wrong. This audit reads every Arabic string werdy shows. The wording questions the owner answered are listed below as applied.

## What was checked

* `locales/ar/*.ftl`: all 11 files (`common`, `deeds`, `first-run`, `reminders`, `reports`, `settings`, `sharing`, `sheet`, `starter-sets`, `starter`, `whats-new`), every key read.
* `data/starter-sets.toml`: only Arabic is in comments. Names are Fluent keys, so they are covered by `starter-sets.ftl`.
* Public pages: `crates/werdy-app/public/privacy.html`, `delete-account.html`, and the store texts `docs/store/delete-account.md`, `docs/store/listing.md`.
* Rust and JS: Arabic there is only test expectations and digit handling. Test strings match the FTL (no change needed).

## Fixes made

| File | Key | Current text | Fixed text | Why |
| --- | --- | --- | --- | --- |
| `locales/ar/starter-sets.ftl` | `deed-walking-to-mosque-adhkar` | ذكر الخروج إلى المسجد | ذكر المشي إلى المسجد | "Leaving to the mosque" mixes leaving with going. The English is "Walking to the mosque" and the level set already says المشي إلى المسجد. |
| `locales/ar/starter-sets.ftl` | `deed-lv-home-adhkar` | ذكر دخول المنزل والخروج | ذكر دخول المنزل والخروج منه | "الخروج" needs its object. Same form as the starter set (`deed-home-adhkar`). |
| `locales/ar/starter-sets.ftl` | `deed-lv-mosque-enter-leave-adhkar` | ذكر دخول المسجد والخروج | ذكر دخول المسجد والخروج منه | Same: the mosque is the thing left. Matches `deed-mosque-adhkar`. |
| `locales/ar/deeds.ftl` | `editor-error-missing-deed` | لم يوجد هذا العمل. | هذا العمل غير موجود. | "لم يوجد" is a stiff past tense. The plain form says the deed is missing. |
| `crates/werdy-app/public/delete-account.html`, `docs/store/delete-account.md` | (prose) | من تشاركهم سجلك ومن تتابعهم | من يدعمونك ومن تدعمهم | The role is دعم everywhere (#167). تابع is banned in the app by a test but was still in these pages. |

## Owner decisions (2026-11-30), now applied

| File | Key | Change | Why |
| --- | --- | --- | --- |
| `common.ftl`, `reminders.ftl` | `app-name`, `reminders-push-*` | `werdy` to وِردي | The app is werdy in English and وِردي in Arabic. `crates/werdy-app/README.md` updated to say so. |
| `first-run.ftl`, `sharing.ftl`, `whats-new.ftl` | `first-run-title`, `first-run-level-empty`, `first-run-watcher-help`, `first-run-summary-title`, `sharing-purpose`, `sharing-request-consent*`, `whats-new-0-2-0-levels` | صفحتك / صحيفتك / ورقتك to سجلك | One word for the person's own record. |
| `starter-sets.ftl` | `level-card-1-summary`, `deed-lv-wird-two-quarters` | ربعين to ربعان | Dual, nominative. |
| `starter-sets.ftl` | `deed-lv-friday-dua-imam` | صعود الإمام to صعود الإمام للمنبر | Says what the imam climbs. |
| `starter-sets.ftl` | `level-card-2-summary`, `deed-lv-*-dua-between` | بين الأذانين to بين الأذان والإقامة | The commonly known phrase. |
| `deeds.ftl` | `range-dhul-hijjah-takbir` | No text change | The owner confirmed the days end on 13 Dhul Hijjah. The open question comment was removed. |

## Looked at and left alone

* Plural and dual forms for deeds, days, pages, rakaat, hours, minutes: correct for all six Arabic plural categories.
* Hijri months, weekdays, Gregorian months (يناير etc.), prayer names, city and country names.
* The watcher is دعم / يدعمك / يدعمونني everywhere in the app strings.
