//! Loads werdy's starter sets from `data/starter-sets.toml` and checks them.
//!
//! The data file lists the known time slots, groups, sheet order,
//! categories, Hijri ranges and units, then every deed once, then each set
//! as a list of deed keys. Two
//! sets that share a deed name the same deed key, so adding both sets adds
//! the deed once. Names are Fluent message keys, looked up in
//! `locales/<lang>/starter-sets.ftl`.

use std::collections::BTreeSet;
use std::fmt;

use serde::Deserialize;

pub mod adhkar;
pub mod quran;

const BUILTIN_DATA: &str = include_str!("../../../data/starter-sets.toml");
const BUILTIN_AR: &str = include_str!("../../../locales/ar/starter-sets.ftl");
const BUILTIN_EN: &str = include_str!("../../../locales/en/starter-sets.ftl");

/// Everything in one starter sets file, after it passed the checks.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// Known time slot keys, in day order.
    pub slots: Vec<String>,
    /// Known group keys, in sheet order (decision 0045).
    pub groups: Vec<String>,
    /// Every slot and group once, in the order the sheet shows them.
    pub sheet_order: Vec<String>,
    /// Known category keys.
    pub categories: Vec<String>,
    /// Known Hijri range keys.
    pub hijri_ranges: Vec<String>,
    /// Known target units.
    pub units: Vec<Unit>,
    /// Every deed, each once.
    pub deeds: Vec<Deed>,
    /// The starter sets, in the order they are offered.
    pub sets: Vec<StarterSet>,
    /// The five fard prayers in day order, for the reports block.
    #[serde(default)]
    pub fard_prayers: Vec<FardPrayer>,
    /// Prayer habits in Reports order.
    #[serde(default)]
    pub habits: Vec<Habit>,
    /// The sunnah deeds that go with each prayer, for the sunnah score
    /// (decision 0053). `___`: to confirm with the owner.
    #[serde(default)]
    pub sunnah_prayers: Vec<SunnahPrayer>,
    /// Other sunnah prayers listed under the rawatib on Reports, such as
    /// witr. They do not count in the sunnah score.
    #[serde(default)]
    pub sunnah_others: Vec<SunnahOther>,
    /// Deeds a Support person can pick when adding a deed, in groups
    /// (decision 0053).
    #[serde(default)]
    pub support_picks: Vec<SupportPicks>,
    /// Changes to apply to existing starter deeds for Friday (decision 0059).
    #[serde(default)]
    pub friday: Friday,
}

/// Starter deed changes for Friday.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Friday {
    /// Deed keys that skip Friday.
    pub hidden: Vec<String>,
    /// Deeds added when one of the matching Dhuhr deeds skips Friday.
    #[serde(default)]
    pub adds: Vec<FridayAddition>,
    /// Pairs that allow an existing Friday mark to carry over to its replacement.
    #[serde(default)]
    pub mark_pairs: Vec<FridayMarkPair>,
}

/// A hidden starter deed whose Friday mark can carry over to its replacement.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FridayMarkPair {
    /// The hidden deed key, which must trigger the replacement.
    pub from: String,
    /// The Friday replacement deed key.
    pub to: String,
}

/// One Friday deed and the Dhuhr deeds it can replace.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FridayAddition {
    /// The Friday deed key. This deed sits in the Dhuhr slot.
    pub deed: String,
    /// Dhuhr deed keys that trigger this addition.
    #[serde(rename = "for")]
    pub for_deeds: Vec<String>,
}

/// One habit measured across its prayer slots.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Habit {
    /// Stable habit key.
    pub key: String,
    /// Prayer slots and their deed keys.
    #[serde(default)]
    pub prayers: Vec<HabitPrayer>,
    /// Takes its prayers from `[[sunnah_prayers]]`, so the rawatib are
    /// written once for both the habit and the sunnah score (#378). That list
    /// then also follows the habit rules: fard prayer slots, each slot once,
    /// and no deed in another habit.
    #[serde(default)]
    pub from_sunnah_list: bool,
}

/// Deeds that count toward a habit for one prayer.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HabitPrayer {
    /// The prayer's time slot.
    pub slot: String,
    /// Every deed key that counts for this prayer.
    pub deeds: Vec<String>,
}

/// One group of ready deeds in the Support add deed sheet.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SupportPicks {
    /// Names the group's title: the text key is `cohort-pick-<group>`.
    pub group: String,
    /// Deed keys, each from the catalog.
    pub deeds: Vec<String>,
}

/// One other sunnah prayer and every deed key that counts as it.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SunnahOther {
    /// Names it: the first deed's name is its title.
    pub key: String,
    /// Deed keys, each from the catalog.
    pub deeds: Vec<String>,
}

/// The sunnah deeds of one prayer (decision 0053).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SunnahPrayer {
    /// The prayer's time slot, which also names it.
    pub slot: String,
    /// Every deed key that counts as this prayer's sunnah.
    pub deeds: Vec<String>,
}

/// Which deeds mark one fard prayer (decisions 0041 and 0048).
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FardPrayer {
    /// The prayer's time slot, which also names it.
    pub slot: String,
    /// The on time deed key.
    pub on_time: String,
    /// Congregation deed keys, tried in this order before the on time deed.
    #[serde(default)]
    pub congregation: Vec<String>,
    /// An optional congregation deed reported as prayed in congregation or missed.
    #[serde(default)]
    pub binary_congregation: Option<String>,
}

