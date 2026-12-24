use std::collections::BTreeSet;

use fluent_syntax::{ast, parser};
use werdy_data::{Error, Schedule, Weekday, builtin, load, parse};

/// A small valid file. Tests break one part of it at a time.
const SMALL: &str = r#"
slots = ["fajr", "night"]
groups = ["dua"]
sheet_order = ["fajr", "night", "dua"]
categories = ["prayer", "adhkar"]
hijri_ranges = ["ramadan"]

[[units]]
key = "rakaat"
name = "unit-rakaat"

[[deeds]]
key = "fajr_on_time"
name = "deed-fajr-on-time"
slot = "fajr"
category = "prayer"
schedule = "every_day"

[[deeds]]
key = "qiyam"
name = "deed-qiyam"
slot = "night"
category = "prayer"
schedule = { hijri = "ramadan" }
target = { amount = 4, unit = "rakaat" }

[[sets]]
key = "basic"
name = "set-basic"
deeds = ["fajr_on_time", "qiyam"]
"#;

const SMALL_FTL: &str = "\
# Names for the small file.
set-basic = Basic
deed-fajr-on-time = Fajr on time
deed-qiyam = Qiyam
unit-rakaat =
    { $count ->
        [one] rakah
       *[other] rakaat
    }
";

#[test]
fn every_set_uses_only_known_keys() {
    let catalog = builtin().expect("the shipped starter sets load");
    for set in &catalog.sets {
        for deed in catalog.deeds_in(set) {
            let place = deed.place();
            assert!(
                catalog
                    .slots
                    .iter()
                    .chain(&catalog.groups)
                    .any(|key| key == place),
                "{}",
                deed.key
            );
            assert!(catalog.categories.contains(&deed.category), "{}", deed.key);
            if let Schedule::Hijri(range) = &deed.schedule {
                assert!(catalog.hijri_ranges.contains(range), "{}", deed.key);
            }
        }
    }

    let bad_slot = SMALL.replace("slot = \"fajr\"", "slot = \"dawn\"");
    assert_eq!(
        parse(&bad_slot),
        Err(Error::UnknownSlot {
            deed: "fajr_on_time".into(),
            slot: "dawn".into()
        })
    );
    let bad_range = SMALL.replace("hijri = \"ramadan\"", "hijri = \"shaban\"");
    assert_eq!(
        parse(&bad_range),
        Err(Error::UnknownHijriRange {
            deed: "qiyam".into(),
            range: "shaban".into()
        })
    );
    let bad_category = SMALL.replace("category = \"prayer\"", "category = \"sport\"");
    assert!(matches!(
        parse(&bad_category),
        Err(Error::UnknownCategory { .. })
    ));
}

#[test]
fn deed_keys_are_unique() {
    let catalog = builtin().expect("the shipped starter sets load");
    let keys: BTreeSet<&str> = catalog.deeds.iter().map(|deed| deed.key.as_str()).collect();
    assert_eq!(keys.len(), catalog.deeds.len());

    let copy = SMALL.replace("key = \"qiyam\"", "key = \"fajr_on_time\"");
    assert_eq!(
        parse(&copy),
        Err(Error::DuplicateKey {
            kind: "deed",
            key: "fajr_on_time".into()
        })
    );
}

#[test]
fn overlapping_sets_share_one_deed() {
    let catalog = builtin().expect("the shipped starter sets load");
    let in_set = |set_key: &str| {
        let set = catalog.set(set_key).expect("set exists");
        set.deeds.contains(&"sleep_adhkar".to_owned())
    };
    assert!(in_set("morning_evening"));
    assert!(in_set("daily_adhkar"));
    let copies = catalog
        .deeds
        .iter()
        .filter(|deed| deed.key == "sleep_adhkar")
        .count();
    assert_eq!(copies, 1);
}

