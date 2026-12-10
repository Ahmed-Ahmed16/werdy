use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::score::{ScoreTotals, due_value};
use crate::{
    CategoryKey, DeedId, Error, Fraction, OwnerRecords, Score, ScoreValue, SlotKey, Weight,
    WerdyDay, day_has_any_note, day_has_late_note, score,
};

const THREE_DAYS: i64 = 3;
const WEEK_DAYS: i64 = 7;
// ___: Confirm the rolling month length with the owner.
const MONTH_DAYS: i64 = 30;
// ___: Confirm the rolling six month length with the owner.
const SIX_MONTH_DAYS: i64 = 182;
const YEAR_DAYS: i64 = 365;

/// Rolling report period ending before today.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Period {
    /// Last three finished werdy days.
    ThreeDays,
    /// Last seven finished werdy days.
    Week,
    /// Last thirty finished werdy days.
    Month,
    /// Last 182 finished werdy days.
    SixMonths,
    /// Last 365 finished werdy days.
    Year,
}

impl Period {
    fn length(self) -> i64 {
        match self {
            Self::ThreeDays => THREE_DAYS,
            Self::Week => WEEK_DAYS,
            Self::Month => MONTH_DAYS,
            Self::SixMonths => SIX_MONTH_DAYS,
            Self::Year => YEAR_DAYS,
        }
    }

    /// Returns days in oldest to newest order. Step one moves one whole period back.
    /// At the day count limit, only representable days are returned.
    pub fn days(self, today: WerdyDay, steps_back: usize) -> Vec<WerdyDay> {
        let Ok(steps_back) = i64::try_from(steps_back) else {
            return Vec::new();
        };
        let Some(first_offset) = steps_back
            .checked_mul(self.length())
            .and_then(|offset| offset.checked_add(1))
        else {
            return Vec::new();
        };
        (0..self.length())
            .rev()
            .filter_map(|index| {
                first_offset
                    .checked_add(index)
                    .and_then(|offset| today.checked_sub_days(offset))
            })
            .collect()
    }
}

/// Score thresholds used by report cells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScoreBands {
    /// Percent at or above which a score is good.
    pub good: u8,
    /// Percent at or above which a score is middle.
    pub mid: u8,
}

impl Default for ScoreBands {
    fn default() -> Self {
        Self { good: 80, mid: 50 }
    }
}

impl ScoreBands {
    /// Maps a percent to its configured band.
    pub fn band(self, percent: u8) -> Band {
        if percent >= self.good {
            Band::Good
        } else if percent >= self.mid {
            Band::Mid
        } else {
            Band::Low
        }
    }
}

/// Colour band for a score with due deeds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Band {
    /// At or above the good threshold.
    Good,
    /// At or above the middle threshold.
    Mid,
    /// Below the middle threshold.
    Low,
}

/// Returns the time slot's position from Fajr through any time.
/// Groups and custom slots follow the known slots.
pub fn slot_order(slot: &str) -> usize {
    const TIME_SLOTS: [&str; 8] = [
        "fajr", "morning", "dhuhr", "asr", "maghrib", "isha", "night", "any_time",
    ];
    TIME_SLOTS
        .iter()
        .position(|key| *key == slot)
        .unwrap_or(TIME_SLOTS.len())
}

/// A due deed's mark fraction and dated weight.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeedDay {
    /// Finished werdy day.
    pub day: WerdyDay,
    /// Fraction after any excuse credit, before applying the weight.
    pub value: Fraction,
    /// Weight in force on this day.
    pub weight: Weight,
    /// A mark was recorded for this deed and day.
    pub marked: bool,
    /// A mark or day note added more than two days after this day.
    pub added_later: bool,
}

/// One sentence chosen from report facts. The caller supplies translated text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReportLead {
    /// No deed was due.
    Empty,
    /// All due deeds have full value.
    AllDone,
    /// Deed with the greatest weighted loss.
    MostMissed(DeedId),
}

