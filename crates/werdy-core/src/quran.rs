//! A person's place in the mushaf (#530). The Quran is a line of half ayahs,
//! two to an ayah, numbered from 0. A range does not hold its end. No screen,
//! no storage and no Quran text.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::{Amount, Error, MAX_LOG_RANGES, Mark, WerdyDay};

/// A set of half ayahs, such as all a person has memorised.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HalfAyahs(Vec<Range<u32>>);

impl HalfAyahs {
    /// The half ayahs in any of `ranges`. Empty ranges add nothing.
    pub fn new(ranges: impl IntoIterator<Item = Range<u32>>) -> Self {
        let mut ranges: Vec<_> = ranges
            .into_iter()
            .filter(|range| !range.is_empty())
            .collect();
        ranges.sort_by_key(|range| range.start);
        let mut merged: Vec<Range<u32>> = Vec::with_capacity(ranges.len());
        for range in ranges {
            match merged.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => merged.push(range),
            }
        }
        Self(merged)
    }

    /// Reads a saved list of ranges. It must be the list [`Self::pairs`]
    /// writes: in order, none empty or touching, all inside the Quran.
    pub fn from_saved(pairs: &[(u32, u32)]) -> Result<Self, Error> {
        let set = Self::new(pairs.iter().map(|&(from, to)| from..to));
        let inside = pairs.iter().all(|&(_, to)| to <= QURAN_HALF_AYAHS);
        if pairs.len() > MAX_LOG_RANGES || !inside || set.pairs() != pairs {
            return Err(Error::InvalidQuranLog);
        }
        Ok(set)
    }

    /// The ranges as they are saved.
    pub fn pairs(&self) -> Vec<(u32, u32)> {
        self.0
            .iter()
            .map(|range| (range.start, range.end))
            .collect()
    }

    /// In order, none empty and no two touching.
    pub fn ranges(&self) -> &[Range<u32>] {
        &self.0
    }

    /// Whether the set holds nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the set holds this half ayah.
    pub fn contains(&self, half: u32) -> bool {
        let at = self.0.partition_point(|range| range.end <= half);
        self.0.get(at).is_some_and(|range| range.contains(&half))
    }

    /// The part of the set inside `span`, such as what is memorised of a juz.
    pub fn within(&self, span: &Range<u32>) -> Self {
        let inside = self.0.iter();
        Self::new(inside.map(|range| range.start.max(span.start)..range.end.min(span.end)))
    }
}

/// An amount to one decimal, half up. Something is at least 0.1, and a part
/// of `whole` never reads as all of it.
pub(crate) fn one_decimal(exact: Amount, whole: Amount) -> Amount {
    let tenth = 10;
    let mut shown = (exact.hundredths() + tenth / 2) / tenth * tenth;
    if exact > Amount::ZERO {
        shown = shown.max(tenth);
    }
    if exact < whole && shown >= whole.hundredths() {
        shown = whole.hundredths().saturating_sub(tenth);
    }
    Amount::from_hundredths(shown).unwrap_or(Amount::MAX)
}

/// Which half of a page: half of its ayahs, not of its printed lines.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PageHalf {
    First,
    Second,
}

/// The order surahs are memorised in. Each surah is read forward.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum Direction {
    /// From Al Faatiha towards An Naas.
    FromStart,
    /// From An Naas towards Al Faatiha.
    FromEnd,
}

/// Every ayah of the Quran, two half ayahs each.
pub const QURAN_HALF_AYAHS: u32 = 12_472;

/// What a log says a person did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(rename_all = "snake_case")
)]
pub enum QuranLogKind {
    /// Memorised before werdy. It has no day.
    Before,
    Memorised,
    Revised,
}

/// One thing a person logged on the Quran page.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuranLog {
    pub kind: QuranLogKind,
    /// `None` for "before".
    pub day: Option<WerdyDay>,
    pub ranges: HalfAyahs,
}

/// All that is memorised: "before" and every memorised log. Revising adds
/// nothing.
pub fn memorised(logs: &[QuranLog]) -> HalfAyahs {
    let held = logs.iter().filter(|log| log.kind != QuranLogKind::Revised);
    HalfAyahs::new(held.flat_map(|log| log.ranges.ranges().iter().cloned()))
}

/// What the revision card offers.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Revision {
    /// Today's plan is reached.
    Done,
    /// The memorised parts to revise next. Empty when nothing memorised is
    /// left to see today.
    Portion(HalfAyahs),
}

/// How a log filled one deed's mark.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LogFill {
    /// It added this many pages to the count of a deed with a pages target.
    Pages(Amount),
    /// It marked a deed without a target done. `another_remains` says whether
    /// another log of that day and kind is left.
    Done { another_remains: bool },
}

