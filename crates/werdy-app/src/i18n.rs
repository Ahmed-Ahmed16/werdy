//! UI text from Fluent files (ADR 0025). Code asks for keys, never for text.

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::rc::Rc;
use unic_langid::LanguageIdentifier;
use werdy_core::{Amount, HijriRange, Schedule, Weekday};
use werdy_store::Digits;

/// An amount as a message argument, so a message can pick its plural form.
/// Hundredths divided by 100 print as the same decimal, and it is only shown.
pub fn amount_value(amount: Amount) -> FluentValue<'static> {
    FluentValue::from(amount.hundredths() as f64 / 100.0)
}

/// Rewrites decimal glyphs in displayed text. Stored numbers stay unchanged.
pub fn format_digits(text: &str, digits: Digits) -> String {
    text.chars()
        .map(|ch| {
            let digit_value = match ch {
                '0'..='9' => Some(u32::from(ch) - u32::from('0')),
                '٠'..='٩' => Some(u32::from(ch) - u32::from('٠')),
                '۰'..='۹' => Some(u32::from(ch) - u32::from('۰')),
                _ => None,
            };
            digit_value
                .and_then(|digit| {
                    char::from_u32(match digits {
                        Digits::Western => u32::from('0') + digit,
                        Digits::ArabicIndic => u32::from('٠') + digit,
                    })
                })
                .unwrap_or(ch)
        })
        .collect()
}

/// One number in the chosen digits, with the decimal mark that goes with them:
/// `.` with Western digits and `٫` with Arabic Indic ones. Not for running
/// text, where `.` is also a full stop.
pub fn format_number(number: &str, digits: Digits) -> String {
    let text = format_digits(number, digits);
    match digits {
        Digits::Western => text,
        Digits::ArabicIndic => text.replace('.', "٫"),
    }
}

/// Interface language. Arabic is the default (ADR 0014).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Language {
    /// Arabic, right to left.
    #[default]
    Arabic,
    /// English, left to right.
    English,
}

impl Language {
    /// Reads a stored language code. Unknown codes fall back to Arabic.
    pub fn from_code(code: &str) -> Self {
        match code {
            "en" => Self::English,
            _ => Self::Arabic,
        }
    }

    /// Returns the code stored in settings and used for the `lang` attribute.
    pub fn code(self) -> &'static str {
        match self {
            Self::Arabic => "ar",
            Self::English => "en",
        }
    }

    /// Returns the text direction for the `dir` attribute.
    pub fn dir(self) -> &'static str {
        match self {
            Self::Arabic => "rtl",
            Self::English => "ltr",
        }
    }
}

/// Fluent files for one language, one per feature.
const ARABIC: &[&str] = &[
    include_str!("../../../locales/ar/whats-new.ftl"),
    include_str!("../../../locales/ar/sharing.ftl"),
    include_str!("../../../locales/ar/support.ftl"),
    include_str!("../../../locales/ar/common.ftl"),
    include_str!("../../../locales/ar/sheet.ftl"),
    include_str!("../../../locales/ar/starter.ftl"),
    include_str!("../../../locales/ar/reports.ftl"),
    include_str!("../../../locales/ar/deeds.ftl"),
    include_str!("../../../locales/ar/starter-sets.ftl"),
    include_str!("../../../locales/ar/first-run.ftl"),
    include_str!("../../../locales/ar/settings.ftl"),
    include_str!("../../../locales/ar/reminders.ftl"),
    include_str!("../../../locales/ar/cohort.ftl"),
    include_str!("../../../locales/ar/streak.ftl"),
    include_str!("../../../locales/ar/adhkar.ftl"),
    include_str!("../../../locales/ar/quran.ftl"),
];
const ENGLISH: &[&str] = &[
    include_str!("../../../locales/en/whats-new.ftl"),
    include_str!("../../../locales/en/sharing.ftl"),
    include_str!("../../../locales/en/support.ftl"),
    include_str!("../../../locales/en/common.ftl"),
    include_str!("../../../locales/en/sheet.ftl"),
    include_str!("../../../locales/en/starter.ftl"),
    include_str!("../../../locales/en/reports.ftl"),
    include_str!("../../../locales/en/deeds.ftl"),
    include_str!("../../../locales/en/starter-sets.ftl"),
    include_str!("../../../locales/en/first-run.ftl"),
    include_str!("../../../locales/en/settings.ftl"),
    include_str!("../../../locales/en/reminders.ftl"),
    include_str!("../../../locales/en/cohort.ftl"),
    include_str!("../../../locales/en/streak.ftl"),
    include_str!("../../../locales/en/adhkar.ftl"),
    include_str!("../../../locales/en/quran.ftl"),
];