/// A target unit such as pages or times.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    /// Stable unit key stored on a target.
    pub key: String,
    /// Fluent key for the unit's name.
    pub name: String,
    /// Decimal places an amount in this unit may have. A writer checks it;
    /// readers accept any stored amount.
    #[serde(default)]
    pub places: u8,
}

/// One deed a starter set can add.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Deed {
    /// Stable deed key, unique in the file.
    pub key: String,
    /// Fluent key for the deed's name.
    pub name: String,
    /// Time slot key, when the deed sits in a slot.
    #[serde(default)]
    pub slot: Option<String>,
    /// Group key, when the deed sits in a group. A deed has a slot or a group.
    #[serde(default)]
    pub group: Option<String>,
    /// Category key.
    pub category: String,
    /// Days the deed is due.
    pub schedule: Schedule,
    /// Optional daily target.
    #[serde(default)]
    pub target: Option<Target>,
}

/// Rule for the days a deed is due.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Schedule {
    /// Due every day. Written as `"every_day"`.
    EveryDay,
    /// Due on the listed weekdays. Written as `{ weekdays = ["friday"] }`.
    Weekdays(Vec<Weekday>),
    /// Due inside a Hijri range. Written as `{ hijri = "ramadan" }`.
    Hijri(String),
    /// Due once in each Saturday to Friday week, on the day it is marked.
    /// Written as `"once_a_week"`.
    OnceAWeek,
    /// Due only on a day it is marked. Written as `"when_it_comes_up"`.
    WhenItComesUp,
}

/// Day of the week, written in lower case in the file.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

/// Daily amount with a unit key.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// Positive daily amount.
    pub amount: u32,
    /// Unit key from the known units.
    pub unit: String,
}

/// A named list of deeds that fills a sheet in one tap.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StarterSet {
    /// Stable set key, unique in the file.
    pub key: String,
    /// Fluent key for the set's name.
    pub name: String,
    /// Optional Fluent key for a line that credits the set's authors.
    #[serde(default)]
    pub credit: Option<String>,
    /// Optional card details for an Academy level.
    #[serde(default)]
    pub level: Option<Level>,
    /// Deed keys in the order they are added.
    pub deeds: Vec<String>,
}

/// Card details for an Academy level.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Level {
    /// Card order, starting at one.
    pub order: u32,
    /// Fluent key for the card title.
    pub title: String,
    /// Fluent key for the card summary.
    pub summary: String,
    /// Extra sets offered in card order.
    #[serde(default)]
    pub offers: Vec<LevelOffer>,
}

/// Extra set offered after a person chooses a level.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LevelOffer {
    /// Key of the offered set.
    pub set: String,
    /// Fluent key explaining the offer.
    pub why: String,
    /// Whether the offer starts selected.
    #[serde(default)]
    pub ticked: bool,
}

