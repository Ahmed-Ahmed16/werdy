reports-title = التقارير
reports-periods = فترة التقرير
reports-three-days = 3 أيام
reports-week = أسبوع
reports-month = 30 يومًا
reports-six-months = 6 أشهر
reports-year = سنة
reports-previous = الفترة السابقة
reports-next = الفترة التالية
reports-range = من { $startDay } { $startMonth } { $startYear } إلى { $endDay } { $endMonth } { $endYear }
reports-range-one-year = من { $startDay } { $startMonth } إلى { $endDay } { $endMonth } { $endYear }
reports-until-yesterday = حتى أمس
reports-lead-missed = أكثر ما فاتك: { $deed }.
reports-lead-all-done = أتممت كل الأعمال المستحقة.
reports-due-deeds =
    { $due ->
        [zero] { $due } أعمال مستحقة
        [one] عمل واحد مستحق
        [two] عملين مستحقين
        [few] { $due } أعمال مستحقة
        [many] { $due } عملًا مستحقًا
       *[other] { $due } عمل مستحق
    }
reports-cell-due-deeds =
    { $due ->
        [zero] { $due } أعمال مستحقة
        [one] عمل واحد مستحق
        [two] عملان مستحقان
        [few] { $due } أعمال مستحقة
        [many] { $due } عملًا مستحقًا
       *[other] { $due } عمل مستحق
    }
reports-due-days =
    { $due ->
        [zero] { $due } أيام مستحقة
        [one] يوم واحد مستحق
        [two] يومين مستحقين
        [few] { $due } أيام مستحقة
        [many] { $due } يومًا مستحقًا
       *[other] { $due } يوم مستحق
    }
reports-missed-due-days =
    { $days ->
        [zero] { $days } أيام مستحقة غير مكتملة
        [one] يوم واحد مستحق غير مكتمل
        [two] يومان مستحقان غير مكتملين
        [few] { $days } أيام مستحقة غير مكتملة
        [many] { $days } يومًا مستحقًا غير مكتمل
       *[other] { $days } يوم مستحق غير مكتمل
    }
reports-score-due = من { reports-due-deeds }
reports-percent = { "\u2068" }{ $percent }%{ "\u2069" }
reports-previous-empty = لم تستحق أعمال في الفترة السابقة.
reports-previous-unavailable = تعذر حساب الفترة السابقة.
reports-series = الأيام والأشهر
reports-today = اليوم، جارٍ
reports-today-short = اليوم
reports-today-counts = { $done } تم، { $partial } جزئي، { $open } مفتوح، { $missed } فائت
reports-open-today = افتح اليوم
reports-category = حسب الفئة
reports-missed-days = { reports-missed-due-days }
reports-deed-due = من { reports-due-days }
reports-category-due = من { reports-due-deeds }
reports-cell-due = { reports-cell-due-deeds }
reports-not-due = غير مستحق في هذه الفترة، فلا يحسب
reports-empty = لم تستحق أعمال في هذه الفترة. افتح اليوم لترى ما يستحق الآن.
reports-error = تعذر حساب هذا التقرير.
reports-no-score = لا أعمال مستحقة
reports-day-value = { $day } { $month }: { $percent }%، من { reports-due-deeds }
reports-month-value = { $month } { $year }: { $percent }%، من { reports-due-deeds }
reports-day-no-due = { $day } { $month }: لا أعمال مستحقة
reports-month-no-due = { $month } { $year }: لا أعمال مستحقة
reports-history-day = { $day } { $month }
reports-history-label = { $date }: { $mark }
reports-detail-label = { $base } · { $detail }
reports-history-done = تم
reports-history-partial = جزئي
reports-history-missed = فائت
reports-history-unmarked = لم تُسجَّل
reports-note = ملاحظة اليوم
reports-note-sign = ✎
reports-late-sign = *
reports-unknown-deed = عمل محذوف
category-prayer = صلاة
category-quran = قرآن
category-adhkar = أذكار
category-fasting = صيام
category-charity = صدقة
category-study = دراسة
category-family = أسرة
category-health = صحة
category-work = عمل
category-other = أخرى
reports-change-up = أعلى بـ { $points } من الفترة السابقة ({ $percent }%)
reports-change-down = أقل بـ { $points } من الفترة السابقة ({ $percent }%)
reports-change-same = مثل الفترة السابقة ({ $percent }%)
reports-legend-good = { $percent }% فأكثر
reports-legend-mid = من { $low }% إلى أقل من { $high }%
reports-legend-low = أقل من { $percent }%
reports-show-numbers = اعرض الأرقام
reports-ranked = الأقوى والأضعف
reports-by-slot = الأعمال حسب وقت الصلاة
reports-slot-weakest = الأضعف
reports-by-habit = العادات عبر الصلوات
habit-opening-takbir = تكبيرة الإحرام
habit-rawatib = السنن الرواتب
habit-dua-between = الدعاء بين الأذان والإقامة
reports-weakest = يحتاج اهتمامًا
reports-strongest = الأقوى
reports-none-weak = أتممت كل عمل مستحق كاملًا.
reports-prayers = الصلوات الخمس
reports-prayers-by-day = كل عمود يوم، { $range }
reports-prayers-by-week = كل عمود أسبوع، { $range }
reports-prayers-by-month = كل عمود شهر، { $range }
reports-prayers-share-cell = لون الخانة نسبة ما أدّيت من الصلاة في ذلك الأسبوع أو الشهر، والرقم فوق العمود رقم الشهر.
reports-sunnah = السنن الرواتب
reports-sunnah-title = السنن
reports-nothing-logged = لم تُسجَّل بعد
reports-nothing-logged-hint = لم تسجّل شيئًا في هذه المدة. علِّم أعمال اليوم لتبدأ الأرقام.
reports-history-before = قبل أول تسجيل
reports-split-done = تم
reports-split-partial = جزئي
reports-split-alone = منفردًا
reports-split-missed = فات
reports-split-not-logged = لم تُسجَّل
reports-split-part = { $part } { $percent }
reports-rest = بقية الأوراد
reports-times =
    { $count ->
        [zero] لا مرة
        [one] مرة واحدة
        [two] مرتان
        [few] { $count } مرات
       *[other] { $count } مرة
    }
