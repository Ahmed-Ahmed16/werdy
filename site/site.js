// werdy download page: language toggle, platform hint and the Android release.
// No build step and no libraries. The page works without this file; it then
// shows English and every platform card.
"use strict";

// Set `apkUrl` when the owner marks a stable Android release. Until then the
// Android card says "coming soon" and offers no APK.
const RELEASE = {
  apkUrl: null,
};

// `movedTo` holds the landing site's Get werdy page in each language (#392).
// This page sends every visitor there in their language, so old links keep
// working. Set it to null to show this page again.
const SITE = {
  movedTo: {
    ar: "https://werdy-app.vercel.app/get/",
    en: "https://werdy-app.vercel.app/en/get/",
  },
};

const STRINGS = {
  en: {
    pageTitle: "werdy · Get the app",
    skip: "Skip to downloads",
    langToggle: "العربية",
    langToggleLabel: "Switch language to Arabic",
    source: "Source",
    eyebrow: "Free · Arabic and English · Works offline",
    heroTitle: "Your prayers, Quran and adhkar, one day at a time",
    heroLead: "Mark what you did, what you half did and what you missed. werdy turns your days into reports for the week, the month and the year.",
    openApp: "Open werdy",
    tryDemo: "Try the demo",
    altToday: "The Today screen, with deeds grouped from Fajr to Night and a check, half circle and cross for each one.",
    hintIos: "On iPhone: open werdy in Safari, then add it to your home screen.",
    hintAndroid: "On Android: open werdy in Chrome, then install it from the menu.",
    featuresTitle: "What werdy does",
    f1Title: "Your own list of deeds",
    f1Body: "Start from a ready set or add your own. Each deed has a time of day, the days it is due, and a count or pages if it has a goal.",
    f2Title: "See your weeks and months",
    f2Body: "A grid of the five prayers, a score for every deed, and periods from 3 days to a year. A deed only counts on the days it is due.",
    f3Title: "Support from people you trust",
    f3Body: "Share your code with someone you trust so they can read your reports. Teachers can follow a whole cohort. Nothing is shared until you accept.",
    fact1: "Your records stay on your device. Sign in with Google only if you want sync.",
    fact2: "Works offline after the first visit.",
    fact3: "Arabic and English, light and dark.",
    fact4: "Free and open source.",
    getTitle: "Get werdy",
    getLead: "werdy runs in your browser. Add it to your home screen and it opens like an app.",
    iosTitle: "iPhone and iPad",
    iosStep1: "Open werdy in Safari.",
    iosStep2: "Tap Share, then Add to Home Screen.",
    iosStep3: "Open werdy from the new icon. Turn on reminders from Settings if you want them.",
    iosButton: "Open in Safari",
    iosNote: "There is no App Store version yet.",
    iosWhy: "Why?",
    androidTitle: "Android",
    androidStep1: "Open werdy in Chrome.",
    androidStep2: "Open the menu and choose Install app or Add to Home screen.",
    androidButton: "Open in Chrome",
    apkSoon: "Android app: coming soon",
    apkSoonNote: "A stable APK will be on GitHub Releases. The web app works the same until then.",
    apkReady: "Download the APK",
    apkReadyNote: "Android asks you to allow installs from this source. That is normal for an app outside Google Play.",
    desktopTitle: "Computer",
    desktopStep1: "Open werdy in Chrome, Edge or Safari.",
    desktopStep2: "Chrome and Edge show an install button in the address bar.",
    desktopButton: "Open werdy",
    desktopPhone: "On your phone, open this address:",
    faqTitle: "Questions",
    q1: "Does werdy cost anything?",
    a1: "No. werdy is free, with no ads, and its code is open source.",
    q2: "Where are my records kept?",
    a2: "On your device. If you sign in with Google, werdy also keeps a copy in its database so you can use more than one device. Only people you accept through Support can read your reports.",
    q3: "Does it work without internet?",
    a3: "Yes. Open werdy once while online. After that you can mark deeds offline, and it syncs when you are back online.",
    q4: "Can I try it before I start?",
    a4: "Yes. The demo fills werdy with four months of sample records. Your own sheet stays separate.",
    footerSource: "Source on GitHub",
    footerPrivacy: "Privacy",
    footerIssues: "Report a problem",
    footerLicense: "MIT or Apache 2.0",
  },
  ar: {
    pageTitle: "وِردي · احصل على التطبيق",
    skip: "انتقل إلى التثبيت",
    langToggle: "English",
    langToggleLabel: "Switch language to English",
    source: "المصدر",
    eyebrow: "مجاني · بالعربية والإنجليزية · يعمل دون إنترنت",
    heroTitle: "صلواتك وقرآنك وأذكارك، يومًا بيوم",
    heroLead: "علّم ما أتممته، وما أديته جزئيًا، وما فاتك. ويجمع وِردي أيامك في تقارير للأسبوع والشهر والسنة.",
    openApp: "افتح وِردي",
    tryDemo: "جرّب النسخة التجريبية",
    altToday: "شاشة اليوم، والأعمال مرتبة من الفجر إلى الليل، ولكل عمل علامة تم وجزئي وفات.",
    hintIos: "على الآيفون: افتح وِردي في سفاري، ثم أضفه إلى الشاشة الرئيسية.",
    hintAndroid: "على أندرويد: افتح وِردي في كروم، ثم ثبّته من القائمة.",
    featuresTitle: "ماذا يقدّم وِردي",
    f1Title: "قائمة أعمالك",
    f1Body: "ابدأ من مجموعة جاهزة أو أضف أعمالك. لكل عمل وقت في اليوم، وأيام يستحق فيها، وعدد أو صفحات إن كان له هدف.",
    f2Title: "تابع أسابيعك وشهورك",
    f2Body: "شبكة للصلوات الخمس، ونسبة لكل عمل، وفترات من 3 أيام إلى سنة. ولا يُحسب العمل إلا في الأيام المستحق فيها.",
    f3Title: "دعم ممن تثق بهم",
    f3Body: "شارك رمزك مع من تثق به ليقرأ تقاريرك. ويتابع المعلم دفعة كاملة. لا يرى أحد شيئًا قبل قبولك.",
    fact1: "سجلاتك تبقى على جهازك. سجّل الدخول بحساب Google فقط إن أردت المزامنة.",
    fact2: "يعمل دون إنترنت بعد أول زيارة.",
    fact3: "بالعربية والإنجليزية، بمظهر فاتح وداكن.",
    fact4: "مجاني ومفتوح المصدر.",
    getTitle: "احصل على وِردي",
    getLead: "يعمل وِردي في المتصفح. أضفه إلى شاشتك الرئيسية فيفتح كتطبيق.",
    iosTitle: "الآيفون والآيباد",
    iosStep1: "افتح وِردي في سفاري.",
    iosStep2: "اضغط زر المشاركة، ثم «إضافة إلى الشاشة الرئيسية».",
    iosStep3: "افتح وِردي من أيقونته الجديدة. وفعّل التذكيرات من الإعدادات إن أردتها.",
    iosButton: "افتح في سفاري",
    iosNote: "لا توجد نسخة في متجر App Store بعد.",
    iosWhy: "لماذا؟",
    androidTitle: "أندرويد",
    androidStep1: "افتح وِردي في كروم.",
    androidStep2: "افتح القائمة واختر «تثبيت التطبيق» أو «إضافة إلى الشاشة الرئيسية».",
    androidButton: "افتح في كروم",
    apkSoon: "تطبيق أندرويد: قريبًا",
    apkSoonNote: "ستكون نسخة APK مستقرة على صفحة الإصدارات في GitHub. وحتى ذلك الحين يعمل تطبيق الويب بالطريقة نفسها.",
    apkReady: "نزّل ملف APK",
    apkReadyNote: "سيطلب الهاتف السماح بالتثبيت من هذا المصدر، وهذا طبيعي لتطبيق خارج متجر Google Play.",
    desktopTitle: "الحاسوب",
    desktopStep1: "افتح وِردي في كروم أو إيدج أو سفاري.",
    desktopStep2: "يظهر زر التثبيت في شريط العنوان في كروم وإيدج.",
    desktopButton: "افتح وِردي",
    desktopPhone: "على هاتفك، افتح هذا العنوان:",
    faqTitle: "أسئلة",
    q1: "هل وِردي مدفوع؟",
    a1: "لا. وِردي مجاني بلا إعلانات، وشفرته مفتوحة المصدر.",
    q2: "أين تُحفظ سجلاتي؟",
    a2: "على جهازك. وإن سجّلت الدخول بحساب Google يحفظ وِردي نسخة في قاعدة بياناته لتستخدمه على أكثر من جهاز. ولا يقرأ تقاريرك إلا من قبلتهم في الدعم.",
    q3: "هل يعمل دون إنترنت؟",
    a3: "نعم. افتح وِردي مرة واحدة وأنت متصل، ثم تستطيع تعليم أعمالك دون إنترنت، ويزامن عند عودة الاتصال.",
    q4: "هل أستطيع تجربته أولًا؟",
    a4: "نعم. النسخة التجريبية تملأ وِردي بسجلات أربعة أشهر للتجربة، وتبقى ورقتك الخاصة منفصلة.",
    footerSource: "المصدر على GitHub",
    footerPrivacy: "الخصوصية",
    footerIssues: "أبلغ عن مشكلة",
    footerLicense: "رخصة MIT أو Apache 2.0",
  },
};

