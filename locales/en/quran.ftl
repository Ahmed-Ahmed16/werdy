# The Quran page (issue #530). Page numbers and surah names come from
# data/quran-mushaf.toml.
quran-title = Quran tracking
quran-back = Back
quran-open = Open Quran tracking

## Progress
quran-progress = Progress
quran-held-line = { $held } of { $total } pages memorised
quran-of-total = of { $total } pages memorised
quran-juz-grid = Juz
quran-juz-line = Juz { $number }: { $held } of { $of } pages memorised
quran-pages-grid = Pages of juz { $number }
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
quran-run-from_naas = From An Naas back to surah
quran-run-from_faatiha = From Al Faatiha to the end of surah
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