#[test]
fn academy_levels_load_in_card_order() {
    let catalog = builtin().expect("the shipped starter sets load");
    let levels = catalog.level_sets();
    assert_eq!(
        levels
            .iter()
            .map(|set| set.key.as_str())
            .collect::<Vec<_>>(),
        ["level_1", "levels_2_3", "level_advanced"]
    );
    assert_eq!(
        levels
            .iter()
            .filter_map(|set| set.level.as_ref().map(|level| level.order))
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
}

#[test]
fn every_academy_level_offers_three_sets_in_order() {
    let catalog = builtin().expect("the shipped starter sets load");
    for set in catalog.level_sets() {
        let offers = &set.level.as_ref().expect("level details").offers;
        assert_eq!(
            offers
                .iter()
                .map(|offer| offer.set.as_str())
                .collect::<Vec<_>>(),
            ["five_prayers", "fasting_seasons", "ramadan"]
        );
        assert_eq!(
            offers.iter().map(|offer| offer.ticked).collect::<Vec<_>>(),
            [true, false, false]
        );
    }
}

#[test]
fn invalid_academy_offers_are_rejected() {
    let text = include_str!("../../../data/starter-sets.toml");
    for (replacement, expected) in [
        (
            "missing_set",
            Error::UnknownOfferedSet {
                level: "level_1".into(),
                set: "missing_set".into(),
            },
        ),
        (
            "levels_2_3",
            Error::LevelOfferedAsExtra {
                level: "level_1".into(),
                set: "levels_2_3".into(),
            },
        ),
    ] {
        let changed = text.replacen(
            "{ set = \"five_prayers\"",
            &format!("{{ set = \"{replacement}\""),
            1,
        );
        assert_ne!(changed, text);
        assert_eq!(parse(&changed), Err(expected));
    }
    let duplicate = text.replacen("{ set = \"fasting_seasons\"", "{ set = \"five_prayers\"", 1);
    assert_ne!(duplicate, text);
    assert_eq!(
        parse(&duplicate),
        Err(Error::DuplicateOffer {
            level: "level_1".into(),
            set: "five_prayers".into()
        })
    );
}

#[test]
fn academy_offer_why_keys_exist_in_both_locales() {
    let text = include_str!("../../../data/starter-sets.toml");
    let ar = include_str!("../../../locales/ar/starter-sets.ftl");
    let en = include_str!("../../../locales/en/starter-sets.ftl");
    let changed = text.replacen("level-offer-why-five-prayers", "missing-offer-why", 1);
    assert_ne!(changed, text);
    assert_eq!(
        load(&changed, ar, en),
        Err(Error::MissingName {
            locale: "ar",
            name: "missing-offer-why".into()
        })
    );
    let ar_with_key = format!("{ar}\nmissing-offer-why = Example\n");
    assert_eq!(
        load(&changed, &ar_with_key, en),
        Err(Error::MissingName {
            locale: "en",
            name: "missing-offer-why".into()
        })
    );
}

#[test]
fn duplicate_academy_level_order_is_rejected() {
    let text = include_str!("../../../data/starter-sets.toml");
    let duplicate = text.replacen(
        "level = { order = 2, title =",
        "level = { order = 1, title =",
        1,
    );
    assert_ne!(duplicate, text);
    assert_eq!(
        parse(&duplicate),
        Err(Error::DuplicateKey {
            kind: "level order",
            key: "1".into()
        })
    );
}

#[test]
fn unknown_academy_level_title_or_summary_is_rejected_in_both_locales() {
    let text = include_str!("../../../data/starter-sets.toml");
    let ar = include_str!("../../../locales/ar/starter-sets.ftl");
    let en = include_str!("../../../locales/en/starter-sets.ftl");
    for (old, missing) in [
        ("level-card-1-title", "unknown-level-title"),
        ("level-card-1-summary", "unknown-level-summary"),
    ] {
        let changed = text.replacen(old, missing, 1);
        assert_ne!(changed, text);
        assert_eq!(
            load(&changed, ar, en),
            Err(Error::MissingName {
                locale: "ar",
                name: missing.into()
            })
        );
        let ar_with_key = format!("{ar}\n{missing} = placeholder\n");
        assert_eq!(
            load(&changed, &ar_with_key, en),
            Err(Error::MissingName {
                locale: "en",
                name: missing.into()
            })
        );
    }
}

#[test]
fn every_name_key_exists_in_ar_and_en() {
    builtin().expect("the shipped starter sets load");
    assert!(load(SMALL, SMALL_FTL, SMALL_FTL).is_ok());

    let en_without_qiyam = SMALL_FTL.replace("deed-qiyam = Qiyam\n", "");
    assert_eq!(
        load(SMALL, SMALL_FTL, &en_without_qiyam),
        Err(Error::MissingName {
            locale: "en",
            name: "deed-qiyam".into()
        })
    );
}

#[test]
fn shipped_names_parse_with_values_for_every_key() {
    let catalog = builtin().expect("the shipped starter sets load");
    for (locale, source) in [
        ("ar", include_str!("../../../locales/ar/starter-sets.ftl")),
        ("en", include_str!("../../../locales/en/starter-sets.ftl")),
    ] {
        let resource = parser::parse(source)
            .unwrap_or_else(|(_, errors)| panic!("{locale}: invalid Fluent: {errors:?}"));
        let mut ids = BTreeSet::new();
        for entry in resource.body {
            if let ast::Entry::Message(message) = entry {
                assert!(
                    message
                        .value
                        .as_ref()
                        .is_some_and(|value| !value.elements.is_empty()),
                    "{locale}: {} has no value",
                    message.id.name
                );
                ids.insert(message.id.name);
            }
        }
        for name in catalog.name_keys() {
            assert!(ids.contains(name), "{locale}: missing {name}");
        }
    }
}

#[test]
fn empty_set_is_rejected() {
    let empty = SMALL.replace("deeds = [\"fajr_on_time\", \"qiyam\"]", "deeds = []");
    assert_eq!(
        parse(&empty),
        Err(Error::EmptySet {
            set: "basic".into()
        })
    );
}

#[test]
fn repeated_deed_in_set_is_rejected() {
    let repeated = SMALL.replace(
        "deeds = [\"fajr_on_time\", \"qiyam\"]",
        "deeds = [\"fajr_on_time\", \"fajr_on_time\"]",
    );
    assert_eq!(
        parse(&repeated),
        Err(Error::DeedTwiceInSet {
            set: "basic".into(),
            deed: "fajr_on_time".into()
        })
    );
}

#[test]
fn empty_weekday_schedule_is_rejected() {
    let no_days = SMALL.replace("schedule = \"every_day\"", "schedule = { weekdays = [] }");
    assert_eq!(
        parse(&no_days),
        Err(Error::NoWeekdays {
            deed: "fajr_on_time".into()
        })
    );
}

#[test]
fn unknown_target_unit_is_rejected() {
    let unknown = SMALL.replace("unit = \"rakaat\"", "unit = \"pages\"");
    assert_eq!(
        parse(&unknown),
        Err(Error::UnknownUnit {
            deed: "qiyam".into(),
            unit: "pages".into()
        })
    );
}

#[test]
fn repeated_name_key_is_rejected() {
    let repeated = SMALL.replace("name = \"deed-qiyam\"", "name = \"deed-fajr-on-time\"");
    assert_eq!(
        parse(&repeated),
        Err(Error::DuplicateName {
            name: "deed-fajr-on-time".into()
        })
    );
}

#[test]
fn five_prayers_set_includes_jumuah_after_dhuhr() {
    let catalog = builtin().expect("the shipped starter sets load");
    let set = catalog.set("five_prayers").expect("set exists");
    let deeds = catalog.deeds_in(set);
    let slots: Vec<&str> = deeds.iter().map(|deed| deed.place()).collect();
    assert_eq!(slots, ["fajr", "dhuhr", "dhuhr", "asr", "maghrib", "isha"]);
    for deed in deeds {
        assert_eq!(deed.category, "prayer");
        if !["dhuhr_on_time", "jumuah_prayer"].contains(&deed.key.as_str()) {
            assert_eq!(deed.schedule, Schedule::EveryDay);
        }
    }
}

#[test]
fn loading_a_broken_file_is_an_error() {
    assert!(matches!(parse("slots = [\"fajr\""), Err(Error::Parse(_))));
    let typo = SMALL.replace("schedule = \"every_day\"", "shedule = \"every_day\"");
    assert!(matches!(parse(&typo), Err(Error::Parse(_))));
    let unknown_deed = SMALL.replace("\"qiyam\"]", "\"witr\"]");
    assert_eq!(
        parse(&unknown_deed),
        Err(Error::UnknownDeedInSet {
            set: "basic".into(),
            deed: "witr".into()
        })
    );
    let zero = SMALL.replace("amount = 4", "amount = 0");
    assert_eq!(
        parse(&zero),
        Err(Error::ZeroTarget {
            deed: "qiyam".into()
        })
    );
}

#[test]
fn level_sets_come_first_with_the_sheet_counts() {
    let catalog = builtin().expect("the shipped starter sets load");
    let keys: Vec<&str> = catalog.sets.iter().map(|set| set.key.as_str()).collect();
    assert_eq!(keys[..3], ["level_1", "levels_2_3", "level_advanced"]);
    // Each level includes the Friday replacements for its Dhuhr deeds.
    for (key, count) in [("level_1", 46), ("levels_2_3", 67), ("level_advanced", 117)] {
        let set = catalog.set(key).expect("set exists");
        assert_eq!(catalog.deeds_in(set).len(), count, "{key}");
    }
}

#[test]
fn level_sets_follow_sheet_order() {
    let catalog = builtin().expect("the shipped starter sets load");
    let first = |key: &str, count: usize| -> Vec<String> {
        catalog.set(key).expect("set exists").deeds[..count].to_vec()
    };
    assert_eq!(
        first("level_1", 4),
        [
            "lv_fajr_sunnah_before",
            "lv_fajr_congregation",
            "lv_fajr_adhkar_after",
            "lv_morning_adhkar"
        ]
    );
    assert_eq!(
        first("level_advanced", 3),
        [
            "lv_fajr_early",
            "lv_fajr_adhan_adhkar",
            "lv_fajr_dua_between"
        ]
    );
}

#[test]
fn moving_up_a_level_keeps_shared_deeds() {
    let catalog = builtin().expect("the shipped starter sets load");
    let shared = [
        "lv_fajr_congregation",
        "lv_witr",
        "lv_parents",
        "lv_sleep_adhkar",
    ];
    for key in ["level_1", "levels_2_3", "level_advanced"] {
        let set = catalog.set(key).expect("set exists");
        for deed in shared {
            assert!(
                set.deeds.iter().any(|key| key == deed),
                "{key} lacks {deed}"
            );
        }
    }
}

#[test]
fn friday_deeds_outside_dhuhr_share_the_jumuah_group_and_due_day() {
    let catalog = builtin().expect("the shipped starter sets load");
    let friday = Schedule::Weekdays(vec![Weekday::Friday]);
    for deed in &catalog.deeds {
        if deed.key.starts_with("lv_friday_")
            || catalog
                .set("friday")
                .expect("Friday set")
                .deeds
                .contains(&deed.key)
        {
            assert_eq!(deed.schedule, friday, "{}", deed.key);
        }
        assert_eq!(
            deed.group.as_deref() == Some("jumuah"),
            deed.schedule == friday && deed.slot.as_deref() != Some("dhuhr"),
            "{}",
            deed.key
        );
    }
}

#[test]
fn jumuah_deeds_are_in_their_prayer_sets_friday_set_and_all_levels() {
    let catalog = builtin().expect("the shipped starter sets load");
    for (key, set, amount) in [
        ("jumuah_prayer", "five_prayers", None),
        ("sunnah_after_jumuah", "sunnah_prayers", Some((4, "rakaat"))),
    ] {
        let deed = catalog.deed(key).expect(key);
        assert_eq!(deed.category, "prayer");
        assert_eq!(deed.slot.as_deref(), Some("dhuhr"));
        assert_eq!(deed.group, None);
        assert_eq!(deed.schedule, Schedule::Weekdays(vec![Weekday::Friday]));
        assert_eq!(
            deed.target
                .as_ref()
                .map(|target| (target.amount, target.unit.as_str())),
            amount
        );
        for set in catalog
            .level_sets()
            .into_iter()
            .chain([set, "friday"].map(|set| catalog.set(set).expect(set)))
        {
            assert!(set.deeds.contains(&deed.key), "{} lacks {key}", set.key);
        }
    }
}

#[test]
fn dhuhr_report_sources_include_the_jumuah_deeds() {
    let catalog = builtin().expect("the shipped starter sets load");
    let dhuhr_fard = catalog
        .fard_prayers
        .iter()
        .find(|row| row.slot == "dhuhr")
        .expect("Dhuhr fard");
    assert_eq!(dhuhr_fard.on_time, "dhuhr_on_time");
    assert_eq!(
        dhuhr_fard.congregation,
        [
            "lv_dhuhr_congregation",
            "dhuhr_congregation",
            "jumuah_prayer"
        ]
    );
    let dhuhr_sunnah = catalog
        .sunnah_prayers
        .iter()
        .find(|row| row.slot == "dhuhr")
        .expect("Dhuhr sunnah");
    assert_eq!(
        dhuhr_sunnah.deeds,
        [
            "sunnah_before_dhuhr",
            "lv_dhuhr_sunnah_before_four",
            "lv_dhuhr_sunnah_before",
            "sunnah_after_dhuhr",
            "lv_dhuhr_sunnah_after",
            "sunnah_after_jumuah"
        ]
    );
}

#[test]
fn friday_config_rejects_unknown_deed_keys() {
    let text = SMALL.replace(
        "schedule = \"every_day\"",
        "schedule = { weekdays = [\"monday\"] }",
    );
    for block in [
        "[friday]\nhidden = [\"missing\"]",
        "[friday]\nhidden = [\"fajr_on_time\"]\nadds = [{ deed = \"missing\", for = [\"fajr_on_time\"] }]",
        "[friday]\nhidden = [\"fajr_on_time\"]\nadds = [{ deed = \"qiyam\", for = [\"missing\"] }]",
    ] {
        let text = format!("{text}\n{block}\n");
        assert_eq!(
            parse(&text),
            Err(Error::UnknownFridayDeed {
                deed: "missing".into()
            }),
            "{block}"
        );
    }
}

#[test]
fn invalid_friday_placement_and_schedules_are_rejected() {
    let shipped = include_str!("../../../data/starter-sets.toml").replace("\r\n", "\n");
    for (original, changed, expected) in [
        (
            "key = \"friday_ghusl\"\nname = \"deed-friday-ghusl\"\ngroup = \"jumuah\"",
            "key = \"friday_ghusl\"\nname = \"deed-friday-ghusl\"\nslot = \"morning\"",
            Error::FridayDeedGroup {
                deed: "friday_ghusl".into(),
            },
        ),
        (
            "schedule = { weekdays = [\"saturday\", \"sunday\", \"monday\", \"tuesday\", \"wednesday\", \"thursday\"] }",
            "schedule = { weekdays = [\"monday\", \"friday\"] }",
            Error::FridayHiddenSchedule {
                deed: "dhuhr_on_time".into(),
            },
        ),
        (
            "    \"dhuhr\",\n    \"jumuah\",\n    \"asr\",",
            "    \"dhuhr\",\n    \"asr\",\n    \"jumuah\",",
            Error::JumuahOrder,
        ),
    ] {
        assert!(shipped.contains(original), "{original}");
        assert_eq!(
            parse(&shipped.replacen(original, changed, 1)),
            Err(expected),
            "{changed}"
        );
    }
}

fn small_with_friday_replacement() -> String {
    SMALL.replace("\"night\"", "\"dhuhr\"").replace(
        "schedule = { hijri = \"ramadan\" }",
        "schedule = { weekdays = [\"friday\"] }",
    )
}

const SMALL_FRIDAY_RULE: &str = r#"
[friday]
hidden = []
adds = [{ deed = "qiyam", for = ["fajr_on_time"] }]
"#;

fn small_with_friday_mark_pair(from: &str, to: &str, hidden: &[&str], triggers: &[&str]) -> String {
    let text = small_with_friday_replacement().replace(
        "schedule = \"every_day\"",
        "schedule = { weekdays = [\"monday\"] }",
    );
    format!(
        r#"{text}
[friday]
hidden = {hidden:?}
adds = [{{ deed = "qiyam", for = {triggers:?} }}]
mark_pairs = [{{ from = "{from}", to = "{to}" }}]
"#
    )
}

#[test]
fn friday_mark_pair_accepts_a_hidden_trigger_for_its_replacement() {
    let source = ["fajr_on_time"];
    let text = small_with_friday_mark_pair("fajr_on_time", "qiyam", &source, &source);
    let catalog = parse(&text).expect("valid Friday mark pair");
    let [pair] = &catalog.friday.mark_pairs[..] else {
        panic!("expected one Friday mark pair");
    };
    assert_eq!(
        (pair.from.as_str(), pair.to.as_str()),
        ("fajr_on_time", "qiyam")
    );
}

#[test]
fn builtin_friday_mark_pairs_cover_only_congregation_and_sunnah_after() {
    let catalog = builtin().expect("the shipped starter sets load");
    let pairs: Vec<_> = catalog
        .friday
        .mark_pairs
        .iter()
        .map(|pair| (pair.from.as_str(), pair.to.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("dhuhr_congregation", "jumuah_prayer"),
            ("lv_dhuhr_congregation", "jumuah_prayer"),
            ("sunnah_after_dhuhr", "sunnah_after_jumuah"),
            ("lv_dhuhr_sunnah_after", "sunnah_after_jumuah"),
        ]
    );
}

#[test]
fn friday_mark_pairs_require_known_deeds_and_a_hidden_trigger_for_the_addition() {
    let from = "fajr_on_time";
    let to = "qiyam";
    let source: &[_] = &[from];
    let unknown_deed = || Error::UnknownFridayDeed {
        deed: "missing".into(),
    };
    let invalid_pair = |from: &str, to: &str| Error::InvalidFridayMarkPair {
        from: from.into(),
        to: to.into(),
    };
    for (from, to, hidden, triggers, expected) in [
        ("missing", to, source, source, unknown_deed()),
        (from, "missing", source, source, unknown_deed()),
        (from, from, source, source, invalid_pair(from, from)),
        (from, to, source, &[], invalid_pair(from, to)),
        (from, to, &[], source, invalid_pair(from, to)),
    ] {
        let text = small_with_friday_mark_pair(from, to, hidden, triggers);
        assert_eq!(
            parse(&text),
            Err(expected),
            "{from} to {to}, hidden {hidden:?}, triggers {triggers:?}"
        );
    }
}

#[test]
fn parse_rejects_a_set_missing_a_triggered_friday_replacement() {
    let text = small_with_friday_replacement().replace(
        "deeds = [\"fajr_on_time\", \"qiyam\"]",
        "deeds = [\"fajr_on_time\"]",
    );
    let text = format!("{text}{SMALL_FRIDAY_RULE}");
    assert_eq!(
        parse(&text),
        Err(Error::MissingFridayReplacement {
            set: "basic".into(),
            deed: "qiyam".into(),
        })
    );
}

#[test]
fn friday_additions_are_identified_by_catalog_keys() {
    let unlisted = small_with_friday_replacement();
    let listed = format!("{unlisted}{SMALL_FRIDAY_RULE}");

    let catalog = parse(&listed).expect("valid Friday addition without mark pairs");
    assert!(catalog.friday.mark_pairs.is_empty());
    assert_eq!(
        parse(&unlisted),
        Err(Error::FridayDeedGroup {
            deed: "qiyam".into(),
        })
    );
}

#[test]
fn friday_additions_require_the_dhuhr_slot_and_a_friday_only_schedule() {
    let text = small_with_friday_replacement();
    let text = format!("{text}{SMALL_FRIDAY_RULE}");
    for (original, changed) in [
        ("slot = \"dhuhr\"", "slot = \"fajr\""),
        ("slot = \"dhuhr\"", "group = \"dua\""),
        ("\"friday\"] }", "\"thursday\", \"friday\"] }"),
        ("\"friday\"] }", "\"thursday\"] }"),
    ] {
        assert!(text.contains(original));
        assert_eq!(
            parse(&text.replace(original, changed)),
            Err(Error::FridayAdditionRule {
                deed: "qiyam".into()
            }),
            "{changed}",
        );
    }
}

#[test]
fn friday_validation_applies_without_a_friday_block() {
    let daily_dhuhr = SMALL.replace("fajr", "dhuhr");
    assert_eq!(
        parse(&daily_dhuhr),
        Err(Error::EveryDayDhuhr {
            deed: "dhuhr_on_time".into()
        })
    );

    let ungrouped_friday_deed = SMALL.replace(
        "schedule = \"every_day\"",
        "schedule = { weekdays = [\"friday\"] }",
    );
    assert_eq!(
        parse(&ungrouped_friday_deed),
        Err(Error::FridayDeedGroup {
            deed: "fajr_on_time".into()
        })
    );
}

#[test]
fn hidden_deed_may_have_any_weekdays_without_friday() {
    let text = SMALL.replace(
        "schedule = \"every_day\"",
        "schedule = { weekdays = [\"monday\"] }",
    );
    let text = format!("{text}\n[friday]\nhidden = [\"fajr_on_time\"]\n");
    assert!(parse(&text).is_ok());
}

#[test]
fn all_scheduled_dhuhr_deeds_skip_friday() {
    let catalog = builtin().expect("the shipped starter sets load");
    let mut hidden = BTreeSet::new();
    let additions: BTreeSet<_> = catalog
        .friday
        .adds
        .iter()
        .map(|addition| addition.deed.as_str())
        .collect();
    for deed in catalog
        .deeds
        .iter()
        .filter(|deed| deed.slot.as_deref() == Some("dhuhr"))
    {
        if deed.key == "lv_dhuhr_makeup" {
            assert_eq!(deed.schedule, Schedule::WhenItComesUp);
        } else if !additions.contains(deed.key.as_str()) {
            hidden.insert(deed.key.as_str());
            assert_eq!(
                deed.schedule,
                Schedule::Weekdays(vec![
                    Weekday::Saturday,
                    Weekday::Sunday,
                    Weekday::Monday,
                    Weekday::Tuesday,
                    Weekday::Wednesday,
                    Weekday::Thursday,
                ]),
                "{}",
                deed.key
            );
        }
    }
    assert_eq!(
        catalog
            .friday
            .hidden
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>(),
        hidden
    );
}

#[test]
fn mosque_prayer_set_lists_jumuah_after_dhuhr_congregation() {
    let catalog = builtin().expect("the shipped starter sets load");
    let mosque_prayer = catalog
        .set("mosque_prayer")
        .expect("the Mosque Prayer set exists");
    assert!(
        mosque_prayer
            .deeds
            .windows(2)
            .any(|pair| pair == ["dhuhr_congregation", "jumuah_prayer"]),
        "the Mosque Prayer set lists Jumuah directly after Dhuhr congregation"
    );
}

#[test]
fn friday_replacements_match_the_dhuhr_prayer_sunnah_and_habits() {
    let catalog = builtin().expect("the shipped starter sets load");
    let additions: Vec<_> = catalog
        .friday
        .adds
        .iter()
        .map(|addition| {
            (
                addition.deed.as_str(),
                addition
                    .for_deeds
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        additions,
        [
            (
                "jumuah_prayer",
                vec![
                    "dhuhr_on_time",
                    "dhuhr_congregation",
                    "lv_dhuhr_congregation"
                ]
            ),
            (
                "sunnah_after_jumuah",
                vec![
                    "sunnah_before_dhuhr",
                    "lv_dhuhr_sunnah_before_four",
                    "lv_dhuhr_sunnah_before",
                    "sunnah_after_dhuhr",
                    "lv_dhuhr_sunnah_after"
                ]
            ),
            (
                "jumuah_opening_takbir",
                vec!["dhuhr_opening_takbir", "lv_dhuhr_opening_takbir"]
            ),
            (
                "jumuah_dua_between",
                vec!["dhuhr_dua_before_iqama", "lv_dhuhr_dua_between"]
            ),
        ]
    );
}

#[test]
fn jumuah_habits_are_friday_only_dhuhr_deeds_in_their_starter_sets() {
    let catalog = builtin().expect("the shipped starter sets load");
    for (key, name, category, matching_set) in [
        (
            "jumuah_opening_takbir",
            "deed-jumuah-opening-takbir",
            "prayer",
            "mosque_prayer",
        ),
        (
            "jumuah_dua_between",
            "deed-jumuah-dua-between",
            "adhkar",
            "with_every_prayer",
        ),
    ] {
        let deed = catalog.deed(key).expect(key);
        assert_eq!(deed.name, name);
        assert_eq!(deed.category, category);
        assert_eq!(deed.slot.as_deref(), Some("dhuhr"));
        assert_eq!(deed.group, None);
        assert_eq!(deed.schedule, Schedule::Weekdays(vec![Weekday::Friday]));
        let sets = catalog
            .sets
            .iter()
            .filter(|set| set.deeds.contains(&deed.key))
            .map(|set| set.key.as_str())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            sets,
            BTreeSet::from(["levels_2_3", "level_advanced", matching_set, "friday"]),
            "{key}"
        );
    }
}

#[test]
fn dhuhr_habit_report_sources_include_the_jumuah_deeds() {
    let catalog = builtin().expect("the shipped starter sets load");
    for (habit_key, jumuah_deed) in [
        ("opening_takbir", "jumuah_opening_takbir"),
        ("dua_between", "jumuah_dua_between"),
        ("rawatib", "sunnah_after_jumuah"),
    ] {
        let habit = catalog
            .habits
            .iter()
            .find(|habit| habit.key == habit_key)
            .expect(habit_key);
        let dhuhr = habit
            .prayers
            .iter()
            .find(|prayer| prayer.slot == "dhuhr")
            .expect("Dhuhr habit");
        assert_eq!(
            dhuhr.deeds.last().map(String::as_str),
            Some(jumuah_deed),
            "{habit_key}"
        );
    }
}

#[test]
fn advanced_weekly_box_is_due_once_a_week() {
    let catalog = builtin().expect("the shipped starter sets load");
    let advanced = catalog.set("level_advanced").expect("set exists");
    let weekly = catalog
        .deeds_in(advanced)
        .into_iter()
        .filter(|deed| deed.schedule == Schedule::OnceAWeek)
        .map(|deed| deed.key.as_str())
        .collect::<Vec<_>>();
    assert_eq!(weekly, ["lv_visiting_graves", "lv_weekly_fitra"]);

    // Levels 1 to 3 keep sunan al fitra in the Friday box.
    for key in ["level_1", "levels_2_3"] {
        let set = catalog.set(key).expect("set exists");
        assert!(
            set.deeds.iter().any(|deed| deed == "lv_friday_fitra"),
            "{key}"
        );
        assert!(
            !set.deeds.iter().any(|deed| deed == "lv_weekly_fitra"),
            "{key}"
        );
    }
}

#[test]
fn deeds_for_a_need_are_due_when_they_come_up() {
    let catalog = builtin().expect("the shipped starter sets load");
    let mut comes_up = catalog
        .deeds
        .iter()
        .filter(|deed| deed.schedule == Schedule::WhenItComesUp)
        .map(|deed| deed.key.as_str())
        .collect::<Vec<_>>();
    comes_up.sort_unstable();
    assert_eq!(
        comes_up,
        [
            "lv_asr_makeup",
            "lv_dhuhr_makeup",
            "lv_fajr_makeup",
            "lv_fasting",
            "lv_hajah",
            "lv_isha_makeup",
            "lv_istikhara",
            "lv_maghrib_makeup",
        ]
    );

    // Situational adhkar happen almost every day, so they stay daily.
    for key in [
        "lv_riding_adhkar",
        "lv_mosque_enter_leave_adhkar",
        "lv_food_adhkar",
    ] {
        let deed = catalog.deed(key).expect("deed exists");
        assert_eq!(deed.schedule, Schedule::EveryDay, "{key}");
    }
}

#[test]
fn once_a_week_is_read_from_the_file() {
    let weekly = SMALL.replace(
        "schedule = { hijri = \"ramadan\" }",
        "schedule = \"once_a_week\"",
    );
    let catalog = parse(&weekly).expect("once a week parses");
    assert_eq!(
        catalog.deed("qiyam").map(|deed| &deed.schedule),
        Some(&Schedule::OnceAWeek)
    );
}

#[test]
fn when_it_comes_up_is_read_from_the_file() {
    let comes_up = SMALL.replace(
        "schedule = { hijri = \"ramadan\" }",
        "schedule = \"when_it_comes_up\"",
    );
    let catalog = parse(&comes_up).expect("when it comes up parses");
    assert_eq!(
        catalog.deed("qiyam").map(|deed| &deed.schedule),
        Some(&Schedule::WhenItComesUp)
    );
}

#[test]
fn only_level_sets_credit_the_instructors() {
    let catalog = builtin().expect("the shipped starter sets load");
    for set in &catalog.sets {
        let expected = set
            .key
            .starts_with("level")
            .then_some("set-credit-instructors");
        assert_eq!(set.credit.as_deref(), expected, "{}", set.key);
    }

    let credit_is_a_deed_name = SMALL.replace(
        "name = \"set-basic\"",
        "name = \"set-basic\"\ncredit = \"deed-qiyam\"",
    );
    assert_eq!(
        parse(&credit_is_a_deed_name),
        Err(Error::DuplicateName {
            name: "deed-qiyam".into()
        })
    );

    let credited = SMALL.replace(
        "name = \"set-basic\"",
        "name = \"set-basic\"\ncredit = \"set-credit\"",
    );
    assert_eq!(
        load(&credited, SMALL_FTL, SMALL_FTL),
        Err(Error::MissingName {
            locale: "ar",
            name: "set-credit".into()
        })
    );
}

#[test]
fn counted_level_deeds_carry_a_times_target() {
    let catalog = builtin().expect("the shipped starter sets load");
    for key in ["lv_tahlil_100", "lv_istighfar_100", "lv_friday_salawat_100"] {
        let target = catalog
            .deed(key)
            .and_then(|deed| deed.target.as_ref())
            .unwrap_or_else(|| panic!("{key} has no target"));
        assert_eq!(
            (target.amount, target.unit.as_str()),
            (100, "times"),
            "{key}"
        );
    }
}

/// The Level 2 night wird names its amount (one hizb) in its label and is
/// marked done, partial or missed with no page goal. The owner chose this on
/// 2026-12-18: people know how much a hizb is, so a counter adds steps
/// (issue #517, reverting #518).
#[test]
fn level_two_wird_is_marked_without_a_page_goal() {
    let catalog = builtin().expect("the shipped starter sets load");
    let deed = catalog
        .deed("lv_wird_hizb")
        .expect("lv_wird_hizb is shipped");
    assert_eq!(deed.target, None);
}

/// SMALL with one more deed that sits in the dua group.
fn small_with_group_deed(place: &str) -> String {
    SMALL.replace(
        "[[sets]]",
        &format!(
            "[[deeds]]
key = \"dua_self\"
name = \"deed-dua-self\"
{place}
category = \"adhkar\"
schedule = \"every_day\"

[[sets]]"
        ),
    )
}

#[test]
fn a_deed_sits_in_one_place_a_slot_or_a_group() {
    let catalog = parse(&small_with_group_deed("group = \"dua\"")).expect("a group deed parses");
    let deed = catalog.deed("dua_self").expect("deed exists");
    assert_eq!(deed.place(), "dua");
    assert_eq!(
        catalog.deed("qiyam").map(|deed| deed.place()),
        Some("night")
    );

    assert_eq!(
        parse(&small_with_group_deed("group = \"quran\"")),
        Err(Error::UnknownGroup {
            deed: "dua_self".into(),
            group: "quran".into()
        })
    );
    assert_eq!(
        parse(&small_with_group_deed(
            "slot = \"night\"
group = \"dua\""
        )),
        Err(Error::NotOnePlace {
            deed: "dua_self".into()
        })
    );
    assert_eq!(
        parse(&small_with_group_deed("")),
        Err(Error::NotOnePlace {
            deed: "dua_self".into()
        })
    );
}

#[test]
fn a_group_key_may_not_repeat_a_slot_key() {
    let clash = SMALL
        .replace("groups = [\"dua\"]", "groups = [\"night\"]")
        .replace("\"night\", \"dua\"]", "\"night\", \"night\"]");
    assert_eq!(
        parse(&clash),
        Err(Error::DuplicateKey {
            kind: "place",
            key: "night".into()
        })
    );
}

#[test]
fn the_sheet_order_lists_every_slot_and_group_once() {
    let catalog = parse(SMALL).expect("small file parses");
    assert_eq!(catalog.sheet_order, ["fajr", "night", "dua"]);
    for (order, key) in [
        ("[\"fajr\", \"dua\"]", "night"),
        ("[\"fajr\", \"night\", \"dua\", \"dawn\"]", "dawn"),
        ("[\"fajr\", \"night\", \"dua\", \"fajr\"]", "fajr"),
    ] {
        let changed = SMALL.replace("[\"fajr\", \"night\", \"dua\"]", order);
        assert_eq!(
            parse(&changed),
            Err(Error::SheetOrder { key: key.into() }),
            "{order}"
        );
    }
}

#[test]
fn the_sheet_shows_jumuah_after_dhuhr_before_the_remaining_slots() {
    let catalog = builtin().expect("the shipped starter sets load");
    assert_eq!(
        catalog.groups,
        [
            "jumuah",
            "situational_adhkar",
            "quran",
            "dua",
            "heart_and_character",
            "knowledge",
            "self_review"
        ]
    );
    assert_eq!(
        catalog.sheet_order,
        [
            "fajr",
            "morning",
            "dhuhr",
            "jumuah",
            "asr",
            "maghrib",
            "isha",
            "night",
            "situational_adhkar",
            "quran",
            "dua",
            "heart_and_character",
            "knowledge",
            "self_review",
            "any_time"
        ]
    );
}

/// The level deeds that decision 0045 puts in each group.
const LEVEL_GROUPS: [(&str, &[&str]); 6] = [
    (
        "situational_adhkar",
        &[
            "lv_waking_adhkar",
            "lv_toilet_adhkar",
            "lv_dressing_adhkar",
            "lv_wudu_adhkar",
            "lv_home_adhkar",
            "lv_mosque_adhkar",
            "lv_mosque_enter_leave_adhkar",
            "lv_walking_to_mosque_adhkar",
            "lv_food_adhkar",
            "lv_riding_adhkar",
            "lv_sleep_adhkar",
            "lv_istighfar_100",
            "lv_gathering_istighfar",
            "lv_gathering_kaffara",
        ],
    ),
    (
        "quran",
        &[
            "lv_memorise_half_page",
            "lv_read_six_quarters",
            "lv_memorise_page",
            "lv_read_juz",
            "lv_recite_reflect",
            "lv_review_memorise",
        ],
    ),
    (
        "dua",
        &[
            "lv_dua_self",
            "lv_dua_teachers",
            "lv_dua_brothers",
            "lv_dua_muslims",
        ],
    ),
    (
        "heart_and_character",
        &[
            "lv_tongue",
            "lv_gaze",
            "lv_heart",
            "lv_parents",
            "lv_kinship",
            "lv_rights",
            "lv_dawah",
        ],
    ),
    (
        "knowledge",
        &[
            "lv_attend_lessons",
            "lv_review_lessons",
            "lv_worldly_knowledge",
            "lv_attend_sharia",
            "lv_review_sharia",
        ],
    ),
    ("self_review", &["lv_self_review", "lv_repentance"]),
];

#[test]
fn level_deeds_sit_in_the_groups_of_decision_0045() {
    let catalog = builtin().expect("the shipped starter sets load");
    for (group, keys) in LEVEL_GROUPS {
        for key in keys {
            assert_eq!(catalog.group_of(key), Some(group), "{key}");
        }
    }
    let grouped: BTreeSet<&str> = LEVEL_GROUPS
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
        .collect();
    let any_time: BTreeSet<&str> = catalog
        .deeds
        .iter()
        .filter(|deed| deed.key.starts_with("lv_") && deed.place() == "any_time")
        .map(|deed| deed.key.as_str())
        .collect();
    assert_eq!(
        any_time,
        BTreeSet::from([
            "lv_fasting_monday_thursday",
            "lv_fasting",
            "lv_general_istighfar",
            "lv_salawat",
            "lv_charity",
            "lv_istikhara",
            "lv_hajah",
            "lv_keep_wudu",
            "lv_wudu_before_sleep",
            "lv_study_or_work",
            // The advanced weekly box came with 0047, after 0045 named its
            // groups, so it stays in any time.
            "lv_visiting_graves",
            "lv_weekly_fitra",
        ])
    );
    let in_groups = catalog
        .deeds
        .iter()
        .filter(|deed| deed.group.as_deref().is_some_and(|group| group != "jumuah"))
        .count();
    assert_eq!(in_groups, grouped.len());
}

#[test]
fn group_of_is_none_for_slot_deeds_and_unknown_keys() {
    let catalog = builtin().expect("the shipped starter sets load");
    assert_eq!(catalog.group_of("lv_general_istighfar"), None);
    assert_eq!(catalog.group_of("lv_witr"), None);
    assert_eq!(catalog.group_of("no_such_deed"), None);
}

/// SMALL with one fard prayer appended.
fn with_prayer(slot: &str, congregation: &str) -> String {
    format!(
        "{SMALL}\n[[fard_prayers]]\nslot = \"{slot}\"\non_time = \"fajr_on_time\"\ncongregation = [{congregation}]\n"
    )
}

#[test]
fn every_fard_prayer_has_an_on_time_deed_and_congregation_deeds() {
    let catalog = builtin().expect("the shipped starter sets load");
    let slots: Vec<_> = catalog
        .fard_prayers
        .iter()
        .map(|p| p.slot.as_str())
        .collect();
    assert_eq!(slots, ["fajr", "dhuhr", "asr", "maghrib", "isha"]);
    let five = catalog.set("five_prayers").expect("set exists");
    for prayer in &catalog.fard_prayers {
        assert!(five.deeds.contains(&prayer.on_time), "{}", prayer.slot);
        assert!(!prayer.congregation.is_empty(), "{}", prayer.slot);
        assert_eq!(
            prayer.binary_congregation.as_deref(),
            (prayer.slot == "dhuhr").then_some("jumuah_prayer"),
            "{}",
            prayer.slot
        );
    }
}

#[test]
fn fard_prayers_must_use_known_slots_and_deeds() {
    assert!(parse(&with_prayer("fajr", "\"qiyam\"")).is_ok());
    assert_eq!(
        parse(&with_prayer("asr", "")),
        Err(Error::UnknownPrayerSlot { slot: "asr".into() })
    );
    assert_eq!(
        parse(&with_prayer("fajr", "\"fajr_congregation\"")),
        Err(Error::UnknownPrayerDeed {
            slot: "fajr".into(),
            deed: "fajr_congregation".into()
        })
    );
    let twice = format!(
        "{}{}",
        with_prayer("fajr", ""),
        &with_prayer("fajr", "")[SMALL.len()..]
    );
    assert_eq!(
        parse(&twice),
        Err(Error::DuplicateKey {
            kind: "fard prayer",
            key: "fajr".into()
        })
    );
}

#[test]
fn a_fard_prayer_can_mark_any_of_its_congregation_deeds_as_binary() {
    let prayer = with_prayer("fajr", "\"qiyam\"");
    let omitted = parse(&prayer).expect("the key is optional");
    assert_eq!(omitted.fard_prayers[0].binary_congregation, None);

    let text = format!("{prayer}binary_congregation = \"qiyam\"\n");
    let named = parse(&text).expect("the deed is in this prayer's congregation list");
    assert_eq!(
        named.fard_prayers[0].binary_congregation.as_deref(),
        Some("qiyam")
    );
}

#[test]
fn a_binary_congregation_deed_must_exist() {
    let prayer = with_prayer("fajr", "\"qiyam\"");
    let text = format!("{prayer}binary_congregation = \"unknown\"\n");
    assert_eq!(
        parse(&text),
        Err(Error::UnknownPrayerDeed {
            slot: "fajr".into(),
            deed: "unknown".into(),
        })
    );
}

#[test]
fn a_binary_congregation_deed_must_belong_to_that_prayer() {
    let prayer = with_prayer("fajr", "");
    let text = format!(
        "{prayer}binary_congregation = \"qiyam\"\n{}",
        &with_prayer("night", "\"qiyam\"")[SMALL.len()..],
    );
    assert_eq!(
        parse(&text),
        Err(Error::BinaryDeedOutsideCongregation {
            slot: "fajr".into(),
            deed: "qiyam".into(),
        })
    );
}

/// The unit picker offers every shipped unit, hours included (#175), and
/// each one has a picker label in both locales.
#[test]
fn every_unit_has_a_picker_label_and_hours_is_offered() {
    let catalog = builtin().expect("the shipped starter sets load");
    let keys: Vec<_> = catalog.units.iter().map(|unit| unit.key.as_str()).collect();
    assert_eq!(keys, ["pages", "rakaat", "times", "hours"]);
    for (locale, source) in [
        ("ar", include_str!("../../../locales/ar/deeds.ftl")),
        ("en", include_str!("../../../locales/en/deeds.ftl")),
    ] {
        for key in &keys {
            let label = format!("\neditor-unit-{key} = ");
            assert!(
                source.contains(&label),
                "{locale}: missing editor-unit-{key}"
            );
        }
    }
}

#[test]
fn other_sunnah_prayers_use_known_deeds() {
    let catalog = builtin().expect("the shipped starter sets load");
    let keys: Vec<_> = catalog
        .sunnah_others
        .iter()
        .map(|o| o.key.as_str())
        .collect();
    assert_eq!(keys, ["witr", "duha"]);
    let known = format!("{SMALL}\n[[sunnah_others]]\nkey = \"night\"\ndeeds = [\"qiyam\"]\n");
    assert!(parse(&known).is_ok());
    let unknown = format!("{SMALL}\n[[sunnah_others]]\nkey = \"witr\"\ndeeds = [\"witr\"]\n");
    assert_eq!(
        parse(&unknown),
        Err(Error::UnknownPrayerDeed {
            slot: "witr".into(),
            deed: "witr".into()
        })
    );
}

/// The Quran students' set the owner asked for on 2026-12-14, for a Quran
/// teacher to hand to his students: last in the list, five deeds in his order.
#[test]
fn quran_students_set_comes_last_with_the_teachers_six_deeds() {
    let catalog = builtin().expect("the shipped starter sets load");
    let last = catalog.sets.last().expect("there are sets");
    assert_eq!(last.key, "quran_students");
    let deeds: Vec<(&str, Option<(u32, &str)>)> = catalog
        .deeds_in(last)
        .into_iter()
        .map(|deed| {
            let target = deed
                .target
                .as_ref()
                .map(|target| (target.amount, target.unit.as_str()));
            (deed.key.as_str(), target)
        })
        .collect();
    assert_eq!(
        deeds,
        [
            ("qs_repetition", Some((10, "times"))),
            ("qs_reading", Some((20, "times"))),
            ("qs_listening", Some((10, "times"))),
            ("qs_tafsir_meanings", None),
            ("quran_review", None),
            ("qs_recitation", None),
        ]
    );
    for deed in catalog.deeds_in(last) {
        assert_eq!(deed.category, "quran", "{}", deed.key);
        assert_eq!(deed.place(), "any_time", "{}", deed.key);
        let expected = if deed.key == "qs_recitation" {
            Schedule::Weekdays(vec![Weekday::Friday, Weekday::Saturday])
        } else {
            Schedule::EveryDay
        };
        assert_eq!(deed.schedule, expected, "{}", deed.key);
    }
}

#[test]
fn only_pages_take_decimal_places() {
    let catalog = builtin().expect("the shipped starter sets load");
    let places: Vec<_> = catalog
        .units
        .iter()
        .map(|unit| (unit.key.as_str(), unit.places))
        .collect();
    assert_eq!(
        places,
        [("pages", 2), ("rakaat", 0), ("times", 0), ("hours", 0)]
    );
}
