# The Quran page (issue #530). Page numbers and surah names come from
# data/quran-mushaf.toml.
quran-title = متابعة القرآن
quran-back = رجوع
quran-open = فتح متابعة القرآن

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
quran-run-from_naas = من سورة الناس رجوعًا إلى سورة
quran-run-from_faatiha = من الفاتحة حتى نهاية سورة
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
