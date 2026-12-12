//! One overall streak of counted days, with one grace day in any 7 days
//! (decision 0068). Every number here comes from the record; nothing is stored.

use crate::{DeedId, ExcuseCredit, OwnerRecords, WerdyDay};

/// Days in the span that may hold at most one grace day.
pub const GRACE_SPAN_DAYS: i64 = 7;

/// The share of due deeds, in percent, that makes a day count. The page
/// draws its mark on the ring here; [`DayFill::counts`] checks it in whole
/// numbers.
pub const STREAK_LINE_PERCENT: u8 = 80;

/// Finished days the Streak and badges page shows, newest last.
pub const LAST_DAYS_SHOWN: usize = 7;

/// Due deeds on one werdy day, and how many of them are filled: marked Done,
/// Partial or Missed, or covered by a note with credit.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct DayFill {
    /// Due deeds that carry a mark or are covered by a note with credit.
    pub filled: usize,
    /// Due deeds on the day.
    pub due: usize,
}

impl DayFill {
    /// Counts the filled and due deeds of one werdy day.
    pub fn on(records: &OwnerRecords<'_>, day: WerdyDay) -> Self {
        let mut fill = Self::default();
        for (_, filled) in due_deeds(records, day) {
            fill.due = fill.due.saturating_add(1);
            if filled {
                fill.filled = fill.filled.saturating_add(1);
            }
        }
        fill
    }

    /// The due deeds of one werdy day that are not filled yet, in record
    /// order: no mark, and no note with credit covers them.
    pub fn unfilled(records: &OwnerRecords<'_>, day: WerdyDay) -> Vec<DeedId> {
        due_deeds(records, day)
            .filter(|(_, filled)| !filled)
            .map(|(id, _)| id)
            .collect()
    }

    /// The day counts when at least 80% of its due deeds are filled. A day
    /// with no due deed never counts.
    pub fn counts(self) -> bool {
        self.due > 0 && self.filled.saturating_mul(5) >= self.due.saturating_mul(4)
    }

    /// Share of due deeds filled, from 0 to 100, rounded down. None when no
    /// deed is due.
    pub fn percent(self) -> Option<u8> {
        if self.due == 0 {
            return None;
        }
        let share = self.filled.min(self.due).saturating_mul(100) / self.due;
        u8::try_from(share).ok()
    }
}

/// Each due deed of the day, with whether it is filled.
fn due_deeds<'a>(
    records: &'a OwnerRecords<'_>,
    day: WerdyDay,
) -> impl Iterator<Item = (DeedId, bool)> + 'a {
    let legacy_credit = records
        .day_notes
        .get(&day)
        .is_some_and(|note| note.credit() != ExcuseCredit::None);
    let notes: Vec<_> = records
        .deed_notes
        .iter()
        .filter(|note| note.day() == day && note.credit() != ExcuseCredit::None)
        .collect();
    records
        .deeds
        .iter()
        .filter(move |deed| deed.is_due_on(day, &records.calendar, records.marks))
        .map(move |deed| {
            let covered = legacy_credit || notes.iter().any(|note| note.covers(deed.id));
            (
                deed.id,
                covered || records.marks.contains_key(&(deed.id, day)),
            )
        })
}

/// How one finished werdy day stands in the streak.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreakDay {
    /// At least 80% of due deeds filled.
    Counted,
    /// Did not count, and the grace day kept the streak alive.
    Grace,
    /// Did not count, and no grace day was free.
    Missed,
    /// No deed was due.
    Skipped,
}

/// The newest turn the finished days took (decision 0068): a grace day
/// that kept the streak, or a missed day that ended it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreakEvent {
    /// The grace day on `day` kept the streak alive.
    Grace { day: WerdyDay },
    /// The streak of `length` days ended on `day`.
    Ended { day: WerdyDay, length: usize },
}

impl StreakEvent {
    /// The finished day the event happened on.
    pub fn day(self) -> WerdyDay {
        match self {
            Self::Grace { day } | Self::Ended { day, .. } => day,
        }
    }
}

