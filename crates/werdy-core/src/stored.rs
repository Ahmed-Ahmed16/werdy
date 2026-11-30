//! Checked shapes for loading stored data. Each one goes through the same
//! rules as the normal constructors, so bad data returns an error.

use crate::deed::RuleVersion;
use crate::{
    DayNote, Deed, DeedId, DeedNote, Error, ExcuseCredit, HijriRange, NoteId, ScoreValue, Target,
    WerdyDay,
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

#[derive(serde::Deserialize)]
pub(crate) struct TargetData {
    amount: u32,
    unit: String,
}

impl TryFrom<TargetData> for Target {
    type Error = Error;

    fn try_from(data: TargetData) -> Result<Self, Error> {
        Self::new(data.amount, &data.unit)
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
