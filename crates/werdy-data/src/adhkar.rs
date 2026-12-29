//! Loads the adhkar lists (morning, evening, sleep and waking) from `data/adhkar.toml` and checks
//! them (issue #528).
//!
//! The text and counts are copied from `docs/context/adhkar-texts.md`, and a
//! test keeps the two equal. Each list is named in
//! `locales/<lang>/adhkar.ftl`.

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

use crate::Catalog;

const BUILTIN_DATA: &str = include_str!("../../../data/adhkar.toml");
const BUILTIN_AR: &str = include_str!("../../../locales/ar/adhkar.ftl");
const BUILTIN_EN: &str = include_str!("../../../locales/en/adhkar.ftl");

/// How many text sizes there are.
const TEXT_STEPS: u8 = 5;

/// Everything in the adhkar file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Adhkar {
    /// How long a reached dhikr stays on screen before the next one.
    pub move_on_ms: u32,
    /// Above this count, one bead stands for this many.
    pub bead_group: u32,
    /// Whether the tashkil shows until the person chooses.
    pub tashkil_on: bool,
    /// Which of the text sizes shows until the person chooses, from 0.
    pub text_step: u8,
    /// Who the Quran words are from. The page names and links them.
    #[serde(default)]
    pub quran_credit: Option<Credit>,
    /// The adhkar said 100 times, shared by every list.
    pub hundreds: Hundreds,
    /// The lists: morning, evening, sleep and waking.
    pub lists: Vec<List>,
}

/// The source of a text whose licence asks to be named and linked.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Credit {
    pub name: String,
    pub url: String,
    pub licence: String,
}

/// The adhkar said 100 times, which sit together at one end of each list.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Hundreds {
    /// Which end of each list they sit at.
    pub position: Position,
    /// Whether a list needs them to be finished.
    pub required: bool,
    /// In the order shown.
    pub items: Vec<Dhikr>,
}

/// Where the hundreds sit.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    Start,
    End,
}

/// One adhkar list, such as the morning one.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct List {
    /// Stable list key.
    pub key: String,
    /// Starter deed keys this list can mark.
    pub deeds: Vec<String>,
    /// Whether the hundreds sit at one end of this list. The morning and
    /// evening lists have them; the sleep and waking lists do not.
    #[serde(default = "yes")]
    pub hundreds: bool,
    /// In the order shown.
    pub items: Vec<Dhikr>,
}

fn yes() -> bool {
    true
}

impl List {
    /// The message that names this list.
    pub fn name_key(&self) -> String {
        format!("adhkar-list-{}", self.key)
    }
}

/// One line of a list, with its own count.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Dhikr {
    /// Stable key. It never changes and is never reused, even when the dhikr
    /// moves, so its number says nothing about the order.
    pub key: String,
    /// The words with their tashkil, or the name when `name_only` is set.
    pub text: String,
    /// How many times to say it.
    pub count: u32,
    /// `text` names the dhikr and is not its words.
    #[serde(default)]
    pub name_only: bool,
    /// The words of a `name_only` dhikr, once an approved wording exists.
    #[serde(default)]
    pub full_text: Option<String>,
    /// `full_text` without tashkil, as its source writes it. It is shown
    /// as it is, never derived.
    #[serde(default)]
    pub plain_text: Option<String>,
    /// The group of a list's dhikr, which has its own heading. Every list
    /// dhikr has one and the hundreds have none.
    #[serde(default)]
    pub group: Option<String>,
    /// The list is finished without it, as with the hundreds. Only a list
    /// dhikr can be optional; the hundreds follow `Hundreds::required`.
    #[serde(default)]
    pub optional: bool,
}

impl Dhikr {
    /// The message that names this dhikr's group.
    pub fn group_name_key(&self) -> Option<String> {
        self.group.as_deref().map(group_name_key)
    }
}

/// The message that names a group, which the screen shows on its tab and
/// heading.
pub fn group_name_key(group: &str) -> String {
    format!("adhkar-group-{group}")
}

