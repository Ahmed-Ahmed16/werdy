//! One overall streak of counted days, with one grace day in any 7 days
//! (decision 0068). Every number here comes from the record; nothing is stored.

use std::collections::btree_map::Range;
use std::iter::Peekable;

use crate::score::NotesByDay;
use crate::{Deed, DeedId, DeedNote, ExcuseCredit, MarkEntry, Marks, OwnerRecords, WerdyDay};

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
        Self::from_deeds(due_deeds(
            records,
            day,
            &notes_on(records, day),
            marked_in(records, day),
        ))
    }

    fn from_deeds(deeds: impl Iterator<Item = (DeedId, bool)>) -> Self {
        let mut fill = Self::default();
        for (_, filled) in deeds {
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
        due_deeds(
            records,
            day,
            &notes_on(records, day),
            marked_in(records, day),
        )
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

/// The deed notes on one day, in record order.
fn notes_on<'a>(records: &OwnerRecords<'a>, day: WerdyDay) -> Vec<&'a DeedNote> {
    records
        .deed_notes
        .iter()
        .filter(|note| note.day() == day)
        .collect()
}

/// Says whether a deed has a mark on `day`, by a lookup in the marks.
fn marked_in<'a>(
    records: &'a OwnerRecords<'_>,
    day: WerdyDay,
) -> impl FnMut(usize, &Deed) -> bool + 'a {
    move |_, deed| records.marks.contains_key(&(deed.id, day))
}

/// Each deed's marks in day order, for a walk over many days in a row.
/// One lookup per deed and day in a map with a mark for every deed and day
/// was most of the streak's time (#448); stepping through each deed's
/// marks in order finds the same marks without it.
struct MarkCursors<'a> {
    cursors: Vec<Peekable<Range<'a, (DeedId, WerdyDay), MarkEntry>>>,
}

impl<'a> MarkCursors<'a> {
    /// Cursors over each deed's marks from `from` up to the day before `to`.
    /// `from` must be before `to`.
    fn new(records: &OwnerRecords<'a>, from: WerdyDay, to: WerdyDay) -> Self {
        let marks: &'a Marks = records.marks;
        Self {
            cursors: records
                .deeds
                .iter()
                .map(|deed| marks.range((deed.id, from)..(deed.id, to)).peekable())
                .collect(),
        }
    }

    /// Says whether the deed at `index` in the record has a mark on `day`.
    /// Each cursor must be asked about days in order, oldest first.
    fn marked(&mut self, index: usize, day: WerdyDay) -> bool {
        let Some(cursor) = self.cursors.get_mut(index) else {
            return false;
        };
        while cursor.next_if(|((_, marked), _)| *marked < day).is_some() {}
        cursor.peek().is_some_and(|((_, marked), _)| *marked == day)
    }
}

/// Each due deed of the day, with whether it is filled. `day_notes` holds
/// the deed notes on `day`, and `marked` says whether the deed at an index
/// in the record has a mark on `day`.
fn due_deeds<'a>(
    records: &'a OwnerRecords<'_>,
    day: WerdyDay,
    day_notes: &[&'a DeedNote],
    mut marked: impl FnMut(usize, &Deed) -> bool + 'a,
) -> impl Iterator<Item = (DeedId, bool)> + 'a {
    let legacy_credit = records
        .day_notes
        .get(&day)
        .is_some_and(|note| note.credit() != ExcuseCredit::None);
    let notes: Vec<&DeedNote> = day_notes
        .iter()
        .copied()
        .filter(|note| note.credit() != ExcuseCredit::None)
        .collect();
    records
        .deeds
        .iter()
        .enumerate()
        .filter(move |(_, deed)| deed.is_due_on(day, &records.calendar, records.marks))
        .map(move |(index, deed)| {
            let covered = legacy_credit || notes.iter().any(|note| note.covers(deed.id));
            (deed.id, covered || marked(index, deed))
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
    /// The first day the walk has not judged yet, or None when there is
    /// nothing left to walk (no mark, or the last day the calendar holds).
    next: Option<WerdyDay>,
}

impl FinishedStreak {
    /// Walks every finished day from the owner's first mark to yesterday.
    ///
    /// Days before the first mark never count against the owner.
    pub fn through(records: &OwnerRecords<'_>, today: WerdyDay) -> Self {
        let mut finished = Self {
            next: records.marks.keys().map(|(_, day)| *day).min(),
            ..Self::default()
        };
        finished.advance(records, today);
        finished
    }

    /// Walks on from where the last walk stopped, up to the day before
    /// `today`. The result is the same as [`FinishedStreak::through`] with
    /// `today`, as long as `records` are the ones the walk started with.
    /// A `today` at or before the last walk's end changes nothing.
    pub fn advance(&mut self, records: &OwnerRecords<'_>, today: WerdyDay) {
        let Some(mut day) = self.next else {
            return;
        };
        if day >= today {
            return;
        }
        let notes = NotesByDay::for_days(records.deed_notes, &[day, today]);
        let mut marks = MarkCursors::new(records, day, today);
        let finished = self;
        loop {
            if day >= today {
                finished.next = Some(day);
                return;
            }
            let fill = DayFill::from_deeds(due_deeds(records, day, notes.on(day), |index, _| {
                marks.marked(index, day)
            }));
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
                finished.next = None;
                return;
            };
            day = next;
        }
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