reports-not-logged-count = لم تُسجَّل بعد: { $count }
reports-prayers-missed-total =
    { $count ->
        [one] صلاة واحدة فاتت أو لم تُسجَّل في هذه المدة
        [two] صلاتان فاتتا أو لم تُسجَّلا في هذه المدة
        [few] { $count } صلوات فاتت أو لم تُسجَّل في هذه المدة
       *[other] { $count } صلاة فاتت أو لم تُسجَّل في هذه المدة
    }
reports-prayer-missed = فاتت { $count }
reports-prayer-none-missed = لم تفت صلاة
reports-prayer-first = الجماعة الأولى
reports-prayer-later = جماعة غير الأولى
reports-prayer-alone = صليت منفردًا
reports-history-not-due = غير مستحق
reports-legend-sign = ملاحظة أو تسجيل متأخر
reports-contents = أقسام التقرير
reports-prayer-section = الصلاة
reports-overview = نظرة عامة
reports-deeds = الأعمال
reports-open-day = افتح هذا اليوم
reports-answer = نتيجتك
reports-day-before = اليوم السابق
reports-day-after = اليوم التالي
reports-close-day = إغلاق تفاصيل اليوم
reports-day-strip-label = تفاصيل اليوم المحدد
reports-prayer-status = { $prayer }: { $status }
reports-on-time-title = التسجيل في يومه
reports-on-time-share = { $percent }٪ من العلامات معلومة التوقيت سُجّلت في يومها
reports-on-time-counts = في اليوم نفسه: { $same } · في اليوم التالي: { $next } · بعد يومين أو أكثر: { $later }
reports-on-time-unknown = توقيت غير معروف: { $unknown }
reports-on-time-note = إحصاء منفصل لا يؤثر في نتيجتك.
tracker-open = جدول للطباعة
tracker-help = صفحة فيها كل أعمال هذه الفترة يوما بيوم، جاهزة للطباعة أو للحفظ ملف PDF.
tracker-title = جدول وِردي
tracker-print = اطبع أو احفظ PDF
tracker-close = إغلاق
tracker-deed = العمل
tracker-empty = لم يكن في الورقة أي عمل في هذه الفترة.
tracker-legend = ✓ تم، ½ تم جزئيا، ✗ فات، ○ مغطى بملاحظة. المربع المظلل لم يُحسب ذلك اليوم.
tracker-cell-off = ليس في الورقة
tracker-cell-open = بلا تسجيل
tracker-cell-done = تم
tracker-cell-partial = تم جزئيا
tracker-cell-missed = فات
tracker-cell-excused = مغطى بملاحظة
