//! What the Quran page asks of the mushaf (#530): the juz and page grids, how
//! fresh a page is, and what a person picks as memorised before werdy.

use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

use crate::quran::one_decimal;
use crate::{Amount, Direction, HalfAyahs, Mushaf, QuranLog, WerdyDay, memorised};

/// How much of a page or a juz is memorised.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Held {
    None,
    Part,
    All,
}

/// One cell of the page or the juz grid.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct QuranCell {
    pub number: u32,
    pub held: Held,
    /// Pages memorised in it.
    pub amount: Amount,
    /// Pages in it.
    pub of: Amount,
    /// Days since it was last seen. A juz takes its longest unseen memorised
    /// page. `None` where there is no date.
    pub days: Option<u32>,
}

/// What a person is choosing as memorised before werdy: a run of surahs from
/// either end of the mushaf, and juz and surahs picked one at a time.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MemorisedPick {
    /// The last surah of the run from Al Faatiha.
    from_start: Option<u32>,
    /// The last surah of the run from An Naas.
    from_end: Option<u32>,
    picked: HalfAyahs,
}

impl MemorisedPick {
    /// The choice that holds what was saved before. The whole surahs reaching
    /// in from an end are named as a run again, so that a shorter run takes
    /// them out. The whole mushaf is named as one run only.
    pub fn from_saved(mushaf: &Mushaf, held: HalfAyahs) -> Self {
        let whole = |surah: &u32| mushaf.surah(*surah).is_some_and(|span| held.covers(&span));
        let surahs = 1..=mushaf.surah_count();
        let from_end = surahs.clone().rev().take_while(whole).last();
        let from_start = surahs
            .take_while(whole)
            .last()
            .filter(|_| from_end != Some(1));
        let mut pick = Self {
            from_start,
            from_end,
            picked: held,
        };
        for direction in [Direction::FromStart, Direction::FromEnd] {
            if let Some(to) = pick.run(direction) {
                for span in mushaf.surah_run(direction, to).ranges() {
                    pick.picked = pick.picked.without(span);
                }
            }
        }
        pick
    }

    /// The last surah of the run going in `direction`.
    pub fn run(&self, direction: Direction) -> Option<u32> {
        match direction {
            Direction::FromStart => self.from_start,
            Direction::FromEnd => self.from_end,
        }
    }

    /// Names the run going in `direction`, in place of the one before.
    pub fn set_run(&mut self, direction: Direction, to: Option<u32>) {
        match direction {
            Direction::FromStart => self.from_start = to,
            Direction::FromEnd => self.from_end = to,
        }
    }

    /// Everything chosen.
    pub fn held(&self, mushaf: &Mushaf) -> HalfAyahs {
        [Direction::FromStart, Direction::FromEnd]
            .into_iter()
            .filter_map(|direction| Some(mushaf.surah_run(direction, self.run(direction)?)))
            .fold(self.picked.clone(), |held, run| held.union(&run))
    }

    /// Takes `span` out when all of it is chosen, and adds all of it
    /// otherwise. A run that loses a part is no longer named; the rest of it
    /// stays chosen.
    pub fn toggle(&mut self, mushaf: &Mushaf, span: &Range<u32>) {
        if !self.held(mushaf).covers(span) {
            self.picked = self.picked.with(span);
            return;
        }
        for direction in [Direction::FromStart, Direction::FromEnd] {
            let Some(to) = self.run(direction) else {
                continue;
            };
            let run = mushaf.surah_run(direction, to);
            if !run.within(span).is_empty() {
                self.picked = self.picked.union(&run);
                self.set_run(direction, None);
            }
        }
        self.picked = self.picked.without(span);
    }
}

impl HalfAyahs {
    /// Whether the set holds all of `span`.
    pub fn covers(&self, span: &Range<u32>) -> bool {
        self.within(span) == Self::new([span.clone()])
    }

    /// The set with all of `span` added.
    pub fn with(&self, span: &Range<u32>) -> Self {
        Self::new(self.ranges().iter().cloned().chain([span.clone()]))
    }

    /// The set with all of `span` taken out.
    pub fn without(&self, span: &Range<u32>) -> Self {
        Self::new(self.ranges().iter().flat_map(|range| {
            [
                range.start..range.end.min(span.start),
                range.start.max(span.end)..range.end,
            ]
        }))
    }

    /// The half ayahs in either set.
    fn union(&self, other: &Self) -> Self {
        Self::new(self.ranges().iter().chain(other.ranges()).cloned())
    }
}