/// What can be wrong with a starter sets file or its names.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    /// The text is not valid TOML or does not match the format.
    Parse(String),
    /// A key appears twice. `kind` says which list it is in.
    DuplicateKey {
        /// The list, such as "deed" or "set".
        kind: &'static str,
        /// The repeated key.
        key: String,
    },
    /// Two entries share one Fluent name key.
    DuplicateName {
        /// The repeated name key.
        name: String,
    },
    /// A deed uses a slot that is not in the known list.
    UnknownSlot {
        /// The deed key.
        deed: String,
        /// The unknown slot.
        slot: String,
    },
    /// A deed uses a group that is not in the known list.
    UnknownGroup {
        /// The deed key.
        deed: String,
        /// The unknown group.
        group: String,
    },
    /// A deed names both a slot and a group, or neither.
    NotOnePlace {
        /// The deed key.
        deed: String,
    },
    /// The sheet order misses, repeats or adds this slot or group key.
    SheetOrder {
        /// The key at fault.
        key: String,
    },
    /// A deed uses a category that is not in the known list.
    UnknownCategory {
        /// The deed key.
        deed: String,
        /// The unknown category.
        category: String,
    },
    /// A deed uses a Hijri range that is not in the known list.
    UnknownHijriRange {
        /// The deed key.
        deed: String,
        /// The unknown range.
        range: String,
    },
    /// A deed target uses a unit that is not in the known list.
    UnknownUnit {
        /// The deed key.
        deed: String,
        /// The unknown unit.
        unit: String,
    },
    /// A deed target has an amount of zero.
    ZeroTarget {
        /// The deed key.
        deed: String,
    },
    /// A weekday schedule lists no days.
    NoWeekdays {
        /// The deed key.
        deed: String,
    },
    /// A set lists no deeds.
    EmptySet {
        /// The set key.
        set: String,
    },
    /// A set lists a deed key that is not defined.
    UnknownDeedInSet {
        /// The set key.
        set: String,
        /// The unknown deed key.
        deed: String,
    },
    /// A set lists the same deed twice.
    DeedTwiceInSet {
        /// The set key.
        set: String,
        /// The repeated deed key.
        deed: String,
    },
    /// A set includes a Friday trigger and omits the corresponding replacement.
    MissingFridayReplacement {
        /// The set that includes a trigger deed.
        set: String,
        /// The replacement deed missing from the set.
        deed: String,
    },
    /// A level offers a set that is not in the catalog.
    UnknownOfferedSet { level: String, set: String },
    /// A level offers another level set.
    LevelOfferedAsExtra { level: String, set: String },
    /// A level offers the same set twice.
    DuplicateOffer { level: String, set: String },
    /// A fard prayer uses a slot that is not in the known list.
    UnknownPrayerSlot {
        /// The unknown slot.
        slot: String,
    },
    /// A fard prayer names a deed key that is not defined.
    UnknownPrayerDeed {
        /// The prayer's slot.
        slot: String,
        /// The unknown deed key.
        deed: String,
    },
    /// A habit lists no prayers.
    EmptyHabit { habit: String },
    /// A habit that takes its prayers from `[[sunnah_prayers]]` also lists its own.
    HabitPrayersTwice { habit: String },
    /// A habit prayer lists no deeds.
    EmptyHabitPrayer { habit: String, slot: String },
    /// A habit uses a slot without a fard prayer.
    UnknownHabitSlot { habit: String, slot: String },
    /// A habit lists one prayer slot twice.
    SlotTwiceInHabit { habit: String, slot: String },
    /// A habit lists an unknown deed.
    UnknownHabitDeed { habit: String, deed: String },
    /// The same deed appears more than once in the habit list.
    DeedTwiceInHabits { deed: String },
    /// A binary congregation deed must appear in the same prayer's congregation list.
    BinaryDeedOutsideCongregation { slot: String, deed: String },
    /// Friday rules name a deed key that is not defined.
    UnknownFridayDeed {
        /// The unknown deed key.
        deed: String,
    },
    /// A deed in Friday's hidden list needs a weekday schedule without Friday.
    FridayHiddenSchedule { deed: String },
    /// A Friday only deed outside the list of additions needs the Jumuah group.
    FridayDeedGroup { deed: String },
    /// A Friday addition must be due only on Friday and sit in the Dhuhr slot.
    FridayAdditionRule { deed: String },
    /// A mark pair must link a hidden trigger deed to its Friday addition.
    InvalidFridayMarkPair { from: String, to: String },
    /// A Dhuhr deed cannot be due every day.
    EveryDayDhuhr { deed: String },
    /// The Jumuah group must be immediately after Dhuhr in sheet order.
    JumuahOrder,
    /// A name key has no message in one locale file.
    MissingName {
        /// The locale, such as "ar" or "en".
        locale: &'static str,
        /// The missing name key.
        name: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(message) => write!(f, "starter sets file does not parse: {message}"),
            Self::DuplicateKey { kind, key } => write!(f, "{kind} key {key} appears twice"),
            Self::DuplicateName { name } => write!(f, "name key {name} appears twice"),
            Self::UnknownSlot { deed, slot } => write!(f, "deed {deed} uses unknown slot {slot}"),
            Self::UnknownGroup { deed, group } => {
                write!(f, "deed {deed} uses unknown group {group}")
            }
            Self::NotOnePlace { deed } => {
                write!(f, "deed {deed} needs exactly one of slot or group")
            }
            Self::SheetOrder { key } => {
                write!(f, "sheet order must list {key} once, as a slot or group")
            }
            Self::UnknownCategory { deed, category } => {
                write!(f, "deed {deed} uses unknown category {category}")
            }
            Self::UnknownHijriRange { deed, range } => {
                write!(f, "deed {deed} uses unknown Hijri range {range}")
            }
            Self::UnknownUnit { deed, unit } => write!(f, "deed {deed} uses unknown unit {unit}"),
            Self::ZeroTarget { deed } => write!(f, "deed {deed} has a target of zero"),
            Self::NoWeekdays { deed } => write!(f, "deed {deed} lists no weekdays"),
            Self::EmptySet { set } => write!(f, "set {set} lists no deeds"),
            Self::UnknownDeedInSet { set, deed } => {
                write!(f, "set {set} lists unknown deed {deed}")
            }
            Self::DeedTwiceInSet { set, deed } => write!(f, "set {set} lists deed {deed} twice"),
            Self::MissingFridayReplacement { set, deed } => {
                write!(f, "set {set} needs Friday replacement deed {deed}")
            }
            Self::UnknownOfferedSet { level, set } => {
                write!(f, "level {level} offers unknown set {set}")
            }
            Self::LevelOfferedAsExtra { level, set } => {
                write!(f, "level {level} offers level set {set}")
            }
            Self::DuplicateOffer { level, set } => {
                write!(f, "level {level} offers set {set} twice")
            }
            Self::UnknownPrayerSlot { slot } => write!(f, "fard prayer uses unknown slot {slot}"),
            Self::UnknownPrayerDeed { slot, deed } => {
                write!(f, "fard prayer {slot} names unknown deed {deed}")
            }
            Self::EmptyHabit { habit } => write!(f, "habit {habit} lists no prayers"),
            Self::HabitPrayersTwice { habit } => write!(
                f,
                "habit {habit} takes its prayers from sunnah_prayers and must not list its own"
            ),
            Self::EmptyHabitPrayer { habit, slot } => {
                write!(f, "habit {habit} lists no deeds for {slot}")
            }
            Self::UnknownHabitSlot { habit, slot } => {
                write!(f, "habit {habit} uses unknown prayer slot {slot}")
            }
            Self::SlotTwiceInHabit { habit, slot } => {
                write!(f, "habit {habit} lists prayer slot {slot} twice")
            }
            Self::UnknownHabitDeed { habit, deed } => {
                write!(f, "habit {habit} lists unknown deed {deed}")
            }
            Self::DeedTwiceInHabits { deed } => write!(f, "habit deed {deed} appears twice"),
            Self::BinaryDeedOutsideCongregation { slot, deed } => {
                write!(
                    f,
                    "fard prayer {slot} must list binary deed {deed} in congregation"
                )
            }
            Self::UnknownFridayDeed { deed } => write!(f, "Friday rules name unknown deed {deed}"),
            Self::FridayHiddenSchedule { deed } => {
                write!(
                    f,
                    "Friday rules need weekday schedule without Friday for {deed}"
                )
            }
            Self::FridayDeedGroup { deed } => write!(f, "Friday deed {deed} needs group jumuah"),
            Self::FridayAdditionRule { deed } => {
                write!(
                    f,
                    "Friday addition {deed} needs slot dhuhr and a Friday only schedule"
                )
            }
            Self::InvalidFridayMarkPair { from, to } => {
                write!(
                    f,
                    "Friday mark pair {from} to {to} needs a hidden deed that triggers the addition"
                )
            }
            Self::EveryDayDhuhr { deed } => write!(f, "Dhuhr deed {deed} cannot be due every day"),
            Self::JumuahOrder => write!(f, "sheet order must put jumuah right after dhuhr"),
            Self::MissingName { locale, name } => write!(f, "locale {locale} has no {name}"),
        }
    }
}