/// The streak as of today.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Streak {
    /// Counted days in a row ending yesterday, plus today once it counts.
    pub current: usize,
    /// The longest streak in the record, today included.
    pub best: usize,
    /// Today's filled and due deeds.
    pub today: DayFill,
    /// Today has reached 80%.
    pub today_counts: bool,
    /// A grace day would save the streak if today ended without counting.
    /// False while there is no streak to save.
    pub grace_free: bool,
    /// Up to the last 7 finished days from the first mark on, oldest first.
    pub last_days: Vec<(WerdyDay, StreakDay)>,
}

/// The finished days of the record, up to yesterday. Today is added by
/// [`FinishedStreak::with_today`], so a mark on today needs no new walk.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FinishedStreak {
    run: usize,
    best: usize,
    last_grace: Option<WerdyDay>,
    last_days: Vec<(WerdyDay, StreakDay)>,
    /// The day the run first reached each length: entry `k` is the day it
    /// first reached `k + 1` days. Its length is the best finished streak.
    reached: Vec<WerdyDay>,
    /// The newest grace day or end of a streak among the finished days.
    last_event: Option<StreakEvent>,
}

impl FinishedStreak {
    /// Walks every finished day from the owner's first mark to yesterday.
    ///
    /// Days before the first mark never count against the owner.
    pub fn through(records: &OwnerRecords<'_>, today: WerdyDay) -> Self {
        let mut finished = Self::default();
        let Some(first) = records.marks.keys().map(|(_, day)| *day).min() else {
            return finished;
        };
        let mut day = first;
        while day < today {
            let fill = DayFill::on(records, day);
            let kind = if fill.due == 0 {
                StreakDay::Skipped
            } else if fill.counts() {
                finished.run = finished.run.saturating_add(1);
                if finished.run > finished.reached.len() {
                    finished.reached.push(day);
                }
                StreakDay::Counted
            } else if finished.run > 0 && grace_free_on(day, finished.last_grace) {
                finished.last_grace = Some(day);
                finished.last_event = Some(StreakEvent::Grace { day });
                StreakDay::Grace
            } else {
                if finished.run > 0 {
                    finished.last_event = Some(StreakEvent::Ended {
                        day,
                        length: finished.run,
                    });
                }
                finished.run = 0;
                StreakDay::Missed
            };
            finished.best = finished.best.max(finished.run);
            finished.last_days.push((day, kind));
            if finished.last_days.len() > LAST_DAYS_SHOWN {
                finished.last_days.remove(0);
            }
            let Ok(next) = day.next() else {
                break;
            };
            day = next;
        }
        finished
    }

    /// The newest grace day or end of a streak among the finished days.
    pub fn last_event(&self) -> Option<StreakEvent> {
        self.last_event
    }

    /// Counted days in a row ending yesterday.
    pub fn run(&self) -> usize {
        self.run
    }

    /// The longest streak among the finished days.
    pub fn best(&self) -> usize {
        self.best
    }

    /// The day the finished record first held a streak of `length` days.
    pub(crate) fn reached_on(&self, length: usize) -> Option<WerdyDay> {
        length
            .checked_sub(1)
            .and_then(|index| self.reached.get(index).copied())
    }

    /// Adds today's fill. Today never breaks the streak while in progress.
    pub fn with_today(&self, today: WerdyDay, fill: DayFill) -> Streak {
        let today_counts = fill.counts();
        let current = self.run.saturating_add(usize::from(today_counts));
        Streak {
            current,
            best: self.best.max(current),
            today: fill,
            today_counts,
            grace_free: self.run > 0 && grace_free_on(today, self.last_grace),
            last_days: self.last_days.clone(),
        }
    }
}

/// Works out the streak from the whole record, as of today.
pub fn streak(records: &OwnerRecords<'_>, today: WerdyDay) -> Streak {
    FinishedStreak::through(records, today).with_today(today, DayFill::on(records, today))
}

fn grace_free_on(day: WerdyDay, last_grace: Option<WerdyDay>) -> bool {
    last_grace.is_none_or(|used| {
        day.days_since_unix_epoch()
            .saturating_sub(used.days_since_unix_epoch())
            >= GRACE_SPAN_DAYS
    })
}
