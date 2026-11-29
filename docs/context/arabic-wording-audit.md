# Arabic wording audit (2026-11-30)

The owner said some Arabic wording does not make sense or is wrong. This audit reads every Arabic string werdy shows. Anything about religious wording that I am not sure of is marked `___` for the owner.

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

## Not sure: owner decides

| File | Key | Current text | Question |
| --- | --- | --- | --- |
| `reminders.ftl`, `sharing.ftl`, `whats-new.ftl`, `install` keys in `settings.ftl` | many | وِردي in some, `werdy` in others | Which one is the Arabic app name? `reminders-push-privacy`, `reminders-push-iphone`, `reminders-push-title` use Latin `werdy`; `install-*`, `sharing-qr-help`, `whats-new-*` use وِردي. `___` |
| `sharing.ftl`, `first-run.ftl`, `settings.ftl`, `sheet.ftl` | `sharing-purpose`, `first-run-title`, `account-purpose`, `whats-new-0-2-0-sheet` | صحيفتك / صفحتك / سجلك / ورقتك | Four words for the person's own record. صحيفة also carries the "book of deeds" meaning. Pick one term. `___` |
| `starter-sets.ftl` | `level-card-1-summary`, `deed-lv-wird-two-quarters` | الورد ربعين / الورد (ربعين) | Should it be ربعان (dual, nominative), or "ورد ربعين" as the sheet writes it? Copied from the Academy sheet, so I left it. `___` |
| `starter-sets.ftl` | `deed-lv-friday-dua-imam` | الدعاء عند صعود الإمام | Likely means the imam going up the minbar: الدعاء عند صعود الإمام المنبر. `___` |
| `starter-sets.ftl` | `deed-lv-fajr-dua-between` and others | الدعاء بين الأذانين | Common phrase (between the adhan and iqama), kept as the sheet has it. `___` only if the owner wants الأذان والإقامة |
| `deeds.ftl` | `range-dhul-hijjah-takbir` | أيام التكبير | Already flagged in the file: does it end on 13 Dhul Hijjah? `___` |

## Looked at and left alone

* Plural and dual forms for deeds, days, pages, rakaat, hours, minutes: correct for all six Arabic plural categories.
* Hijri months, weekdays, Gregorian months (يناير etc.), prayer names, city and country names.
* The watcher is دعم / يدعمك / يدعمونني everywhere in the app strings.