const LANG_KEY = "werdy-site-lang";

function pickLanguage() {
  try {
    const saved = localStorage.getItem(LANG_KEY);
    if (saved && STRINGS[saved]) return saved;
  } catch (_) {
    // Storage can be blocked, for example in private browsing.
  }
  const wanted = (navigator.languages || [navigator.language || "en"]).map((tag) => String(tag).toLowerCase());
  return wanted.some((tag) => tag.startsWith("ar")) ? "ar" : "en";
}

function detectPlatform() {
  const agent = navigator.userAgent || "";
  // iPadOS reports a Mac user agent; touch points tell them apart.
  if (/iPhone|iPad|iPod/.test(agent) || (/Macintosh/.test(agent) && navigator.maxTouchPoints > 1)) return "ios";
  if (/Android/.test(agent)) return "android";
  return "desktop";
}

function applyLanguage(lang) {
  const text = STRINGS[lang];
  const root = document.documentElement;
  root.lang = lang;
  root.dir = lang === "ar" ? "rtl" : "ltr";
  document.title = text.pageTitle;
  for (const node of document.querySelectorAll("[data-i18n]")) {
    const value = text[node.dataset.i18n];
    if (value !== undefined) node.textContent = value;
  }
  for (const node of document.querySelectorAll("[data-i18n-label]")) {
    const value = text[node.dataset.i18nLabel];
    if (value !== undefined) node.setAttribute("aria-label", value);
  }
  for (const node of document.querySelectorAll("[data-i18n-alt]")) {
    const value = text[node.dataset.i18nAlt];
    if (value !== undefined) node.alt = value;
  }
  for (const img of document.querySelectorAll("img[data-src-ar]")) {
    if (!img.dataset.srcEn) img.dataset.srcEn = img.getAttribute("src");
    img.src = lang === "ar" ? img.dataset.srcAr : img.dataset.srcEn;
  }
  const toggle = document.getElementById("lang-toggle");
  toggle.lang = lang === "ar" ? "en" : "ar";
  showPlatformHint(lang);
  showRelease(lang);
}

