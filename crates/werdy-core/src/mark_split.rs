//! How due days split between done, partial, missed and not yet logged.
//!
//! Setup deeds start a week before first run (decision 0050), so a new owner
//! has a week of due days they never had a chance to mark. Days before the
//! owner's first mark read as not logged yet, not as missed. Scores do not
//! change; only how the days are shown.

use std::collections::BTreeSet;

use crate::{DayDot, DeedId, Fraction, PrayerRow, Report, WerdyDay};

/// Due days by how they went.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct MarkSplit {
    /// Done in full.
    pub done: usize,
    /// Done in part.
    pub partial: usize,
    /// Prayed alone on a congregation day. Only prayers have these.
    pub alone: usize,
    /// Missed, marked or not, from the first mark on.
    pub missed: usize,
    /// Due before the first mark and never marked.
    pub not_logged: usize,
}

/// The parts of a split as whole percents of its due days. They add to 100.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct SplitShares {
    pub done: u8,
    pub partial: u8,
    pub alone: u8,
    pub missed: u8,
    pub not_logged: u8,
}

impl MarkSplit {
    /// Every due day in the split.
    pub fn due(&self) -> usize {
        [
            self.done,
            self.partial,
            self.alone,
            self.missed,
            self.not_logged,
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }

    /// Whole percents that add to 100: each part is rounded down, then the
    /// parts with the largest remainders get one more, earlier parts first
    /// on a tie. No shares when nothing was due.
    pub fn shares(&self) -> Option<SplitShares> {
        let due = self.due();
        if due == 0 {
            return None;
        }
        let parts = [
            self.done,
            self.partial,
            self.alone,
            self.missed,
            self.not_logged,
        ];
        let mut whole = [0usize; 5];
        let mut remainders = [(0usize, 0usize); 5];
        for (index, part) in parts.into_iter().enumerate() {
            let scaled = part.saturating_mul(100);
            whole[index] = scaled / due;
            remainders[index] = (scaled % due, index);
        }
        let given: usize = whole.iter().sum();
        remainders.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, index) in remainders.iter().take(100usize.saturating_sub(given)) {
            whole[*index] += 1;
        }
        let percent = |value: usize| u8::try_from(value).unwrap_or(100);
        Some(SplitShares {
            done: percent(whole[0]),
            partial: percent(whole[1]),
            alone: percent(whole[2]),
            missed: percent(whole[3]),
            not_logged: percent(whole[4]),
        })
    }

    /// Shares of the logged days only: days before the first mark are left
    /// out, so done, partial, alone and missed add to 100. No shares when
    /// nothing was logged.
    pub fn logged_shares(&self) -> Option<SplitShares> {
        MarkSplit {
            not_logged: 0,
            ..*self
        }
        .shares()
    }
}

/// The earliest day with any mark, if the owner ever marked anything.
pub fn first_marked_day(days: impl IntoIterator<Item = WerdyDay>) -> Option<WerdyDay> {
    days.into_iter().min()
}

/// A day before the owner's first mark. With no mark yet, every day is.
pub fn before_logging(day: WerdyDay, first_marked: Option<WerdyDay>) -> bool {
    first_marked.is_none_or(|first| day < first)
}

/// Every day of the period is before the first mark, so the period has
/// nothing logged yet. An empty period has nothing logged either.
pub fn nothing_logged(days: &[WerdyDay], first_marked: Option<WerdyDay>) -> bool {
    days.iter().all(|day| before_logging(*day, first_marked))
}

/// One prayer's days split the way its dots draw.
pub fn prayer_split(row: &PrayerRow, first_marked: Option<WerdyDay>) -> MarkSplit {
    let mut split = MarkSplit::default();
    for cell in &row.days {
        let part = match cell.dot {
            DayDot::NotDue => continue,
            DayDot::Done => &mut split.done,
            DayDot::Partial => &mut split.partial,
            DayDot::Missed if cell.unmarked && before_logging(cell.day, first_marked) => {
                &mut split.not_logged
            }
            DayDot::Missed if cell.congregation && !cell.unmarked => &mut split.alone,
            DayDot::Missed => &mut split.missed,
        };
        *part = part.saturating_add(1);
    }
    split
}

/// Every due day of every deed in the report except `skip`, split by value.
pub fn deed_split(
    report: &Report,
    skip: &BTreeSet<DeedId>,
    first_marked: Option<WerdyDay>,
) -> MarkSplit {
    let mut split = MarkSplit::default();
    let entries = report
        .per_deed_days
        .iter()
        .filter(|(id, _)| !skip.contains(id))
        .flat_map(|(_, entries)| entries);
    for entry in entries {
        let part = if entry.value == Fraction::ONE {
            &mut split.done
        } else if entry.value != Fraction::ZERO {
            &mut split.partial
        } else if !entry.marked && before_logging(entry.day, first_marked) {
            &mut split.not_logged
        } else {
            &mut split.missed
        };
        *part = part.saturating_add(1);
    }
    split
}