/// Selects the plain report lead without language or display logic.
pub fn report_lead(report: &Report) -> ReportLead {
    if report.overall.due == 0 {
        ReportLead::Empty
    } else if let Some(missed) = report.missed.first() {
        ReportLead::MostMissed(missed.deed_id)
    } else {
        ReportLead::AllDone
    }
}

/// One day or Gregorian month in report series.
#[derive(Clone, Debug, PartialEq)]
pub enum SeriesEntry {
    /// One finished werdy day.
    Day {
        /// Day label.
        day: WerdyDay,
        /// Weighted score for this day.
        score: Score,
        /// None when no deed was due.
        band: Option<Band>,
    },
    /// All period days in one Gregorian month.
    Month {
        /// Gregorian year.
        year: i32,
        /// Gregorian month from one to twelve.
        month: u8,
        /// Weighted score for included days in this month.
        score: Score,
        /// None when no deed was due.
        band: Option<Band>,
    },
}

/// Due deed with unfinished days in this period.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissedDeed {
    /// Stable deed identity.
    pub deed_id: DeedId,
    /// Due days worth less than one after any credit.
    pub days_not_done: usize,
    /// Sum of weighted value lost across due days.
    pub lost: ScoreValue,
}

/// Scores for all due deeds under one dated time slot key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SlotScore {
    /// Weighted score across all due deeds in the slot.
    pub score: Score,
    /// Due deeds ordered by lowest plain rate, greatest weighted loss, then deed id.
    pub deeds: Vec<SlotDeed>,
}

/// One deed's results on days it was due in a slot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SlotDeed {
    /// Stable deed identity.
    pub deed_id: DeedId,
    /// Plain per deed rate on due days in the slot.
    pub score: Score,
    /// Due days worth less than one after any credit.
    pub days_not_done: usize,
    /// Sum of weighted value lost on due days in the slot.
    pub lost: ScoreValue,
}

/// Scores and history for one rolling period.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Thresholds used for this report's score bands.
    pub bands: ScoreBands,
    /// Finished days included in this period.
    pub days: Vec<WerdyDay>,
    /// Weighted score pooled across all due deeds.
    pub overall: Score,
    /// Daily or monthly score entries.
    pub series: Vec<SeriesEntry>,
    /// Weighted scores under each dated category key.
    pub by_category: BTreeMap<CategoryKey, Score>,
    /// Weighted scores and deed results under each dated slot key with due deeds.
    pub by_slot: BTreeMap<SlotKey, SlotScore>,
    /// Deeds ordered by greatest weighted loss, earliest slot on their latest
    /// due day, then deed id.
    pub missed: Vec<MissedDeed>,
    /// Plain rate for each deed due in this period.
    pub per_deed: BTreeMap<DeedId, Score>,
    /// Values only on days each deed was due.
    pub per_deed_days: BTreeMap<DeedId, Vec<DeedDay>>,
    /// Deeds never due in this period.
    pub not_due: Vec<DeedId>,
    /// Days with a note or excuse credit.
    pub noted_days: BTreeSet<WerdyDay>,
    /// Days whose note was added more than two days late.
    pub late_noted_days: BTreeSet<WerdyDay>,
}

/// Builds scores for a rolling period ending yesterday.
/// Pooled scores use the weight in force on each due day. Per deed rates count each due day once.
/// Returns `ScoreOverflow` if any exact total or due count cannot fit.
pub fn build_report(
    records: &OwnerRecords<'_>,
    period: Period,
    steps_back: usize,
    today: WerdyDay,
    bands: ScoreBands,
) -> Result<Report, Error> {
    let days = period.days(today, steps_back);
    let overall = score(records, &days, today)?;
    let series = match period {
        Period::ThreeDays | Period::Week | Period::Month => {
            build_day_series(records, &days, today, bands)?
        }
        Period::SixMonths | Period::Year => build_month_series(records, &days, today, bands)?,
    };
    let by_category = category_scores(records, &days)?;
    let by_slot = slot_scores(records, &days)?;
    let (missed, per_deed) = deed_summaries(records, &days)?;
    let (per_deed_days, not_due) = deed_day_history(records, &days);
    let noted_days = days
        .iter()
        .filter(|day| day_has_any_note(records, **day))
        .copied()
        .collect();
    let late_noted_days = days
        .iter()
        .filter(|day| day_has_late_note(records, **day))
        .copied()
        .collect();
    Ok(Report {
        bands,
        days,
        overall,
        series,
        by_category,
        by_slot,
        missed,
        per_deed,
        per_deed_days,
        not_due,
        noted_days,
        late_noted_days,
    })
}

