# الستريك والأوسمة (القرار 0068).

streak-title = الستريك والأوسمة
streak-back = رجوع
streak-chip-label =
    { $days ->
        [zero] الستريك: لا أيام بعد. امتلأ يومك { $percent }٪. افتح الستريك والأوسمة
        [one] الستريك: يوم واحد. امتلأ يومك { $percent }٪. افتح الستريك والأوسمة
        [two] الستريك: يومان. امتلأ يومك { $percent }٪. افتح الستريك والأوسمة
        [few] الستريك: { $days } أيام. امتلأ يومك { $percent }٪. افتح الستريك والأوسمة
        [many] الستريك: { $days } يومًا. امتلأ يومك { $percent }٪. افتح الستريك والأوسمة
       *[other] الستريك: { $days } يوم. امتلأ يومك { $percent }٪. افتح الستريك والأوسمة
    }
streak-days-unit =
    { $days ->
        [one] يوم
        [two] يومان
        [few] أيام
        [many] يومًا
       *[other] يوم
    }
streak-today-counts =
    { $days ->
        [one] ما شاء الله، يومك يُحسب. الستريك الآن يوم واحد.
        [two] ما شاء الله، يومك يُحسب. الستريك الآن يومان.
        [few] ما شاء الله، يومك يُحسب. الستريك الآن { $days } أيام.
        [many] ما شاء الله، يومك يُحسب. الستريك الآن { $days } يومًا.
       *[other] ما شاء الله، يومك يُحسب. الستريك الآن { $days } يوم.
    }
streak-today-left =
    { $left ->
        [one] باقٍ عمل واحد ويُحسب يومك. أنت قريب.
        [two] باقٍ عملان ويُحسب يومك. أنت قريب.
        [few] باقٍ { $left } أعمال ويُحسب يومك. أنت قريب.
        [many] باقٍ { $left } عملًا ويُحسب يومك. أنت قريب.
       *[other] باقٍ { $left } عمل ويُحسب يومك. أنت قريب.
    }
streak-today-none = لا شيء مطلوب اليوم. الستريك محفوظ.
streak-fresh-start = بداية جديدة اليوم. أفضل ستريك لك باقٍ، وكل يوم تملؤه يبني ستريك جديدًا.
streak-today-start = ابدأ بعمل واحد، والباقي يتبعه.
streak-today-fill = امتلأ يومك { $percent }٪، ويُحسب عند { $line }٪. وعلامة «فات» الصادقة تُحسب أيضًا.
streak-best =
    { $days ->
        [one] أفضل ستريك لك: يوم واحد
        [two] أفضل ستريك لك: يومان
        [few] أفضل ستريك لك: { $days } أيام
        [many] أفضل ستريك لك: { $days } يومًا
       *[other] أفضل ستريك لك: { $days } يوم
    }
streak-last-days = آخر ٧ أيام
streak-day-counted = محسوب
streak-day-grace = يوم سماح
streak-day-missed = فائت
streak-day-skipped = لا شيء مستحق
streak-day-before = قبل أول علامة
streak-day-today = اليوم
streak-day-today-counts = اليوم، محسوب
streak-grace-note = لك يوم سماح كل أسبوع. لو لم يُحسب يوم، يحفظ الستريك فلا تبدأ من الصفر.
streak-grace-free = معك يوم سماح هذا الأسبوع.
streak-grace-used = استخدمت يوم السماح هذا الأسبوع.
streak-card-days =
    { $days ->
        [zero] لا أيام متتالية بعد
        [one] يوم واحد متتالٍ
        [two] يومان متتاليان
        [few] { $days } أيام متتالية
        [many] { $days } يومًا متتاليًا
       *[other] { $days } يوم متتالٍ
    }
streak-off = الستريك والأوسمة مطفأة. يمكنك تشغيلها من الإعدادات، في «اللغة والمظهر».
streak-settings-title = الستريك والأوسمة
streak-settings-toggle = أظهر الستريك والأوسمة
streak-settings-help = الأيام المتتالية التي تملأ فيها ٨٠٪ من أعمالك على الأقل، والأوسمة التي تنالها. ويراها من قبلتهم أيضًا. أطفئها لتعود تنبيهات الأيام المحفوظة بدلًا منها.
streak-watch-best =
    { $days ->
        [zero] أفضل ستريك: لا أيام بعد
        [one] أفضل ستريك: يوم واحد
        [two] أفضل ستريك: يومان
        [few] أفضل ستريك: { $days } أيام
        [many] أفضل ستريك: { $days } يومًا
       *[other] أفضل ستريك: { $days } يوم
    }
