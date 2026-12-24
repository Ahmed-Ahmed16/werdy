//! What a Quran log does to a deed (#530), and how a portion is named. Pure
//! rules: no screen and no storage.

use crate::{
    Amount, DeedId, Direction, HalfAyahs, Mark, Mushaf, QuranLogEntry, Target, WerdyDay,
    convert_mark_for_target,
};

/// What a log does to one deed on its day.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fill {
    /// The pages are added to the deed's count.
    Count { before: Amount, after: Amount },
    /// A deed without a target is marked done.
    Done,
    /// A log marked it done already. The mark stays and this log counts for
    /// it too, so deleting the other log leaves it done.
    DoneByLog,
    /// Done by hand. The mark stays and the log changes progress only.
    AlreadyDone,
    /// The deed counts something else than pages.
    OtherUnit,
}

impl Fill {
    /// The mark to write, when the log changes it.
    pub fn mark(self) -> Option<Mark> {
        match self {
            Self::Count { after, .. } => Some(Mark::Count(after)),
            Self::Done => Some(Mark::Done),
            Self::DoneByLog | Self::AlreadyDone | Self::OtherUnit => None,
        }
    }

    /// Whether the log lists the deed as filled by it.
    pub fn lists(self) -> bool {
        matches!(self, Self::Count { .. } | Self::Done | Self::DoneByLog)
    }
}

/// A deed and the unit its pages are counted in.
#[derive(Clone, Copy, Debug)]
pub struct PagesDeed<'a> {
    pub target: Option<&'a Target>,
    /// The unit key of a pages target.
    pub unit: &'a str,
    /// Decimal places a partial may take as a count.
    pub places: u8,
}

/// The pages a mark counts so far.
fn counted(mark: Option<Mark>, target: &Target, places: u8) -> Amount {
    // The conversion is for a mark made before the deed had a target, so a
    // count is taken as it is.
    match mark {
        Some(Mark::Count(count)) => count,
        Some(mark) => match convert_mark_for_target(mark, None, Some(target), places) {
            Mark::Count(count) => count,
            _ => Amount::ZERO,
        },
        None => Amount::ZERO,
    }
}

/// Whether a log leaves this mark alone, because the deed counts pages in
/// no way a log can add to or take from: it is done by hand, or its target
/// is in another unit. `logged` is what the day's logs filled it with.
///
/// A count at or over the target that those logs do not account for was made
/// by hand, as the check button stores the target as a count.
pub fn out_of_reach(mark: Option<Mark>, deed: PagesDeed, logged: Amount) -> bool {
    let Some(target) = deed.target else {
        return false;
    };
    let count = counted(mark, target, deed.places);
    target.unit() != deed.unit
        || mark == Some(Mark::Done)
        || count >= target.amount() && count > logged
}

/// What logging `pages` does to a deed marked `mark`. `logged` is what the
/// day's earlier logs filled the deed with, or `None` when none lists it.
pub fn fill(mark: Option<Mark>, deed: PagesDeed, pages: Amount, logged: Option<Amount>) -> Fill {
    let Some(target) = deed.target else {
        return match mark {
            Some(Mark::Done) if logged.is_some() => Fill::DoneByLog,
            Some(Mark::Done) => Fill::AlreadyDone,
            Some(Mark::Count(count)) if count > Amount::ZERO => Fill::AlreadyDone,
            _ => Fill::Done,
        };
    };
    if target.unit() != deed.unit {
        return Fill::OtherUnit;
    }
    if out_of_reach(mark, deed, logged.unwrap_or(Amount::ZERO)) {
        return Fill::AlreadyDone;
    }
    let before = counted(mark, target, deed.places);
    Fill::Count {
        before,
        after: before.saturating_add(pages),
    }
}

/// The count of a deed that holds less than its logs of the day filled it
/// with, as happens when two devices log while apart.
pub fn count_behind_logs(mark: Option<Mark>, deed: PagesDeed, logged: Amount) -> Option<Amount> {
    let target = deed.target.filter(|target| target.unit() == deed.unit)?;
    let count = counted(mark, target, deed.places);
    (mark != Some(Mark::Done) && count < logged).then_some(count)
}

/// Some ayahs of one surah, both ends included.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Passage {
    pub surah: u32,
    pub from: u32,
    pub to: u32,
}

impl Mushaf {
    /// The pages the logs of `day` filled `deed` with, or `None` when no log
    /// of that day lists it.
    pub fn filled_by_logs(
        &self,
        logs: &[QuranLogEntry],
        deed: DeedId,
        day: WerdyDay,
    ) -> Option<Amount> {
        logs.iter()
            .filter(|entry| entry.log().day == Some(day) && entry.filled().contains(&deed))
            .map(|entry| self.log_amount(&entry.log().ranges))
            .reduce(Amount::saturating_add)
    }

    /// The set as ayahs of each surah it touches, the surahs in the order
    /// `direction` takes them, forward inside each. A half ayah names its
    /// whole ayah.
    pub fn passages(&self, set: &HalfAyahs, direction: Direction) -> Vec<Passage> {
        let mut surahs: Vec<u32> = (1..=self.surah_count()).collect();
        if direction == Direction::FromEnd {
            surahs.reverse();
        }
        surahs
            .into_iter()
            .filter_map(|number| Some((number, self.surah(number)?)))
            .flat_map(|(number, surah)| {
                let part = set.within(&surah);
                let passages: Vec<Passage> = part
                    .ranges()
                    .iter()
                    .map(|range| Passage {
                        surah: number,
                        from: (range.start - surah.start) / 2 + 1,
                        to: (range.end - 1 - surah.start) / 2 + 1,
                    })
                    .collect();
                passages
            })
            .collect()
    }

    /// The pages the set touches, as runs of pages with none left out, each
    /// its first and last page.
    pub fn page_runs(&self, set: &HalfAyahs) -> Vec<(u32, u32)> {
        let pages = (set.ranges().iter())
            .flat_map(|range| self.on_pages(range))
            .map(|(number, ..)| number);
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for page in pages {
            match runs.last_mut() {
                Some((_, last)) if page <= last.saturating_add(1) => *last = page,
                _ => runs.push((page, page)),
            }
        }
        runs
    }
}

#[cfg(test)]
#[path = "quran_fill_tests.rs"]
mod tests;
