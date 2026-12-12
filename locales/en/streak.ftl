# Streak and badges (decision 0068).

streak-title = Streak and badges
streak-back = Back
streak-chip-label =
    { $days ->
        [one] Streak: { $days } day. Today is { $percent }% filled. Open streak and badges
       *[other] Streak: { $days } days. Today is { $percent }% filled. Open streak and badges
    }
streak-days-unit =
    { $days ->
        [one] day
       *[other] days
    }
streak-today-counts =
    { $days ->
        [one] Today counts. Your streak is now { $days } day.
       *[other] Today counts. Your streak is now { $days } days.
    }
streak-today-left =
    { $left ->
        [one] { $left } more deed and today counts. You are close.
       *[other] { $left } more deeds and today counts. You are close.
    }
streak-today-none = Nothing is due today. Your streak waits for you.
streak-fresh-start = A fresh start today. Your best streak is still yours, and every day you fill builds a new one.
streak-today-start = Start with one deed, and the rest will follow.
streak-today-fill = Today is { $percent }% filled and counts at { $line }%. An honest “Missed” counts too.
streak-best =
    { $days ->
        [one] Your best streak: { $days } day
       *[other] Your best streak: { $days } days
    }
streak-last-days = Last 7 days
streak-day-counted = counted
streak-day-grace = grace day
streak-day-missed = missed
streak-day-skipped = nothing due
streak-day-before = before the first mark
streak-day-today = today
streak-day-today-counts = today, counted
streak-grace-note = You get one grace day each week. If a day does not count, it keeps your streak, so you do not start from zero.
streak-grace-free = You have a grace day this week.
streak-grace-used = This week's grace day is used.
streak-card-days =
    { $days ->
        [one] { $days } day in a row
       *[other] { $days } days in a row
    }
streak-off = Streak and badges are off. You can turn them on in Settings, under “Language and theme”.
streak-settings-title = Streak and badges
streak-settings-toggle = Show streak and badges
streak-settings-help = Days in a row where you fill at least 80% of your deeds, and the badges you earn. People you accepted see them too. Turn this off to see the kept days milestones instead.
streak-watch-best =
    { $days ->
        [one] Best streak: { $days } day
       *[other] Best streak: { $days } days
    }
streak-watch-fill = Today is { $percent }% filled. A day counts at { $line }%.
streak-watch-off = This streak is turned off.
streak-intro-open = How the streak works
streak-intro-title = How your streak works
streak-intro-count = A day counts when you mark at least { $line }% of that day's deeds, and every day that counts adds one to your streak.
streak-intro-honest = An honest “Missed” counts just like “Done”, so you never need to mark a deed done that you skipped to keep your streak.
streak-intro-grace = You get one grace day each week. If a day does not count, it keeps your streak, so you do not start from zero. Today stays open until Fajr.
streak-intro-badges = Badges come with longer streaks, a full Ramadan and prayers in congregation. Only you and the people you accepted see them.
streak-intro-off = You can turn the streak and badges off at any time in Settings, under “Language and theme”.
streak-intro-done = Got it

## The after Isha "keep your streak" reminder (issue 431).
streak-reminder-switch = Keep your streak reminder
streak-reminder-help = It comes { $minutes } minutes after the time of your Isha reminder, while your streak is going and today is under { $line }%. It needs a saved location and the Isha reminder on.
streak-reminder-title = Keep your streak
streak-reminder-body = Your streak is waiting. Some of today's deeds are still open.
streak-reminder-push-last = { streak-reminder-body } Open werdy to keep getting reminders.

badges-title = Badges
badges-all = All
badges-earned = Earned
badges-earned-count = { $earned } of { $total } earned
badges-none-earned = No badges yet. Your first one comes after 3 days in a row.
badges-recent = Your newest badges
badge-progress = { $have } of { $need }
badge-earned-on = Earned on { $date }
badge-moment-title = A new badge
badge-moment-close = Alhamdulillah
badge-moment-done = Close
badge-record-3-name = Steady step
badge-record-3-line = 3 days in a row
badge-record-7-name = Blessed week
badge-record-7-line = 7 days in a row
badge-record-30-name = Month of steadiness
badge-record-30-line = 30 days in a row
badge-record-100-name = A hundred days
badge-record-100-line = 100 days in a row
badge-record-365-name = A year of werd
badge-record-365-line = 365 days in a row
badge-ramadan-name = A full Ramadan
badge-ramadan-line = Every day of Ramadan counted
badge-jamaah-five-7-name = People of the congregation
badge-jamaah-five-7-line = All five prayers in congregation, 7 days in a row
badge-jamaah-fajr-40-name = Light of Fajr
badge-jamaah-fajr-40-line = Fajr in congregation, 40 days in a row

## Grace day and fresh start lines on Today (issue 432).
streak-moment-grace =
    { $days ->
        [one] Your grace day kept your streak going. It stands at { $days } day.
       *[other] Your grace day kept your streak going. It stands at { $days } days.
    }
streak-moment-fresh =
    { $length ->
        [one] A fresh start. Your last streak ran { $length } day, and every day you fill builds a new one.
       *[other] A fresh start. Your last streak ran { $length } days, and every day you fill builds a new one.
    }
streak-moment-dismiss = Close this streak note

## What's new in 0.8.5 (data/whats-new.json). They live here so that the
## streak words stay in this file.
whats-new-0-8-5-streak-title = Your streak on Today
whats-new-0-8-5-streak = A day counts when you mark at least 80% of its deeds, and an honest Missed counts just like Done. Tap the flame on Today to see your streak, your best one and the last 7 days. One grace day each week keeps your streak if a day does not count. You can turn the streak and badges off in Settings, under Language and theme.
whats-new-0-8-5-badges-title = Badges
whats-new-0-8-5-badges = Badges come with longer streaks, a full Ramadan and prayers in congregation. A short note on Today tells you when a new badge arrives, when a grace day kept your streak, and when a fresh start begins.
whats-new-0-8-5-streak-reminder-title = Keep your streak reminder
whats-new-0-8-5-streak-reminder = An hour after your Isha reminder, werdy can remind you while your streak is going and today is still under 80%. It needs a saved location and the Isha reminder on, and the switch says what it is waiting for.
whats-new-0-8-5-streak-card-title = Streak in Reports and Support
whats-new-0-8-5-streak-card = Reports show your streak and your best one. The people you accepted in Support see your streak and badges too, and nobody else does.
