## The daily sheet.

sheet-date = { $weekday }, { $day } { $month } { $year }
sheet-hijri-date = { $day } { $month } { $year } AH
sheet-hijri-unavailable = Hijri date unavailable
hijri-month-1 = Muharram
hijri-month-2 = Safar
hijri-month-3 = Rabi al Awwal
hijri-month-4 = Rabi al Thani
hijri-month-5 = Jumada al Ula
hijri-month-6 = Jumada al Akhira
hijri-month-7 = Rajab
hijri-month-8 = Shaban
hijri-month-9 = Ramadan
hijri-month-10 = Shawwal
hijri-month-11 = Dhul Qadah
hijri-month-12 = Dhul Hijjah
sheet-previous-day = Previous day
sheet-next-day = Next day
sheet-back-to-today = Back to today
sheet-empty = No deeds are due on this day.
sheet-day-clear = Nothing left for today.

summary-title-today = Today so far
summary-title-past = This day
summary-in-progress = Today is not over yet, so it has no percent until it ends.
summary-score = Score: { $percent }%
summary-score-error = Score unavailable.
summary-line-today = { $done } done · { $partial } partial · { $last } open
summary-line-past = { $done } done · { $partial } partial · { $last } missed

slot-fajr = Fajr
slot-morning = Morning
slot-dhuhr = Dhuhr
slot-asr = Asr
slot-maghrib = Maghrib
slot-isha = Isha
slot-night = Night
slot-any_time = Any time
group-situational_adhkar = Situational adhkar
group-jumuah = Jumuah
group-quran = Quran
group-dua = Dua
group-heart_and_character = Heart and character
group-knowledge = Knowledge
group-self_review = Self review
slot-count = { $marked } of { $total }
slot-chip-name = { $slot }
slot-chip-fraction = { $marked }/{ $total }
slot-chip-label = { $slot }, { $marked } of { $total } marked
slot-done-rest = Done rest
slot-done-rest-label = Mark remaining deeds in { $slot } as done
sheet-slots = Slots of the day
sheet-fold-all = Fold all
sheet-open-all = Open all
sheet-open-only = Only open ({ $count })
sheet-left = { $count } open
sheet-left-label = { $count } open. Go to the first one.
sheet-unmarked-only = Showing deeds with no mark yet.
sheet-unmarked-none = Every deed today has a mark.
sheet-show-all = Show all

mark-done = Done
mark-partial = Partial
mark-missed = Missed
mark-added-later = Added later
sheet-this-week = This week
sheet-when-it-comes-up = When it comes up
count-progress = { $count } of { $target }
count-edit = Enter count
count-empty = #
count-goal = Goal { $target }
count-invalid = Enter a whole number from 0 to { $max }.
count-invalid-decimal = Enter a number from 0 to { $max }, with up to two decimal places.
count-step-minus-10 = Decrease count by 10
count-step-minus-1 = Decrease count by 1
count-step-plus-1 = Increase count by 1
count-step-plus-10 = Increase count by 10
count-preset-half = Half
count-preset-half-label = Set count to half, { $count }
count-preset-goal = Goal
count-preset-goal-label = Set count to goal, { $count }

note-button = Note
note-sign = Note on this day
note-sign-symbol = ✎
note-title = Day note
note-close = Close note
note-text-label = What happened this day?
note-credit-label = Excuse credit
note-credit-none = None
note-credit-half = Half
note-credit-full = Full
note-credit-none-explain = The score stays as marked. This note helps you remember.
note-credit-half-explain = Each due deed counts for at least half.
note-credit-full-explain = Each due deed counts in full.
note-empty-error = Write a note or choose a credit.
note-length-error = Note is too long. Shorten it before saving.
note-save-error = Could not save note.
note-date-error = Cannot change a note for this day.
note-save = Save
note-cancel = Cancel
note-delete = Delete note
note-list-title = Notes on this day
note-edit-legacy = Edit day note
note-edit = Edit note
note-add = Add note
note-cover-deeds = Choose deeds for this note
note-no-yellow = No deeds are marked partial on this day.
note-pick-yellow-error = Choose at least one eligible deed.
note-deed-credit-half = Each selected deed counts for at least half.
note-deed-credit-full = Each selected deed counts in full.
note-prompt-title = Add { $deed } to a note?
note-prompt-choose = Choose which note should cover this deed.
note-prompt-choose-button = Choose note
note-prompt-add = Add to this note
note-prompt-no = No, keep the mark
note-hijri-day = { $weekday } { $hijri }
note-prompt-new = New note for this deed
note-list-subtitle = { $date } · { $notes }
note-count =
    { $count ->
        [0] No notes
        [one] 1 note
       *[other] { $count } notes
    }
note-card-title = Note { $number }
note-credit-pill = Excuse: { $credit }
note-empty = No notes on this day yet.
note-yellow-hint = “{ $deed }” is partial and has no note yet.
note-yellow-hint-add = Add a note
note-how-to = Mark a deed partial (yellow) to write a note for it. A note can give it excuse credit.
note-new = New note
note-new-title = New note
note-edit-title = Edit note
note-pick-legend = Which deeds?
note-pick-help = Only partial (yellow) deeds show here. Choose one or more. Each note has its own excuse.
note-in-note = In note { $number }
note-reason-label = Reason
note-deed-credit-legend = How much does the excuse count?
note-save-deeds =
    { $count ->
        [0] Save note
        [one] Save note for 1 deed
       *[other] Save note for { $count } deeds
    }
deed-note-add = Add a note for { $deed }
deed-note-open = Note for { $deed }
deed-noted = Has a note
sheet-welcome-back = Welcome back. Pick up where you are today.
sheet-saying-source = Source: { $source }
sheet-saying = { $text }
sheet-milestone =
    { $days ->
        [one] You kept a record on { $days } day. Thank you for coming back to it.
       *[other] You kept a record on { $days } days. Thank you for coming back to it.
    }
sheet-milestone-chip =
    { $days ->
        [one] { $days } day kept
       *[other] { $days } days kept
    }
sheet-dismiss-milestone = Dismiss
consistency-line =
    { $due ->
        [one] Done on { $done } of the last { $due } due day.
       *[other] Done on { $done } of the last { $due } due days.
    }
consistency-no-due = No finished due days yet.
summary-last-week = Last 7 days
summary-open-reports = Full report
weekday-short-monday = Mon
weekday-short-tuesday = Tue
weekday-short-wednesday = Wed
weekday-short-thursday = Thu
weekday-short-friday = Fri
weekday-short-saturday = Sat
weekday-short-sunday = Sun
week-ribbon-day-score = { $weekday } { $day }, { $percent }%
week-ribbon-day-open = { $weekday } { $day }, no score
week-ribbon-today = Today, { $weekday } { $day }
