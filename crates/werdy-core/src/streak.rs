//! One overall streak of counted days, with one grace day in any 7 days
//! (decision 0068). Every number here comes from the record; nothing is stored.

use crate::{ExcuseCredit, OwnerRecords, WerdyDay};

/// Days in the span that may hold at most one grace day.
pub const GRACE_SPAN_DAYS: i64 = 7;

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
        let legacy_credit = records
            .day_notes
            .get(&day)
            .is_some_and(|note| note.credit() != ExcuseCredit::None);
        let mut fill = Self::default();
        for deed in records.deeds {
            if !deed.is_due_on(day, &records.calendar, records.marks) {
                continue;
            }
            fill.due = fill.due.saturating_add(1);
            let covered = legacy_credit
                || records.deed_notes.iter().any(|note| {
                    note.day() == day && note.covers(deed.id) && note.credit() != ExcuseCredit::None
                });
            if covered || records.marks.contains_key(&(deed.id, day)) {
                fill.filled = fill.filled.saturating_add(1);
            }
        }
        fill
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
    pub grace_free: bool,
    /// Up to the last 7 finished days from the first mark on, oldest first.
    pub last_days: Vec<(WerdyDay, StreakDay)>,
}

/// Works out the streak from the whole record, as of today.
///
/// Days before the owner's first mark never count against them. Today never
/// breaks the streak while it is in progress.
pub fn streak(records: &OwnerRecords<'_>, today: WerdyDay) -> Streak {
    let today_fill = DayFill::on(records, today);
    let today_counts = today_fill.counts();
    let mut result = Streak {
        today: today_fill,
        today_counts,
        grace_free: true,
        ..Streak::default()
    };
    let Some(first) = records.marks.keys().map(|(_, day)| *day).min() else {
        result.current = usize::from(today_counts);
        result.best = result.current;
        return result;
    };

    let mut run = 0usize;
    let mut last_grace: Option<WerdyDay> = None;
    let mut day = first;
    while day < today {
        let fill = DayFill::on(records, day);
        let kind = if fill.due == 0 {
            StreakDay::Skipped
        } else if fill.counts() {
            run = run.saturating_add(1);
            StreakDay::Counted
        } else if run > 0 && grace_free_on(day, last_grace) {
            last_grace = Some(day);
            StreakDay::Grace
        } else {
            run = 0;
            StreakDay::Missed
        };
        result.best = result.best.max(run);
        result.last_days.push((day, kind));
        if result.last_days.len() > LAST_DAYS_SHOWN {
            result.last_days.remove(0);
        }
        let Ok(next) = day.next() else {
            break;
        };
        day = next;
    }

    result.current = run.saturating_add(usize::from(today_counts));
    result.best = result.best.max(result.current);
    result.grace_free = grace_free_on(today, last_grace);
    result
}

fn grace_free_on(day: WerdyDay, last_grace: Option<WerdyDay>) -> bool {
    last_grace.is_none_or(|used| {
        day.days_since_unix_epoch()
            .saturating_sub(used.days_since_unix_epoch())
            >= GRACE_SPAN_DAYS
    })
}
