# werdy

werdy tracks daily Islamic deeds and life work for one person and shows clear statistics about them: what was done, half done and missed, counting only the days each deed was due.

## People

**Owner**:
The person whose deeds and marks these are. Only the owner adds deeds and marks them.
_Avoid_: user (too vague), student, child

**Watcher**:
A person who sees another person's sheet and reports. A family watcher, allowed by the owner, reads only. A cohort watcher (a mentor) reads everything of every student in the cohort and writes their deeds and notes, never marks, and never hard deletes (0053). It may also set deed weights and catch up switches (0055). The app shows this role as **Support** (Arabic **دعم**, #167); code and database names keep `watcher`.
_Avoid_: parent (a watcher need not be one), follower, supervisor, teacher

**Share code**:
Retired (#303). A short code the owner used to create to let one watcher in. The server no longer accepts one; a share now starts from a personal code or a watch request.
_Avoid_: invite, link

**Watch request**:
A request, sent to a Google email, to start watching. The owner can ask someone to watch them, or a watcher can ask to watch an owner. Nothing changes until the other person accepts. Declined, cancelled and expired requests just go away.
_Avoid_: invite, invitation, follow request, friend request

**Share**:
The link between one owner and one watcher that lets the watcher see. A share starts from a personal code request or a watch request, once the other person accepts, and ends when the owner revokes it or the watcher stops watching.
_Avoid_: connection, follow, subscription

**Cohort**:
A label on a student, such as "cohort 1", set only by a watcher. A student is in at most one cohort and can not change it. The watchers of a cohort follow every student in it, up to a limit kept as a setting (3 today).
_Avoid_: group (taken by the daily sheet), class, team

**Student**:
The owner of the data when they are in a cohort. Same person as the owner, named this way only where a cohort watcher is involved.
_Avoid_: member, trainee

**Cohort deed**:
A deed a watcher adds once for the whole cohort (or for one student). Each student gets a copy that is locked for them, and later edits reach every copy from that day on. A student who leaves the cohort keeps the copies, unlocked.
_Avoid_: shared deed, assigned deed

## Deeds

**Deed**:
One thing the owner means to do on the days it is due, such as Fajr in the mosque or reading 5 pages of Quran.
_Avoid_: task, habit, item, werd

**Time slot**:
The part of the day a deed belongs to on the sheet: Fajr, morning, Dhuhr, Asr, Maghrib, Isha, night, or any time.
_Avoid_: section, period

**Group**:
A part of the daily sheet for deeds tied to a kind of deed rather than a time, from a fixed list: situational adhkar, Quran, dua, heart and character, knowledge, self review. A deed sits in either a time slot or a group, never both. In Arabic: مجموعة.
_Avoid_: section, category, block

**Category**:
What kind of deed it is, from a fixed list: Prayer, Quran, Adhkar, Fasting, Charity, Study, Family, Health, Work, Other. Used to slice reports, not to order the sheet.
_Avoid_: section, tag

**Schedule**:
The rule that says on which days a deed is due: every day, given weekdays, a Hijri date range (Ramadan, the last ten nights, the first ten days of Dhul Hijjah, Ayyam al Bid), once a week, or when it comes up.
_Avoid_: frequency, recurrence, repeat

**Once a week**:
A schedule for a deed due on one day of each Saturday to Friday week, the day the owner marks it. With no mark by the end of Friday, it is due on Friday and Missed.
_Avoid_: weekly goal, N times a week

**When it comes up**:
A schedule for a deed that applies only when a need arises, such as istikhara. It is due only on a day it has a mark; unmarked, it is never Missed.
_Avoid_: optional, situational, not applicable

**Due**:
A deed is due on a werdy day when its schedule includes that day and the deed already existed that day. For once a week and when it comes up, the marks decide which day that is. Only due deeds count.
_Avoid_: active, scheduled, applicable

**Archived deed**:
A deed that is no longer due from the day it was archived. Its past marks still count in reports for the days it was due.
_Avoid_: deleted, removed, inactive

**Starter set**:
A ready made group of deeds, written by werdy, that fills a new sheet in one tap.
_Avoid_: program, template, pack

**Target**:
An optional amount with a unit that a deed aims for each due day, such as 5 pages or 100 tasbeeh.
_Avoid_: goal, quota, amount

## Adhkar

**Dhikr** (plural adhkar):
One line of an adhkar list, with its own count.
_Avoid_: item (in the words a person reads), zikr

**Adhkar list**:
The morning list or the evening list.
_Avoid_: category (taken by the kind of a deed), set (taken by starter sets)

**Read**:
A dhikr whose count is reached.
_Avoid_: marked, checked (a mark is for deeds)

**The hundreds**:
The optional adhkar said 100 times.
_Avoid_: group (taken by the daily sheet)

## Quran

**Quran log**:
One entry of what a person memorised or revised: pages, a surah or a juz. It is optional. It may fill the matching deed for the day, and it can be undone or deleted.
_Avoid_: session, record (taken by the owner's records), mark (a mark is for deeds)

**Memorised before**:
What a person says they had memorised before werdy. It has no date, fills no deed, and is asked once.
_Avoid_: import (taken by past marks), initial log

**Plan**:
The daily amounts to memorise and to revise, the direction to memorise in, and whether new memorisation is paused. The amounts are the targets of the two deeds.
_Avoid_: goal, schedule (taken by the days a deed is due)

## Days and marks

**werdy day**:
A day that runs from one Fajr to the next, at the owner's location. Qiyam and witr after midnight belong to the day before.
_Avoid_: date, calendar day

**Daily sheet**:
The list of deeds due on one werdy day, in time slots first, then groups, then any time.
_Avoid_: program, checklist, page

**Mark**:
The owner's record of how a due deed went on one werdy day: Done, Partial or Missed. Each mark is worth a fraction from 0 to 1.
_Avoid_: check, tick, status

**Late mark**:
A mark entered more than 2 days after its werdy day. It counts like any mark and carries an "added later" sign.
_Avoid_: backfill, edit

**Sign up window**:
The 90 days before the day a person finished first run. They may fill those days, and a day there counts only once it has a mark (0074).
_Avoid_: backfill period, grace window

**Import**:
Marks brought in at once from a pasted reply in the fixed `WERDY IMPORT 1` format, after a preview and a confirm (0075). It fills the sign up window and the empty boxes from the sign up day through yesterday. An imported mark is a late mark when its day is more than 2 days back.
_Avoid_: sync, restore, upload

**Missed**:
A mark worth 0. A due deed still unmarked when its werdy day ends is Missed. A once a week deed is only Missed this way at the end of Friday, and a when it comes up deed never is.
_Avoid_: failed, skipped

**Partial**:
A mark worth more than 0 and less than 1: the count over the target for a deed with a target, or a fixed half for a deed without one.
_Avoid_: half done, in progress

**In progress**:
The state of the current werdy day until its Fajr ends it. Unmarked deeds on an in progress day are open, not missed.
_Avoid_: pending, incomplete

**Note**:
A short free text note the owner attaches to one werdy day and to the yellow deeds (Partial) it explains, such as "I was ill, so only two pages". A day can have several. Each note has its own excuse credit.
_Avoid_: comment, journal, excuse (the excuse is the credit, not the note)

**Legacy day note**:
A note written before decision 0054. It has no deed list, so it covers every due deed on its day. At most one per day. Its score never changes.
_Avoid_: old note, whole day note

**Excuse credit**:
An optional value the owner gives a note: none, half or full. It lifts each deed the note covers to at least that value; a deed that is Done stays 1. On a legacy day note it lifts every due deed on that day. Where several notes cover one deed, the best credit counts; credits never add up.
_Avoid_: exemption, skip, pardon

**Day boundary**:
The start and end of one werdy day as UTC times. The phone works out the next 7 days (a setting) from its own location and uploads them, so the server can tell when a day is finished. Past the last one the server assumes 24 hour days. Location itself is not uploaded.
_Avoid_: day end, rollover

**Under logged day**:
A finished werdy day with due deeds where fewer than half of them carry a mark (Done, Partial or Missed). A day with any note (a day note or a deed note), with any credit, is never under logged.
_Avoid_: bad day, missed day (Missed is a mark)

**Flag**:
The state of a student with 2 under logged days in a row (the 2 is a setting). It shows on the watcher's dashboard and sends a warning to the watchers and the student. It clears when a later finished day is not under logged.
_Avoid_: alert, strike, red flag

**Prayers score** and **Sunnah score**:
The score (as defined under Reports) over only the five fard prayer deeds, and over only their sunnah deeds. Always shown first, before other deeds, on the cohort dashboard and in a student's stats (0053).
_Avoid_: prayer rate

**Warning**:
The in app message and the push that go out when a student is flagged. Each person turns their own off.
_Avoid_: alert, reminder (reminders are for deeds)

## Reports

**Score**:
For a set of werdy days, the sum of weight times mark fraction over the sum of the weights of the due deeds, as a rounded percentage. Worship and life work deeds are scored together; a report can split the score by category, weighted inside each category.
_Avoid_: points, progress, rate

**Weight**:
How much a deed counts in the score: a whole number from 1 to 5, default 1. A partial mark earns that fraction of the weight. A late mark uses the weight the deed had on its day. A cohort watcher may set it (0055).
_Avoid_: points, importance, priority

**Catch up**:
A mark made on the next werdy day for yesterday's deed, which raises yesterday's fraction by the caught up part times the catch up factor (stored as data, default 0.5). On by default, with a switch per deed. Only the next day counts.
_Avoid_: backfill, makeup, qada (that is a prayer)

## Streaks and badges

**Counted day**:
A finished werdy day on which at least 80% of the due deeds are filled: marked Done, Partial or Missed, or covered by a note with credit. An honest Missed counts (0068).
_Avoid_: good day, done day, kept day (a kept day needs every due deed marked)

**Streak**:
Counted days in a row ending yesterday, plus today once it reaches 80%. One per owner, never per deed.
_Avoid_: chain, run, combo

**Grace day**:
A finished day that does not count but keeps the streak alive, because no grace day was used in the 6 days before it. It adds nothing to the streak.
_Avoid_: freeze, skip, excuse (that is a note's credit)

**Badge**:
A mark of a milestone in the record, such as 7 counted days in a row or a full Ramadan. Seen only by the owner and their watchers. It follows from the record; nothing is awarded by hand.
_Avoid_: achievement, trophy, medal

## Getting werdy

**Web app**:
werdy running in a browser, which a person can also add to the home screen. It is the app itself, not a page about it.
_Avoid_: website, site

**Landing site**:
The public pages about werdy, for sharing and onboarding: a Home page and a Get werdy page in Arabic and English. It links to the web app but is not the app.
_Avoid_: website (ambiguous with the web app), homepage, marketing site

**Get werdy page**:
The landing site page with install steps for each kind of phone and for a computer.
_Avoid_: download page (it covers more than downloads), install page

**Stable release**:
An Android release the owner has tested and marked stable. Every other release is a test build. Only stable releases are offered to people.
_Avoid_: latest (GitHub's label), production build, final