impl std::error::Error for Error {}

impl Deed {
    /// The slot or group key the deed sits in. A checked catalog gives each
    /// deed exactly one; an unchecked deed with neither gives an empty key.
    pub fn place(&self) -> &str {
        self.slot
            .as_deref()
            .or(self.group.as_deref())
            .unwrap_or_default()
    }
}

impl Catalog {
    /// Finds a deed by key.
    pub fn deed(&self, key: &str) -> Option<&Deed> {
        self.deeds.iter().find(|deed| deed.key == key)
    }

    /// The group a starter deed sits in, or `None` for a slot deed or an
    /// unknown key. A saved starter key (decision 0041) finds its group here.
    pub fn group_of(&self, key: &str) -> Option<&str> {
        self.deed(key)?.group.as_deref()
    }

    /// Finds a set by key.
    pub fn set(&self, key: &str) -> Option<&StarterSet> {
        self.sets.iter().find(|set| set.key == key)
    }

    /// Academy level sets in card order.
    pub fn level_sets(&self) -> Vec<&StarterSet> {
        let mut levels: Vec<_> = self.sets.iter().filter(|set| set.level.is_some()).collect();
        levels.sort_by_key(|set| set.level.as_ref().map(|level| level.order));
        levels
    }

    /// Returns the deeds of a set, in set order. A checked catalog knows them all.
    pub fn deeds_in(&self, set: &StarterSet) -> Vec<&Deed> {
        set.deeds.iter().filter_map(|key| self.deed(key)).collect()
    }

    /// Every Fluent key the file uses: names, level text, credits and offer reasons.
    pub fn name_keys(&self) -> impl Iterator<Item = &str> {
        let credits = self.sets.iter().filter_map(|set| set.credit.as_deref());
        let reasons = self
            .sets
            .iter()
            .filter_map(|set| set.level.as_ref())
            .flat_map(|level| level.offers.iter().map(|offer| offer.why.as_str()));
        self.own_name_keys().chain(credits).chain(reasons)
    }

    /// Keys that name one thing each, so each may appear only once.
    /// Several sets may share one credit, so credits are not in this list.
    fn own_name_keys(&self) -> impl Iterator<Item = &str> {
        let units = self.units.iter().map(|unit| unit.name.as_str());
        let deeds = self.deeds.iter().map(|deed| deed.name.as_str());
        let sets = self.sets.iter().map(|set| set.name.as_str());
        let level_text = self
            .sets
            .iter()
            .filter_map(|set| set.level.as_ref())
            .flat_map(|level| [level.title.as_str(), level.summary.as_str()]);
        units.chain(deeds).chain(sets).chain(level_text)
    }
}

/// Parses a starter sets file and checks its keys. Names are not checked here.
pub fn parse(text: &str) -> Result<Catalog, Error> {
    let mut catalog: Catalog =
        toml::from_str(text).map_err(|error| Error::Parse(error.to_string()))?;
    fill_sunnah_habits(&mut catalog)?;
    check_keys(&catalog)?;
    Ok(catalog)
}

