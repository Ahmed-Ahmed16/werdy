# PROTOTYPE: the adhkar screen (issue 173)

Throwaway code on the branch `prototype/adhkar-173`. It stays off `main`.

Open `index.html` by double click. Switch variants with the arrows at the bottom, or with `?variant=A`, `B` or `C`. The gear opens the state switch (fresh, half way, half way through a 100, one tap left, finished), the already marked deed, language, theme, digits and the place of the hundreds. Progress lives in memory, so a reload starts over.

## The question

What is the calmest and quickest way to read the morning and evening adhkar on a phone, one handed, with counts of 1, 3, 4, 7, 10 and 100, without losing the place or miscounting?

## Recommendation

Build variant C: a checklist, with a full screen "tap anywhere" counter behind each line. The owner tried the prototype and picked it.

* The circle beside a line marks the **whole** dhikr from the list, counted ones and hundreds included. Tapping it again takes the mark off and brings back the count from before. One undo reverses one whole check.
* Tapping the text opens the counter. The whole screen counts, the number stops at the target, and a ring of beads shows the count. Above ten, one bead stands for ten.
* After the target it moves on by itself after 0.7 seconds and ignores taps during that pause, so a tap never spills into the next dhikr.
* Undo is always on screen.
* The circle is 56px with a 16px gap from the text, so opening a dhikr does not check it by mistake.

The research below pointed to one dhikr per screen (variant A) as the safest against miscounting. C keeps that counter and adds the overview and the quick check, which is what the owner wants. Its weak point is a small phone (320 by 568), where the text above the ring has about 175px, so long adhkar need a scroll.

## Variants

* **A, one at a time:** one dhikr fills the screen, a big count button sits under the thumb, a strip of segments shows the place.
* **B, reading page:** all texts on one scroll, finished ones fold away, one docked counter follows the highlighted dhikr.
* **C, checklist then tap (lead, the default):** a list you can check from outside, and a tap anywhere counter for those who want to count.

The list check is in C only. A and B still count tap by tap.

## Research

