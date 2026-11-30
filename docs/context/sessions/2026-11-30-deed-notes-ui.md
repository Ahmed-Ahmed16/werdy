# 2026-11-30: making notes per deed visible

## Asked

The orchestrator session asked for this. The owner could not find notes per deed in the app after #255, #257 and #258 were merged. Find the cause, add clear ways in from the daily sheet, restyle the day notes list, the note picker, the warning banner and the locked deed line to match the design mockups, and fix two P2 follow ups (#258 prompt not cleared, #257 Support draft lost on a cursor conflict).

## Found

The only way in was a small "ملاحظة" text button in the day header. It opened an editor whose deed list was empty, with Save turned off, unless a deed was already yellow. Deed rows had no note control. The yellow prompt only appears when the day already has a note.

## Done (PR #265)

* A yellow deed row has a note button. It opens that deed's note, or a new note with the deed chosen.
* The header note button is a pill with an icon and the day's note count. It always opens the day notes list.
* The list shows note cards, a hint for each yellow deed with no note, and a short how to when no deed is yellow.
* The picker, the editor labels, the warning banner (CSS only) and the locked line follow the mockups.
* #258: the prompt clears on day or screen change and shows only for the viewed day on the sheet.
* #257: Support's typed deed note stays in `LiveCohorts.note_draft` until the save lands. After a conflict, Support can continue or discard it.

Decisions: "عمل / أعمال" wording kept; credit labels left to the Arabic audit; no icon in the warning banner, to stay out of `flag_warnings.rs`.

## Pending

* Not checked on screen: light theme, wide layout, Android, the warning banner, the locked row, and Support's draft after a real 409.
* `cargo xtask gates` step 3 hit a Windows file lock on the werdy-sync test binary. The same tests pass when run alone. CI decides.