fn deed_day_history(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
) -> (BTreeMap<DeedId, Vec<DeedDay>>, Vec<DeedId>) {
    let mut history = BTreeMap::new();
    let mut not_due = Vec::new();
    for deed in records.deeds {
        let due_days: Vec<_> = days
            .iter()
            .filter_map(|day| {
                deed.due_rule_on(*day, &records.calendar, records.marks)
                    .map(|rule| {
                        let mark = records.marks.get(&(deed.id, *day));
                        DeedDay {
                            day: *day,
                            value: due_value(records, deed, *day, rule),
                            weight: rule.weight,
                            marked: mark.is_some(),
                            added_later: mark
                                .is_some_and(|entry| entry.shows_added_later_sign(*day))
                                || records
                                    .day_notes
                                    .get(day)
                                    .is_some_and(|note| note.is_late_for(*day)),
                        }
                    })
            })
            .collect();
        if due_days.is_empty() {
            not_due.push(deed.id);
        } else {
            history.insert(deed.id, due_days);
        }
    }
    (history, not_due)
}

fn build_day_series(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
    today: WerdyDay,
    bands: ScoreBands,
) -> Result<Vec<SeriesEntry>, Error> {
    days.iter()
        .map(|day| {
            let day_score = score(records, &[*day], today)?;
            Ok(SeriesEntry::Day {
                day: *day,
                score: day_score,
                band: day_score.percent.map(|percent| bands.band(percent)),
            })
        })
        .collect()
}

fn build_month_series(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
    today: WerdyDay,
    bands: ScoreBands,
) -> Result<Vec<SeriesEntry>, Error> {
    let mut buckets: BTreeMap<(i32, u8), Vec<WerdyDay>> = BTreeMap::new();
    for day in days {
        buckets.entry(day.year_month()).or_default().push(*day);
    }
    buckets
        .into_iter()
        .map(|((year, month), bucket_days)| {
            let month_score = score(records, &bucket_days, today)?;
            Ok(SeriesEntry::Month {
                year,
                month,
                score: month_score,
                band: month_score.percent.map(|percent| bands.band(percent)),
            })
        })
        .collect()
}

fn category_scores(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
) -> Result<BTreeMap<CategoryKey, Score>, Error> {
    let mut totals: BTreeMap<CategoryKey, ScoreTotals> = BTreeMap::new();
    for day in days {
        for deed in records.deeds {
            if let Some(rule) = deed.due_rule_on(*day, &records.calendar, records.marks) {
                totals
                    .entry(rule.category.clone())
                    .or_default()
                    .add(due_value(records, deed, *day, rule), rule.weight)?;
            }
        }
    }
    Ok(totals
        .into_iter()
        .map(|(key, totals)| (key, totals.into_score()))
        .collect())
}

#[derive(Default)]
struct SlotTotals {
    score: ScoreTotals,
    deeds: BTreeMap<DeedId, DeedTotals>,
}

impl SlotTotals {
    fn into_score(self) -> SlotScore {
        let mut deeds: Vec<_> = self
            .deeds
            .into_iter()
            .map(|(deed_id, totals)| SlotDeed {
                deed_id,
                score: totals.score.into_score(),
                days_not_done: totals.missed.days_not_done,
                lost: totals.missed.lost,
            })
            .collect();
        deeds.sort_by_key(|deed| (deed.score.percent, Reverse(deed.lost), deed.deed_id));
        SlotScore {
            score: self.score.into_score(),
            deeds,
        }
    }
}