/// Translations shared by the UI, demo and reminders on this thread.
pub struct Texts(Rc<Catalog>);

#[derive(Default)]
struct Catalog {
    arabic: OnceCell<FluentBundle<FluentResource>>,
    english: OnceCell<FluentBundle<FluentResource>>,
    arabic_indic: OnceCell<FluentBundle<FluentResource>>,
    english_indic: OnceCell<FluentBundle<FluentResource>>,
}

/// Reads a schedule back as one sentence in the selected language.
pub fn schedule_sentence(texts: &Texts, language: Language, schedule: &Schedule) -> String {
    match schedule {
        Schedule::EveryDay => texts.get(language, "schedule-every-day-sentence", &[]),
        Schedule::Weekdays(days) => weekdays_sentence(texts, language, days),
        Schedule::Hijri(range) => hijri_sentence(texts, language, range),
        Schedule::OnceAWeek => texts.get(language, "schedule-once-a-week-sentence", &[]),
        Schedule::WhenItComesUp => texts.get(language, "schedule-when-it-comes-up-sentence", &[]),
    }
}

/// Shows a stored cohort name in the interface language. A name of the form
/// `Cohort <number>` (any spacing around and between the two words) becomes
/// the `cohort-numbered` message with the chosen digits, so "Cohort 2" reads
/// "دفعة 2" in Arabic. Any other name is shown exactly as stored.
pub fn cohort_label(texts: &Texts, language: Language, digits: Digits, stored: &str) -> String {
    let mut words = stored.split_whitespace();
    let number = match (words.next(), words.next(), words.next()) {
        (Some("Cohort"), Some(number), None)
            if number.bytes().all(|byte| byte.is_ascii_digit()) =>
        {
            number.parse::<u64>().ok()
        }
        _ => None,
    };
    match number {
        Some(number) => texts.get_with_digits(
            language,
            digits,
            "cohort-numbered",
            &[("number", FluentValue::from(number))],
        ),
        None => stored.to_owned(),
    }
}

pub const WEEKDAY_ORDER: [Weekday; 7] = [
    Weekday::Saturday,
    Weekday::Sunday,
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
];

fn weekdays_sentence(texts: &Texts, language: Language, days: &BTreeSet<Weekday>) -> String {
    if days.is_empty() {
        return texts.get(language, "schedule-no-weekdays", &[]);
    }
    let names = WEEKDAY_ORDER
        .into_iter()
        .filter(|day| days.contains(day))
        .map(|day| texts.get(language, weekday_key(day), &[]))
        .collect::<Vec<_>>();
    let names = join_localized_list(&names, |key| texts.get(language, key, &[]));
    texts.get(
        language,
        "schedule-weekdays-sentence",
        &[("days", FluentValue::from(names))],
    )
}

pub(crate) fn join_localized_list(names: &[String], text: impl Fn(&str) -> String) -> String {
    let Some((last, first)) = names.split_last() else {
        return String::new();
    };
    if first.is_empty() {
        return last.clone();
    }
    let separator = if first.len() == 1 {
        "schedule-pair-separator"
    } else {
        "schedule-final-separator"
    };
    format!(
        "{}{}{}",
        first.join(&text("schedule-list-separator")),
        text(separator),
        last
    )
}

fn hijri_sentence(texts: &Texts, language: Language, range: &HijriRange) -> String {
    let choice = crate::editor_data::ranges()
        .ok()
        .into_iter()
        .flatten()
        .find(|choice| choice.range().ok().as_ref() == Some(range));
    let Some(choice) = choice else {
        return texts.get(language, "schedule-hijri-unavailable", &[]);
    };
    let name = texts.get(
        language,
        &format!("range-{}", choice.key.replace('_', "-")),
        &[],
    );
    texts.get(
        language,
        "schedule-hijri-sentence",
        &[("range", FluentValue::from(name))],
    )
}

pub fn weekday_key(day: Weekday) -> &'static str {
    match day {
        Weekday::Monday => "weekday-monday",
        Weekday::Tuesday => "weekday-tuesday",
        Weekday::Wednesday => "weekday-wednesday",
        Weekday::Thursday => "weekday-thursday",
        Weekday::Friday => "weekday-friday",
        Weekday::Saturday => "weekday-saturday",
        Weekday::Sunday => "weekday-sunday",
    }
}

impl Texts {
    /// Parse each language and digit combination on first use.
    pub fn load() -> Self {
        thread_local! {
            static CATALOG: Rc<Catalog> = Rc::default();
        }
        Self(CATALOG.with(Rc::clone))
    }

