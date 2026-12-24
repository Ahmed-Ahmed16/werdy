//! Loads the mushaf layout from `data/quran-mushaf.toml` and the Quran page's
//! choices from `data/quran-page.toml`, and checks them (issue #530).

use std::fmt;

use serde::Deserialize;
use werdy_core::{Amount, Direction, Mushaf};

use crate::Catalog;

const BUILTIN_MUSHAF: &str = include_str!("../../../data/quran-mushaf.toml");
const BUILTIN_PAGE: &str = include_str!("../../../data/quran-page.toml");

/// The mushaf and what the Quran page offers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Quran {
    /// Who to credit for the layout and the names.
    pub credit: Credit,
    /// Every surah, in mushaf order.
    pub surahs: Vec<Surah>,
    /// Where each surah, juz and page lies.
    pub mushaf: Mushaf,
    /// The page's choices.
    pub page: Page,
}

/// The source of the layout, shown at the foot of the Quran page.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Credit {
    pub name: String,
    pub licence: String,
    pub url: String,
}

/// One surah's names and length.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Surah {
    pub ayahs: u32,
    pub name_ar: String,
    pub name_en: String,
}

/// The Quran page's choices.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// The cards, top to bottom.
    pub cards: Vec<Card>,
    /// What a log can name.
    pub log_units: Vec<LogUnit>,
    /// The ways to say what was memorised before werdy, top to bottom.
    pub before_ways: Vec<BeforeWay>,
    /// Daily amounts offered for new memorisation.
    pub new_amounts: Vec<Choice>,
    /// Daily amounts offered for revision.
    pub revise_amounts: Vec<Choice>,
    /// The new memorisation amount of a person with no plan yet.
    pub default_new: Choice,
    /// The same for revision.
    pub default_revise: Choice,
    /// A page is shaded by the first of these it was seen within, in days.
    pub fresh_days: Vec<u32>,
    /// The key of the direction of a person with no plan yet.
    pub default_direction: String,
    /// The orders surahs can be memorised in.
    pub directions: Vec<DirectionChoice>,
    /// The unit key of a pages target.
    pub page_unit: String,
    /// The starter deed each job fills.
    pub deeds: Deeds,
}

/// One part of the Quran page.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Card {
    Memorise,
    Revise,
    Log,
    Progress,
}

/// A way to say what was read.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum LogUnit {
    Page,
    Surah,
    Juz,
}

/// A way to say what was memorised before werdy.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BeforeWay {
    /// From an end of the mushaf up to a surah.
    Ends,
    Juz,
    Surahs,
}

/// One daily amount a plan offers, written as a string.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(try_from = "String")]
pub enum Choice {
    /// Nothing for now.
    None,
    /// The person types a number.
    Typed,
    /// This many pages, above zero.
    Pages(Amount),
}

impl TryFrom<String> for Choice {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        match text.as_str() {
            "none" => Ok(Self::None),
            "typed" => Ok(Self::Typed),
            number => Amount::parse(number)
                .filter(|amount| *amount > Amount::ZERO)
                .map(Self::Pages)
                .ok_or_else(|| format!("{number:?} is not an amount of pages")),
        }
    }
}

/// One order to memorise surahs in.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DirectionChoice {
    /// Stable key, held by a person's setting.
    pub key: String,
    pub order: Direction,
}

/// Starter deed keys.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Deeds {
    /// Filled by new memorisation.
    pub memorise: String,
    /// Filled by revision.
    pub revise: String,
    /// Filled too when the person ticks the box.
    pub reading: String,
}