/// What can be wrong with an adhkar file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    /// The text is not valid TOML or does not match the format.
    Parse(String),
    /// A list or dhikr key appears twice. `kind` says which.
    DuplicateKey { kind: &'static str, key: String },
    /// A list has no dhikr.
    EmptyList { list: String },
    /// A dhikr is said zero times.
    ZeroCount { key: String },
    /// A dhikr has no words or name.
    EmptyText { key: String },
    /// A list names a deed the starter catalog does not have.
    UnknownDeed { list: String, deed: String },
    /// Two lists, or one list twice, name one deed.
    DeedInTwoLists { deed: String },
    /// `bead_group` is zero.
    ZeroBeadGroup,
    /// `text_step` is not one of the text sizes.
    TextStep { step: u8 },
    /// A list or a group has no name in one locale file.
    MissingName { locale: &'static str, name: String },
    /// A list's dhikr has no group, or one of the hundreds has one.
    Group { key: String },
    /// A group's dhikr do not sit together in a list.
    SplitGroup { list: String, group: String },
    /// One of the hundreds is marked optional. They follow
    /// `Hundreds::required` instead.
    OptionalHundred { key: String },
    /// Every dhikr of a list is optional, so the list could never be needed.
    NothingNeeded { list: String },
    /// The starter catalog, which holds the deed keys, did not load.
    Starters(crate::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) => write!(f, "adhkar file does not parse: {message}"),
            Self::DuplicateKey { kind, key } => write!(f, "{kind} key {key} appears twice"),
            Self::EmptyList { list } => write!(f, "list {list} has no dhikr"),
            Self::ZeroCount { key } => write!(f, "dhikr {key} has a count of zero"),
            Self::EmptyText { key } => write!(f, "dhikr {key} has an empty text"),
            Self::UnknownDeed { list, deed } => {
                write!(f, "list {list} names unknown deed {deed}")
            }
            Self::DeedInTwoLists { deed } => write!(f, "deed {deed} is listed twice"),
            Self::ZeroBeadGroup => f.write_str("bead_group must be at least one"),
            Self::TextStep { step } => write!(f, "text_step {step} is not below {TEXT_STEPS}"),
            Self::MissingName { locale, name } => {
                write!(f, "name {name} is missing from the {locale} file")
            }
            Self::Group { key } => write!(
                f,
                "dhikr {key} needs a group in a list and none in the hundreds"
            ),
            Self::SplitGroup { list, group } => {
                write!(f, "group {group} of list {list} is split")
            }
            Self::OptionalHundred { key } => {
                write!(
                    f,
                    "dhikr {key} is one of the hundreds and cannot be optional"
                )
            }
            Self::NothingNeeded { list } => {
                write!(f, "every dhikr of list {list} is optional")
            }
            Self::Starters(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

/// Parses an adhkar file and checks it against the starter catalog.
pub fn parse(text: &str, catalog: &Catalog) -> Result<Adhkar, Error> {
    let adhkar: Adhkar = toml::from_str(text).map_err(|error| Error::Parse(error.to_string()))?;
    check(&adhkar, catalog)?;
    Ok(adhkar)
}

/// Parses an adhkar file and checks that both locales name every list.
pub fn load(text: &str, catalog: &Catalog, ar_ftl: &str, en_ftl: &str) -> Result<Adhkar, Error> {
    let adhkar = parse(text, catalog)?;
    check_names(&adhkar, "ar", ar_ftl)?;
    check_names(&adhkar, "en", en_ftl)?;
    Ok(adhkar)
}

/// Loads the adhkar shipped with werdy.
pub fn builtin() -> Result<Adhkar, Error> {
    let catalog = crate::builtin().map_err(Error::Starters)?;
    load(BUILTIN_DATA, &catalog, BUILTIN_AR, BUILTIN_EN)
}

fn check(adhkar: &Adhkar, catalog: &Catalog) -> Result<(), Error> {
    if adhkar.bead_group == 0 {
        return Err(Error::ZeroBeadGroup);
    }
    if adhkar.text_step >= TEXT_STEPS {
        return Err(Error::TextStep {
            step: adhkar.text_step,
        });
    }
    check_lists(adhkar, catalog)?;
    check_dhikr(adhkar)?;
    check_groups(adhkar)?;
    check_optional(adhkar)
}

/// The hundreds are never optional one by one, and a list needs at least one
/// dhikr that is not optional.
fn check_optional(adhkar: &Adhkar) -> Result<(), Error> {
    if let Some(dhikr) = adhkar.hundreds.items.iter().find(|d| d.optional) {
        return Err(Error::OptionalHundred {
            key: dhikr.key.clone(),
        });
    }
    if let Some(list) = adhkar
        .lists
        .iter()
        .find(|list| list.items.iter().all(|d| d.optional))
    {
        return Err(Error::NothingNeeded {
            list: list.key.clone(),
        });
    }
    Ok(())
}

/// Every list dhikr has a group, no hundred has one, and the dhikr of one
/// group sit together.
fn check_groups(adhkar: &Adhkar) -> Result<(), Error> {
    if let Some(dhikr) = adhkar.hundreds.items.iter().find(|d| d.group.is_some()) {
        return Err(Error::Group {
            key: dhikr.key.clone(),
        });
    }
    for list in &adhkar.lists {
        let mut closed = BTreeSet::new();
        let mut current: Option<&str> = None;
        for dhikr in &list.items {
            // The group names a message, so it holds only what a message id may.
            let named = |g: &&str| {
                !g.is_empty()
                    && g.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            };
            let Some(group) = dhikr.group.as_deref().filter(named) else {
                return Err(Error::Group {
                    key: dhikr.key.clone(),
                });
            };
            if current != Some(group) {
                if !closed.insert(group) {
                    return Err(Error::SplitGroup {
                        list: list.key.clone(),
                        group: group.to_owned(),
                    });
                }
                current = Some(group);
            }
        }
    }
    Ok(())
}

fn check_lists(adhkar: &Adhkar, catalog: &Catalog) -> Result<(), Error> {
    let mut lists = BTreeSet::new();
    let mut deeds = BTreeSet::new();
    for list in &adhkar.lists {
        if !lists.insert(&list.key) {
            return Err(Error::DuplicateKey {
                kind: "list",
                key: list.key.clone(),
            });
        }
        if list.items.is_empty() {
            return Err(Error::EmptyList {
                list: list.key.clone(),
            });
        }
        for deed in &list.deeds {
            if catalog.deed(deed).is_none() {
                return Err(Error::UnknownDeed {
                    list: list.key.clone(),
                    deed: deed.clone(),
                });
            }
            if !deeds.insert(deed) {
                return Err(Error::DeedInTwoLists { deed: deed.clone() });
            }
        }
    }
    Ok(())
}

/// Every dhikr of every list and of the hundreds, whose keys share one space.
fn check_dhikr(adhkar: &Adhkar) -> Result<(), Error> {
    let mut keys = BTreeSet::new();
    let listed = adhkar.lists.iter().flat_map(|list| &list.items);
    for dhikr in adhkar.hundreds.items.iter().chain(listed) {
        let key = || dhikr.key.clone();
        if !keys.insert(&dhikr.key) {
            return Err(Error::DuplicateKey {
                kind: "dhikr",
                key: key(),
            });
        }
        if dhikr.count == 0 {
            return Err(Error::ZeroCount { key: key() });
        }
        let mut texts = std::iter::once(&dhikr.text)
            .chain(&dhikr.full_text)
            .chain(&dhikr.plain_text);
        if texts.any(|text| text.trim().is_empty()) {
            return Err(Error::EmptyText { key: key() });
        }
    }
    Ok(())
}

fn check_names(adhkar: &Adhkar, locale: &'static str, ftl: &str) -> Result<(), Error> {
    let groups = adhkar
        .lists
        .iter()
        .flat_map(|list| &list.items)
        .filter_map(Dhikr::group_name_key);
    let names: BTreeSet<String> = adhkar
        .lists
        .iter()
        .map(List::name_key)
        .chain(groups)
        .collect();
    for name in names {
        // A name is one line, so an empty rest of the line is no name.
        let named = ftl.lines().any(|line| {
            line.split_once('=')
                .is_some_and(|(id, value)| id.trim_end() == name && !value.trim().is_empty())
        });
        if !named {
            return Err(Error::MissingName { locale, name });
        }
    }
    Ok(())
}