    /// Returns the text for a key. A missing key shows the key itself, so a
    /// gap is visible and never a crash.
    pub fn get(&self, language: Language, key: &str, args: &[(&str, FluentValue<'_>)]) -> String {
        self.get_with_digits(language, Digits::Western, key, args)
    }

    /// Formats number arguments with chosen digits while preserving text arguments.
    pub fn get_with_digits(
        &self,
        language: Language,
        digits: Digits,
        key: &str,
        args: &[(&str, FluentValue<'_>)],
    ) -> String {
        let entry = match (language, digits) {
            (Language::Arabic, Digits::Western) => &self.0.arabic,
            (Language::English, Digits::Western) => &self.0.english,
            (Language::Arabic, Digits::ArabicIndic) => &self.0.arabic_indic,
            (Language::English, Digits::ArabicIndic) => &self.0.english_indic,
        };
        let sources = match language {
            Language::Arabic => ARABIC,
            Language::English => ENGLISH,
        };
        Self::format(
            entry.get_or_init(|| bundle(language, sources, digits)),
            language,
            key,
            args,
        )
    }

    fn format(
        bundle: &FluentBundle<FluentResource>,
        language: Language,
        key: &str,
        args: &[(&str, FluentValue<'_>)],
    ) -> String {
        let Some(pattern) = bundle.get_message(key).and_then(|message| message.value()) else {
            return key.to_owned();
        };
        let mut fluent_args = FluentArgs::new();
        for (name, value) in args {
            fluent_args.set(*name, value.clone());
            if language == Language::Arabic {
                fluent_args.set(format!("{name}-form"), arabic_plural_selector(value));
            }
        }
        let mut errors = Vec::new();
        bundle
            .format_pattern(pattern, Some(&fluent_args), &mut errors)
            .into_owned()
    }
}

fn bundle(language: Language, sources: &[&str], digits: Digits) -> FluentBundle<FluentResource> {
    let locale: Vec<LanguageIdentifier> = language.code().parse().into_iter().collect();
    let mut bundle = FluentBundle::new(locale);
    if digits == Digits::ArabicIndic {
        bundle.set_formatter(Some(|value, _| match value {
            FluentValue::Number(number) => {
                Some(format_number(&number.as_string(), Digits::ArabicIndic))
            }
            _ => None,
        }));
    }
    for source in sources {
        let source = match language {
            Language::Arabic => select_on_plural_form(source),
            Language::English => (*source).to_owned(),
        };
        let resource = match FluentResource::try_new(source) {
            Ok(resource) => resource,
            Err((partial, _errors)) => partial,
        };
        bundle.add_resource_overriding(resource);
    }
    bundle
}

/// Points every `$name ->` selector at `$name-form`. Only the selector moves,
/// so `{ $name }` still shows the real number (#506).
fn select_on_plural_form(source: &str) -> String {
    let mut pieces = source.split("->").peekable();
    let mut rewritten = String::with_capacity(source.len());
    while let Some(piece) = pieces.next() {
        if pieces.peek().is_none() {
            rewritten.push_str(piece);
            break;
        }
        let head = piece.trim_end();
        let before_name =
            head.trim_end_matches(|ch: char| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'));
        if before_name.ends_with('$') && before_name.len() < head.len() {
            rewritten.push_str(head);
            rewritten.push_str("-form");
            rewritten.push_str(&piece[head.len()..]);
        } else {
            rewritten.push_str(piece);
        }
        rewritten.push_str("->");
    }
    rewritten
}

/// What an Arabic selector matches on. Arabic picks the noun by the last two
/// digits, but the plural library compares the whole number (#506). So from
/// 100 up we name the form here. A number with a fraction takes `other`
/// (#530), which the library gets wrong by looking at the whole part. Every
/// other value goes to the library as is.
fn arabic_plural_selector<'a>(value: &FluentValue<'a>) -> FluentValue<'a> {
    match value {
        FluentValue::Number(number) if number.value.fract() != 0.0 => FluentValue::from("other"),
        FluentValue::Number(number) if number.value.abs() >= 100.0 => {
            let last_two = number.value.abs() % 100.0;
            FluentValue::from(if (3.0..=10.0).contains(&last_two) {
                "few"
            } else if (11.0..=99.0).contains(&last_two) {
                "many"
            } else {
                "other"
            })
        }
        _ => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use fluent_bundle::{FluentResource, FluentValue};

    use super::{ARABIC, ENGLISH, Language, Texts};
    use werdy_store::Digits;

    #[test]
    fn a_lookup_only_loads_the_requested_translation_bundle() {
        let texts = Texts(std::rc::Rc::default());
        assert!(texts.0.arabic.get().is_none());
        assert_ne!(texts.get(Language::Arabic, "app-name", &[]), "app-name");
        assert!(texts.0.arabic.get().is_some());
        assert!(texts.0.arabic_indic.get().is_none());
        assert!(texts.0.english.get().is_none());
        assert!(texts.0.english_indic.get().is_none());
    }

    #[test]
    fn digits_convert_ascii_fluent_and_existing_arabic_glyphs() {
        assert_eq!(
            super::format_digits("2026: ٣ of ۵ ✓", Digits::Western),
            "2026: 3 of 5 ✓"
        );
        assert_eq!(
            super::format_digits("2026: ٣ of ۵ ✓", Digits::ArabicIndic),
            "٢٠٢٦: ٣ of ٥ ✓"
        );
        let fluent = Texts::load().get(
            Language::Arabic,
            "count-progress",
            &[
                ("count", FluentValue::from(3)),
                ("target", FluentValue::from(5)),
            ],
        );
        assert_eq!(
            super::format_digits(&fluent, Digits::Western).replace(['\u{2068}', '\u{2069}'], ""),
            "3 من 5"
        );
        assert_eq!(
            super::format_digits(&fluent, Digits::ArabicIndic)
                .replace(['\u{2068}', '\u{2069}'], ""),
            "٣ من ٥"
        );
    }

    fn cohort(language: Language, digits: Digits, stored: &str) -> String {
        super::cohort_label(&Texts::load(), language, digits, stored)
            .replace(['\u{2068}', '\u{2069}'], "")
    }

    #[test]
    fn numbered_cohort_reads_in_the_interface_language() {
        assert_eq!(
            cohort(Language::Arabic, Digits::Western, "Cohort 1"),
            "دفعة 1"
        );
        assert_eq!(
            cohort(Language::Arabic, Digits::Western, "Cohort 2"),
            "دفعة 2"
        );
        assert_eq!(
            cohort(Language::English, Digits::Western, "Cohort 1"),
            "Cohort 1"
        );
        assert_eq!(
            cohort(Language::English, Digits::Western, "Cohort 2"),
            "Cohort 2"
        );
    }

    #[test]
    fn numbered_cohort_keeps_numbers_above_nine_and_follows_the_digits_setting() {
        assert_eq!(
            cohort(Language::Arabic, Digits::Western, "Cohort 12"),
            "دفعة 12"
        );
        assert_eq!(
            cohort(Language::Arabic, Digits::ArabicIndic, "Cohort 12"),
            "دفعة ١٢"
        );
        assert_eq!(
            cohort(Language::English, Digits::ArabicIndic, "Cohort 12"),
            "Cohort ١٢"
        );
    }

    #[test]
    fn numbered_cohort_ignores_extra_spaces() {
        assert_eq!(
            cohort(Language::Arabic, Digits::Western, "  Cohort   3 "),
            "دفعة 3"
        );
        assert_eq!(
            cohort(Language::English, Digits::Western, "Cohort\t3"),
            "Cohort 3"
        );
    }

    #[test]
    fn any_other_cohort_name_is_shown_as_stored() {
        for stored in [
            "Group",
            "Cohort",
            "Cohort A",
            "Cohort 2 boys",
            "cohort 2",
            "Cohort -2",
            "Cohort ٢",
            "Cohort 99999999999999999999999",
            "الدفعة ١",
            "",
        ] {
            assert_eq!(
                cohort(Language::Arabic, Digits::ArabicIndic, stored),
                stored
            );
        }
    }

    fn message_ids(source: &str) -> Result<BTreeSet<String>, String> {
        let resource = FluentResource::try_new(source.to_owned())
            .map_err(|(_, errors)| format!("{errors:?}"))?;
        Ok(resource
            .entries()
            .filter_map(|entry| match entry {
                fluent_syntax::ast::Entry::Message(message) => Some(message.id.name.to_owned()),
                _ => None,
            })
            .collect())
    }

    #[test]
    fn every_arabic_key_exists_in_english_and_the_reverse() -> Result<(), String> {
        assert_eq!(ARABIC.len(), ENGLISH.len());
        for (arabic, english) in ARABIC.iter().zip(ENGLISH) {
            let arabic_ids = message_ids(arabic)?;
            let english_ids = message_ids(english)?;
            let only_arabic: Vec<_> = arabic_ids.difference(&english_ids).collect();
            let only_english: Vec<_> = english_ids.difference(&arabic_ids).collect();
            assert!(
                only_arabic.is_empty(),
                "missing in English: {only_arabic:?}"
            );
            assert!(
                only_english.is_empty(),
                "missing in Arabic: {only_english:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn streak_and_badge_terms_stay_in_the_streak_file() {
        // Decision 0068 brings streaks and badges back, opt out, in their
        // own file. Other copy still never talks about them (0026).
        for source in ARABIC.iter().chain(ENGLISH) {
            if source.contains("\nstreak-title =") {
                continue;
            }
            let lower = source.to_lowercase();
            for forbidden in ["streak", "badge", "سلسلة", "ستريك", "شارة"] {
                assert!(!lower.contains(forbidden), "found {forbidden}");
            }
        }
    }

    /// The sharing role is called Support / دعم (#167). The old words
    /// "watch" and the Arabic root تابع (as in متابع) must not come back
    /// in sharing copy. Fluent keys keep their old `watch` names, so only
    /// the text after `=` is checked.
    #[test]
    fn sharing_role_copy_says_support_not_watcher() {
        for source in ARABIC.iter().chain(ENGLISH) {
            for line in source.lines() {
                let Some((key, text)) = line.split_once('=') else {
                    continue;
                };
                let lower = text.to_lowercase();
                assert!(!lower.contains("watch"), "{key} still says watch: {text}");
                let sharing_key = key.contains("watch") || key.starts_with("sharing-");
                if sharing_key {
                    assert!(!text.contains("تابع"), "{key} still uses تابع: {text}");
                }
            }
        }
        let texts = Texts::load();
        assert_eq!(
            texts.get(Language::English, "sharing-watchers", &[]),
            "People who support me"
        );
        assert_eq!(
            texts.get(Language::Arabic, "sharing-watchers", &[]),
            "من يدعمونني"
        );
    }

    #[test]
    fn variables_are_filled_in() {
        let texts = Texts::load();

        let text = texts.get(
            Language::English,
            "count-progress",
            &[
                ("count", FluentValue::from(3)),
                ("target", FluentValue::from(5)),
            ],
        );

        assert_eq!(text.replace(['\u{2068}', '\u{2069}'], ""), "3 of 5");
    }

    #[test]
    fn every_slot_and_group_has_a_name_in_both_languages() -> Result<(), String> {
        let texts = Texts::load();
        let catalog = werdy_data::builtin().map_err(|error| error.to_string())?;
        for place in &catalog.sheet_order {
            let key = crate::starter::place_name_key(place);
            for language in [Language::Arabic, Language::English] {
                assert_ne!(texts.get(language, &key, &[]), key, "{language:?}");
            }
        }
        assert_eq!(
            texts.get(Language::Arabic, "group-heart_and_character", &[]),
            "القلب والأخلاق"
        );
        assert_eq!(texts.get(Language::Arabic, "editor-group", &[]), "مجموعة");
        Ok(())
    }

    #[test]
    fn a_missing_key_shows_the_key() {
        assert_eq!(
            Texts::load().get(Language::Arabic, "no-such-key", &[]),
            "no-such-key"
        );
    }

    #[test]
    fn arabic_is_the_default_and_reads_right_to_left() {
        assert_eq!(Language::default().dir(), "rtl");
        assert_eq!(Language::from_code("xx"), Language::Arabic);
        assert_eq!(Language::from_code("en").dir(), "ltr");
    }

    #[test]
    fn owner_reference_hijri_month_exists_in_both_languages() {
        let texts = Texts::load();
        assert_eq!(
            texts.get(Language::English, "hijri-month-5", &[]),
            "Jumada al Ula"
        );
        assert_eq!(
            texts.get(Language::Arabic, "hijri-month-5", &[]),
            "جمادى الأولى"
        );
    }

    #[test]
    fn report_lead_uses_deed_name_in_both_languages() {
        let texts = Texts::load();
        let english = texts.get(
            Language::English,
            "reports-lead-missed",
            &[("deed", FluentValue::from("Witr"))],
        );
        let arabic = texts.get(
            Language::Arabic,
            "reports-lead-missed",
            &[("deed", FluentValue::from("الوتر"))],
        );
        assert_eq!(
            english.replace(['\u{2068}', '\u{2069}'], ""),
            "Most missed: Witr."
        );
        assert_eq!(
            arabic.replace(['\u{2068}', '\u{2069}'], ""),
            "أكثر ما فاتك: الوتر."
        );
    }

    #[test]
    fn the_count_past_a_hundred_follows_the_arabic_plural_form() {
        let texts = Texts::load();
        for (count, arabic) in [
            (101, "قلتها 101 مرة"),
            (103, "قلتها 103 مرات"),
            (110, "قلتها 110 مرات"),
            (137, "قلتها 137 مرة"),
            (200, "قلتها 200 مرة"),
        ] {
            let args = [("count", FluentValue::from(count))];
            let rendered = texts.get(Language::Arabic, "adhkar-said", &args);
            assert_eq!(rendered.replace(['\u{2068}', '\u{2069}'], ""), arabic);
        }
    }

    #[test]
    fn counted_report_nouns_follow_arabic_and_english_plural_forms() {
        let texts = Texts::load();
        let due_deeds_arabic = [
            "عمل واحد مستحق",
            "عملين مستحقين",
            "3 أعمال مستحقة",
            "11 عملًا مستحقًا",
            "100 عمل مستحق",
        ];
        let due_deeds_english = ["1 due deed", "2 due deeds"];
        let cases = [
            (
                "reports-score-due",
                "due",
                due_deeds_arabic,
                due_deeds_english,
            ),
            (
                "reports-category-due",
                "due",
                due_deeds_arabic,
                due_deeds_english,
            ),
            (
                "reports-day-value",
                "due",
                due_deeds_arabic,
                due_deeds_english,
            ),
            (
                "reports-month-value",
                "due",
                due_deeds_arabic,
                due_deeds_english,
            ),
            (
                "reports-cell-due",
                "due",
                [
                    "عمل واحد مستحق",
                    "عملان مستحقان",
                    "3 أعمال مستحقة",
                    "11 عملًا مستحقًا",
                    "100 عمل مستحق",
                ],
                ["1 due deed", "2 due deeds"],
            ),
            (
                "reports-deed-due",
                "due",
                [
                    "يوم واحد مستحق",
                    "يومين مستحقين",
                    "3 أيام مستحقة",
                    "11 يومًا مستحقًا",
                    "100 يوم مستحق",
                ],
                ["1 due day", "2 due days"],
            ),
            (
                "reports-missed-days",
                "days",
                [
                    "يوم واحد مستحق غير مكتمل",
                    "يومان مستحقان غير مكتملين",
                    "3 أيام مستحقة غير مكتملة",
                    "11 يومًا مستحقًا غير مكتمل",
                    "100 يوم مستحق غير مكتمل",
                ],
                ["1 due day not done", "2 due days not done"],
            ),
        ];
        for (key, count_arg, arabic, english) in cases {
            for (index, count) in [1, 2, 3, 11, 100].into_iter().enumerate() {
                let args = [
                    (count_arg, FluentValue::from(count)),
                    ("day", FluentValue::from(7)),
                    ("month", FluentValue::from("October")),
                    ("year", FluentValue::from(2026)),
                    ("percent", FluentValue::from(50)),
                ];
                let rendered = texts.get(Language::Arabic, key, &args);
                let rendered = rendered.replace(['\u{2068}', '\u{2069}'], "");
                assert!(rendered.contains(arabic[index]), "{key}: {rendered}");
                if index < 2 {
                    let rendered = texts.get(Language::English, key, &args);
                    let rendered = rendered.replace(['\u{2068}', '\u{2069}'], "");
                    assert!(rendered.contains(english[index]), "{key}: {rendered}");
                }
            }
        }
    }

    /// Arabic picks the noun by the last two digits, so 103 reads like 3 and
    /// 117 like 17 (#506). The plural library compares the whole number.
    #[test]
    fn arabic_counts_above_one_hundred_follow_the_last_two_digits() {
        let texts = Texts::load();
        let count = |digits, count: u32| {
            texts
                .get_with_digits(
                    Language::Arabic,
                    digits,
                    "first-run-set-count",
                    &[("count", FluentValue::from(count))],
                )
                .replace(['\u{2068}', '\u{2069}'], "")
        };
        for (number, noun) in [
            (3, "أعمال"),
            (10, "أعمال"),
            (11, "عملًا"),
            (99, "عملًا"),
            (100, "عمل"),
            (101, "عمل"),
            (102, "عمل"),
            (103, "أعمال"),
            (110, "أعمال"),
            (111, "عملًا"),
            (117, "عملًا"),
            (199, "عملًا"),
            (200, "عمل"),
            (203, "أعمال"),
            (211, "عملًا"),
            (1000, "عمل"),
            (1005, "أعمال"),
        ] {
            assert_eq!(count(Digits::Western, number), format!("{number} {noun}"));
        }
        assert_eq!(count(Digits::Western, 0), "لا أعمال");
        assert_eq!(count(Digits::Western, 1), "عمل واحد");
        assert_eq!(count(Digits::Western, 2), "عملان");
        assert_eq!(count(Digits::ArabicIndic, 117), "١١٧ عملًا");
    }

    #[test]
    fn every_arabic_selector_reads_the_plural_form() -> Result<(), String> {
        let mut selectors = 0;
        for source in ARABIC {
            let rewritten = super::select_on_plural_form(source);
            message_ids(&rewritten)?;
            let mut heads = rewritten.split("->").collect::<Vec<_>>();
            heads.pop();
            for head in heads {
                let selector = head.trim_end().rsplit('{').next().unwrap_or_default();
                let selector = selector.trim();
                assert!(
                    selector.starts_with('$') && selector.ends_with("-form"),
                    "selector not rewritten: {selector}"
                );
                selectors += 1;
            }
        }
        assert!(selectors > 0);
        Ok(())
    }

    #[test]
    fn sheet_and_streak_plurals_above_one_hundred_use_few_and_many() {
        let texts = Texts::load();
        for (key, argument, few, many) in [
            ("note-count", "count", "103 ملاحظات", "117 ملاحظة"),
            (
                "sheet-milestone-chip",
                "days",
                "103 أيام من التدوين",
                "117 يومًا من التدوين",
            ),
            ("streak-days-unit", "days", "أيام", "يومًا"),
            (
                "streak-best",
                "days",
                "أفضل ستريك لك: 103 أيام",
                "أفضل ستريك لك: 117 يومًا",
            ),
        ] {
            for (number, expected) in [(103, few), (117, many)] {
                let args = [(argument, FluentValue::from(number))];
                let rendered = texts.get(Language::Arabic, key, &args);
                assert_eq!(
                    rendered.replace(['\u{2068}', '\u{2069}'], ""),
                    expected,
                    "{key}"
                );
            }
        }
    }

    #[test]
    fn report_change_line_names_the_points_and_the_previous_percent() {
        let texts = Texts::load();
        let args = [
            ("points", FluentValue::from(6)),
            ("percent", FluentValue::from(66)),
        ];
        for (key, english, arabic) in [
            (
                "reports-change-up",
                "Up 6 from the previous period (66%)",
                "أعلى بـ 6 من الفترة السابقة (66%)",
            ),
            (
                "reports-change-down",
                "Down 6 from the previous period (66%)",
                "أقل بـ 6 من الفترة السابقة (66%)",
            ),
        ] {
            for (language, expected) in [(Language::English, english), (Language::Arabic, arabic)] {
                let rendered = texts.get(language, key, &args);
                assert_eq!(rendered.replace(['\u{2068}', '\u{2069}'], ""), expected);
            }
        }
    }

    #[test]
    fn target_units_follow_count_forms() {
        let texts = Texts::load();
        for (unit_key, count, arabic, english) in [
            ("unit-pages", 1, "الهدف: صفحة", "Target: 1 page"),
            ("unit-pages", 2, "الهدف: صفحتان", "Target: 2 pages"),
            ("unit-pages", 3, "الهدف: 3 صفحات", "Target: 3 pages"),
            ("unit-pages", 11, "الهدف: 11 صفحةً", "Target: 11 pages"),
            ("unit-pages", 100, "الهدف: 100 صفحة", "Target: 100 pages"),
            ("unit-rakaat", 1, "الهدف: ركعة", "Target: 1 rakah"),
            ("unit-rakaat", 2, "الهدف: ركعتان", "Target: 2 rakaat"),
            ("unit-rakaat", 3, "الهدف: 3 ركعات", "Target: 3 rakaat"),
            ("unit-rakaat", 11, "الهدف: 11 ركعةً", "Target: 11 rakaat"),
            ("unit-rakaat", 100, "الهدف: 100 ركعة", "Target: 100 rakaat"),
            ("unit-times", 1, "الهدف: مرة", "Target: 1 time"),
            ("unit-times", 2, "الهدف: مرتان", "Target: 2 times"),
            ("unit-times", 3, "الهدف: 3 مرات", "Target: 3 times"),
            ("unit-times", 11, "الهدف: 11 مرةً", "Target: 11 times"),
            ("unit-times", 100, "الهدف: 100 مرة", "Target: 100 times"),
            ("unit-hours", 1, "الهدف: ساعة", "Target: 1 hour"),
            ("unit-hours", 2, "الهدف: ساعتان", "Target: 2 hours"),
            ("unit-hours", 3, "الهدف: 3 ساعات", "Target: 3 hours"),
            ("unit-hours", 11, "الهدف: 11 ساعةً", "Target: 11 hours"),
            ("unit-hours", 100, "الهدف: 100 ساعة", "Target: 100 hours"),
        ] {
            for (language, expected) in [(Language::Arabic, arabic), (Language::English, english)] {
                let unit = texts.get(language, unit_key, &[("count", FluentValue::from(count))]);
                let rendered = texts.get(
                    language,
                    "deeds-target",
                    &[
                        ("amount", FluentValue::from(count)),
                        ("unit", FluentValue::from(unit)),
                    ],
                );
                assert_eq!(rendered.replace(['\u{2068}', '\u{2069}'], ""), expected);
            }
        }
    }

    #[test]
    fn decimal_amounts_read_in_both_languages_and_digit_settings() {
        use super::Digits::{ArabicIndic, Western};
        let texts = Texts::load();
        // Hundredths, the Arabic line and the English line.
        for (hundredths, digits, arabic, english) in [
            (2000, ArabicIndic, "الهدف: ٢٠ صفحةً", "Target: ٢٠ pages"),
            (2050, ArabicIndic, "الهدف: ٢٠٫٥ صفحة", "Target: ٢٠٫٥ pages"),
            (50, ArabicIndic, "الهدف: ٠٫٥ صفحة", "Target: ٠٫٥ pages"),
            (
                2033,
                ArabicIndic,
                "الهدف: ٢٠٫٣٣ صفحة",
                "Target: ٢٠٫٣٣ pages",
            ),
            (50, Western, "الهدف: 0.5 صفحة", "Target: 0.5 pages"),
            (150, Western, "الهدف: 1.5 صفحة", "Target: 1.5 pages"),
            (350, Western, "الهدف: 3.5 صفحة", "Target: 3.5 pages"),
            (1150, Western, "الهدف: 11.5 صفحة", "Target: 11.5 pages"),
            (2050, Western, "الهدف: 20.5 صفحة", "Target: 20.5 pages"),
            (10050, Western, "الهدف: 100.5 صفحة", "Target: 100.5 pages"),
        ] {
            let amount = werdy_core::Amount::from_hundredths(hundredths).expect("in range");
            for (language, expected) in [(Language::Arabic, arabic), (Language::English, english)] {
                let line = |key, args: &[(&str, FluentValue<'_>)]| {
                    texts.get_with_digits(language, digits, key, args)
                };
                let unit = line("unit-pages", &[("count", super::amount_value(amount))]);
                let rendered = line(
                    "deeds-target",
                    &[
                        ("amount", super::amount_value(amount)),
                        ("unit", FluentValue::from(unit)),
                    ],
                );
                assert_eq!(rendered.replace(['\u{2068}', '\u{2069}'], ""), expected);
            }
        }
    }

    #[test]
    fn counted_report_still_uses_arabic_indic_digits() {
        let rendered = Texts::load().get_with_digits(
            Language::Arabic,
            Digits::ArabicIndic,
            "reports-missed-days",
            &[("days", FluentValue::from(3))],
        );
        assert_eq!(
            rendered.replace(['\u{2068}', '\u{2069}'], ""),
            "٣ أيام مستحقة غير مكتملة"
        );
    }

    #[test]
    fn schedule_sentences_read_back_daily_weekdays_and_hijri_in_both_languages() {
        use werdy_core::{HijriRange, Schedule, Weekday};
        let texts = Texts::load();
        let cases = [
            (Schedule::EveryDay, "Due every day.", "مستحق كل يوم."),
            (
                Schedule::Weekdays(BTreeSet::from([Weekday::Monday, Weekday::Thursday])),
                "Due every Monday and Thursday.",
                "مستحق كل الاثنين والخميس.",
            ),
            (
                Schedule::Weekdays(BTreeSet::from([Weekday::Saturday])),
                "Due every Saturday.",
                "مستحق كل السبت.",
            ),
            (
                Schedule::Weekdays(BTreeSet::from([
                    Weekday::Saturday,
                    Weekday::Monday,
                    Weekday::Thursday,
                ])),
                "Due every Saturday, Monday, and Thursday.",
                "مستحق كل السبت، الاثنين، والخميس.",
            ),
            (
                Schedule::Hijri(HijriRange::ramadan()),
                "Due during Ramadan.",
                "مستحق خلال رمضان.",
            ),
            (
                Schedule::OnceAWeek,
                "Due once a week, on the day you mark it. The week runs Saturday to Friday. With no mark by the end of Friday, it counts as missed on Friday.",
                "مستحق مرة في الأسبوع، في اليوم الذي تسجله فيه. الأسبوع من السبت إلى الجمعة. إن لم تسجله حتى نهاية الجمعة يُحسب فائتًا يوم الجمعة.",
            ),
            (
                Schedule::WhenItComesUp,
                "Counts only on a day you mark it. Left unmarked, it is never missed.",
                "يحسب فقط في يوم تسجله فيه. إن لم تسجله فلا يعد فائتًا.",
            ),
        ];
        for (schedule, english, arabic) in cases {
            assert_eq!(
                super::schedule_sentence(&texts, Language::English, &schedule)
                    .replace(['\u{2068}', '\u{2069}'], ""),
                english
            );
            assert_eq!(
                super::schedule_sentence(&texts, Language::Arabic, &schedule)
                    .replace(['\u{2068}', '\u{2069}'], ""),
                arabic
            );
        }
    }
}