/// What can be wrong with the Quran files.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    /// A file is not valid TOML or does not match its format.
    Parse(String),
    /// The mushaf does not have this many of something: 114 surahs, 30 juz,
    /// 604 pages and 6236 ayahs.
    Total(&'static str),
    /// Juz or page starts are not rising places in the mushaf.
    Layout,
    /// A surah has no name. Holds its number.
    EmptyName(usize),
    /// A list of choices is empty.
    Empty(&'static str),
    /// A list holds one choice twice.
    Repeated(&'static str),
    /// A default is not one of the choices offered.
    Default(&'static str),
    /// `fresh_days` is empty, holds 0 or does not rise.
    FreshDays,
    /// The pages unit is not a unit of the catalog with decimal places.
    Unit(String),
    /// A job names a deed the starter catalog does not have.
    UnknownDeed(String),
    /// The starter catalog, which holds the deed keys, did not load.
    Starters(crate::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) => write!(f, "Quran file does not parse: {message}"),
            Self::Total(what) => write!(f, "the mushaf has the wrong number of {what}"),
            Self::Layout => f.write_str("juz or page starts do not fit the surahs"),
            Self::EmptyName(surah) => write!(f, "surah {surah} has an empty name"),
            Self::Empty(list) => write!(f, "{list} is empty"),
            Self::Repeated(list) => write!(f, "{list} holds a choice twice"),
            Self::Default(key) => write!(f, "{key} is not one of the choices"),
            Self::FreshDays => f.write_str("fresh_days must rise from above zero"),
            Self::Unit(unit) => write!(f, "{unit} is not a unit with decimals"),
            Self::UnknownDeed(deed) => write!(f, "unknown deed {deed}"),
            Self::Starters(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MushafFile {
    credit: Credit,
    mushaf: Layout,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layout {
    surahs: Vec<Surah>,
    juz_starts: Vec<(u32, u32)>,
    page_starts: Vec<(u32, u32)>,
}

/// Parses the two Quran files and checks them against the starter catalog.
pub fn parse(mushaf_text: &str, page_text: &str, catalog: &Catalog) -> Result<Quran, Error> {
    let parse_error = |error: toml::de::Error| Error::Parse(error.to_string());
    let MushafFile { credit, mushaf } = toml::from_str(mushaf_text).map_err(parse_error)?;
    let page: Page = toml::from_str(page_text).map_err(parse_error)?;
    check_totals(&mushaf)?;
    check_page(&page, catalog)?;
    let ayahs: Vec<u32> = mushaf.surahs.iter().map(|surah| surah.ayahs).collect();
    let layout =
        Mushaf::new(&ayahs, &mushaf.juz_starts, &mushaf.page_starts).map_err(|_| Error::Layout)?;
    Ok(Quran {
        credit,
        surahs: mushaf.surahs,
        mushaf: layout,
        page,
    })
}

/// Loads the Quran data shipped with werdy.
pub fn builtin() -> Result<Quran, Error> {
    let catalog = crate::builtin().map_err(Error::Starters)?;
    parse(BUILTIN_MUSHAF, BUILTIN_PAGE, &catalog)
}

fn check_totals(layout: &Layout) -> Result<(), Error> {
    let ayahs = layout.surahs.iter().map(|surah| u64::from(surah.ayahs));
    for (what, found, expected) in [
        ("surahs", layout.surahs.len() as u64, 114),
        ("juz", layout.juz_starts.len() as u64, 30),
        ("pages", layout.page_starts.len() as u64, 604),
        ("ayahs", ayahs.sum(), 6236),
    ] {
        if found != expected {
            return Err(Error::Total(what));
        }
    }
    let unnamed = layout
        .surahs
        .iter()
        .position(|surah| surah.name_ar.trim().is_empty() || surah.name_en.trim().is_empty());
    unnamed.map_or(Ok(()), |index| Err(Error::EmptyName(index + 1)))
}

fn check_page(page: &Page, catalog: &Catalog) -> Result<(), Error> {
    let directions: Vec<&str> = page.directions.iter().map(|one| one.key.as_str()).collect();
    check_list("cards", &page.cards)?;
    check_list("log_units", &page.log_units)?;
    check_list("before_ways", &page.before_ways)?;
    check_list("new_amounts", &page.new_amounts)?;
    check_list("revise_amounts", &page.revise_amounts)?;
    check_list("directions", &directions)?;
    for (key, default, offered) in [
        ("default_new", page.default_new, &page.new_amounts),
        ("default_revise", page.default_revise, &page.revise_amounts),
    ] {
        if !matches!(default, Choice::Pages(_)) || !offered.contains(&default) {
            return Err(Error::Default(key));
        }
    }
    if !directions.contains(&page.default_direction.as_str()) {
        return Err(Error::Default("default_direction"));
    }
    let days = &page.fresh_days;
    if days.first().is_none_or(|&first| first == 0) || !days.is_sorted_by(|a, b| a < b) {
        return Err(Error::FreshDays);
    }
    let unit = &page.page_unit;
    if !(catalog.units.iter()).any(|known| &known.key == unit && known.places > 0) {
        return Err(Error::Unit(unit.clone()));
    }
    let Deeds {
        memorise,
        revise,
        reading,
    } = &page.deeds;
    for deed in [memorise, revise, reading] {
        if catalog.deed(deed).is_none() {
            return Err(Error::UnknownDeed(deed.clone()));
        }
    }
    Ok(())
}

/// A list of choices holds at least one, and none twice.
fn check_list<T: PartialEq>(name: &'static str, list: &[T]) -> Result<(), Error> {
    if list.is_empty() {
        return Err(Error::Empty(name));
    }
    let repeated = list
        .iter()
        .enumerate()
        .any(|(index, one)| list[..index].contains(one));
    if repeated {
        return Err(Error::Repeated(name));
    }
    Ok(())
}
