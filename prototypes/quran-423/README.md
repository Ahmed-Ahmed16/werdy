# PROTOTYPE: Quran tracking screen (issue 423)

Throwaway. It stays on the `prototype/quran-423` branch and is not merged.

Open `index.html` by double clicking it. The dashed box at the top switches language, theme, sample data and the teacher view. The bar at the bottom (or the left and right arrow keys) switches the variant. The same choices work in the address: `?variant=B&lang=en&theme=dark&state=near&role=teacher`. Nothing is saved.

## The question

What is the fastest honest way for one person to log "memorised X" or "revised Y" on a phone, and see progress over 604 pages?

## Recommendation

Build variant A as the screen: two cards, "next to memorise" and "next to revise", each logged with one tap and one confirm. Under it, take variant B's juz rows that open into page cells as the progress view and as the way to log something else. For memorisation from before werdy, offer "from An Naas back to surah X" first, then tapping juz, surahs and pages for the rest.

Why: most days a person does what the plan says, so that path is two taps (the button, then Confirm). The same log takes four taps in B (juz, page, verb, Confirm) and more in C's form. B's map is the best picture of 604 pages, but it is a poor front door: 30 rows do not fit on one phone screen.

## Research

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| The first screen is today's plan, with one card and one button for each kind of work. Due work is split into new and review | [Quran Pomodoro](https://apps.apple.com/us/app/quran-pomodoro/id6782597092), [Anki](https://docs.ankiweb.net/studying.html) | Seen in a screenshot; documented | Variant A. A card for new memorisation and a card for revision |
| The whole mushaf is a juz list that opens into a grid of pages, coloured by how fresh each page is | [Quran Pomodoro](https://apps.apple.com/us/app/quran-pomodoro/id6782597092) | Seen in a screenshot | Variant B. Colour by days since the last revision, because "memorised" alone hides what needs work |
| Memorise and review are separate actions, each with a range and an amount per session. Reverse order is supported | [Tarteel goals](https://support.tarteel.ai/en/articles/12782033-how-do-i-use-the-goals-feature) | Documented | One daily amount for each, and a direction setting |
| Memorisation from before is entered by picking juz or surahs, and goes straight to revision | [Quran Hifz: Memorization Plan](https://apps.apple.com/app/id6797550498), [Haafidh](https://apps.apple.com/app/id1571078630) | Documented (store listings) | A one time setup that is not dated and fills no deed |
| Every unit of the whole Quran is listed on one long page, each as a button (measured 48 by 34 px) | [Zikr uz Zikr](https://noureddin.github.io/zz/), open source, Apache 2.0 | Measured | Do not list 604 targets at once. Open one juz at a time, so cells stay large (measured 62 by 48 px at 390 px) |
| Targets of 44 by 44 px; a grid of many buttons should be one tab stop with arrow keys | [WCAG target size](https://www.w3.org/WAI/WCAG22/Understanding/target-size-enhanced.html), [WAI ARIA grid](https://www.w3.org/WAI/ARIA/apg/patterns/grid/) | Documented | Buttons are at least 44 px. The arrow key grid is for the real build; the prototype does not have it |

**Skip:** streaks (werdy has its own), recitation detection by microphone, rating every ayah to schedule reviews, and a session timer. Each asks for more work than the question allows.

**Couldn't check:** no native app was installed or used, so the Quran apps are known only from their store listings, screenshots and help pages. Tarteel's memorisation tracker screen is not described on its help page. No motion was measured.

## The variants

* **A, Today first:** the plan is the screen; one tap and a confirm logs it; "log something else" opens a form; progress sits below.
* **B, Mushaf map:** the 30 juz are the screen; open one, pick pages (or half of one), surahs or the whole juz, then say memorised or revised. It shows the plan against what is done but has no one tap button for it.
* **C, Log book:** a form that is always open (verb, unit, which), with today's deeds, a history and a surah or juz ledger under it.

## What the prototype assumes

* A log saves only after the confirm. The confirm shows which deed it fills and the count before and after. "Quran reading" is an extra box, unticked.
* Revision order: the pages revised longest ago come first, then mushaf order.
* Half a page is half of the ayahs on that page, not half of the printed lines.
* A new portion follows the chosen direction surah by surah, and reads forward inside a surah.
* Revising pages that are not marked memorised does not add them to progress. The confirm says so.
* The teacher view hides every action. `CONTEXT.md` calls this role Support and says to avoid "teacher", so the banner names both.
* The sample data in "part way" and "nearly complete" is made up.

## Two facts from the code that the spec must deal with

* A deed count is a whole number (`u32` in `werdy-core`), so half a page cannot be stored today.
* In the starter set, "New memorisation" and "Review what I memorised" have no target, so they are marked done, partial or missed and hold no page count.

## Data

Surah names, ayah counts, juz starts and page starts come from [Tanzil Quran Metadata 1.0](https://tanzil.net/docs/quran_metadata) (`quran-data.xml`), copyright 2008 to 2009 Tanzil.info, licence CC BY. Pages are those of the Medina (Madani) mushaf, 604 pages. No Quran text is included. Anything built from this must credit Tanzil.

Checked at the source and again when the page loads (see "State" at the bottom of the screen): 114 surahs, 30 juz, 604 pages, 6236 ayahs, juz and page starts strictly rising, and a checksum of the copied numbers and names that matches the values read from the file.

## Questions for the owner

1. Half a page: should a deed count hold half pages? Recommendation: yes, or half a page can never fill a deed.
2. Should the daily plan amount become the target of "New memorisation" and "Review", so reaching it marks done and less marks partial? Recommendation: yes.
3. Should memorising or revising also count as "Quran reading"? Recommendation: keep it as an unticked box.
4. Revision order: oldest first (as here), or a fixed cycle through the mushaf in order?
5. Is half a page by ayah count good enough, or must it follow the printed lines (which needs another data source)?

## Not verified

Real iOS Safari and the Home Screen web app. The layout was checked in the desktop app's browser at 390 px and 1280 px only.
