//! Badges from decision 0068: record streaks, a full Ramadan and prayers in
//! congregation. Nothing is stored; every badge follows from the record, so a
//! change to old marks can change them.

use crate::{
    DayFill, ExcuseCredit, FinishedStreak, HijriDate, Mark, OwnerRecords, PrayerSource, WerdyDay,
};

/// The Hijri month of Ramadan.
const RAMADAN: u8 = 9;

/// Days in the longest Hijri month, used for progress outside Ramadan.
const LONGEST_MONTH: usize = 30;

/// Days in the shortest Hijri month: a Ramadan ended by the owner's offset
/// after this many days is still a whole month.
const SHORTEST_MONTH: usize = 29;

/// The prayers that must all be in congregation for the all five badge.
const FIVE_PRAYERS: [&str; 5] = ["fajr", "dhuhr", "asr", "maghrib", "isha"];

/// What earns a badge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BadgeRule {
    /// A streak of this many counted days, from the best streak.
    Record(usize),
    /// Every werdy day of one Ramadan counted. A grace day does not fill one.
    Ramadan,
    /// All five prayers in congregation this many days in a row.
    AllFiveInCongregation(usize),
    /// Fajr in congregation this many days in a row.
    FajrInCongregation(usize),
}

/// The picture inside a badge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BadgeIcon {
    /// A sprout, for the first steps.
    Sprout,
    /// A star.
    Star,
    /// A crescent moon.
    Moon,
    /// A mountain.
    Mountain,
    /// A crown.
    Crown,
    /// A lantern, for Ramadan.
    Lantern,
    /// A mosque, for congregation.
    Mosque,
    /// A sunrise, for Fajr.
    Sunrise,
}

/// One badge in the table: its id, rule, colour token and icon. Names and
/// lines live in the Fluent files under `badge-<id>-name` and `badge-<id>-line`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BadgeKind {
    /// Stable id, used for Fluent keys and the celebrated set on each device.
    pub id: &'static str,
    /// What earns it.
    pub rule: BadgeRule,
    /// Design token for its colour, without the leading dashes.
    pub colour: &'static str,
    /// Its picture.
    pub icon: BadgeIcon,
}

/// Every badge, in the order the vault shows them.
pub const BADGES: [BadgeKind; 8] = [
    BadgeKind {
        id: "record-3",
        rule: BadgeRule::Record(3),
        colour: "badge-green",
        icon: BadgeIcon::Sprout,
    },
    BadgeKind {
        id: "record-7",
        rule: BadgeRule::Record(7),
        colour: "badge-amber",
        icon: BadgeIcon::Star,
    },
    BadgeKind {
        id: "record-30",
        rule: BadgeRule::Record(30),
        colour: "badge-sky",
        icon: BadgeIcon::Moon,
    },
    BadgeKind {
        id: "record-100",
        rule: BadgeRule::Record(100),
        colour: "badge-violet",
        icon: BadgeIcon::Mountain,
    },
    BadgeKind {
        id: "record-365",
        rule: BadgeRule::Record(365),
        colour: "badge-gold",
        icon: BadgeIcon::Crown,
    },
    BadgeKind {
        id: "ramadan",
        rule: BadgeRule::Ramadan,
        colour: "badge-plum",
        icon: BadgeIcon::Lantern,
    },
    BadgeKind {
        id: "jamaah-five-7",
        rule: BadgeRule::AllFiveInCongregation(7),
        colour: "badge-teal",
        icon: BadgeIcon::Mosque,
    },
    BadgeKind {
        id: "jamaah-fajr-40",
        rule: BadgeRule::FajrInCongregation(40),
        colour: "badge-coral",
        icon: BadgeIcon::Sunrise,
    },
];

/// One badge as the record stands today.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Badge {
    /// The badge in the table.
    pub kind: &'static BadgeKind,
    /// Progress toward `need`, never above it.
    pub have: usize,
    /// What earns it, in days.
    pub need: usize,
    /// The werdy day it was first earned, or none while it is not.
    pub earned_on: Option<WerdyDay>,
}

impl Badge {
    /// The badge has been earned.
    pub fn earned(&self) -> bool {
        self.earned_on.is_some()
    }
}

/// A run of days in congregation for one badge.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct Run {
    days: usize,
    earned_on: Option<WerdyDay>,
}

impl Run {
    fn step(&mut self, day: WerdyDay, kept: bool, need: usize) {
        if !kept {
            self.days = 0;
            return;
        }
        self.days = self.days.saturating_add(1);
        if self.days >= need && self.earned_on.is_none() {
            self.earned_on = Some(day);
        }
    }

    /// Adds today when it is kept. Today never breaks a run while in progress.
    fn with_today(mut self, today: WerdyDay, kept: bool, need: usize) -> Self {
        if kept {
            self.step(today, true, need);
        }
        self
    }

