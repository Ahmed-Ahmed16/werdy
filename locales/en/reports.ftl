reports-title = Reports
reports-periods = Report period
reports-three-days = 3 days
reports-week = Week
reports-month = 30 days
reports-six-months = 6 months
reports-year = Year
reports-previous = Previous period
reports-next = Next period
reports-range = { $startDay } { $startMonth } { $startYear } to { $endDay } { $endMonth } { $endYear }
reports-range-one-year = { $startDay } { $startMonth } to { $endDay } { $endMonth } { $endYear }
reports-until-yesterday = Up to yesterday
reports-lead-missed = Most missed: { $deed }.
reports-lead-all-done = All due deeds were done.
reports-due-deeds =
    { $due ->
        [one] { $due } due deed
       *[other] { $due } due deeds
    }
reports-cell-due-deeds = { reports-due-deeds }
reports-due-days =
    { $due ->
        [one] { $due } due day
       *[other] { $due } due days
    }
reports-missed-due-days =
    { $days ->
        [one] { $days } due day not done
       *[other] { $days } due days not done
    }
reports-score-due = Out of { reports-due-deeds }
reports-percent = { "\u2068" }{ $percent }%{ "\u2069" }
reports-previous-empty = No deeds were due in the previous period.
reports-previous-unavailable = Could not calculate the previous period.
reports-series = Days and months
reports-today = Today, in progress
reports-today-short = Today
reports-today-counts = { $done } done, { $partial } partial, { $open } open, { $missed } missed
reports-open-today = Open Today
reports-category = By category
reports-missed-days = { reports-missed-due-days }
reports-deed-due = Out of { reports-due-days }
reports-category-due = Out of { reports-due-deeds }
reports-cell-due = { reports-cell-due-deeds }
reports-not-due = Not due in this period, so not counted
reports-empty = No deeds were due in this period. Open Today to see what is due now.
reports-error = Could not calculate this report.
reports-no-score = No deeds due
reports-day-value = { $day } { $month }: { $percent }%, out of { reports-due-deeds }
reports-month-value = { $month } { $year }: { $percent }%, out of { reports-due-deeds }
reports-day-no-due = { $day } { $month }: no deeds due
reports-month-no-due = { $month } { $year }: no deeds due
reports-history-day = { $day } { $month }
reports-history-label = { $date }: { $mark }
reports-detail-label = { $base } · { $detail }
reports-history-done = Done
reports-history-partial = Partial
reports-history-missed = Missed
reports-history-unmarked = Not marked
reports-note = Day note
reports-note-sign = ✎
reports-late-sign = *
reports-unknown-deed = Deleted deed
category-prayer = Prayer
category-quran = Quran
category-adhkar = Adhkar
category-fasting = Fasting
category-charity = Charity
category-study = Study
category-family = Family
category-health = Health
category-work = Work
category-other = Other
reports-change-up = Up { $points } from the previous period ({ $percent }%)
reports-change-down = Down { $points } from the previous period ({ $percent }%)
reports-change-same = Same as the previous period ({ $percent }%)
reports-legend-good = { $percent }% or more
reports-legend-mid = { $low }% to under { $high }%
reports-legend-low = Under { $percent }%
reports-show-numbers = Show the numbers
reports-ranked = Strongest and weakest
reports-by-slot = Deeds by prayer time
reports-slot-weakest = Weakest
reports-by-habit = Habits across the prayers
habit-opening-takbir = Opening takbir
habit-rawatib = Regular sunnah prayers
habit-dua-between = Dua between adhan and iqama
reports-weakest = Needs attention
reports-strongest = Strongest
reports-none-weak = Every due deed was done in full.
reports-prayers = The five prayers
reports-prayers-by-day = One column per day, { $range }
reports-prayers-by-week = One column per week, { $range }
reports-prayers-by-month = One column per month, { $range }
reports-prayers-share-cell = A cell's colour is how much of that prayer you kept in that week or month. The number above a column is the month.
reports-sunnah = The regular sunnah
reports-sunnah-title = Sunnah
reports-nothing-logged = Nothing marked yet
reports-nothing-logged-hint = Nothing is marked in this period yet. Mark today's deeds to start your numbers.
reports-history-before = Before your first mark
reports-split-done = Done
reports-split-partial = Partial
reports-split-alone = Alone
reports-split-missed = Missed
reports-split-not-logged = Not marked yet
reports-split-part = { $part } { $percent }
reports-rest = The rest of your deeds
reports-times =
    { $count ->
        [one] once
       *[other] { $count } times
    }
reports-not-logged-count = Not marked yet: { $count }
reports-prayers-missed-total =
    { $count ->
        [one] 1 prayer missed or not marked in this period
       *[other] { $count } prayers missed or not marked in this period
    }
reports-prayer-missed = Missed { $count }
reports-prayer-none-missed = None missed
reports-prayer-first = First congregation
reports-prayer-later = Congregation, not the first
reports-prayer-alone = Alone
reports-history-not-due = Not due
reports-legend-sign = Note or late mark
reports-contents = Report sections
reports-prayer-section = Prayers
reports-overview = Overview
reports-deeds = Deeds
reports-open-day = Open this day
reports-answer = Your score
reports-day-before = Previous day
reports-day-after = Next day
reports-close-day = Close day details
reports-day-strip-label = Selected day details
reports-prayer-status = { $prayer }: { $status }
reports-on-time-title = Logged on time
reports-on-time-share = { $percent }% of marks with known timing were logged on their own day
reports-on-time-counts = Same day: { $same } · Next day: { $next } · 2 days or more: { $later }
reports-on-time-unknown = Timing unknown: { $unknown }
reports-on-time-note = A separate figure. It does not change your score.
tracker-open = Printable tracker
tracker-help = A page with every deed of this period by day, ready to print or save as a PDF.
tracker-title = werdy tracker
tracker-print = Print or save as PDF
tracker-close = Close
tracker-deed = Deed
tracker-empty = No deeds were on the sheet in this period.
tracker-legend = ✓ done, ½ partly done, ✗ missed, ○ covered by a note. A shaded square was not counted that day.
tracker-cell-off = Not on the sheet
tracker-cell-open = No mark
tracker-cell-done = Done
tracker-cell-partial = Partly done
tracker-cell-missed = Missed
tracker-cell-excused = Covered by a note
