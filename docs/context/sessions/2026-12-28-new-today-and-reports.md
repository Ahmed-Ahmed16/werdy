# 2026-12-28: new Today and new Reports

## Asked

- The owner moved the work from his PC to a cloud session and asked to finish New Today there, with the PC sessions switched off. New Reports came next, as he had picked it from the prototype.

## Found and decided

- New Today: at the larger text size the word for today broke in two in the tablet week card. Its column now takes the width the word needs.
- New Reports follows decision 0083: the answer first, long lists folded, and a tap in the 30 day grid picks the whole day. Sliding a finger along the grid was left out, since the day buttons do the same.
- The review of #573 found no P0 or P1 and four small scrolling points. Three are fixed in #574.
- The review of #574 found no P0 or P1 and three small points, all fixed in the same pull request: lost parts of a pixel while a section closes, the day buttons for keyboard and screen reader users, and a picked day turning into one prayer in the week view.

## Files changed

- #573: Today's sheet, `fold-slot.js`, `platform/dom.rs`, `app.css`, decision 0082.
- #574: `ui/reports.rs`, `ui/reports/model.rs`, `app.css`, `fold-slot.js`, `platform/dom.rs`, `webkit-layout.cjs`, both `reports.ftl` files, decision 0083.

## Pending

- Nobody has tried either screen on a real iPhone or Android phone.
- On a small phone, a section heading that wraps to two lines can cover part of the row the open count jumps to.
- On hold: #560, #569 and `feature/weights`. No release and no APK until the owner asks.
- Open questions for the owner: whether family watchers see the Quran page, and the wording for «الصلاة على النبي».