#[derive(Default)]
struct DeedTotals {
    score: ScoreTotals,
    missed: MissedTotals,
}

impl DeedTotals {
    fn add(&mut self, earned: Fraction, weight: Weight) -> Result<(), Error> {
        self.score.add(earned, Weight::DEFAULT)?;
        self.missed.add(earned, weight)
    }
}

#[derive(Default)]
struct MissedTotals {
    days_not_done: usize,
    lost: ScoreValue,
}

impl MissedTotals {
    fn add(&mut self, earned: Fraction, weight: Weight) -> Result<(), Error> {
        if earned < Fraction::ONE {
            self.days_not_done = self
                .days_not_done
                .checked_add(1)
                .ok_or(Error::ScoreOverflow)?;
            self.lost = self.lost.add_weighted(earned.complement(), weight)?;
        }
        Ok(())
    }
}

/// Pools due deeds under their slot keys on the supplied finished days.
/// Each slot score uses the weights in force on those days. Each deed rate counts days.
/// Omits slots with no due deeds and returns `ScoreOverflow` if a total cannot fit.
pub fn slot_scores(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
) -> Result<BTreeMap<SlotKey, SlotScore>, Error> {
    let mut totals: BTreeMap<&SlotKey, SlotTotals> = BTreeMap::new();
    for day in days {
        for deed in records.deeds {
            let Some(rule) = deed.due_rule_on(*day, &records.calendar, records.marks) else {
                continue;
            };
            let earned = due_value(records, deed, *day, rule);
            let slot = totals.entry(&rule.slot).or_default();
            slot.score.add(earned, rule.weight)?;
            slot.deeds
                .entry(deed.id)
                .or_default()
                .add(earned, rule.weight)?;
        }
    }
    Ok(totals
        .into_iter()
        .map(|(key, totals)| (key.clone(), totals.into_score()))
        .collect())
}

fn deed_summaries(
    records: &OwnerRecords<'_>,
    days: &[WerdyDay],
) -> Result<(Vec<MissedDeed>, BTreeMap<DeedId, Score>), Error> {
    let mut missed = Vec::new();
    let mut per_deed = BTreeMap::new();
    for deed in records.deeds {
        let mut totals = DeedTotals::default();
        let mut latest_due_slot = None;
        for day in days {
            let Some(rule) = deed.due_rule_on(*day, &records.calendar, records.marks) else {
                continue;
            };
            let earned = due_value(records, deed, *day, rule);
            totals.add(earned, rule.weight)?;
            latest_due_slot = Some(&rule.slot);
        }
        let Some(slot) = latest_due_slot else {
            continue;
        };
        per_deed.insert(deed.id, totals.score.into_score());
        if totals.missed.days_not_done > 0 {
            missed.push((
                slot_order(&slot.0),
                MissedDeed {
                    deed_id: deed.id,
                    days_not_done: totals.missed.days_not_done,
                    lost: totals.missed.lost,
                },
            ));
        }
    }
    missed.sort_by_key(|(slot, deed)| (Reverse(deed.lost), *slot, deed.deed_id));
    Ok((missed.into_iter().map(|(_, deed)| deed).collect(), per_deed))
}

/// A deed and its score for the period, in a ranked list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeedRank {
    /// Stable deed identity.
    pub deed_id: DeedId,
    /// Score for this deed over its due days.
    pub score: Score,
}

/// The weakest and strongest deeds of a period. No deed is in both lists.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RankedDeeds {
    /// Lowest percent first. Never holds a deed at 100 percent.
    pub weakest: Vec<DeedRank>,
    /// Highest percent first. Never holds a deed at 0 percent.
    pub strongest: Vec<DeedRank>,
}