Done before the owner picked a variant. References were only looked at. Nothing was copied from them: no text, code or assets.

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| A counter at the bottom of each card scrolls out of reach. Wird's morning list is 24 cards and 20,732px tall at 375 by 812, one card is 1,533px, and the counter is an 80 by 48 button at its end | [Wird](https://wird.open-waqf.org), [remembrances](https://omarso7.github.io/remembrances/) | Measured | Keep the counter in one fixed place under the thumb |
| Big counts get a full screen that counts on a tap anywhere | Wird focus mode (only for the 100s), [Adhkar App](https://apps.apple.com/us/app/adhkar-app/id1390285484), [a knitting row counter](https://apps.apple.com/us/app/rows-stitches-row-counter/id6778170499) | Measured and read in source; the two apps documented in their listings | Use it for every counted dhikr |
| Mistakes are hard to take back. Wird has a reset per card and no undo in focus mode, remembrances has only a reset. The row counter has shake to undo and asks before lowering a count | Wird, remembrances, the row counter | Measured, read in source, documented | A visible Undo that reverses the last step |
| Wird stops at the target but stays on the card. remembrances counts past the target | [Wird source](https://github.com/open-waqf/wird), [remembrances source](https://github.com/omarso7/remembrances) | Measured, read in source | Stop at the target, then move on |
| Count when the finger lifts, so a drag or a changed mind does not count. Announce the new count without moving focus. Space and Enter work a button | [WCAG 2.5.2](https://www.w3.org/WAI/WCAG22/Understanding/pointer-cancellation.html), [WCAG 4.1.3](https://www.w3.org/WAI/WCAG22/Understanding/status-messages.html), [APG button](https://www.w3.org/WAI/ARIA/apg/patterns/button/) | Documented | Plain buttons and click events, one polite live region |
| Safari has no vibration. Screen wake lock works in Home Screen web apps from iOS 18.4 | [MDN compatibility data](https://github.com/mdn/browser-compat-data/blob/main/api/Navigator.json) | Documented | Show every count on screen and never rely on a buzz. Keep the screen awake while counting |

Wird is under the PolyForm Noncommercial licence and remembrances has no licence file, so both were read for behaviour only.

**Skip:** share, copy and favourite buttons on every line (noise beside religious text), translation and transliteration (none were given to us), celebration animation, a digital counter typeface, weekly progress rings.

**Couldn't check:** Adhkar App and the row counter were not run, only their listings read. Nothing was tried on a real iPhone, so touch feel, momentum scroll against tapping, safe areas, the Home Screen web app and VoiceOver are untested. No person has been timed reading with any variant. The prototype loads no font files, so it uses the system Arabic font unless IBM Plex Sans Arabic is installed; line height and clipping need a look with the app's own font.

## How the owner's decisions show up

* A full screen of its own, morning and evening only, no custom dhikr. Opened from the adhkar card on Today or from the deed row. No new item in the bottom bar.
* Finishing offers one button to mark the matching deed. Nothing is marked silently, and nothing is unmarked.
* **The hundreds are optional.** Progress, finishing and the offer count only the other adhkar. The group sits at the end, after the offer, or at the start with a skip link. Moving on by itself never leads from the adhkar into the group. A half done hundred is kept. A `required` flag on the group is `false`; nothing else is built around it.
* **Ayat al Kursi** (once) and **the Mu'awwidhat** (3 times) are two lines. Both show the name only, with a note that the full text is still to be added.
* The two lines printed as 10 times stay in the main list.
* **Tashkil toggle** beside the text size, in every variant. **On by default:** that is the text as printed, the marks help a reader say it correctly, and hiding them is a personal choice. The plain form is made in code by removing U+064B to U+0652, U+0670 and tatweel U+0640. Letters and hamza stay. There is one text per dhikr in the data. Some lines carry few or no marks, so the toggle changes little on them.

Morning has 21 counted adhkar and 3 optional hundreds. Evening has 19 and 3.

## The text

It is a draft that the owner has not proofread, and the screen says so. No hadith source is given, so none is shown.

* The adhkar and counts come from `docs/context/adhkar-texts.md`, copied by script, byte for byte.
* The three hundreds come from the owner's message of 2026-12-24, not from the pictures. Please check the spelling fixes: the space in «وبحمده», the hamza in «إله إلا», «على» and «شيء».
* «الصلاة على النبي» is the name of a dhikr, not its wording. The screen says so.
* «سبحان الله وبحمده» replaces the morning only first line and keeps its star in the morning.

## What the real app should keep as data

The owner wants feedback after release to be a data change.

* Each dhikr: a stable key (not its position), Arabic text, count, star, and whether it is only a name or still missing its text.
* Each category: order, the deed keys it can mark (`morning_adhkar` and `lv_morning_adhkar`, the same for evening), and the legend.
* The group: its members, position, stars per category and the `required` flag.
* Settings: move on by itself and its pause, bead group size, from which count the reading area counts, text sizes, tashkil default, digits.
* Labels in the locale files. Colours, sizes, line height, bead and ring sizes in tokens.
* Progress, kept on the phone per person, werdy day, category and dhikr key: the count, and the count from before a check so unchecking can restore it.

## Not in this prototype

Saving progress, the Fajr day change, choosing between two matching deeds, a deed already marked partial or missed, and keeping the screen awake.

## Questions for the owner

1. Do the hundred tahlil and the hundred salawat replace the two lines printed as 10 times, or do you keep both?
2. For «الصلاة على النبي», should the line stay a name, or do you want to give the wording to show?
3. Only «سبحان الله وبحمده» in the morning has a star in the group. Should it, or the other two, have one in the evening or the morning as well?
4. You uncheck a dhikr that you counted to the end. It goes back to 0, and Undo brings it back. Is that right?
5. With the starred filter on, finishing the starred ones still offers to mark the deed and says how many were not read. Should it?
6. Where should the full text of Ayat al Kursi and the Mu'awwidhat come from, and which surahs does the line cover?
