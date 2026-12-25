use sha2::{Digest, Sha256};
use werdy_data::adhkar::{Adhkar, Dhikr, Error, builtin, load, parse};

const APPROVED: &str = include_str!("../../../docs/context/adhkar-texts.md");

/// The text and count of every row in the table under `heading`.
/// `str::lines` drops the `\r` of a CRLF checkout.
#[allow(clippy::expect_used, clippy::panic)]
fn approved(heading: &str) -> Vec<(&'static str, u32)> {
    let mut rows = Vec::new();
    for line in APPROVED
        .lines()
        .skip_while(|line| !line.starts_with(heading))
        .skip(1)
        .take_while(|line| !line.starts_with("## "))
        .filter(|line| line.starts_with('|'))
        // The header and divider rows.
        .skip(2)
    {
        let cells: Vec<&str> = line
            .strip_prefix("| ")
            .and_then(|line| line.strip_suffix(" |"))
            .map(|cells| cells.split(" | ").collect())
            .unwrap_or_default();
        let [number, text, count] = cells[..] else {
            panic!("a badly formed table row: {line}");
        };
        assert_eq!(number.parse(), Ok(rows.len() + 1), "row under {heading}");
        rows.push((text, count.parse().expect("a count")));
    }
    assert!(!rows.is_empty(), "no table under {heading}");
    rows
}

fn shipped(items: &[Dhikr]) -> Vec<(&str, u32)> {
    items
        .iter()
        .map(|item| (item.text.as_str(), item.count))
        .collect()
}

#[allow(clippy::expect_used)]
fn shipped_adhkar() -> Adhkar {
    builtin().expect("the shipped adhkar load")
}

#[test]
fn the_shipped_text_and_counts_match_the_approved_tables() {
    let adhkar = shipped_adhkar();
    let keys: Vec<&str> = adhkar.lists.iter().map(|list| list.key.as_str()).collect();
    assert_eq!(keys, ["morning", "evening"]);
    assert_eq!(shipped(&adhkar.lists[0].items), approved("## Morning"));
    assert_eq!(shipped(&adhkar.lists[1].items), approved("## Evening"));
    assert_eq!(shipped(&adhkar.hundreds.items), approved("## The hundreds"));
    // Only the Quran has words for its name, so no other wording may ship.
    let [kursi, kursi_plain, three, three_plain] = &quran()[..] else {
        panic!("the Quran section holds four texts");
    };
    let all = adhkar.lists.iter().flat_map(|list| &list.items);
    for item in all.chain(&adhkar.hundreds.items) {
        let words = (item.full_text.as_deref(), item.plain_text.as_deref());
        let approved = match item.key.as_str() {
            "m_kursi" | "e_kursi" => (Some(kursi.as_str()), Some(kursi_plain.as_str())),
            "m_muawwidhat" | "e_muawwidhat" => (Some(three.as_str()), Some(three_plain.as_str())),
            _ => (None, None),
        };
        assert_eq!(words, approved, "{}", item.key);
    }
}

/// The text blocks of the Quran section: each text, then its form without
/// tashkil. The last block is Tanzil's notice.
fn quran() -> Vec<String> {
    let mut blocks = Vec::new();
    let mut lines = APPROVED
        .lines()
        .skip_while(|line| *line != "## Quran text")
        .skip(1)
        .take_while(|line| !line.starts_with("## "));
    while lines.any(|line| line == "```text") {
        let block: Vec<&str> = lines.by_ref().take_while(|line| *line != "```").collect();
        blocks.push(block.join("\n"));
    }
    blocks.truncate(4);
    blocks
}

/// The hashes of the words as they were copied from the Tanzil download, so
/// a changed mark fails even when both files change together.
#[test]
fn the_quran_words_are_the_ones_copied_from_tanzil() {
    let hashes: Vec<String> = quran()
        .iter()
        .map(|text| format!("{:x}", Sha256::digest(text.as_bytes())))
        .collect();
    assert_eq!(
        hashes,
        [
            "c072020c49cb3ad85cde9c69689f0f65e428829b5e647b33231f5605604b28d6",
            "ed6706694df1a9a1da77c954825eacb0747994053d51f1edc1b00d926952b0d0",
            "b52f2b7e7699e331664cc87310392974b427cae19e56802b927b6852dcf95a8e",
            "312244efb0f2d397981d51526e6dff54d4a9d5817f8635017ca3bb892f884cb5",
        ]
    );
}

/// A small valid file. Tests break one part of it at a time.
const SMALL: &str = r#"
move_on_ms = 700
bead_group = 10
tashkil_on = true
text_step = 2

[hundreds]
position = "end"
required = false

