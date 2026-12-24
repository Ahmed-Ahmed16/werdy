# How to make werdy's screens better

Research only. No app code changed. Written 2026-12-24.

**What was walked.** The live demo (`?demo`) in Arabic and English, light and dark, at 375 by 812, 320 by 568 and 1280 wide, plus first run and the signed out pages. This ran in a desktop Chrome that pretends to be a phone, not on a real phone. The code was read at commit `f2af0fc`. While this was written, #537, #538 and #539 landed on `main` (typed decimal amounts, and an offer to mark the deed when a list of adhkar is finished). By their changed files they do not move the Today layout measured here. The Quran page and the adhkar screen have approved designs and were left out, except where Today has to make room for them.

**Screenshots** are not in the repo. They are in the research session's scratchpad, folder `ui-shots`. File names are given where a picture carries the point.

**How to read the list.** Best value first. "Value" means how often a person meets the problem, how much it hurts, and how cheap the fix is. Marking happens many times a day, settings almost never. "Judge by" says whether you need to try a prototype first, or whether it is a plain fix.

## The ranked list

| # | Screen | Change | Why it matters to the person | Size | Based on | Judge by |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | Today | Make each adhkar list on the Today card one short row | You open Today to mark. At 375 by 812 only 1 deed row shows. At 320 by 568 none does | medium | Measured: the adhkar card is 227 px tall. [Today](#1-today) | Prototype |
| 2 | Today | Keep "11 left" in the strip that stays at the top. A tap jumps to the first open deed | You always know what is left, and earlier deeds are one tap away | small | Measured: after the jump to the current time, no total is on screen. [Today](#1-today) | Prototype |
| 3 | Today | Stop the date heading from breaking words | The first thing you read each day looks broken on small phones | small | Measured at 320: the weekday splits in two, header 119 to 140 px | Plain fix |
| 4 | Support | Remove the second back arrow on a student's page | Two equal arrows sit one above the other and you must guess | small | Measured in both languages. It is in the code too, not only the demo | Plain fix |
| 5 | Today | Show "done rest" only when 2 or more deeds are open in that time slot | Fewer buttons, and no second button that does what the row's own mark does | small | Measured: 5 of 8 time slots in the demo hold one deed | Prototype |
| 6 | Today | Make a mark feel answered: a pressed look, the short tick of the adhkar screen, and a gentle fold | A tap is felt. The list no longer jumps under your finger | small | Measured: no pressed look anywhere. A finished slot vanishes at once. [All screens](#7-across-all-screens) | Prototype |
| 7 | Reports | Put the answer first: score, change since last time, most missed deed. Streak card moves below the prayer grid | You learn how you did without scrolling | medium | Measured: "most missed" is about 1.2 screens down. [Reports](#2-reports) | Prototype |
| 8 | Reports, dashboard | Darker ink for amber percentages (marks keep their colours) | The big number is faint in light theme | small | Measured: contrast 2.02 to 1, needs 3 to 1 | Plain fix |
| 9 | Starter sets, first run | Each set is a short card. Deed names open on request | New people meet a wall of names on their first screen | small | Measured: picker is 5.5 screens (7.2 in English), first run step 1 is 3.6. [Deeds](#3-my-deeds-the-editor-and-starter-sets) | Prototype |
| 10 | All | Raise text that carries meaning from 13 px to 15 or 16 px, through the type tokens | Easier to read, mostly in Arabic. It costs some height, so try it with change 1 | medium | Measured: 66 of about 100 pieces of text on Today are 13 px | Prototype |
| 11 | My deeds | One or two lines per deed, with a sign that the row opens | Your list is short enough to scan | small | Measured: 11 deeds are 2.8 screens (4.1 at 320) | Prototype |
| 12 | Support | On a student's page, put yesterday's deeds above the statistics | The mentor sees what was done first. The tab is called Sheet, but the sheet is last | small | Seen on the live demo. [Support](#4-support) | Prototype |
| 13 | Settings | Move updates, cache, GitHub and website into an About page | Settings shows only settings | small | Seen: one card with two technical buttons takes half the screen. The approved redesign already lists About | Plain fix |
| 14 | First run | The import step becomes a short question. "Import" opens the full page, "Skip for now" stays | A new person is not met by two screens of form | small | Seen on the live app. [First run](#6-first-run-sign-in-and-import) | Prototype |
| 15 | Today | Show one helper card at a time (install, or reminders) | A new person sees their deeds sooner | small | Seen: both stack above the sheet | Plain fix |
| 16 | Settings | Signed out Notifications: add a sign in button, and show the switches as unavailable | Today it says "sign in" with nothing to tap | small | Seen on the live app. [Settings](#5-settings) | Plain fix |
| 17 | Cohort dashboard | Give the prayer icons in student rows a shape as well as a colour | Some people cannot tell the colours apart | small | Seen: colour is the only signal | Prototype |
| 18 | Reports | In the 30 day grid, make one day column the tap target | Squares of 8 px cannot be hit with a finger | medium | Measured: 181 targets of 8 by 8 px | Prototype |
| 19 | Reports | Year view: do not list months before your first record | 8 rows that say nothing | small | Seen on the live demo | Plain fix |
| 20 | Reports | Fit the period tabs on one row and the date range on one line | The number comes higher | small | Measured: at 320 in English the tabs wrap and no number shows on the first screen | Plain fix |
| 21 | Deed editor | Ask less at once: time of day first, groups behind "Or a group", category tucked away | Adding a deed is quicker | medium | Measured: 25 chips come before "When is it due?" | Prototype |
| 22 | Small fixes | (a) Editor: a heading sits on top of its box border. (b) Dashboard at 320: the floating button covers cards. (c) Locked cohort deeds in My deeds are too faint to read. (d) "System" wraps inside its button. (e) Hijri adjustment: show today's Hijri date as you step. (f) Desktop: limit the width of Settings and Support, and stop the chip strip cutting a chip. (g) Week strip day buttons are 42 px wide, make them 44. (h) Demo students all show "Day times unknown" in red | Each one is small and visible | small each | Seen or measured on the live demo | Plain fixes |
| 23 | Today | A quiet "all done" line when nothing is left | The day has a clear end | small | Seen: all marked shows no message | Plain fix |
| 24 | All | One header shape for every inner page: back in the same place, then the title | You never hunt for back | medium | Seen: 5 header styles. [All screens](#7-across-all-screens) | Prototype |
| 25 | Reports | Fold the long lists of deeds under their headings | A week report is 4.6 screens, a year 5.1 (7 to 7.8 at 320) | medium | Measured | Prototype |

## The three I would do first

1. **Changes 1 and 2 together.** They answer your main question: mark a full day with little scrolling and always know what is left. They also make room before the Quran card arrives. Try them as one prototype.
2. **Change 3.** A cheap fix for something broken that shows every day on small phones.
3. **Change 4.** The other clear bug, and a small change. Do it with change 3.

After those, changes 5 and 6 belong in the same Today prototype.

## 1. Today

**Question:** how does a person mark a full day with the least effort and scrolling, and always know what is left?

**Recommendation.** Keep the sheet as it is: time order, three marks, folding, "done rest" for each time slot. Change what sits around it. Shrink the cards above the sheet so it starts on the first screen. Keep one "left" count in the strip that stays at the top, and let a tap on it jump to the first open deed.

**On our screen today** (`real-today-top-ar-375.jpg`, `real-today-jumped-ar-375.jpg`, `jump-before-slot-dhuhr.jpg`, `jump-after-slot-dhuhr.jpg`):

* Above the first deed row: date header, today card with week strip (107 px), adhkar card (227 px), chip strip, two buttons. At 375 by 812 the first row starts at 666 px and the bottom bar at 740 px, so 1 row shows. At 320 by 568 it starts at 746 px, so none shows. The Quran card of #530 will add to this.
* The app jumps to the current time slot, which helps: 8 rows show (5 at 320). But the date, the "done, partial, left" line and the "only open (11)" button are then all off screen.
* A full day takes 8 taps on "done rest" or 11 taps on rows.
* The adhkar card repeats the morning and evening adhkar rows that are already on the sheet. Linking the two is already planned in #528.
* When the last deed of a slot is marked, the slot folds at once. The next heading lands where your finger was.
* A counted deed opens a row of buttons under it (minus, plus, half, goal). One tap on done still sets the goal. This works well.

Decision 0046 asked for a today card of "one line with a thin progress bar". It has since grown a week strip. Changes 1, 2 and 5 keep the rest of 0046: nothing hides part of the day.

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| The first screen is the list itself. 11 habits show, one line each, with no cards above | [Loop Habit Tracker](https://github.com/iSoron/uhabits/tree/dev/screenshots) | seen in a screenshot | Today should start at the sheet, not at summaries |
| Its check buttons are [48 dp](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/res/values/dimens.xml), and a mark gives a [short buzz](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/java/org/isoron/uhabits/activities/habits/list/views/CheckmarkButton.kt) | Loop Habit Tracker | read in source | Our 44 px mark areas are right. Add a felt answer (change 6) |
| The day's progress is one thin bar above the list. A tap on a habit opens yes, no and skip in place | [Way of Life](https://apps.apple.com/us/app/way-of-life-habit-tracker/id393159800) | seen in a screenshot | Progress can be small and still close to the list |
| Medicines are grouped by time, with one "Log All as Taken" for a group and single buttons below | [Apple Watch Medications](https://support.apple.com/guide/watch/medications-apd3dd24d78b/watchos), and [iPhone](https://support.apple.com/guide/iphone/track-your-medications-iph811670c81/ios) | documented, and seen in a screenshot | "Done rest" for each time slot is the right size. Do not go bigger |
| Finished tasks leave the Today list, and an option brings them back | [Todoist](https://www.todoist.com/help/articles/plan-your-day-with-the-today-view-UVUXaiSs) | documented | Folding finished slots is the same idea. Keep it |
| A target should be at least 24 by 24 px | [WCAG 2.5.8](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html) | documented | Our 44 px marks have room to spare. Do not go below 44 on the sheet |

Also looked at: [Streaks](https://streaksapp.com/) shows each task as a large circle with a ring, up to 24 tasks. It does not fit three marks, so it changes nothing here.

**Skip**

* One button that marks the whole day. One wrong tap would record prayers that did not happen, and the statistics are the product.
* Showing only the current time slot, or hiding partial behind a menu. Both were rejected in 0046 for good reasons.
* A habits by days grid like Loop. It shows history well, but our sheet follows the order of the day.

**Couldn't check:** the Android app, any real phone, and whether an iPhone web page can buzz on a mark.

## 2. Reports

**Question:** what does a person want to know, and is it the first thing they see?

**Recommendation.** A person wants three answers: how did I do, is it better or worse than before, and what am I missing. Show all three at the top of the report. Keep the prayer grid directly under them, then the streak card, then the detail with its lists folded. The streak stays switchable as decision 0068 says; it only moves.

**On our screen today** (`reports-week-ar-light-375.jpg`, `reports-week-en-dark-320.jpg`):

* Before the first number: title, 5 period tabs, a date range on two lines, streak card (also shown on Today), 3 jump buttons. The first number is about 370 px down, and off screen at 320 in English.
* The "most missed" sentence and the change since the last period already exist. They sit about 1.2 screens down, under the five prayer bars.
* The week grid of prayers is clear and is a strength.
* The year view lists 8 empty months. The 30 day grid has squares of 8 px.
* A new person sees "0 days, best 0" and then "no deeds due in this period".

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| The top row is the answer: score, change over a month, change over a year, total. Charts come after | [Loop Habit Tracker](https://github.com/iSoron/uhabits/tree/dev/screenshots) | seen in a screenshot | Score and change go first |
| Each measure says only up or down against a longer span, with advice when down | [Apple Fitness Trends](https://support.apple.com/en-lamr/guide/iphone/iph4c34a8a95/16.0/ios) | documented | One short sentence against the last period is enough. werdy already computes it |
| The calendar of days and the best streaks sit further down | Loop Habit Tracker | seen in a screenshot | The streak card can move below the headline |
| Large text needs 3 to 1 contrast | [WCAG 1.4.3](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html) | documented | Fix the amber percentages (change 8) |
| Headings that open and close reduce scrolling on a page with many parts | [WAI accordion pattern](https://www.w3.org/WAI/ARIA/apg/patterns/accordion/) | documented | Fold the deed lists (change 25) |

Also looked at: [Way of Life](https://apps.apple.com/us/app/way-of-life-habit-tracker/id393159800) shows progress as a pie and bar charts. Our grid with real days says more.

**Skip:** new chart types, ranks, or anything that compares people (decision 0012).

**Couldn't check:** how Apple Screen Time words its weekly change (no official page says), and how a report with a year of real data feels.

## 3. My deeds, the editor and starter sets

**Question:** how does a person find, add and change a deed with the least reading?

**Recommendation.** Make lists short and let details open on request. A starter set card shows its name, the count and one line, with "show deeds" under it. A deed row shows its name and one short line. The editor asks for name, time and due days first.

**On our screen today** (`setpicker-ar-light-375-full.jpg`, `deeds-ar-light-375-full.jpg`, `editor-ar-light-375-full.jpg`):

* Each set card prints every deed name as one paragraph. The two larger Academy levels are each about 2 screens of names. The whole picker is 5.5 screens at 375 and up to 12.7 at 320.
* The add button sits in the middle of a tall card, often off screen from the set's title.
* 11 deeds take 2.8 screens. Each row has 3 or 4 lines of small text and no sign that it opens. Deeds locked by a cohort are very faint.
* The editor shows 10 category chips, 8 time chips and 7 group chips. Time and group are one choice ("a deed lives in one place"), shown as two long rows.

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| A template card is a picture, a name, one line and its type. The name opens its own page | [Todoist templates](https://www.todoist.com/templates) | documented, and seen in a screenshot | A set card needs a name, a count and one line |
| Hide details that only some people need. Do not hide what most people need | [GOV.UK details](https://github.com/alphagov/govuk-design-system/blob/main/src/components/details/index.md) | read in source | Deed names open on request. Name and add button stay visible |
| Editing a habit is one short column of fields, and how often is a single dropdown | [Loop edit screen](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/res/layout/activity_edit_habit.xml) | read in source | Show fewer chips at once |
| Suggested tasks are shown as short names only | [Streaks](https://streaksapp.com/) | seen in a screenshot | Short names invite a pick. Long paragraphs do not |
| The habit list is one line for each habit | [Loop Habit Tracker](https://github.com/iSoron/uhabits/tree/dev/screenshots) | seen in a screenshot | One or two lines for each deed |

**Skip:** search inside the set picker (there are only 16 sets), pictures for sets (more art to make and translate), and a step by step editor (too slow for a small change).

**Couldn't check:** what Todoist shows when you open a template, and whether you use category reports enough to keep category up front.

## 4. Support

**Question:** how does a mentor or friend see at a glance who needs help, and what one person did?

**Recommendation.** Keep the cohort dashboard as it is, with flagged students first. Fix the double back arrow, open a student's page on the day's deeds, and add a shape to the colour in student rows.

**On our screen today** (`dashboard-ar-light-375-full.jpg`, `student-ar-375-full.jpg`):

* A student's page has two back arrows stacked.
* Its Sheet tab shows prayer bars, then a 30 day calendar, and only then yesterday's deeds.
* In student rows the five prayer icons differ by colour only. Our own token rules say colour is never the only signal.
* The dashboard is 2.8 screens. At 320 the "deed for the cohort" button covers the summary cards.
* Every demo student shows "Day times unknown" in red, which reads as a fault.
* The signed out Support page is good: one sentence and one button.

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| Tapping a friend's name shows their numbers for the day | [Apple Activity sharing](https://support.apple.com/guide/watch/share-activity-apd68a69f5c7/watchos) | documented | A student's page should open on the day |
| A teacher opens one student and sees their work with its status, and can filter to missing | [Google Classroom](https://support.google.com/edu/classroom/answer/9157286?hl=en) | documented | The work itself comes first, not the summary of it |
| The class report is one row for each student, sorted by name, with a group filter | [Moodle](https://github.com/moodle/moodle/blob/main/public/report/progress/index.php) | read in source | We already do better: flagged students first. Keep it |
| Colour must not be the only way to tell something | [WCAG 1.4.1](https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html) | documented | Add a shape or letter, without changing any colour |

**Skip:** rebuilding the dashboard as a grid of students by deeds (too wide for a phone, and you like the current one), and any ranking of students.

**Couldn't check:** adding and following someone, share codes, the person sheet, co mentors and a real cohort. All need a real account.

## 5. Settings

**Question:** how does a person find the one setting they came for?

**Recommendation.** Keep the short list of rows. Move everything that is not a setting into an About page, and give each dead end a button.

**On our screen today** (`settings-ar-light-375-full.jpg`, `fresh-settings-p0-ar-375-full.jpg`):

* Below the rows sit a large "app updates and cache" card with a big heading and two technical buttons, then GitHub and website cards. There is no About row.
* Signed out Notifications says to sign in, offers no button, and shows switches that look usable.
* The approved redesign in `docs/design/settings-redesign` already asks for About and for a live Hijri date preview. Neither is on the live app.

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| Keep facts about the app off the settings front page, on their own screen | [Android settings guidance](https://developer.android.com/design/ui/mobile/guides/patterns/settings) | documented | Updates and links go to About |
| When a setting cannot be used, say why and point to the fix | Android settings guidance | documented | Notifications signed out gets a sign in button |
| On wide screens, do not stretch a single column of settings to full width | Android settings guidance | documented | Limit the width on desktop |
| Keep the number of settings small | [Apple guidance](https://developer.apple.com/design/human-interface-guidelines/settings) | documented | Add no new switches in this overhaul |
| Troubleshooting and links are plain rows at the end of the list | [Loop settings](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/res/xml/preferences.xml) | read in source | Rows, not large cards |
| A list of facts is label, value, then a change link | [GOV.UK summary list](https://github.com/alphagov/govuk-design-system/blob/main/src/components/summary-list/index.md) | read in source | A row may show its current value, for example your city |

**Skip:** search in settings (there are fewer than 15 rows), and moving Settings out of the bottom bar (the approved redesign keeps it).

**Couldn't check:** the signed in Account page, sync, and reminders turned on.

## 6. First run, sign in and import

**Question:** how fast can a new person reach a sheet they can mark?

**Recommendation.** Keep the five steps with one question each. Shorten step 1 (change 9). Turn the import step into a short question that opens the full import only if wanted. This keeps decision 0075 (and its update for #504): import is still the last step of setup and can be skipped.

**On our screen today** (`_contact-first.jpg`):

* Step 1 is the long set list: 3.6 screens. The "I am here to support someone" link is a good door.
* Steps 2 to 5 are short and clear, with a progress bar and back.
* After the summary comes an unnumbered import page of about 2 screens: a prompt box, four source choices, a paste box and a file button. Every new person sees it.
* Signing in is one Google button, on Support and on Account.

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| Put off setup that is not needed, and give good defaults | [Apple onboarding guidance](https://developer.apple.com/design/human-interface-guidelines/onboarding) | documented | Import is not needed to start |
| A step people may skip should be easy to find later | Apple onboarding guidance | documented | Keep the Settings entry, and say so on the skip |
| One question for each page, with back and continue | [GOV.UK question pages](https://github.com/alphagov/govuk-design-system/blob/main/src/patterns/question-pages/index.md) | read in source | Our steps already do this. Only import asks many things at once |
| Import is a button inside an account, used when wanted. It shows a preview before anything is saved | [Actual Budget](https://github.com/actualbudget/actual/blob/master/packages/docs/docs/transactions/importing.md) | read in source | Our preview is right. The page only needs to wait for a yes |
| Import lives in the settings list, under its data heading | [Loop settings](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/res/xml/preferences.xml) | read in source | Same as our Settings row |

**Skip:** a welcome tour or tips carousel.

**Couldn't check:** Google sign in itself, and an import with a real reply.

## 7. Across all screens

**Question:** what would make every screen feel like the adhkar screen you like?

**Recommendation.** The adhkar screen (`adhkar-list-ar-375.jpg`) has four habits worth copying: rows split by thin lines instead of boxes, large text, one main button at the bottom that says what is left, and a short tick when you tap. Apply them through tokens, Today first. Add one header shape for inner pages.

**What I measured**

* Text is mostly 13 px. Only a few pieces are 16 px, though `docs/design/tokens.md` says body text is never below 16.
* No pressed look on any button. Mark buttons have a ring on hover, which phones do not have.
* Headers differ: Today, Reports, My deeds, Settings inner pages, the editor and the dashboard each do it their own way.
* Desktop: two panes on Today work well. The chip strip cuts a chip at 1280, and settings rows stretch very wide.
* Empty states mostly explain themselves. No page scrolled sideways. Dark theme passed the contrast check; light theme failed only on amber percentages.

**What I found**

| Finding | Who does it | How I know | For us |
| --- | --- | --- | --- |
| A bottom bar holds 3 to 5 places, each with icon and word | [Material 3](https://m3.material.io/components/navigation-bar/guidelines), [Apple](https://developer.apple.com/design/human-interface-guidelines/tab-bars) | documented | Our bar is right. Add no sixth place for Quran or adhkar |
| Default text on iPhone is 17 pt and the smallest is 11 pt | [Apple typography](https://developer.apple.com/design/human-interface-guidelines/typography) | documented | 13 px is allowed but small for reading (change 10) |
| Keep movement under 300 ms, fast at the start, with a purpose, and off for people who ask for less motion | [Emil Kowalski](https://emilkowal.ski/ui/great-animations) | documented | The fold and tick follow this (change 6) |
| Show the result near the thing you touched. Keep confirm messages for what matters | [Apple feedback guidance](https://developer.apple.com/design/human-interface-guidelines/feedback) | documented | Answer on the mark itself, no pop up message |
| A mark buzzes, and movement can be turned off | Loop Habit Tracker ([code](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/java/org/isoron/uhabits/activities/habits/list/views/CheckmarkButton.kt), [settings](https://github.com/iSoron/uhabits/blob/dev/uhabits-android/src/main/res/xml/preferences.xml)) | read in source | The Android app can buzz |

**Skip:** celebration effects for ordinary marks, swipe gestures for marking (easy to do by accident, and clash with scrolling), and a new colour scheme.

**Couldn't check:** loading and error states (the demo never waits or fails), screen readers, large system text, iPhone Safari and the Home Screen app. Each change still needs the iPhone check in `AGENTS.md` when it is built.

## Leave as it is

* The mark colours, shapes and meanings, and their order (done on the right, missed on the left).
* The 44 px mark areas and the 44 px rows.
* "Done rest" for each time slot with several open deeds, and folding of finished slots.
* The strip of time slots with counts, and the jump to the current time.
* The counted deed buttons and the note sheet.
* The week grid of prayers and the "most missed" sentence (only move it up).
* The streak rules and their kind wording.
* The cohort dashboard's shape, with flagged students first.
* The short list of settings rows, the bottom bar, and the signed out Support and Account pages.
* First run's progress bar and one question for each step.
* The adhkar screen.

## Questions for you

1. Should the Today card always show both adhkar lists (morning and evening), or only the one for the time of day? The #528 design shows the card to everyone, so this is yours to decide.
2. Do you use the week strip on Today to go back to a day? If not, it can go, and change 1 gets easier.
3. Would you accept a few fewer rows on screen in exchange for bigger text? The prototype can show both side by side.

## Next step

One prototype of Today (changes 1, 2, 5, 6 and 10), then one of Reports (changes 7 and 25). The plain fixes can go straight to tickets.
