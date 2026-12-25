# The Quran page (issue #530). Page numbers and surah names come from
# data/quran-mushaf.toml.
quran-title = Quran tracking
quran-back = Back
quran-open = Open Quran tracking
quran-today-switch = Show on Today
quran-today-help = Quran tracking is optional. Turn this off to hide its card from Today. This page, your progress and your deeds stay, and you can still open it from Settings. This choice stays on this device only.

## Progress
quran-progress = Progress
quran-held-line = { $held } of { $total } pages memorised
quran-of-total = of { $total } pages memorised
quran-juz-grid = Juz
quran-juz-line = Juz { $number }: { $held } of { $of } pages memorised
quran-pages-grid = Pages of juz { $number }
quran-tap-page = Tap a page to log that you memorised or revised it
quran-log-juz = Log juz { $number }
# The spoken name of a cell: what it is, then when it was last seen.
quran-label = { $what }, { $seen }
quran-juz-all = Juz { $number }, memorised
quran-juz-part = Juz { $number }, { $held } of { $of } pages memorised
quran-juz-none = Juz { $number }, not memorised
quran-page-all = Page { $number }, memorised
quran-page-part = Page { $number }, partly memorised
quran-page-none = Page { $number }, not memorised
quran-seen-today = last seen today
quran-seen-yesterday = last seen yesterday
quran-seen-days = last seen { $days ->
        [one] { $days } day ago
       *[other] { $days } days ago
    }
quran-seen-never = no date yet
quran-oldest-today = oldest page seen today
quran-oldest-yesterday = oldest page seen yesterday
quran-oldest-days = oldest page seen { $days ->
        [one] { $days } day ago
       *[other] { $days } days ago
    }
quran-oldest-never = some pages have no date
quran-legend = What the marks mean
quran-legend-first = Seen in the last { $days ->
        [one] { $days } day
       *[other] { $days } days
    }
quran-legend-between = Seen { $from } to { $to } days ago
quran-legend-older = Over { $days } days ago, or no date
quran-legend-part = Partly memorised
quran-legend-none = Not memorised
quran-credit = Surah names and page numbers: { $name }, { $licence }

## Memorised before werdy
quran-before-add = Add what I had memorised before
quran-before-change = Change what I had memorised before
quran-before-title = What had you already memorised?
quran-before-why = It has no date and changes no deed. You can change it later on this page.
# One of these ways to answer is chosen.
quran-before-way-from_naas = From An Naas back
quran-before-way-from_faatiha = From Al Faatiha
quran-before-way-choose = I will choose myself
# The surah named is counted whole.
quran-before-reached-from_naas = I reached surah (all of it)
quran-before-reached-from_faatiha = I reached the end of surah
quran-run-none = None
quran-before-juz = Juz
# The spoken name of a juz toggle.
quran-juz-grid-pick = Juz { $number }
quran-before-surahs = Surahs
quran-before-search = Find a surah
quran-before-no-match = No surah has that name.
quran-before-total = Marked as memorised: { $pages ->
        [one] { $pages } page
       *[other] { $pages } pages
    }
quran-before-changed = This changed on another device. Check it, then save again.
quran-before-save = Save
quran-before-skip = Skip
quran-before-cancel = Cancel

## Numbers and portions
quran-pages = { $pages ->
        [one] { $pages } page
       *[other] { $pages } pages
    }
quran-passage = { $surah } { $from } to { $to }
quran-passage-one = { $surah } { $from }
quran-passage-more = { $count } more
quran-page-span-one = page { $from }
quran-page-run = { $from } to { $to }
quran-pages-list = pages { $list }
quran-pages-join = { $list }, { $next }

## Plan
quran-plan-open = Plan
quran-plan-title = Your Quran plan
quran-plan-why = It sets the pages target of two deeds from today. You can skip it and change it later.
quran-plan-direction = Where you memorise from
quran-direction-from_naas = From An Naas back
quran-direction-from_faatiha = From Al Faatiha on
quran-plan-new = New pages to memorise each day
quran-plan-new-none = None
quran-plan-revise = Pages to revise each day
quran-plan-typed = Type a number
quran-plan-typed-label = Pages to revise
quran-plan-locked = A cohort sets this deed, so it stays as it is.
quran-plan-invalid = Write a number of pages.
quran-plan-failed = The plan could not be saved.

## Cards
quran-card-memorise = Next to memorise
quran-card-revise = Next to revise
quran-card-log = Log something else
quran-log-memorised = I memorised it
quran-log-revised = I revised it
quran-paused = New memorisation is paused. You can change the deed in Deeds.
quran-all-held = All of the mushaf is memorised.
quran-nothing-to-revise = Nothing is marked memorised yet.
quran-revise-done = Today's revision is done.

## Log something else
quran-pick-kind = What you did
quran-kind-memorised = Memorised
quran-kind-revised = Revised
quran-pick-unit = What part
quran-unit-page = A page
quran-unit-surah = A surah
quran-unit-juz = A juz
quran-pick-page = Page number, { $first } to { $total }
quran-pick-part = How much of it
quran-part-whole = The whole page
quran-part-first = First half
quran-part-second = Second half
quran-pick-next = Continue

## Confirm
quran-confirm-overlap = Some of this is already memorised.
quran-confirm-not-held = Some of this is not marked memorised.
quran-confirm-day = Day
quran-day-today = Today
quran-day-yesterday = Yesterday
quran-effect-count = now { $before }, after { $after }
quran-effect-done = will be marked done
quran-effect-done-by-log = stays done
quran-effect-already = already done, stays as it is
quran-effect-other-unit = counted in another unit, not changed
quran-effect-not-that-day = not on that day's sheet, not changed
quran-effect-none = No deed for this. Only the log is saved.
quran-job-memorise = Memorisation
quran-job-revise = Revision
quran-job-reading = Reading
quran-confirm-reading = Count it for Quran reading too
quran-confirm-save = Confirm
quran-saved = Saved.
quran-undo = Undo

## Logs
quran-history = Logs
quran-history-more = Show more
quran-delete = Delete
quran-delete-title = Delete this log?
quran-delete-count = { $deed }: now { $before }, after { $after }
quran-delete-cleared = { $deed }: the mark is cleared
quran-delete-kept = { $deed } can no longer be changed. Only the log is deleted.
quran-delete-none = Only the log is deleted. Your deeds do not change.
quran-mark-done = done
quran-behind = { $deed }: the count is { $count }, today's logs add up to { $logged }.
quran-behind-fix = Make the count { $logged }

## Sharing
quran-sharing-note = Anyone you accept also sees which Quran pages you memorised and revised.