[[hundreds.items]]
key = "h_one"
text = "hundred"
count = 100

[[lists]]
key = "morning"
deeds = ["morning_adhkar"]

[[lists.items]]
key = "m_one"
text = "first"
count = 1
group = "a"

[[lists]]
key = "evening"
deeds = ["evening_adhkar"]

[[lists.items]]
key = "e_one"
text = "second"
count = 3
group = "a"
"#;

const SMALL_FTL: &str =
    "adhkar-list-morning = Morning\nadhkar-list-evening = Evening\nadhkar-group-a = A\n";

/// The error for `SMALL` with `from` replaced by `to`.
#[allow(clippy::expect_used)]
fn broken(from: &str, to: &str) -> Error {
    assert!(SMALL.contains(from), "{from}");
    let catalog = werdy_data::builtin().expect("the shipped starter sets load");
    parse(&SMALL.replacen(from, to, 1), &catalog).expect_err(to)
}

#[test]
fn the_small_file_loads() {
    let catalog = werdy_data::builtin().expect("the shipped starter sets load");
    let adhkar = load(SMALL, &catalog, SMALL_FTL, SMALL_FTL).expect("a valid file");
    assert_eq!(adhkar.hundreds.items[0].count, 100);
}

#[test]
fn an_unknown_field_is_refused() {
    assert!(matches!(
        broken("count = 1\n", "count = 1\nstarred = true\n"),
        Error::Parse(_)
    ));
}

#[test]
fn a_key_is_used_once_in_the_whole_file() {
    let repeated = |kind, key: &str| Error::DuplicateKey {
        kind,
        key: key.into(),
    };
    // Across two lists, and between a list and the hundreds.
    assert_eq!(broken("e_one", "m_one"), repeated("dhikr", "m_one"));
    assert_eq!(broken("m_one", "h_one"), repeated("dhikr", "h_one"));
    assert_eq!(
        broken("key = \"evening\"", "key = \"morning\""),
        repeated("list", "morning")
    );
}

#[test]
fn every_list_has_a_dhikr() {
    assert_eq!(
        broken(
            "[[lists.items]]\nkey = \"m_one\"\ntext = \"first\"\ncount = 1\ngroup = \"a\"\n",
            "items = []\n"
        ),
        Error::EmptyList {
            list: "morning".into()
        }
    );
}

#[test]
fn a_count_is_at_least_one() {
    assert_eq!(
        broken("count = 100", "count = 0"),
        Error::ZeroCount {
            key: "h_one".into()
        }
    );
}

#[test]
fn a_text_is_never_empty() {
    let empty = |key: &str| Error::EmptyText { key: key.into() };
    assert_eq!(broken("text = \"first\"", "text = \" \""), empty("m_one"));
    assert_eq!(
        broken("count = 3\n", "count = 3\nfull_text = \"\"\n"),
        empty("e_one")
    );
}

#[test]
fn a_list_marks_only_starter_deeds_no_other_list_has() {
    assert_eq!(
        broken("\"morning_adhkar\"", "\"no_such_deed\""),
        Error::UnknownDeed {
            list: "morning".into(),
            deed: "no_such_deed".into()
        }
    );
    assert_eq!(
        broken("\"evening_adhkar\"", "\"morning_adhkar\""),
        Error::DeedInTwoLists {
            deed: "morning_adhkar".into()
        }
    );
}

#[test]
fn the_behaviour_numbers_are_in_range() {
    assert_eq!(
        broken("bead_group = 10", "bead_group = 0"),
        Error::ZeroBeadGroup
    );
    assert_eq!(
        broken("text_step = 2", "text_step = 5"),
        Error::TextStep { step: 5 }
    );
}

#[test]
fn every_list_has_a_name_in_both_languages() {
    let catalog = werdy_data::builtin().expect("the shipped starter sets load");
    let morning_only = "adhkar-list-morning = Morning\nadhkar-group-a = A\n";
    let missing = |locale| Error::MissingName {
        locale,
        name: "adhkar-list-evening".into(),
    };
    assert_eq!(
        load(SMALL, &catalog, morning_only, SMALL_FTL),
        Err(missing("ar"))
    );
    assert_eq!(
        load(SMALL, &catalog, SMALL_FTL, morning_only),
        Err(missing("en"))
    );
    // A message with no value names nothing.
    let no_value = "adhkar-list-morning = Morning\nadhkar-list-evening = \nadhkar-group-a = A\n";
    assert_eq!(
        load(SMALL, &catalog, SMALL_FTL, no_value),
        Err(missing("en"))
    );
}

