# The Quran page (issue #530). Page numbers and surah names come from
# data/quran-mushaf.toml.
quran-title = متابعة القرآن
quran-back = رجوع
quran-open = فتح متابعة القرآن
quran-today-switch = أظهر بطاقتها في صفحة اليوم
quran-today-help = متابعة القرآن اختيارية. أطفئ هذا لتخفي بطاقتها من صفحة اليوم. تبقى هذه الصفحة وتقدّمك وأعمالك كما هي، وتفتحها من الإعدادات متى شئت. يبقى هذا الاختيار على هذا الجهاز فقط.

## Progress
quran-progress = التقدم
quran-held-line = محفوظ { $held } من { $total } { $total ->
        [one] صفحة
        [two] صفحتين
        [few] صفحات
        [many] صفحةً
       *[other] صفحة
    }
quran-of-total = من { $total } { $total ->
        [one] صفحة
        [two] صفحتين
        [few] صفحات
        [many] صفحةً
       *[other] صفحة
    } محفوظة
quran-juz-grid = الأجزاء
quran-juz-line = الجزء { $number }: محفوظ { $held } من { $of } { $of ->
        [one] صفحة
        [two] صفحتين
        [few] صفحات
        [many] صفحةً
       *[other] صفحة
    }
quran-pages-grid = صفحات الجزء { $number }
quran-tap-page = اضغط على صفحة لتسجيل حفظها أو مراجعتها
quran-log-juz = سجّل الجزء { $number }
# The spoken name of a cell: what it is, then when it was last seen.
quran-label = { $what }، { $seen }
quran-juz-all = الجزء { $number }، محفوظ
quran-juz-part = الجزء { $number }، محفوظ منه { $held } من { $of } { $of ->
        [one] صفحة
        [two] صفحتين
        [few] صفحات
        [many] صفحةً
       *[other] صفحة
    }
quran-juz-none = الجزء { $number }، غير محفوظ
quran-page-all = صفحة { $number }، محفوظة
quran-page-part = صفحة { $number }، محفوظ بعضها
quran-page-none = صفحة { $number }، غير محفوظة
quran-seen-today = آخر مرة اليوم
quran-seen-yesterday = آخر مرة أمس
quran-seen-days = آخر مرة منذ { $days ->
        [one] يوم
        [two] يومين
        [few] { $days } أيام
        [many] { $days } يومًا
       *[other] { $days } يوم
    }
quran-seen-never = بلا تاريخ
quran-oldest-today = أقدم صفحة فيه: اليوم
quran-oldest-yesterday = أقدم صفحة فيه: أمس
quran-oldest-days = أقدم صفحة فيه: منذ { $days ->
        [one] يوم
        [two] يومين
        [few] { $days } أيام
        [many] { $days } يومًا
       *[other] { $days } يوم
    }
quran-oldest-never = فيه صفحات بلا تاريخ
quran-legend = معنى العلامات
quran-legend-first = خلال آخر { $days ->
        [one] يوم
        [two] يومين
        [few] { $days } أيام
        [many] { $days } يومًا
       *[other] { $days } يوم
    }
quran-legend-between = منذ { $from } إلى { $to } { $to ->
        [few] أيام
        [many] يومًا
       *[other] يوم
    }
quran-legend-older = منذ أكثر من { $days } { $days ->
        [few] أيام
        [many] يومًا
       *[other] يوم
    }، أو بلا تاريخ
quran-legend-part = محفوظ بعضه
quran-legend-none = غير محفوظ
quran-credit = أسماء السور وأرقام الصفحات: { $name }، { $licence }

## Memorised before werdy
quran-before-add = أضف ما حفظته من قبل
quran-before-change = غيّر ما حفظته من قبل
quran-before-title = ماذا حفظت من قبل؟
quran-before-why = لا يُحسب ليوم ولا يغيّر أعمالك. يمكنك تغييره لاحقًا من هذه الصفحة.
# One of these ways to answer is chosen.
quran-before-way-from_naas = من الناس رجوعًا
quran-before-way-from_faatiha = من الفاتحة
quran-before-way-choose = أختار بنفسي
# The surah named is counted whole.
quran-before-reached-from_naas = وصلت إلى سورة (كاملة)
quran-before-reached-from_faatiha = وصلت إلى نهاية سورة
quran-run-none = بدون
quran-before-juz = الأجزاء
# The spoken name of a juz toggle.
quran-juz-grid-pick = الجزء { $number }
quran-before-surahs = السور
quran-before-search = ابحث عن سورة
quran-before-no-match = لا توجد سورة بهذا الاسم.
quran-before-total = سيُعلَّم محفوظًا: { $pages } { $pages ->
        [one] صفحة
        [two] صفحتان
        [few] صفحات
        [many] صفحةً
       *[other] صفحة
    }