/// Ranks due deeds by percent, with equal percents in deed id order.
/// The weakest list takes at most `limit` deeds and at most half the deeds,
/// rounded up, so a short list is split instead of repeated.
pub fn ranked_deeds(report: &Report, limit: usize) -> RankedDeeds {
    let mut ranks: Vec<(u8, DeedRank)> = report
        .per_deed
        .iter()
        .filter_map(|(deed_id, score)| {
            score.percent.map(|percent| {
                (
                    percent,
                    DeedRank {
                        deed_id: *deed_id,
                        score: *score,
                    },
                )
            })
        })
        .collect();
    ranks.sort_by_key(|(percent, rank)| (*percent, rank.deed_id));
    let weakest_cap = limit.min(ranks.len().div_ceil(2));
    let weakest: Vec<DeedRank> = ranks
        .iter()
        .filter(|(percent, _)| *percent < 100)
        .take(weakest_cap)
        .map(|(_, rank)| *rank)
        .collect();
    ranks.sort_by_key(|(percent, rank)| (std::cmp::Reverse(*percent), rank.deed_id));
    let strongest = ranks
        .iter()
        .filter(|(percent, rank)| {
            *percent > 0 && !weakest.iter().any(|weak| weak.deed_id == rank.deed_id)
        })
        .take(limit)
        .map(|(_, rank)| *rank)
        .collect();
    RankedDeeds { weakest, strongest }
}

/// How one deed went on one day, drawn as a dot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DayDot {
    /// The deed was not due that day.
    NotDue,
    /// Full value, after any day credit.
    Done,
    /// More than none and less than full value.
    Partial,
    /// No value.
    Missed,
}

impl DayDot {
    fn from_value(value: Fraction) -> Self {
        if value >= Fraction::ONE {
            Self::Done
        } else if value.numerator() == 0 {
            Self::Missed
        } else {
            Self::Partial
        }
    }
}

/// Where the owner marks one of the five prayers (decision 0049).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrayerSource {
    /// The prayer, named by its time slot, such as `fajr`.
    pub prayer: SlotKey,
    /// Congregation deeds, in the order they are tried. The first one due
    /// that day wins.
    pub congregation: Vec<DeedId>,
    /// A member of `congregation` with prayed or missed marks. An explicit
    /// miss counts as a missed prayer.
    pub binary_congregation: Option<DeedId>,
    /// The on time deed, used on a day no congregation deed is due.
    pub on_time: Option<DeedId>,
}

impl PrayerSource {
    fn deeds(&self) -> impl Iterator<Item = &DeedId> {
        self.congregation.iter().chain(&self.on_time)
    }
}

/// One day in a prayer row.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PrayerDay {
    /// Finished werdy day.
    pub day: WerdyDay,
    /// The deed this day's dot comes from, or none when no deed was due.
    pub deed_id: Option<DeedId>,
    /// How the prayer went that day.
    pub dot: DayDot,
    /// The prayer was due and had neither a mark nor credit.
    pub unmarked: bool,
    /// This deed distinguishes first congregation, later congregation and praying alone.
    pub congregation: bool,
    /// A mark or day note for this day was added more than two days late.
    pub added_later: bool,
    /// The day has a day note, so a credit is never hidden.
    pub noted: bool,
}

/// One prayer's days in the prayer grid.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrayerRow {
    /// The prayer, as given by the caller.
    pub prayer: SlotKey,
    /// One entry per requested day, in the order given.
    pub days: Vec<PrayerDay>,
    /// Weighted score of the selected prayer deeds over the shown days.
    pub score: Score,
}

/// Counts of the shown prayer days.
///
/// A row's tally satisfies `done + partial + alone + missed == due`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct PrayerTally {
    /// Days with a Done dot.
    pub done: usize,
    /// Days with a Partial dot.
    pub partial: usize,
    /// Days marked as prayed alone on a congregation deed.
    pub alone: usize,
    /// Unmarked misses and explicit misses on on time or binary congregation deeds.
    pub missed: usize,
    /// The subset of missed days without a mark.
    pub unmarked: usize,
    /// Days when a prayer deed was due.
    pub due: usize,
}