    fn badge(self, kind: &'static BadgeKind, need: usize) -> Badge {
        Badge {
            kind,
            have: if self.earned_on.is_some() {
                need
            } else {
                self.days.min(need)
            },
            need,
            earned_on: self.earned_on,
        }
    }
}

/// The Ramadan being walked through.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct RamadanRun {
    year: i32,
    length: usize,
    counted: usize,
    /// Days of the month seen so far, and the latest of them.
    seen: usize,
    last: WerdyDay,
    /// Every day so far counted, from the first day of the month.
    whole: bool,
    /// At least one day had a deed due and counted, so a month with nothing
    /// due never earns the badge.
    kept: bool,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct RamadanState {
    current: Option<RamadanRun>,
    earned: Option<(WerdyDay, usize)>,
}

impl RamadanState {
    /// Steps one day. `last` says the next day leaves Ramadan under the
    /// owner's Hijri offset, so an offset that lengthens or shortens the
    /// month still earns it on its real last day.
    fn step(&mut self, day: WerdyDay, date: Option<HijriDate>, fill: DayFill, last: bool) {
        let Some(date) = date.filter(|date| date.month == RAMADAN) else {
            self.finish();
            return;
        };
        let started = self.current.is_some_and(|run| run.year == date.year);
        if !started {
            let length =
                HijriDate::month_length(date.year, RAMADAN).map_or(LONGEST_MONTH, usize::from);
            self.current = Some(RamadanRun {
                year: date.year,
                length,
                counted: 0,
                seen: 0,
                last: day,
                whole: date.day == 1,
                kept: false,
            });
        }
        let Some(run) = self.current.as_mut() else {
            return;
        };
        run.seen = run.seen.saturating_add(1);
        run.last = day;
        if keeps_ramadan(fill) {
            run.counted = run.counted.saturating_add(1);
            run.kept |= fill.counts();
        } else {
            run.whole = false;
        }
        if run.whole && run.kept && last && run.seen >= SHORTEST_MONTH && self.earned.is_none() {
            self.earned = Some((day, run.seen));
        }
    }

    /// Closes the month when the days leave Ramadan. A month that the owner's
    /// Hijri offset ends after 29 days never reaches day 30, so a whole month
    /// is earned here, on its last day.
    fn finish(&mut self) {
        if let Some(run) = self.current.take()
            && run.whole
            && run.kept
            && run.seen >= SHORTEST_MONTH
            && self.earned.is_none()
        {
            self.earned = Some((run.last, run.seen));
        }
    }

    /// Adds today when it counts. Today never breaks the month while in progress.
    fn with_today(
        mut self,
        today: WerdyDay,
        date: Option<HijriDate>,
        fill: DayFill,
        last: bool,
    ) -> Self {
        if keeps_ramadan(fill) {
            self.step(today, date, fill, last);
        } else if date.is_none_or(|date| date.month != RAMADAN) {
            self.finish();
        }
        self
    }

    fn badge(self, kind: &'static BadgeKind) -> Badge {
        if let Some((day, length)) = self.earned {
            return Badge {
                kind,
                have: length,
                need: length,
                earned_on: Some(day),
            };
        }
        let (have, need) = match self.current {
            Some(run) if run.whole => (run.counted.min(run.length), run.length),
            Some(run) => (0, run.length),
            None => (0, LONGEST_MONTH),
        };
        Badge {
            kind,
            have,
            need,
            earned_on: None,
        }
    }
}

/// A Ramadan day keeps the month when it counts for the streak, or when
/// nothing was due on it: the streak skips such a day, so the month does too.
fn keeps_ramadan(fill: DayFill) -> bool {
    fill.due == 0 || fill.counts()
}

/// Badge progress over the finished days, up to yesterday. Today is added by
/// [`FinishedBadges::with_today`], so a mark on today needs no new walk.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct FinishedBadges {
    ramadan: RamadanState,
    five: Run,
    fajr: Run,
}

impl FinishedBadges {
    /// Walks every finished day from the owner's first record to yesterday.
    /// A note with credit counts as a record, so a first Ramadan day kept by
    /// a note alone still starts the month.
    pub fn through(records: &OwnerRecords<'_>, today: WerdyDay, prayers: &[PrayerSource]) -> Self {
        let mut finished = Self::default();
        let Some(first) = first_record(records) else {
            return finished;
        };
        let mut day = first;
        while day < today {
            let date = ramadan_date(records, day);
            // Outside Ramadan the fill is never read, so skip counting it.
            let fill = if date.is_some() {
                DayFill::on(records, day)
            } else {
                DayFill::default()
            };
            finished
                .ramadan
                .step(day, date, fill, last_of_ramadan(records, day));
            finished
                .five
                .step(day, all_five(records, prayers, day), need(Rule::Five));
            finished
                .fajr
                .step(day, fajr(records, prayers, day), need(Rule::Fajr));
            let Ok(next) = day.next() else {
                break;
            };
            day = next;
        }
        finished
    }

