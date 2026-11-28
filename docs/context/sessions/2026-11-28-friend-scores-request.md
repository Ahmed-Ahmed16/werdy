# 2026-11-28: Friend request for deed scores

## Asked

The owner passed on a friend's feature request in Arabic: a score per deed, half a werd earns half, the rest can be caught up the next day for less credit, and "support" can edit scores. File it as a GitHub issue in English, ask about vague parts, and estimate the effort.

## Found and decided

* The request is mostly weights, parked on 2026-11-04 as #105. Partial fractions already exist (0011, 0040).
* Filed as #214 with the translation, the mapping to current decisions, and an effort table.
* Friend's answers, recorded on #214: catch up earns half credit for now, stored as a setting, not hard coded; next day only; most deeds allow catch up (prayers, Quran, studying, training), a few do not (list unknown, `___`); "support" is the watcher; the score stays a percent; both owner and watcher can set catch up and weights, the watcher has the final say; watcher changes apply at once and the owner sees who made them; two watchers can both edit.
* Conflict flagged: a watcher is read only today (0006, 0033, 0039). Editing weights would be the watcher's first write right and needs a new decision and new row level security rules.
* The owner reopened #105 on 2026-11-28. Decision 0008 still stands until the grilling on #105 ends.

## Files changed

* This note. No code or decision changes.

## Pending

* Resume grilling on #105, starting with Q2 (whole numbers) and Q4 (which weight a late mark uses), one example each. The owner chose to do this later.
* Then write the decision that replaces 0008, the **Score** and **Weight** terms in `CONTEXT.md`, the first tests, and update map #104, which still lists weights as out of scope.
* Get from the friend the deeds that do not allow catch up.

## Second request: cohorts (#215)

The same friend asked for cohorts for the next Al Binaa (البناء) group: support adds deeds (for example Monday and Thursday fasting) to every student at once in a cohort category, and a dashboard shows who keeps logging. Filed as #215 with `needs-info`. It touches decision 0018 (no teacher role or assigning deeds in v1) and 0001 (an Academy link needs written permission). Seven questions wait for the friend, starting with what problem the last cohort had and who support is. Suggested order: the logging dashboard first, then cohorts, then pushed deeds.

Owner's answers, posted on #215: the first cohort had no app and was slow to start tracking; support is our own mentors (two, one leading), not the Academy, so 0001 is not involved; no join code, the watcher sets a cohort label on each student (one cohort per student); the watcher gets full admin rights over the student's data, which replaces "read only" in 0006, 0018, 0033 and 0039; the watcher sees all performance; students who forget to log get flagged; at most 2 watchers per cohort today, stored as data because it will grow. New order: admin rights, cohort label, deeds by cohort and the dashboard. Still open on #215: Q8 to Q11 (what counts as forgot, who gets the warning, can the student change their cohort, can they edit a deed the watcher added).

Q8 to Q11 answered and posted on #215; `needs-info` dropped. A finished day with fewer than half of its due deeds marked is under logged; 2 such days flag the student; the watcher and the student both get warnings in the app and as push notifications, and warnings can be turned off; only the watcher changes a cohort; deeds a watcher added are locked for the student, while the student's own deeds stay editable. Left for design: whether the 2 days must be in a row, who can turn warnings off, and whether an excuse note (0028) clears a day.

Those three were then settled: the 2 days must be in a row, each person turns their own warnings off, and a day with an excuse note does not count as under logged.

The owner also asked for notes per deed (filed as #217, revisits 0028): adding a note opens a picker of that day's deeds that are not Done, the note and credit apply only to the ticked ones, and a deed that turns yellow later prompts the owner to add it to the note. Five questions wait on #217 (what yellow covers, several notes per day, credit per note or per deed, when the prompt shows, how old notes migrate).

#217 answered: a note covers yellow deeds only (Partial, including a Missed deed later caught up); several notes per day; credit per note; the prompt shows right after a deed turns yellow on a day with a note; old notes stay as they are. `needs-info` dropped. With yellow only, a sick day of red deeds gets no credit, unlike 0028 today. The owner chose yellow only for now and parked red as #218.

Badges were raised as a later idea and filed as #216. Decision 0026 rules badges out (riya, streaks becoming the goal), so #216 needs a new reason first.