/// Gives each habit marked `from_sunnah_list` the prayers of `[[sunnah_prayers]]`,
/// so reports read the rawatib from one list (#378).
fn fill_sunnah_habits(catalog: &mut Catalog) -> Result<(), Error> {
    let prayers: Vec<HabitPrayer> = catalog
        .sunnah_prayers
        .iter()
        .map(|prayer| HabitPrayer {
            slot: prayer.slot.clone(),
            deeds: prayer.deeds.clone(),
        })
        .collect();
    for habit in catalog
        .habits
        .iter_mut()
        .filter(|habit| habit.from_sunnah_list)
    {
        if !habit.prayers.is_empty() {
            return Err(Error::HabitPrayersTwice {
                habit: habit.key.clone(),
            });
        }
        habit.prayers.clone_from(&prayers);
    }
    Ok(())
}

/// Parses a starter sets file and checks that both locales name everything.
pub fn load(text: &str, ar_ftl: &str, en_ftl: &str) -> Result<Catalog, Error> {
    let catalog = parse(text)?;
    check_names(&catalog, "ar", ar_ftl)?;
    check_names(&catalog, "en", en_ftl)?;
    Ok(catalog)
}

/// Loads the starter sets shipped with werdy.
pub fn builtin() -> Result<Catalog, Error> {
    load(BUILTIN_DATA, BUILTIN_AR, BUILTIN_EN)
}

fn check_keys(catalog: &Catalog) -> Result<(), Error> {
    unique("slot", catalog.slots.iter().map(String::as_str))?;
    unique("group", catalog.groups.iter().map(String::as_str))?;
    unique("place", places(catalog))?;
    check_sheet_order(catalog)?;
    unique("category", catalog.categories.iter().map(String::as_str))?;
    unique(
        "hijri range",
        catalog.hijri_ranges.iter().map(String::as_str),
    )?;
    unique("unit", catalog.units.iter().map(|unit| unit.key.as_str()))?;
    unique("deed", catalog.deeds.iter().map(|deed| deed.key.as_str()))?;
    unique("set", catalog.sets.iter().map(|set| set.key.as_str()))?;
    unique(
        "fard prayer",
        catalog
            .fard_prayers
            .iter()
            .map(|prayer| prayer.slot.as_str()),
    )?;
    for prayer in &catalog.fard_prayers {
        check_prayer(catalog, prayer)?;
    }
    // The sunnah list comes first, so a mistake in it is reported there and
    // not under the habit that reads it.
    for prayer in &catalog.sunnah_prayers {
        if !catalog.slots.contains(&prayer.slot) {
            return Err(Error::UnknownPrayerSlot {
                slot: prayer.slot.clone(),
            });
        }
        if let Some(key) = prayer.deeds.iter().find(|key| catalog.deed(key).is_none()) {
            return Err(Error::UnknownPrayerDeed {
                slot: prayer.slot.clone(),
                deed: key.clone(),
            });
        }
    }
    check_habits(catalog)?;
    for picks in &catalog.support_picks {
        if let Some(key) = picks.deeds.iter().find(|key| catalog.deed(key).is_none()) {
            return Err(Error::UnknownPrayerDeed {
                slot: picks.group.clone(),
                deed: key.clone(),
            });
        }
    }
    for other in &catalog.sunnah_others {
        if let Some(key) = other.deeds.iter().find(|key| catalog.deed(key).is_none()) {
            return Err(Error::UnknownPrayerDeed {
                slot: other.key.clone(),
                deed: key.clone(),
            });
        }
    }

    let mut level_orders = BTreeSet::new();
    for level in catalog.sets.iter().filter_map(|set| set.level.as_ref()) {
        if !level_orders.insert(level.order) {
            return Err(Error::DuplicateKey {
                kind: "level order",
                key: level.order.to_string(),
            });
        }
    }

    let mut names = BTreeSet::new();
    for name in catalog.own_name_keys() {
        if !names.insert(name) {
            return Err(Error::DuplicateName { name: name.into() });
        }
    }
    // A credit may be shared by sets, but must not reuse a name's key.
    let mut credits = catalog.sets.iter().filter_map(|set| set.credit.as_deref());
    if let Some(credit) = credits.find(|credit| names.contains(credit)) {
        return Err(Error::DuplicateName {
            name: credit.into(),
        });
    }

    for deed in &catalog.deeds {
        check_deed(catalog, deed)?;
        check_friday_deed(catalog, deed)?;
    }
    check_friday(catalog)?;
    for set in &catalog.sets {
        check_set(catalog, set)?;
        if let Some(level) = &set.level {
            let mut offered = BTreeSet::new();
            for offer in &level.offers {
                if !offered.insert(&offer.set) {
                    return Err(Error::DuplicateOffer {
                        level: set.key.clone(),
                        set: offer.set.clone(),
                    });
                }
                match catalog.set(&offer.set) {
                    None => {
                        return Err(Error::UnknownOfferedSet {
                            level: set.key.clone(),
                            set: offer.set.clone(),
                        });
                    }
                    Some(extra) if extra.level.is_some() => {
                        return Err(Error::LevelOfferedAsExtra {
                            level: set.key.clone(),
                            set: offer.set.clone(),
                        });
                    }
                    Some(_) => {}
                }
            }
        }
    }
    Ok(())
}

fn unique<'a>(kind: &'static str, keys: impl Iterator<Item = &'a str>) -> Result<(), Error> {
    let mut seen = BTreeSet::new();
    for key in keys {
        if !seen.insert(key) {
            return Err(Error::DuplicateKey {
                kind,
                key: key.into(),
            });
        }
    }
    Ok(())
}