quran-before-changed = تغيّر هذا من جهاز آخر. راجعه ثم احفظ مرة أخرى.
quran-before-save = حفظ
quran-before-skip = تخطَّ
quran-before-cancel = إلغاء

## Numbers and portions
quran-pages = { $pages } { $pages ->
        [one] صفحة
        [two] صفحتان
        [few] صفحات
        [many] صفحةً
       *[other] صفحة
    }
quran-passage = { $surah } من { $from } إلى { $to }
quran-passage-one = { $surah } { $from }
quran-passage-more = و{ $count } غيرها
quran-page-span-one = صفحة { $from }
quran-page-run = من { $from } إلى { $to }
quran-pages-list = الصفحات { $list }
# The mark keeps the list reading from the right: only numbers surround it.
quran-pages-join = { $list }{"\u200F"}، { $next }

## Plan
quran-plan-open = الخطة
quran-plan-title = خطتك مع القرآن
quran-plan-why = تضبط هدف الصفحات لعملين من اليوم. يمكنك تخطيها وتغييرها لاحقًا.
quran-plan-direction = من أين تحفظ
quran-direction-from_naas = من الناس رجوعًا
quran-direction-from_faatiha = من الفاتحة فما بعدها
quran-plan-new = صفحات الحفظ الجديد كل يوم
quran-plan-new-none = بدون
quran-plan-revise = صفحات المراجعة كل يوم
quran-plan-typed = اكتب عددًا
quran-plan-typed-label = صفحات المراجعة
quran-plan-locked = الدفعة تحدد هذا العمل، فيبقى كما هو.
quran-plan-invalid = اكتب عدد الصفحات.
quran-plan-failed = تعذر حفظ الخطة.

## Cards
quran-card-memorise = التالي للحفظ
quran-card-revise = التالي للمراجعة
quran-card-log = سجّل شيئًا آخر
quran-log-memorised = حفظته
quran-log-revised = راجعته
quran-paused = الحفظ الجديد متوقف. يمكنك تغيير العمل من صفحة الأعمال.
quran-all-held = المصحف كله محفوظ.
quran-nothing-to-revise = لم يُعلَّم شيء محفوظًا بعد.
quran-revise-done = تمت مراجعة اليوم.

## Log something else
quran-pick-kind = ماذا فعلت
quran-kind-memorised = حفظ
quran-kind-revised = مراجعة
quran-pick-unit = أي قدر
quran-unit-page = صفحة
quran-unit-surah = سورة
quran-unit-juz = جزء
quran-pick-page = رقم الصفحة من { $first } إلى { $total }
quran-pick-part = كم منها
quran-part-whole = الصفحة كلها
quran-part-first = النصف الأول
quran-part-second = النصف الثاني
quran-pick-next = متابعة

## Confirm
quran-confirm-overlap = بعض هذا محفوظ من قبل.
quran-confirm-not-held = بعض هذا لم يُعلَّم محفوظًا.
quran-confirm-day = متى
quran-day-today = اليوم
quran-day-yesterday = أمس
quran-effect-count = الآن { $before }، وبعدها { $after }
quran-effect-done = سيُعلَّم منجزًا
quran-effect-done-by-log = يبقى منجزًا
quran-effect-already = منجز من قبل، ويبقى كما هو
quran-effect-other-unit = يُعدّ بوحدة أخرى، فلا يتغير
quran-effect-not-that-day = ليس في أعمال ذلك اليوم، فلا يتغير
quran-effect-none = لا يوجد عمل لهذا. يُحفظ السجل فقط.
quran-job-memorise = الحفظ
quran-job-revise = المراجعة
quran-job-reading = التلاوة
quran-confirm-reading = احسبه في تلاوة القرآن أيضًا
quran-confirm-save = تأكيد
quran-saved = تم الحفظ.
quran-undo = تراجع

## Logs
quran-history = السجلات
quran-history-more = عرض المزيد
quran-delete = حذف
quran-delete-title = حذف هذا السجل؟
quran-delete-count = { $deed }: الآن { $before }، وبعدها { $after }
quran-delete-cleared = { $deed }: تُمسح العلامة
quran-delete-kept = لا يمكن تغيير { $deed } الآن. يُحذف السجل فقط.
quran-delete-none = يُحذف السجل فقط، ولا تتغير أعمالك.
quran-mark-done = منجز
quran-behind = { $deed }: العدد { $count }، ومجموع سجلات اليوم { $logged }.
quran-behind-fix = اجعل العدد { $logged }

## Sharing
quran-sharing-note = كل من تقبله يرى أيضًا ما حفظته وراجعته من صفحات القرآن.
