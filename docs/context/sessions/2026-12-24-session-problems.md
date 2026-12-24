# Problems from the 0.9.0 to 0.9.5 session (2026-12-23 and 24)

The owner asked for every problem of this session in one place. A separate session reads this file, adds the problems of other sessions, and runs the pstack `/correct` skill on them, so the same mistake cannot happen again.

`/correct` works on **classes**: a mistake that happened at least twice. It fixes each at the highest level that works: 1 architecture, 2 types or a lint, 3 a test, 4 docs. The "Idea" lines below are candidates, not decisions.

## A. Mistakes in the code

### A1. A stale writer replaces newer data (5 times)
| Where | What happened |
| --- | --- |
| #525 (#411) | An editor left open saved the whole deed over newer edits |
| #533 | A short storage failure dropped or overwrote the adhkar counts |
| #541, P1 | An idle window brought back a deleted Quran log, because it handed the merge every log and not only its own changes |
| #548, P2 | An open question could erase a newer answer from another device |
| #551 | An account switch found while reading wrote the old account's answer into the new account |

Reviews found the #533, #541 and #548 cases, not the first tests. Still open: #526.
Idea (level 1): one way to save that needs what the screen opened with and returns saved, changed or not saved, as `save_memorised_before` now does. Make the direct writes private.

### A2. Tests that stay green when the code is wrong (4 times)
* #547: the `first_marked` rule could be deleted and every test passed.
* #547: the style test checked that a CSS line exists. The tabs still took two rows at 360px.
* #549: the test builds its own small page and never renders the web only `WebReminderSettings`.
* #541: the first tests covered two devices, but not an idle window with a fast phone clock.

Idea (levels 2 and 3): measure layout in the browser job, and ask for one "remove the rule, see it fail" proof per new rule.

### A3. Layout checked only at 320 and 375 (2 times)
* #547: 360px, a very common Android width, was missed.
* At 200% text the bottom bar labels are cut, and at 320 by 568 a sticky heading covers a deed row. Both still open.

Idea (level 3): one browser test that opens each screen at 320, 360, 375 and 412 in both languages and fails on wrapping tabs, cut words or sideways scroll.

### A4. Focus or scroll jumps after closing something (2 times)
* #539: closing an adhkar counter after Fajr went to the top of the list.
* #548: focus could jump to the Quran deed much later.

Idea (level 1): one helper that owns "return to where I was".

### A5. Small text where it carries meaning (2 times)
* The UI research counted 66 of about 100 pieces of text on Today at 13px.
* #547 then made the date range 13px to save a line. It went back to 15px.

Idea (level 2): a style check that allows the small sizes only on a named list of selectors.

### A6. Older bugs found on the way, still open
#526 stale edits left over, #540 wrong "entered late", #542 storage size of Quran logs, #550 update check stuck on "Checking".

## B. Mistakes in how the agents worked

### B1. The owner had to correct the scope (4 times)
* Gradings and sources were added to the adhkar text. His words: "That's not your job."
* The star was built, moved, then removed: three rounds over the spec, the text file and the prototype.
* The adhkar page was called done while آية الكرسي and المعوذات showed only their names, and while 20 items had to be checked by hand.
* 0.9.0 was tagged and published before he said that the adhkar and Quran pages should be in it.

Idea: before a page is called done, open it as its user and do the whole task once. Ask before every tag.

### B2. Claims that were not checked (2 times)
* "The Today prototype is already started." It was not.
* "A tap or another tab cannot lose a log." The review showed that it could.

Idea (level 4): say "I read" or "I ran" with each claim, and nothing without one of them.

### B3. Too much usage for the result
* The 5 hour limit stopped the work three times, and the Quran page was still not finished.
* The helper agents reported at least 4.4 million tokens in total. Most ran at high effort, and the big ones reported 250 to 360 thousand tokens each.
* Causes seen: many small tickets with a full round each, 76 and 96 screenshots for one change, second review passes, two models reviewing, and long status messages.

What helped at the end: tickets 6 and 7 built as one pull request, one review, a short list of screens to check.

### B4. The agent took over the owner's browser pane
An agent tested in the pane he was using. Rule since then: agents use their own headless browser.

### B5. The review rule allowed another model
The debate review used Codex, and the owner wants only Claude. Fixed in #543. The main checkout still has the old rules, see C2.

## C. The computer and the tools

### C1. One test always fails on this PC
`theme_color_sync_covers_every_palette_and_manual_theme` fails here and passes on GitHub, so every agent had to explain a red run. Likely cause, not proven by a fix yet: git writes `tokens.css` with Windows line endings (`core.autocrlf` is true) and the test looks for `{\n  --bg`.
Idea (level 1): a `.gitattributes` with `eol=lf`.

### C2. The main checkout cannot update
`skills-lock.json` has uncommitted changes, so `D:\werdy` stays at 74bbe4c and still loads the old `CLAUDE.md`. The owner decides whether to commit or drop them.

### C3. Build folders filled the drive
Three build folders took about 60 GB. #544 halved a fresh one. `cargo clean` stopped partway once, and Windows locked empty worktree folders, so the owner had to delete them himself.
Idea (level 1): one shared build folder, or `cargo xtask clean merged` in the merge step.

### C4. Small traps that cost a retry
| Trap | Way out |
| --- | --- |
| Git Bash changes `git show origin/main:.claude/...` | `export MSYS_NO_PATHCONV=1` |
| Python cannot print Arabic on Windows | `python -X utf8` |
| Auto mode gives no answer after a `cd` in an earlier call | Put the full path in the same command |
| A new browser tab is blank | `navigate` before anything else |