fn check_friday_deed(catalog: &Catalog, deed: &Deed) -> Result<(), Error> {
    if deed.schedule == Schedule::EveryDay && deed.slot.as_deref() == Some("dhuhr") {
        return Err(Error::EveryDayDhuhr {
            deed: deed.key.clone(),
        });
    }
    if is_friday_only(&deed.schedule)
        && deed.group.as_deref() != Some("jumuah")
        && !catalog
            .friday
            .adds
            .iter()
            .any(|addition| addition.deed == deed.key)
    {
        return Err(Error::FridayDeedGroup {
            deed: deed.key.clone(),
        });
    }
    Ok(())
}

fn is_friday_only(schedule: &Schedule) -> bool {
    matches!(schedule, Schedule::Weekdays(days) if !days.is_empty() && days.iter().all(|day| *day == Weekday::Friday))
}

fn check_friday(catalog: &Catalog) -> Result<(), Error> {
    let known_deed = |key: &String| {
        catalog
            .deed(key)
            .ok_or_else(|| Error::UnknownFridayDeed { deed: key.clone() })
    };
    for key in &catalog.friday.hidden {
        let deed = known_deed(key)?;
        if !matches!(&deed.schedule, Schedule::Weekdays(days) if !days.contains(&Weekday::Friday)) {
            return Err(Error::FridayHiddenSchedule { deed: key.clone() });
        }
    }
    for addition in &catalog.friday.adds {
        let deed = known_deed(&addition.deed)?;
        for key in &addition.for_deeds {
            known_deed(key)?;
        }
        if deed.slot.as_deref() != Some("dhuhr") || !is_friday_only(&deed.schedule) {
            return Err(Error::FridayAdditionRule {
                deed: deed.key.clone(),
            });
        }
    }
    for pair in &catalog.friday.mark_pairs {
        known_deed(&pair.from)?;
        known_deed(&pair.to)?;
        if !catalog.friday.hidden.contains(&pair.from)
            || !catalog
                .friday
                .adds
                .iter()
                .any(|addition| addition.deed == pair.to && addition.for_deeds.contains(&pair.from))
        {
            return Err(Error::InvalidFridayMarkPair {
                from: pair.from.clone(),
                to: pair.to.clone(),
            });
        }
    }
    Ok(())
}

fn places(catalog: &Catalog) -> impl Iterator<Item = &str> {
    catalog
        .slots
        .iter()
        .chain(&catalog.groups)
        .map(String::as_str)
}

fn check_sheet_order(catalog: &Catalog) -> Result<(), Error> {
    let known: BTreeSet<&str> = places(catalog).collect();
    let mut seen = BTreeSet::new();
    for key in catalog.sheet_order.iter().map(String::as_str) {
        if !known.contains(key) || !seen.insert(key) {
            return Err(Error::SheetOrder { key: key.into() });
        }
    }
    if catalog.groups.iter().any(|group| group == "jumuah")
        && !catalog
            .sheet_order
            .windows(2)
            .any(|pair| pair == ["dhuhr", "jumuah"])
    {
        return Err(Error::JumuahOrder);
    }
    match known.difference(&seen).next() {
        Some(missing) => Err(Error::SheetOrder {
            key: (*missing).into(),
        }),
        None => Ok(()),
    }
}

fn check_place(catalog: &Catalog, deed: &Deed) -> Result<(), Error> {
    match (&deed.slot, &deed.group) {
        (Some(slot), None) if !catalog.slots.contains(slot) => Err(Error::UnknownSlot {
            deed: deed.key.clone(),
            slot: slot.clone(),
        }),
        (None, Some(group)) if !catalog.groups.contains(group) => Err(Error::UnknownGroup {
            deed: deed.key.clone(),
            group: group.clone(),
        }),
        (Some(_), None) | (None, Some(_)) => Ok(()),
        _ => Err(Error::NotOnePlace {
            deed: deed.key.clone(),
        }),
    }
}

fn check_deed(catalog: &Catalog, deed: &Deed) -> Result<(), Error> {
    let name = || deed.key.clone();
    check_place(catalog, deed)?;
    if !catalog.categories.contains(&deed.category) {
        return Err(Error::UnknownCategory {
            deed: name(),
            category: deed.category.clone(),
        });
    }
    match &deed.schedule {
        Schedule::EveryDay => {}
        Schedule::Weekdays(days) if days.is_empty() => {
            return Err(Error::NoWeekdays { deed: name() });
        }
        Schedule::Weekdays(_) => {}
        Schedule::Hijri(range) if !catalog.hijri_ranges.contains(range) => {
            return Err(Error::UnknownHijriRange {
                deed: name(),
                range: range.clone(),
            });
        }
        Schedule::Hijri(_) | Schedule::OnceAWeek | Schedule::WhenItComesUp => {}
    }
    if let Some(target) = &deed.target {
        if target.amount == 0 {
            return Err(Error::ZeroTarget { deed: name() });
        }
        if !catalog.units.iter().any(|unit| unit.key == target.unit) {
            return Err(Error::UnknownUnit {
                deed: name(),
                unit: target.unit.clone(),
            });
        }
    }
    Ok(())
}

