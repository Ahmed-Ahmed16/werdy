# 2026-12-29: sleep and waking adhkar

## Asked

The owner asked for «أذكار النوم» and «أذكار الاستيقاظ» in the same style as the morning and evening adhkar. Friends of his asked for them. He sent 16 screenshots of the Hisn al Muslim app on his phone as the source of truth, and confirmed that the last sleep dhikr is سبحان الله 33, الحمد لله 33 and الله أكبر 34.

## Found and decided

* The two lists are new entries in `data/adhkar.toml`, with tables in `docs/context/adhkar-texts.md`. Sleep has 12 dhikr in three groups (Quran, duas, counted) and waking has 4 in two (duas, Quran), in the order of the screenshots.
* They mark the starter deeds that already existed: `sleep_adhkar` and `lv_sleep_adhkar`, `waking_adhkar` and `lv_waking_adhkar`. Each deed name now opens its list, as the morning and evening ones do.
* New list field `hundreds` (default true). The sleep and waking lists set it to false, so they have no hundreds tab, lines or card line.
* New dhikr field `optional`, which the reading rules already supported for the hundreds. The end of Al Baqara (sleep) and Al Imran 190 to 200 (waking) are optional until the owner decides; this was a suggestion, not his decision.
* The morning and evening lists show no hadith source lines, so the new lists do not either.
* The Quran words come from the Tanzil copy already in the file: Ayat al Kursi as it is, and Al Ikhlas, Al Falaq and An Nas as one line each of the المعوذات text. tanzil.net could not be reached from this session, so Al Baqara 285 and 286 and Al Imran 190 to 200 ship as names only, which the screen already marks as a name.
* The lists sit after the evening list on the Today card: morning, evening, sleep, waking.

## Changed

`crates/werdy-data/src/adhkar.rs`, `crates/werdy-data/tests/adhkar.rs`, `crates/werdy-app/src/adhkar.rs`, `crates/werdy-app/src/ui/adhkar/card.rs`, `crates/werdy-app/src/ui/adhkar/tests.rs`, `data/adhkar.toml`, `docs/context/adhkar-texts.md`, `locales/ar/adhkar.ftl`, `locales/en/adhkar.ftl`.

## Pending

* The owner's choice of which sleep and waking dhikr are optional.
* The words for Al Baqara 285 and 286 and Al Imran 190 to 200 with their hashes (done Dec 30 from the owner's pastes, below).
* Screenshots in Arabic and English, light and dark, before any merge, and the independent Claude review.

## Follow up, Dec 30

* PR 578 merged after the owner checked the screenshots. The independent review found no P0 or P1.
* Its P2 finding was that Check all also marked the optional passages (s_baqara, w_imran) read, so the button stayed while one was unread. The owner said "Fix it": Check all now marks only the needed dhikr of the groups; the optional passages keep their own circle.
* Still open from the review: the finished panel in the waking list sits after w03, before the Quran heading and Al Imran; an optional list dhikr has no Skip in the counter.
* Dec 30: the owner asked for the full words of Al Imran 190 to 200 and the end of Al Baqara, "even if scrollable". tanzil.net and Quran.com were blocked from the session, so the owner pasted Al Imran 190 to 200 (Uthmani script, verse numbers) with a screenshot. It ships byte for byte as `full_text` of `w_imran`, with no plain form. The end of Al Baqara waits for its words.
* Dec 30: the owner pasted Al Baqara 285 and 286 (Uthmani, another encoding than Al Imran) with a picture of the mushaf page. It ships as `full_text` of s_baqara, byte for byte, without the ornate brackets and the reference line, with ٢٨٥ and ٢٨٦ in place of the (*). Both passages stay optional.