    /// Every badge in table order, with today added.
    pub fn with_today(
        &self,
        streak: &FinishedStreak,
        records: &OwnerRecords<'_>,
        today: WerdyDay,
        prayers: &[PrayerSource],
    ) -> Vec<Badge> {
        let today_counts = DayFill::on(records, today).counts();
        let current = streak.run().saturating_add(usize::from(today_counts));
        let five = self
            .five
            .with_today(today, all_five(records, prayers, today), need(Rule::Five));
        let fajr = self
            .fajr
            .with_today(today, fajr(records, prayers, today), need(Rule::Fajr));
        let ramadan = self.ramadan.with_today(
            today,
            ramadan_date(records, today),
            DayFill::on(records, today),
            last_of_ramadan(records, today),
        );
        BADGES
            .iter()
            .map(|kind| match kind.rule {
                BadgeRule::Record(length) => {
                    let earned_on = streak
                        .reached_on(length)
                        .or_else(|| (today_counts && current == length).then_some(today));
                    let best = streak.best().max(current);
                    Badge {
                        kind,
                        have: best.min(length),
                        need: length,
                        earned_on,
                    }
                }
                BadgeRule::Ramadan => ramadan.badge(kind),
                BadgeRule::AllFiveInCongregation(days) => five.badge(kind, days),
                BadgeRule::FajrInCongregation(days) => fajr.badge(kind, days),
            })
            .collect()
    }
}

/// Every badge in table order, from the whole record, as of today.
pub fn badges(records: &OwnerRecords<'_>, today: WerdyDay, prayers: &[PrayerSource]) -> Vec<Badge> {
    let streak = FinishedStreak::through(records, today);
    FinishedBadges::through(records, today, prayers).with_today(&streak, records, today, prayers)
}

enum Rule {
    Five,
    Fajr,
}

fn need(rule: Rule) -> usize {
    BADGES
        .iter()
        .find_map(|kind| match (&rule, kind.rule) {
            (Rule::Five, BadgeRule::AllFiveInCongregation(days))
            | (Rule::Fajr, BadgeRule::FajrInCongregation(days)) => Some(days),
            _ => None,
        })
        .unwrap_or(usize::MAX)
}

/// The first day with a mark or a note with credit.
fn first_record(records: &OwnerRecords<'_>) -> Option<WerdyDay> {
    let marks = records.marks.keys().map(|(_, day)| *day);
    let day_notes = records
        .day_notes
        .iter()
        .filter(|(_, note)| note.credit() != ExcuseCredit::None)
        .map(|(day, _)| *day);
    let deed_notes = records
        .deed_notes
        .iter()
        .filter(|note| note.credit() != ExcuseCredit::None)
        .map(crate::DeedNote::day);
    marks.chain(day_notes).chain(deed_notes).min()
}

/// Whether the day after `day` is no longer Ramadan for the owner.
fn last_of_ramadan(records: &OwnerRecords<'_>, day: WerdyDay) -> bool {
    day.next()
        .ok()
        .is_none_or(|next| ramadan_date(records, next).is_none())
}

/// The day's Hijri date, read only when it falls in Ramadan.
fn ramadan_date(records: &OwnerRecords<'_>, day: WerdyDay) -> Option<HijriDate> {
    day.hijri(records.calendar.offset_on(day))
        .ok()
        .filter(|date| date.month == RAMADAN)
}

fn all_five(records: &OwnerRecords<'_>, prayers: &[PrayerSource], day: WerdyDay) -> bool {
    FIVE_PRAYERS
        .iter()
        .all(|slot| prayed_in_congregation(records, prayers, slot, day))
}

fn fajr(records: &OwnerRecords<'_>, prayers: &[PrayerSource], day: WerdyDay) -> bool {
    prayed_in_congregation(records, prayers, "fajr", day)
}

/// The first congregation deed due that day (decision 0049) is Done or
/// Partial. A Partial is a later congregation. With no congregation deed due,
/// the prayer was not in congregation. Jumuah, the binary congregation deed
/// for dhuhr on Friday, counts when Done: it is only ever prayed in
/// congregation. (The report's prayer grid leaves its congregation flag off
/// only to draw the Friday dot differently.)
fn prayed_in_congregation(
    records: &OwnerRecords<'_>,
    prayers: &[PrayerSource],
    slot: &str,
    day: WerdyDay,
) -> bool {
    let Some(source) = prayers.iter().find(|source| source.prayer.0 == slot) else {
        return false;
    };
    let due = source.congregation.iter().find(|deed_id| {
        records.deeds.iter().any(|deed| {
            deed.id == **deed_id && deed.is_due_on(day, &records.calendar, records.marks)
        })
    });
    due.and_then(|deed_id| records.marks.get(&(*deed_id, day)))
        .is_some_and(|entry| matches!(entry.mark, Mark::Done | Mark::Partial(_)))
}