/// The mark left when a log that filled it is deleted, or `None` to clear it.
/// A mark the log did not write was set by hand and stays.
pub fn mark_after_delete(mark: Mark, fill: LogFill) -> Option<Mark> {
    match (mark, fill) {
        (Mark::Count(count), LogFill::Pages(pages)) => {
            let rest = count.saturating_sub(pages);
            (rest != Amount::ZERO).then_some(Mark::Count(rest))
        }
        (Mark::Done, LogFill::Done { another_remains }) => another_remains.then_some(mark),
        _ => Some(mark),
    }
}

/// Where each surah, juz and page lies. All three are numbered from 1.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mushaf {
    /// Where each surah starts, then where the last one ends.
    surahs: Vec<u32>,
    /// The same for the juz.
    juz: Vec<u32>,
    /// The same for the pages.
    pages: Vec<u32>,
}

impl Mushaf {
    /// A layout from the ayah count of each surah and the (surah, ayah) where
    /// each juz and page starts. Starts must rise from the first ayah.
    pub fn new(
        surah_ayahs: &[u32],
        juz_starts: &[(u32, u32)],
        page_starts: &[(u32, u32)],
    ) -> Result<Self, Error> {
        let mut surahs = vec![0];
        let mut end = 0_u32;
        for &ayahs in surah_ayahs {
            end = ayahs
                .checked_mul(2)
                .filter(|&halves| halves > 0)
                .and_then(|halves| end.checked_add(halves))
                .ok_or(Error::InvalidMushaf)?;
            surahs.push(end);
        }
        let juz = bounds(&surahs, juz_starts)?;
        let pages = bounds(&surahs, page_starts)?;
        Ok(Self { surahs, juz, pages })
    }

    /// How many surahs there are.
    pub fn surah_count(&self) -> u32 {
        count(&self.surahs)
    }

    /// How many juz there are.
    pub fn juz_count(&self) -> u32 {
        count(&self.juz)
    }

    /// How many pages there are.
    pub fn page_count(&self) -> u32 {
        count(&self.pages)
    }

    /// The half ayahs of a surah.
    pub fn surah(&self, number: u32) -> Option<Range<u32>> {
        stretch(&self.surahs, number)
    }

    /// The half ayahs of a juz.
    pub fn juz(&self, number: u32) -> Option<Range<u32>> {
        stretch(&self.juz, number)
    }

    /// The half ayahs of a page.
    pub fn page(&self, number: u32) -> Option<Range<u32>> {
        stretch(&self.pages, number)
    }

    /// The half ayahs of one half of a page.
    pub fn half_page(&self, number: u32, half: PageHalf) -> Option<Range<u32>> {
        let page = self.page(number)?;
        let middle = page.start + (page.end - page.start) / 2;
        Some(match half {
            PageHalf::First => page.start..middle,
            PageHalf::Second => middle..page.end,
        })
    }

    /// The unmemorised half ayahs to take next, until `amount` is reached.
    /// Only whole half ayahs are taken, so the last one may pass it.
    pub fn next_to_memorise(
        &self,
        memorised: &HalfAyahs,
        direction: Direction,
        amount: Amount,
    ) -> HalfAyahs {
        let count = self.surah_count();
        let unmemorised = (1..=count)
            .map(|number| match direction {
                Direction::FromStart => number,
                Direction::FromEnd => count + 1 - number,
            })
            .filter_map(|number| self.surah(number))
            .flatten()
            .filter(|&half| !memorised.contains(half));
        let mut short_of = amount.hundredths();
        HalfAyahs::new(unmemorised.map_while(|half| {
            let one = half..half + 1;
            (short_of > 0).then(|| {
                short_of = short_of.saturating_sub(self.hundredths_on(&one));
                one
            })
        }))
    }

    /// What is left of today's `plan` of revision.
    /// Memorised pages not seen today are offered whole: first those with no
    /// date, then the longest unseen, ties in mushaf order. A page dated after
    /// today, from a device whose clock is ahead, counts as just seen.
    pub fn next_to_revise(&self, logs: &[QuranLog], today: WerdyDay, plan: Amount) -> Revision {
        let revised_today = self.amount_revised_on(logs, today);
        let mut short_of = plan.saturating_sub(revised_today).hundredths();
        if short_of == 0 {
            return Revision::Done;
        }
        let held = memorised(logs);
        let seen = self.last_seen(logs);
        let mut pages: Vec<(Option<WerdyDay>, u32)> = (1..=self.page_count())
            .map(|number| (seen.get(&number).copied(), number))
            .filter(|(day, _)| day.is_none_or(|day| day < today))
            .collect();
        pages.sort_unstable();
        let mut portion = Vec::new();
        for page in pages
            .into_iter()
            .filter_map(|(_, number)| self.page(number))
        {
            if short_of == 0 {
                break;
            }
            let part = held.within(&page);
            short_of = short_of.saturating_sub(self.amount(&part).hundredths());
            portion.extend_from_slice(part.ranges());
        }
        Revision::Portion(HalfAyahs::new(portion))
    }