impl Mushaf {
    /// The pages a juz touches. The first and last may be shared with the juz
    /// beside it.
    pub fn juz_pages(&self, juz: u32) -> Option<RangeInclusive<u32>> {
        let span = self.juz(juz)?;
        let mut pages = self.on_pages(&span).map(|(number, ..)| number);
        let first = pages.next()?;
        Some(first..=pages.last().unwrap_or(first))
    }

    /// The surahs from one end of the mushaf up to `to`, going in
    /// `direction`, with `to` among them. Empty when there is no surah `to`.
    pub fn surah_run(&self, direction: Direction, to: u32) -> HalfAyahs {
        let (Some(named), Some(first), Some(last)) = (
            self.surah(to),
            self.surah(1),
            self.surah(self.surah_count()),
        ) else {
            return HalfAyahs::default();
        };
        HalfAyahs::new([match direction {
            Direction::FromStart => first.start..named.end,
            Direction::FromEnd => named.start..last.end,
        }])
    }

    /// The juz to open first: going in `direction`, the first one not wholly
    /// memorised, or the first of all when none is left.
    pub fn juz_to_open(&self, held: &HalfAyahs, direction: Direction) -> u32 {
        let count = self.juz_count();
        let number = |at: u32| match direction {
            Direction::FromStart => at,
            Direction::FromEnd => count + 1 - at,
        };
        (1..=count)
            .map(number)
            .find(|&juz| self.juz(juz).is_some_and(|span| !held.covers(&span)))
            .unwrap_or_else(|| number(1))
    }

    /// The day of the longest unseen memorised page in `span`. The inner
    /// `None` is a memorised page with no date, which is the oldest of all.
    /// The outer `None` says nothing in `span` is memorised.
    pub fn oldest_seen(
        &self,
        held: &HalfAyahs,
        seen: &BTreeMap<u32, WerdyDay>,
        span: &Range<u32>,
    ) -> Option<Option<WerdyDay>> {
        self.on_pages(span)
            .filter(|(.., part)| !held.within(part).is_empty())
            .map(|(number, ..)| seen.get(&number).copied())
            .min()
    }
}

impl Mushaf {
    /// The cells of the juz grid.
    pub fn juz_cells(&self, logs: &[QuranLog], today: WerdyDay) -> Vec<QuranCell> {
        let (held, seen) = (memorised(logs), self.last_seen(logs));
        (1..=self.juz_count())
            .filter_map(|number| {
                let span = self.juz(number)?;
                let oldest = self.oldest_seen(&held, &seen, &span).flatten();
                Some(self.cell(number, &span, &held, oldest, today))
            })
            .collect()
    }

    /// The cells of the page grid of one juz. A page two juz share is in both,
    /// and shows the whole page.
    pub fn page_cells(&self, juz: u32, logs: &[QuranLog], today: WerdyDay) -> Vec<QuranCell> {
        let (held, seen) = (memorised(logs), self.last_seen(logs));
        let pages = self.juz_pages(juz).into_iter().flatten();
        pages
            .filter_map(|number| {
                let span = self.page(number)?;
                let day = seen.get(&number).copied();
                Some(self.cell(number, &span, &held, day, today))
            })
            .collect()
    }

    fn cell(
        &self,
        number: u32,
        span: &Range<u32>,
        held: &HalfAyahs,
        seen: Option<WerdyDay>,
        today: WerdyDay,
    ) -> QuranCell {
        let within = held.within(span);
        let of = self.amount(&HalfAyahs::new([span.clone()]));
        let state = if within.is_empty() {
            Held::None
        } else if held.covers(span) {
            Held::All
        } else {
            Held::Part
        };
        QuranCell {
            number,
            held: state,
            amount: one_decimal(self.amount(&within), of),
            of: one_decimal(of, Amount::MAX),
            days: seen
                .filter(|_| state != Held::None)
                .map(|day| days_since(day, today)),
        }
    }
}

/// How many days ago `day` was. A day after `today`, from a device whose clock
/// is ahead, counts as today.
pub fn days_since(day: WerdyDay, today: WerdyDay) -> u32 {
    let days = today.days_since_unix_epoch() - day.days_since_unix_epoch();
    u32::try_from(days).unwrap_or(0)
}

/// Which band of freshness a page is in: the first of `limits`, in days, it
/// was seen within. Past the last limit, or never seen, is `limits.len()`.
pub fn freshness(days: Option<u32>, limits: &[u32]) -> usize {
    days.and_then(|days| limits.iter().position(|&limit| days <= limit))
        .unwrap_or(limits.len())
}