streak-watch-fill = امتلأ اليوم { $percent }٪، ويُحسب اليوم عند { $line }٪.
streak-watch-off = هذا الستريك مطفأ.
streak-intro-open = كيف يعمل الستريك
streak-intro-title = كيف يعمل الستريك
streak-intro-count = يُحسب يومك حين تضع علامة على { $line }٪ من أعمال اليوم على الأقل، وكل يوم يُحسب يزيد الستريك يومًا.
streak-intro-honest = علامة «فات» الصادقة تُحسب مثل «تم»، فلا تحتاج أن تكتب ما لم تفعله لتحفظ الستريك.
streak-intro-grace = لك يوم سماح كل أسبوع. لو لم يُحسب يوم، يحفظ الستريك فلا تبدأ من الصفر. ويبقى يومك مفتوحًا حتى الفجر.
streak-intro-badges = تأتي الأوسمة مع أطول ستريكس، ورمضان كاملًا، والصلاة في جماعة. تراها أنت ومن قبلتهم فقط.
streak-intro-off = يمكنك إطفاء الستريك والأوسمة متى شئت من الإعدادات، في «اللغة والمظهر».
streak-intro-done = فهمت

## The after Isha "keep your streak" reminder (issue 431).
streak-reminder-switch = تذكير الحفاظ على الستريك
streak-reminder-help = يصل بعد موعد تذكير العشاء بـ{ $minutes } دقيقة، ما دام لك ستريك قائم ويومك دون { $line }٪. يحتاج موقعًا محفوظًا وتذكير العشاء مفعّلًا.
streak-reminder-title = حافظ على الستريك
streak-reminder-body = الستريك ينتظرك. بقي من أعمال اليوم ما لم تسجّله.
streak-reminder-push-last = { streak-reminder-body } افتح وِردي لتستمر التذكيرات.

badges-title = الأوسمة
badges-all = الكل
badges-earned = المكتسبة
badges-earned-count = { $earned } من { $total }
badges-none-earned = لا أوسمة بعد. أول وسام بعد ٣ أيام متتالية.
badges-recent = أحدث أوسمتك
badge-progress = { $have } من { $need }
badge-earned-on = نلته في { $date }
badge-moment-title = وسام جديد
badge-moment-close = الحمد لله
badge-moment-done = إغلاق
badge-record-3-name = خطوة ثابتة
badge-record-3-line = ٣ أيام متتالية
badge-record-7-name = أسبوع مبارك
badge-record-7-line = ٧ أيام متتالية
badge-record-30-name = شهر الثبات
badge-record-30-line = ٣٠ يومًا متتالية
badge-record-100-name = مئة يوم
badge-record-100-line = ١٠٠ يوم متتالية
badge-record-365-name = عام من الوِرد
badge-record-365-line = ٣٦٥ يومًا متتالية
badge-ramadan-name = رمضان كاملًا
badge-ramadan-line = كل أيام رمضان محسوبة
badge-jamaah-five-7-name = أهل الجماعة
badge-jamaah-five-7-line = الصلوات الخمس في جماعة ٧ أيام متتالية
badge-jamaah-fajr-40-name = نور الفجر
badge-jamaah-fajr-40-line = الفجر في جماعة ٤٠ يومًا متتالية

## سطر يوم السماح والبداية الجديدة في صفحة اليوم (المسألة 432).
streak-moment-grace =
    { $days ->
        [one] يوم السماح حفظ الستريك. هو الآن يوم واحد.
        [two] يوم السماح حفظ الستريك. هو الآن يومان.
        [few] يوم السماح حفظ الستريك. هو الآن { $days } أيام.
        [many] يوم السماح حفظ الستريك. هو الآن { $days } يومًا.
       *[other] يوم السماح حفظ الستريك. هو الآن { $days } يوم.
    }
streak-moment-fresh =
    { $length ->
        [one] بداية جديدة. دام الستريك السابق يومًا واحدًا، وكل يوم تملؤه يبني ستريك جديدًا.
        [two] بداية جديدة. دام الستريك السابق يومين، وكل يوم تملؤه يبني ستريك جديدًا.
        [few] بداية جديدة. دام الستريك السابق { $length } أيام، وكل يوم تملؤه يبني ستريك جديدًا.
        [many] بداية جديدة. دام الستريك السابق { $length } يومًا، وكل يوم تملؤه يبني ستريك جديدًا.
       *[other] بداية جديدة. دام الستريك السابق { $length } يوم، وكل يوم تملؤه يبني ستريك جديدًا.
    }
streak-moment-dismiss = إغلاق ملاحظة الستريك
