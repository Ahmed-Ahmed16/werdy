//! What the Quran page asks of the mushaf (#530): the juz and page grids, how
//! fresh a page is, and what a person picks as memorised before werdy.

use std::collections::BTreeMap;
use std::ops::{Range, RangeInclusive};

use crate::quran::one_decimal;
use crate::{Amount, Direction, HalfAyahs, Mushaf, QuranLog, QuranLogKind, WerdyDay, memorised};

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

/// What a person is choosing as memorised before werdy, in one of two ways: a
/// run of surahs from one end of the mushaf, or juz and surahs picked one at a
/// time. Only the way that is chosen is held. The others keep what they were
/// given, so going back to one loses nothing.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct MemorisedPick {
    /// The end the run starts at. None picks juz and surahs one at a time.
    way: Option<Direction>,
    /// The last surah of the run from Al Faatiha.
    from_start: Option<u32>,
    /// The last surah of the run from An Naas.
    from_end: Option<u32>,
    picked: HalfAyahs,
}

impl MemorisedPick {
    /// A first answer: a run going in `direction`, not yet named.
    pub fn new(direction: Direction) -> Self {
        Self {
            way: Some(direction),
            ..Self::default()
        }
    }

    /// The choice that holds what was saved before. One run opens on the end
    /// it starts at, `default` when it could be either. Anything else is the
    /// person's own pick, so that saving it again loses nothing.
    pub fn from_saved(mushaf: &Mushaf, held: HalfAyahs, default: Direction) -> Self {
        if held.is_empty() {
            return Self::new(default);
        }
        let other = match default {
            Direction::FromStart => Direction::FromEnd,
            Direction::FromEnd => Direction::FromStart,
        };
        let run = [default, other].into_iter().find_map(|direction| {
            (1..=mushaf.surah_count())
                .find(|surah| mushaf.surah_run(direction, *surah) == held)
                .map(|surah| (direction, surah))
        });
        let mut pick = Self {
            picked: held,
            ..Self::default()
        };
        if let Some((direction, surah)) = run {
            pick.way = Some(direction);
            pick.set_run(direction, Some(surah));
        }
        pick
    }

    /// The end of the run that is held, or None for a pick of one's own.
    pub fn way(&self) -> Option<Direction> {
        self.way
    }

    pub fn set_way(&mut self, way: Option<Direction>) {
        self.way = way;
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

    /// An end with no surah named is not an answer yet, and saving it would
    /// wipe the one before. An empty pick of one's own is how to clear.
    pub fn can_save(&self) -> bool {
        self.way
            .is_none_or(|direction| self.run(direction).is_some())
    }

    /// What is held by the way that is chosen.
    pub fn held(&self, mushaf: &Mushaf) -> HalfAyahs {
        match self.way {
            Some(direction) => self
                .run(direction)
                .map(|surah| mushaf.surah_run(direction, surah))
                .unwrap_or_default(),
            None => self.picked.clone(),
        }
    }

    /// Takes `span` out of the person's own pick when all of it is there, and
    /// adds all of it otherwise.
    pub fn toggle(&mut self, span: &Range<u32>) {
        self.picked = if self.picked.covers(span) {
            self.picked.without(span)
        } else {
            self.picked.with(span)
        };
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

    /// The way a person with no plan memorises: from the end their answer
    /// about before werdy is one run from, else `default`.
    pub fn memorised_direction(&self, saved: &HalfAyahs, default: Direction) -> Direction {
        let pick = MemorisedPick::from_saved(self, saved.clone(), default);
        pick.way().unwrap_or(default)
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

/// What a tap on a page or a juz offers to log: memorising it until all of it
/// is memorised, then revising it.
pub fn suggested_log_kind(held: &HalfAyahs, portion: &HalfAyahs) -> QuranLogKind {
    if portion.ranges().iter().all(|span| held.covers(span)) {
        QuranLogKind::Revised
    } else {
        QuranLogKind::Memorised
    }
}