fn check_prayer(catalog: &Catalog, prayer: &FardPrayer) -> Result<(), Error> {
    if !catalog.slots.contains(&prayer.slot) {
        return Err(Error::UnknownPrayerSlot {
            slot: prayer.slot.clone(),
        });
    }
    let mut deeds = std::iter::once(&prayer.on_time)
        .chain(&prayer.congregation)
        .chain(&prayer.binary_congregation);
    if let Some(key) = deeds.find(|key| catalog.deed(key).is_none()) {
        return Err(Error::UnknownPrayerDeed {
            slot: prayer.slot.clone(),
            deed: key.clone(),
        });
    }
    if let Some(key) = &prayer.binary_congregation
        && !prayer.congregation.contains(key)
    {
        return Err(Error::BinaryDeedOutsideCongregation {
            slot: prayer.slot.clone(),
            deed: key.clone(),
        });
    }
    Ok(())
}

fn check_habits(catalog: &Catalog) -> Result<(), Error> {
    unique(
        "habit",
        catalog.habits.iter().map(|habit| habit.key.as_str()),
    )?;
    let mut seen_deeds = BTreeSet::new();
    for habit in &catalog.habits {
        check_habit_prayers(catalog, habit)?;
        for deed in habit.prayers.iter().flat_map(|prayer| &prayer.deeds) {
            if catalog.deed(deed).is_none() {
                return Err(Error::UnknownHabitDeed {
                    habit: habit.key.clone(),
                    deed: deed.clone(),
                });
            }
            if !seen_deeds.insert(deed) {
                return Err(Error::DeedTwiceInHabits { deed: deed.clone() });
            }
        }
    }
    Ok(())
}

fn check_habit_prayers(catalog: &Catalog, habit: &Habit) -> Result<(), Error> {
    if habit.prayers.is_empty() {
        return Err(Error::EmptyHabit {
            habit: habit.key.clone(),
        });
    }
    let mut seen_slots = BTreeSet::new();
    for prayer in &habit.prayers {
        let slot = &prayer.slot;
        if !catalog.fard_prayers.iter().any(|fard| &fard.slot == slot) {
            return Err(Error::UnknownHabitSlot {
                habit: habit.key.clone(),
                slot: slot.clone(),
            });
        }
        if !seen_slots.insert(slot) {
            return Err(Error::SlotTwiceInHabit {
                habit: habit.key.clone(),
                slot: slot.clone(),
            });
        }
        if prayer.deeds.is_empty() {
            return Err(Error::EmptyHabitPrayer {
                habit: habit.key.clone(),
                slot: slot.clone(),
            });
        }
    }
    Ok(())
}

fn check_set(catalog: &Catalog, set: &StarterSet) -> Result<(), Error> {
    if set.deeds.is_empty() {
        return Err(Error::EmptySet {
            set: set.key.clone(),
        });
    }
    let mut seen = BTreeSet::new();
    for key in &set.deeds {
        if catalog.deed(key).is_none() {
            return Err(Error::UnknownDeedInSet {
                set: set.key.clone(),
                deed: key.clone(),
            });
        }
        if !seen.insert(key) {
            return Err(Error::DeedTwiceInSet {
                set: set.key.clone(),
                deed: key.clone(),
            });
        }
    }
    for addition in &catalog.friday.adds {
        if !seen.contains(&addition.deed) && addition.for_deeds.iter().any(|key| seen.contains(key))
        {
            return Err(Error::MissingFridayReplacement {
                set: set.key.clone(),
                deed: addition.deed.clone(),
            });
        }
    }
    Ok(())
}

fn check_names(catalog: &Catalog, locale: &'static str, ftl: &str) -> Result<(), Error> {
    let defined = message_ids(ftl);
    match catalog.name_keys().find(|name| !defined.contains(name)) {
        Some(name) => Err(Error::MissingName {
            locale,
            name: name.into(),
        }),
        None => Ok(()),
    }
}

/// Reads the message ids from Fluent text. A message starts at the first
/// column with its id and an equals sign. Comments, blank lines and indented
/// lines are skipped. This is enough to check keys; it does not parse Fluent.
fn message_ids(ftl: &str) -> BTreeSet<&str> {
    ftl.lines()
        .filter(|line| !line.starts_with([' ', '\t', '#']))
        .filter_map(|line| line.split_once('='))
        .map(|(id, _)| id.trim())
        .filter(|id| !id.is_empty())
        .collect()
}

#[cfg(test)]
mod habit_tests {
    use super::*;

    const TEST_CATALOG: &str = r#"
slots = ["fajr", "morning"]
groups = []
sheet_order = ["fajr", "morning"]
categories = ["prayer"]
hijri_ranges = []
units = []
sets = []

[[deeds]]
key = "on_time"
name = "deed-on-time"
slot = "fajr"
category = "prayer"
schedule = "every_day"

[[deeds]]
key = "congregation"
name = "deed-congregation"
slot = "fajr"
category = "prayer"
schedule = "every_day"

[[fard_prayers]]
slot = "fajr"
on_time = "on_time"
congregation = ["congregation"]
"#;

    const TEST_HABIT: &str = r#"
[[habits]]
key = "test_habit"

[[habits.prayers]]
slot = "fajr"
deeds = ["congregation"]
"#;