function showPlatformHint(lang) {
  const platform = detectPlatform();
  const hint = document.getElementById("platform-hint");
  const key = { ios: "hintIos", android: "hintAndroid" }[platform];
  hint.hidden = !key;
  if (key) hint.textContent = STRINGS[lang][key];
}

function showRelease(lang) {
  if (!RELEASE.apkUrl) return;
  const text = STRINGS[lang];
  const box = document.getElementById("apk");
  box.replaceChildren();
  const link = document.createElement("a");
  link.className = "button";
  link.href = RELEASE.apkUrl;
  link.textContent = text.apkReady;
  const note = document.createElement("p");
  note.className = "note";
  note.textContent = text.apkReadyNote;
  box.append(link, note);
}

function markPlatform() {
  const platform = detectPlatform();
  const card = document.querySelector(`[data-platform="${platform}"]`);
  if (!card) return;
  card.classList.add("current");
  card.parentElement.prepend(card);
}

// Forward to the landing site before the page sets itself up.
const movedTo = SITE.movedTo ? SITE.movedTo[pickLanguage()] : null;
if (movedTo) {
  location.replace(movedTo);
}

document.addEventListener("DOMContentLoaded", () => {
  if (movedTo) return;
  let lang = pickLanguage();
  markPlatform();
  applyLanguage(lang);
  document.getElementById("lang-toggle").addEventListener("click", () => {
    lang = lang === "ar" ? "en" : "ar";
    try {
      localStorage.setItem(LANG_KEY, lang);
    } catch (_) {
      // The choice then lasts for this visit only.
    }
    applyLanguage(lang);
  });
});