#[test]
fn the_shipped_lists_mark_their_adhkar_deeds_and_the_names_are_flagged() {
    let adhkar = shipped_adhkar();
    assert_eq!(
        adhkar.lists[0].deeds,
        ["morning_adhkar", "lv_morning_adhkar"]
    );
    assert_eq!(
        adhkar.lists[1].deeds,
        ["evening_adhkar", "lv_evening_adhkar"]
    );
    let names_only: Vec<&str> = adhkar
        .lists
        .iter()
        .flat_map(|list| &list.items)
        .chain(&adhkar.hundreds.items)
        .filter(|item| item.name_only)
        .map(|item| item.key.as_str())
        .collect();
    assert_eq!(
        names_only,
        [
            "m_kursi",
            "m_muawwidhat",
            "e_kursi",
            "e_muawwidhat",
            "h_salah"
        ]
    );
}

#[test]
fn every_list_dhikr_has_a_group_and_the_hundreds_have_none() {
    let group = |key: &str| Error::Group { key: key.into() };
    assert_eq!(
        broken("count = 3\ngroup = \"a\"\n", "count = 3\n"),
        group("e_one")
    );
    assert_eq!(
        broken("count = 1\ngroup = \"a\"\n", "count = 1\ngroup = \" \"\n"),
        group("m_one")
    );
    assert_eq!(
        broken("count = 100\n", "count = 100\ngroup = \"a\"\n"),
        group("h_one")
    );
    // A group names a message, so a space or a capital is refused.
    for bad in ["a b", "A", "a-b"] {
        assert_eq!(
            broken(
                "count = 1\ngroup = \"a\"\n",
                &format!("count = 1\ngroup = \"{bad}\"\n")
            ),
            group("m_one"),
            "{bad}"
        );
    }
}

#[test]
fn the_dhikr_of_a_group_sit_together() {
    let split = "count = 1\ngroup = \"a\"\n\n[[lists.items]]\nkey = \"m_two\"\ntext = \"x\"\ncount = 1\ngroup = \"b\"\n\n[[lists.items]]\nkey = \"m_three\"\ntext = \"y\"\ncount = 1\ngroup = \"a\"\n";
    assert_eq!(
        broken("count = 1\ngroup = \"a\"\n", split),
        Error::SplitGroup {
            list: "morning".into(),
            group: "a".into()
        }
    );
}

#[test]
fn every_group_has_a_name_in_both_languages() {
    let catalog = werdy_data::builtin().expect("the shipped starter sets load");
    let lists_only = "adhkar-list-morning = Morning\nadhkar-list-evening = Evening\n";
    assert_eq!(
        load(SMALL, &catalog, SMALL_FTL, lists_only),
        Err(Error::MissingName {
            locale: "en",
            name: "adhkar-group-a".into()
        })
    );
}

/// The groups the owner set on 2026-12-24, in his order: the أصبحنا (or
/// أمسينا) items, the items said a number of times, the duas, then the Quran.
#[test]
fn the_shipped_lists_are_grouped_as_the_owner_asked() {
    let adhkar = shipped_adhkar();
    let groups = |index: usize| -> Vec<(&str, Vec<&str>)> {
        let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
        for item in &adhkar.lists[index].items {
            let group = item.group.as_deref().unwrap_or_default();
            match groups.last_mut() {
                Some((last, keys)) if *last == group => keys.push(&item.key),
                _ => groups.push((group, vec![&item.key])),
            }
        }
        groups
    };
    assert_eq!(
        groups(0),
        [
            ("asbahna", vec!["m03", "m22", "m07", "m06", "m11", "m04"]),
            (
                "counted",
                vec!["m14", "m15", "m18", "m19", "m10", "m17", "m21"]
            ),
            ("duas", vec!["m08", "m05", "m13", "m12", "m16", "m09"]),
            ("quran", vec!["m_kursi", "m_muawwidhat"]),
        ]
    );
    assert_eq!(
        groups(1),
        [
            ("amsayna", vec!["e03", "e07", "e06", "e11", "e04"]),
            ("counted", vec!["e14", "e15", "e18", "e10", "e17", "e19"]),
            ("duas", vec!["e08", "e05", "e13", "e12", "e16", "e09"]),
            ("quran", vec!["e_kursi", "e_muawwidhat"]),
        ]
    );
}

/// The owner decided on 2026-12-25 that this dhikr is said in the evening only.
#[test]
fn the_kalimat_dhikr_is_in_the_evening_list_only() {
    let adhkar = shipped_adhkar();
    let has = |index: usize| {
        adhkar.lists[index]
            .items
            .iter()
            .any(|item| item.text.starts_with("أَعُوذُ بِكَلِمَاتِ اللَّهِ التَّامَّاتِ"))
    };
    assert!(!has(0), "morning");
    assert!(has(1), "evening");
}