    #[test]
    fn catalog_rejects_invalid_habit_mappings() {
        let habit = || "test_habit".to_owned();
        for (toml, expected) in [
            (
                "[[habits]]\nkey = \"test_habit\"".into(),
                Error::EmptyHabit { habit: habit() },
            ),
            (
                TEST_HABIT.replace("[\"congregation\"]", "[]"),
                Error::EmptyHabitPrayer {
                    habit: habit(),
                    slot: "fajr".into(),
                },
            ),
            (
                TEST_HABIT.replace("slot = \"fajr\"", "slot = \"morning\""),
                Error::UnknownHabitSlot {
                    habit: habit(),
                    slot: "morning".into(),
                },
            ),
            (
                TEST_HABIT.replace("congregation", "unknown_deed"),
                Error::UnknownHabitDeed {
                    habit: habit(),
                    deed: "unknown_deed".into(),
                },
            ),
            (
                format!(
                    "{TEST_HABIT}\n[[habits.prayers]]\nslot = \"fajr\"\ndeeds = [\"on_time\"]\n"
                ),
                Error::SlotTwiceInHabit {
                    habit: habit(),
                    slot: "fajr".into(),
                },
            ),
            (
                format!(
                    "{TEST_HABIT}{}",
                    TEST_HABIT.replace("test_habit", "second_habit")
                ),
                Error::DeedTwiceInHabits {
                    deed: "congregation".into(),
                },
            ),
            (
                format!("{TEST_HABIT}{TEST_HABIT}"),
                Error::DuplicateKey {
                    kind: "habit",
                    key: habit(),
                },
            ),
        ] {
            assert_eq!(
                parse(&format!("{TEST_CATALOG}\n{toml}")).err(),
                Some(expected)
            );
        }
    }

    #[test]
    fn builtin_habits_include_the_required_prayers_and_deed_aliases()
    -> Result<(), Box<dyn std::error::Error>> {
        let catalog = builtin()?;
        let find_habit = |key| catalog.habits.iter().find(|habit| habit.key == key);

        for (key, starter_suffix, level_suffix) in [
            ("opening_takbir", "opening_takbir", "opening_takbir"),
            ("dua_between", "dua_before_iqama", "dua_between"),
        ] {
            let habit = find_habit(key).ok_or_else(|| format!("missing habit {key}"))?;
            for slot in ["fajr", "dhuhr", "asr", "maghrib", "isha"] {
                let prayer = habit
                    .prayers
                    .iter()
                    .find(|prayer| prayer.slot == slot)
                    .ok_or_else(|| format!("habit {key} is missing prayer slot {slot}"))?;
                for deed in [
                    format!("{slot}_{starter_suffix}"),
                    format!("lv_{slot}_{level_suffix}"),
                ] {
                    assert!(
                        prayer.deeds.contains(&deed),
                        "habit {key} is missing {deed}"
                    );
                }
            }
        }

        let rawatib = &find_habit("rawatib")
            .ok_or("missing habit rawatib")?
            .prayers;
        let slots: Vec<_> = rawatib.iter().map(|prayer| prayer.slot.as_str()).collect();
        assert_eq!(slots, ["fajr", "dhuhr", "maghrib", "isha"]);
        Ok(())
    }

    const SUNNAH_HABIT: &str = r#"
[[sunnah_prayers]]
slot = "fajr"
deeds = ["congregation"]

[[habits]]
key = "rawatib"
from_sunnah_list = true
"#;

    #[test]
    fn a_sunnah_habit_takes_its_prayers_from_the_sunnah_list() -> Result<(), Error> {
        let catalog = parse(&format!("{TEST_CATALOG}\n{SUNNAH_HABIT}"))?;
        let prayers: Vec<_> = catalog
            .habits
            .iter()
            .map(|habit| habit.prayers.clone())
            .collect();
        assert_eq!(
            prayers,
            [vec![HabitPrayer {
                slot: "fajr".into(),
                deeds: vec!["congregation".into()],
            }]]
        );
        Ok(())
    }

    #[test]
    fn a_sunnah_habit_cannot_also_list_its_own_prayers() {
        let toml = format!(
            "{TEST_CATALOG}\n{SUNNAH_HABIT}\n[[habits.prayers]]\nslot = \"fajr\"\ndeeds = [\"on_time\"]\n"
        );
        assert_eq!(
            parse(&toml).err(),
            Some(Error::HabitPrayersTwice {
                habit: "rawatib".into(),
            })
        );
    }

    #[test]
    fn every_rawatib_deed_stays_under_its_own_prayer_on_the_sheet() -> Result<(), Error> {
        // Only the report data is shared (#378): on the daily sheet each
        // sunnah keeps its own prayer, and there is no combined sunnah list.
        let catalog = builtin()?;
        assert!(!catalog.sunnah_prayers.is_empty());
        for prayer in &catalog.sunnah_prayers {
            for key in &prayer.deeds {
                let deed = catalog.deed(key).ok_or_else(|| Error::UnknownPrayerDeed {
                    slot: prayer.slot.clone(),
                    deed: key.clone(),
                })?;
                assert_eq!(deed.slot.as_ref(), Some(&prayer.slot), "{key}");
            }
        }
        Ok(())
    }
}
