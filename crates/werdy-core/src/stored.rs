//! Checked shapes for loading stored data. Each one goes through the same
//! rules as the normal constructors, so bad data returns an error.

use crate::deed::RuleVersion;
use crate::{
    Amount, DayNote, Deed, DeedId, DeedNote, Error, ExcuseCredit, Fraction, HalfAyahs, HijriRange,
    Mark, NoteId, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind, ScoreValue, Target, WerdyDay,
};

#[derive(serde::Deserialize)]
pub(crate) struct ScoreValueData {
    numerator: u128,
    denominator: u128,
}

impl TryFrom<ScoreValueData> for ScoreValue {
    type Error = Error;

    fn try_from(data: ScoreValueData) -> Result<Self, Error> {
        Self::from_ratio(data.numerator, data.denominator)
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct HijriRangeData {
    month: Option<u8>,
    first_day: u8,
    last_day: u8,
}

impl TryFrom<HijriRangeData> for HijriRange {
    type Error = Error;

    fn try_from(data: HijriRangeData) -> Result<Self, Error> {
        Self::new(data.month, data.first_day, data.last_day)
    }
}

// A whole amount keeps the form it had before decimals. Only an amount that
// is not whole is stored as hundredths, so each amount has one form, and a
// build from before decimals cannot read one as a smaller whole number.

/// The amount stored as hundredths. A whole value in this form is refused.
fn fractional(hundredths: u64) -> Result<Amount, Error> {
    Amount::from_hundredths(hundredths)
        .filter(|amount| amount.as_whole().is_none())
        .ok_or(Error::InvalidAmount)
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename = "Mark", rename_all = "snake_case")]
pub(crate) enum MarkData {
    Done,
    Partial(Fraction),
    Missed,
    Count(u32),
    Hundredths(u64),
}

impl From<Mark> for MarkData {
    fn from(mark: Mark) -> Self {
        match mark {
            Mark::Done => Self::Done,
            Mark::Partial(fraction) => Self::Partial(fraction),
            Mark::Missed => Self::Missed,
            Mark::Count(amount) => amount
                .as_whole()
                .map_or(Self::Hundredths(amount.hundredths()), Self::Count),
        }
    }
}

impl TryFrom<MarkData> for Mark {
    type Error = Error;

    fn try_from(data: MarkData) -> Result<Self, Error> {
        Ok(match data {
            MarkData::Done => Self::Done,
            MarkData::Partial(fraction) => Self::Partial(fraction),
            MarkData::Missed => Self::Missed,
            MarkData::Count(number) => Self::Count(Amount::whole(number)),
            MarkData::Hundredths(hundredths) => Self::Count(fractional(hundredths)?),
        })
    }
}

/// Reads a field that may be left out, but not written as `null`.
fn present<'de, D: serde::Deserializer<'de>, T: serde::Deserialize<'de>>(
    input: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

#[derive(serde::Deserialize)]
pub(crate) struct TargetData {
    #[serde(default, deserialize_with = "present")]
    amount: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    hundredths: Option<u64>,
    unit: String,
}

impl TryFrom<TargetData> for Target {
    type Error = Error;

    fn try_from(data: TargetData) -> Result<Self, Error> {
        let amount = match (data.amount, data.hundredths) {
            (Some(number), None) => Amount::whole(number),
            (None, Some(hundredths)) => fractional(hundredths)?,
            _ => return Err(Error::InvalidAmount),
        };
        Self::new(amount, &data.unit)
    }
}

impl serde::Serialize for Target {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        let mut target = serializer.serialize_struct("Target", 2)?;
        match self.amount().as_whole() {
            Some(number) => target.serialize_field("amount", &number)?,
            None => target.serialize_field("hundredths", &self.amount().hundredths())?,
        }
        target.serialize_field("unit", self.unit())?;
        target.end()
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct DayNoteData {
    text: String,
    credit: ExcuseCredit,
    entered_on: WerdyDay,
}

impl TryFrom<DayNoteData> for DayNote {
    type Error = Error;

    fn try_from(data: DayNoteData) -> Result<Self, Error> {
        Self::new(&data.text, data.credit, data.entered_on)
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct DeedNoteData {
    id: NoteId,
    day: WerdyDay,
    text: String,
    credit: ExcuseCredit,
    deeds: Vec<DeedId>,
    entered_on: WerdyDay,
}

impl TryFrom<DeedNoteData> for DeedNote {
    type Error = Error;

    fn try_from(data: DeedNoteData) -> Result<Self, Error> {
        Self::new(
            data.id,
            data.day,
            &data.text,
            data.credit,
            data.deeds,
            data.entered_on,
        )
    }
}

/// A saved Quran log as it is written.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct QuranLogData {
    id: QuranLogId,
    kind: QuranLogKind,
    day: Option<WerdyDay>,
    ranges: Vec<(u32, u32)>,
    filled: Vec<DeedId>,
    entered_on: WerdyDay,
}

impl From<QuranLogEntry> for QuranLogData {
    fn from(entry: QuranLogEntry) -> Self {
        Self {
            id: entry.id(),
            kind: entry.log().kind,
            day: entry.log().day,
            ranges: entry.log().ranges.pairs(),
            filled: entry.source_filled().to_vec(),
            entered_on: entry.entered_on(),
        }
    }
}

impl TryFrom<QuranLogData> for QuranLogEntry {
    type Error = Error;

    fn try_from(data: QuranLogData) -> Result<Self, Error> {
        let log = QuranLog {
            kind: data.kind,
            day: data.day,
            ranges: HalfAyahs::from_saved(&data.ranges)?,
        };
        Self::new(data.id, log, data.filled, data.entered_on)
    }
}

#[derive(serde::Deserialize)]
pub(crate) struct DeedData {
    id: DeedId,
    first_rule: RuleVersion,
    later_rules: Vec<RuleVersion>,
    archived_from: Option<WerdyDay>,
    #[serde(default)]
    past_archives: Vec<(WerdyDay, WerdyDay)>,
}

impl TryFrom<DeedData> for Deed {
    type Error = Error;

    /// Rebuilds the deed through `change_rule` and `archive`, so stored
    /// history obeys the same order rules as history made in the app.
    fn try_from(data: DeedData) -> Result<Self, Error> {
        let mut deed = Deed::new(data.id, data.first_rule.from_day, data.first_rule.rule);
        let mut previous = deed.created_on();
        for version in data.later_rules {
            if version.from_day <= previous {
                return Err(Error::RuleBeforeLatest);
            }
            previous = version.from_day;
            deed.change_rule(version.from_day, version.rule)?;
        }
        for (start, end) in data.past_archives {
            deed.archive(start)?;
            if end <= start {
                return Err(Error::RestoreBeforeArchive);
            }
            deed.restore(end)?;
        }
        if let Some(day) = data.archived_from {
            deed.archive(day)?;
        }
        Ok(deed)
    }
}