impl PrayerRow {
    /// Counts only days when the prayer was due.
    pub fn tally(&self) -> PrayerTally {
        let mut tally = PrayerTally::default();
        for cell in &self.days {
            match cell.dot {
                DayDot::NotDue => continue,
                DayDot::Done => tally.done += 1,
                DayDot::Partial => tally.partial += 1,
                DayDot::Missed if cell.congregation && !cell.unmarked => tally.alone += 1,
                DayDot::Missed => {
                    tally.missed += 1;
                    tally.unmarked += usize::from(cell.unmarked);
                }
            }
            tally.due += 1;
        }
        tally
    }
}

/// Counts missed prayers across rows, including an explicit miss for Jumuah.
pub fn missed_prayers(rows: &[PrayerRow]) -> usize {
    rows.iter()
        .map(|row| row.tally().missed)
        .fold(0, usize::saturating_add)
}

/// Builds a row of dots for each prayer over the given days.
///
/// Each day uses the first congregation deed due that day, else the on time
/// deed when it is due (decision 0049). An ordinary congregation deed records
/// first congregation, later congregation or praying alone. A binary congregation
/// deed records prayed or missed. Each due day uses the selected deed's weight.
/// Rows keep the caller's order. Prayers with no deeds in the report are skipped.
/// Returns `ScoreOverflow` if a row total cannot fit.
pub fn prayer_grid(
    report: &Report,
    prayers: &[PrayerSource],
    days: &[WerdyDay],
) -> Result<Vec<PrayerRow>, Error> {
    let mut rows = Vec::new();
    for source in prayers {
        let known = source.deeds().any(|deed_id| {
            report.per_deed_days.contains_key(deed_id) || report.not_due.contains(deed_id)
        });
        if !known {
            continue;
        }
        let mut totals = ScoreTotals::default();
        let mut cells = Vec::with_capacity(days.len());
        for day in days {
            let found = source.deeds().find_map(|deed_id| {
                report
                    .per_deed_days
                    .get(deed_id)
                    .and_then(|entries| entries.iter().find(|entry| entry.day == *day))
                    .map(|entry| (*deed_id, entry))
            });
            if let Some((_, entry)) = found {
                totals.add(entry.value, entry.weight)?;
            }
            let dot = found.map_or(DayDot::NotDue, |(_, entry)| DayDot::from_value(entry.value));
            cells.push(PrayerDay {
                day: *day,
                deed_id: found.map(|(deed_id, _)| deed_id),
                dot,
                unmarked: dot == DayDot::Missed && found.is_some_and(|(_, entry)| !entry.marked),
                congregation: found.is_some_and(|(deed_id, _)| {
                    source.binary_congregation != Some(deed_id)
                        && source.congregation.contains(&deed_id)
                }),
                added_later: found.is_some_and(|(_, entry)| entry.added_later),
                noted: report.noted_days.contains(day),
            });
        }
        rows.push(PrayerRow {
            prayer: source.prayer.clone(),
            days: cells,
            score: totals.into_score(),
        });
    }
    Ok(rows)
}

/// Change in percent points from the previous period, or none when either
/// period had no due deed.
pub fn percent_change(current: &Score, previous: &Score) -> Option<i16> {
    Some(i16::from(current.percent?) - i16::from(previous.percent?))
}

/// Category scores with the lowest percent first, then by key.
pub fn categories_weakest_first(report: &Report) -> Vec<(CategoryKey, Score)> {
    let mut categories: Vec<_> = report
        .by_category
        .iter()
        .map(|(key, score)| (key.clone(), *score))
        .collect();
    categories.sort_by(|(left_key, left), (right_key, right)| {
        left.percent
            .cmp(&right.percent)
            .then_with(|| left_key.cmp(right_key))
    });
    categories
}

#[cfg(test)]
mod tests {
    use super::slot_order;

    #[test]
    fn time_slots_follow_the_day_and_unknown_slots_come_last() {
        let slots = [
            "fajr", "morning", "dhuhr", "asr", "maghrib", "isha", "night", "any_time",
        ];
        for (position, slot) in slots.iter().enumerate() {
            assert_eq!(slot_order(slot), position);
        }
        assert_eq!(slot_order("custom"), slots.len());
    }
}