    /// How many pages were revised on `day`. Every log counts, so a repeat
    /// revision counts again.
    fn amount_revised_on(&self, logs: &[QuranLog], day: WerdyDay) -> Amount {
        logs.iter()
            .filter(|log| log.kind == QuranLogKind::Revised && log.day == Some(day))
            .map(|log| self.log_amount(&log.ranges))
            .fold(Amount::ZERO, Amount::saturating_add)
    }

    /// The latest day of a memorised or revised log that covers any of each
    /// page, by page number. A page seen only "before" is not in it.
    pub fn last_seen(&self, logs: &[QuranLog]) -> BTreeMap<u32, WerdyDay> {
        let mut seen = BTreeMap::new();
        for log in logs.iter().filter(|log| log.kind != QuranLogKind::Before) {
            let Some(day) = log.day else { continue };
            let covered = log.ranges.ranges().iter();
            for (number, ..) in covered.flat_map(|range| self.on_pages(range)) {
                let latest = seen.entry(number).or_insert(day);
                *latest = day.max(*latest);
            }
        }
        seen
    }

    /// How many pages the set comes to. Each page counts its own part by its
    /// ayahs, so a whole page is exactly 1.
    pub fn amount(&self, set: &HalfAyahs) -> Amount {
        let hundredths = set.ranges().iter().map(|range| self.hundredths_on(range));
        Amount::from_hundredths(hundredths.sum()).unwrap_or(Amount::MAX)
    }

    /// The pages of the set as a log, a deed and a total say them: to one
    /// decimal. Every number of pages that was logged comes from here, so the
    /// card, the deed and undo agree. The half ayahs stay exact.
    pub fn log_amount(&self, set: &HalfAyahs) -> Amount {
        one_decimal(self.amount(set), Amount::whole(self.page_count()))
    }

    /// The pages of one range, in hundredths.
    fn hundredths_on(&self, range: &Range<u32>) -> u64 {
        self.on_pages(range)
            .map(|(_, page, part)| {
                let ayahs = u64::from((page.end - page.start) / 2);
                // Rounded half up from the page's start, so the pieces of a
                // page always add up to the page.
                let up_to = |half: u32| (100 * u64::from(half - page.start) + ayahs) / (2 * ayahs);
                up_to(part.end) - up_to(part.start)
            })
            .sum()
    }

    /// The pages a range touches, each with its number, its own half ayahs and
    /// the part of the range on it.
    pub(crate) fn on_pages(
        &self,
        range: &Range<u32>,
    ) -> impl Iterator<Item = (u32, Range<u32>, Range<u32>)> {
        let (from, to) = (range.start, range.end);
        let first = self.pages.partition_point(|&start| start <= from);
        (1..=self.page_count())
            .skip(first.saturating_sub(1))
            .filter_map(|number| Some((number, self.page(number)?)))
            .take_while(move |(_, page)| page.start < to)
            .filter_map(move |(number, page)| {
                let part = from.max(page.start)..to.min(page.end);
                (!part.is_empty()).then_some((number, page, part))
            })
    }
}

/// The (surah, ayah) starts as half ayahs, followed by the end of the mushaf.
fn bounds(surahs: &[u32], starts: &[(u32, u32)]) -> Result<Vec<u32>, Error> {
    let halves = starts.iter().map(|&(surah, ayah)| {
        let span = stretch(surahs, surah)?;
        let half = ayah
            .checked_sub(1)?
            .checked_mul(2)?
            .checked_add(span.start)?;
        (half < span.end).then_some(half)
    });
    let mut bounds: Vec<u32> = halves.collect::<Option<_>>().ok_or(Error::InvalidMushaf)?;
    if bounds.first() != Some(&0) || !bounds.is_sorted_by(|left, right| left < right) {
        return Err(Error::InvalidMushaf);
    }
    bounds.extend(surahs.last());
    Ok(bounds)
}

/// The stretch numbered `number`, from 1.
fn stretch(bounds: &[u32], number: u32) -> Option<Range<u32>> {
    let index = usize::try_from(number.checked_sub(1)?).ok()?;
    match bounds.get(index..)? {
        &[start, end, ..] => Some(start..end),
        _ => None,
    }
}

fn count(bounds: &[u32]) -> u32 {
    u32::try_from(bounds.len().saturating_sub(1)).unwrap_or(u32::MAX)
}
