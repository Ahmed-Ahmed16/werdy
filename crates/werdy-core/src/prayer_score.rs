//! The prayers score and the sunnah score (#244, decision 0053).
//!
//! Both use the weighted score over due deeds, taken over a set of finished
//! werdy days, for each prayer and for all five together. The prayers score
//! follows decision 0049: each day uses the first congregation deed due that
//! day, else the on time deed.

use std::collections::BTreeMap;

use crate::report::prayer_grid;
use crate::score::{ScoreTotals, score_from_totals};
use crate::{DeedId, Error, Period, PrayerSource, Report, Score, ScoreValue, SlotKey, WerdyDay};

/// The spans a mentor looks at on the cohort dashboard and in a student's
/// view. Each ends yesterday.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PrayerPeriod {
    /// Only yesterday.
    Yesterday,
    /// The last three finished days.
    ThreeDays,
    /// The last seven finished days.
    Week,
    /// The last thirty finished days.
    Month,
}

impl PrayerPeriod {
    /// The report period whose days include every day of this span.
    pub fn report_period(self) -> Period {
        match self {
            Self::Yesterday | Self::ThreeDays => Period::ThreeDays,
            Self::Week => Period::Week,
            Self::Month => Period::Month,
        }
    }

    /// Days from oldest to newest, the last one being yesterday.
    pub fn days(self, today: WerdyDay) -> Vec<WerdyDay> {
        let days = self.report_period().days(today, 0);
        let keep = match self {
            Self::Yesterday => 1,
            Self::ThreeDays => 3,
            Self::Week | Self::Month => days.len(),
        };
        days[days.len().saturating_sub(keep)..].to_vec()
    }
}

/// The sunnah deeds that belong to one prayer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SunnahSource {
    /// The prayer, named by its time slot, such as `fajr`.
    pub prayer: SlotKey,
    /// Every sunnah deed of this prayer. All of them count.
    pub deeds: Vec<DeedId>,
}

/// A score for each prayer and for all of them together.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrayerScores {
    /// One score per prayer that has a deed in the report, in the caller's order.
    pub per_prayer: Vec<(SlotKey, Score)>,
    /// The score over every due prayer deed. No percent when none was due.
    pub total: Score,
}

/// Pools earned values, possible weights, and due deed counts.
/// Used for a whole cohort and for the five prayers together.
/// Nothing due gives no percent.
/// Returns `ScoreOverflow` if a total cannot fit.
pub fn pooled_score(parts: &[Score]) -> Result<Score, Error> {
    let mut earned = ScoreValue::default();
    let mut due = 0usize;
    let mut possible = 0u64;
    for part in parts {
        earned.add_value(part.earned)?;
        due = due.checked_add(part.due).ok_or(Error::ScoreOverflow)?;
        possible = possible
            .checked_add(part.possible)
            .ok_or(Error::ScoreOverflow)?;
    }
    Ok(score_from_totals(earned, due, possible))
}

/// Scores the five fard prayers over the given days.
///
/// Only the deeds of `prayers` count, so other deeds never move it. A day on
/// which a prayer is not due is skipped, and a span with nothing due has no
/// percent. Values come from the report, so partial marks and excuse credit
/// use the weight in force on each due day. Returns `ScoreOverflow` if a total cannot fit.
pub fn prayers_score(
    report: &Report,
    prayers: &[PrayerSource],
    days: &[WerdyDay],
) -> Result<PrayerScores, Error> {
    let rows = prayer_grid(report, prayers, days)?;
    let per_prayer: Vec<_> = rows
        .into_iter()
        .map(|row| (row.prayer, row.score))
        .collect();
    let parts: Vec<_> = per_prayer.iter().map(|(_, score)| *score).collect();
    Ok(PrayerScores {
        total: pooled_score(&parts)?,
        per_prayer,
    })
}

/// Scores each due sunnah deed with its weight on that day.
/// A rule with no stored weight counts as one.
///
/// A prayer none of whose sunnah deeds is in the report is left out, so a
/// student with no sunnah deeds has no percent.
pub fn sunnah_score(
    report: &Report,
    sunnah: &[SunnahSource],
    days: &[WerdyDay],
) -> Result<PrayerScores, Error> {
    let mut per_prayer = Vec::new();
    for source in sunnah {
        let known = source
            .deeds
            .iter()
            .any(|id| report.per_deed_days.contains_key(id) || report.not_due.contains(id));
        if !known {
            continue;
        }
        let mut totals = ScoreTotals::default();
        for id in &source.deeds {
            let Some(entries) = report.per_deed_days.get(id) else {
                continue;
            };
            for entry in entries.iter().filter(|entry| days.contains(&entry.day)) {
                totals.add(entry.value, entry.weight)?;
            }
        }
        per_prayer.push((source.prayer.clone(), totals.into_score()));
    }
    let parts: Vec<_> = per_prayer.iter().map(|(_, score)| *score).collect();
    Ok(PrayerScores {
        total: pooled_score(&parts)?,
        per_prayer,
    })
}

/// Which prayer each sunnah deed belongs to, for callers that hold a flat list.
pub fn group_sunnah(deeds: &[(SlotKey, DeedId)]) -> Vec<SunnahSource> {
    let mut grouped: BTreeMap<SlotKey, Vec<DeedId>> = BTreeMap::new();
    for (prayer, id) in deeds {
        grouped.entry(prayer.clone()).or_default().push(*id);
    }
    grouped
        .into_iter()
        .map(|(prayer, deeds)| SunnahSource { prayer, deeds })
        .collect()
}
