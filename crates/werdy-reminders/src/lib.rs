//! Pure reminder planning. Delivery and translated text belong to the app.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use werdy_calendar::{AsrSchool, Date, LocalTime, Method, Place};

use werdy_core::{DeedId, DeedRule, FinishedStreak, Mark, OwnerRecords, SlotKey, WerdyDay};
use werdy_store::{OwnerData, Settings, SlotReminder};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LocalMoment {
    pub date: WerdyDay,
    minute: u16,
}

impl LocalMoment {
    pub fn new(date: WerdyDay, hour: u8, minute: u8) -> Result<Self, Error> {
        calendar_date(date)?;
        let minute = LocalTime::new(hour, minute)?.minutes_since_midnight();
        Ok(Self { date, minute })
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Target {
    Slot(SlotKey),
    Deed(DeedId),
    /// The "keep your streak" reminder after Isha (0068).
    Streak,
}

/// Minutes after the Isha reminder when the streak reminder comes. The spec
/// proposes 60 and leaves the final number to the owner (#426).
pub const STREAK_REMINDER_DELAY_MINUTES: u16 = 60;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Notification {
    /// Collision free key of source date and target. The app maps it to a platform id.
    pub id: String,
    /// Local civil date, which can differ from the werdy day.
    pub date: WerdyDay,
    /// Minutes since local midnight.
    pub minute: u16,
    pub werdy_day: WerdyDay,
    pub target: Target,
    /// Only deeds still due and not completed, in id order. For the streak
    /// reminder, the due deeds not filled yet, as the streak counts them.
    pub deeds: Vec<DeedId>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Plan {
    pub notifications: Vec<Notification>,
    pub prayer_slots_skipped_no_location: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Error {
    Calendar(werdy_calendar::Error),
    Core(werdy_core::Error),
    InvalidSlotRule(SlotKey),
}

impl From<werdy_calendar::Error> for Error {
    fn from(error: werdy_calendar::Error) -> Self {
        Self::Calendar(error)
    }
}
impl From<werdy_core::Error> for Error {
    fn from(error: werdy_core::Error) -> Self {
        Self::Core(error)
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "reminder planning failed: {self:?}")
    }
}
impl std::error::Error for Error {}

/// What keeps the after Isha streak reminder (#431) from coming, apart from
/// its own switch and the streak switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StreakReminderWait {
    /// No saved location, so there are no prayer times.
    Location,
    /// The Isha reminder is off.
    IshaReminder,
}

/// Why the streak reminder cannot come yet, or None when nothing in the
/// settings stops it. The planner and the settings row both use this. The
/// planner still skips a day where Isha does not occur.
/// The Isha reminder comes first: once it is on, the page already offers
/// to save a location for it, so the owner is never sent two ways at once.
pub fn streak_reminder_wait(settings: &Settings) -> Option<StreakReminderWait> {
    match settings
        .reminders
        .slots
        .get(&werdy_core::Prayer::Isha.slot())
    {
        Some(SlotReminder::Prayer { .. }) => {}
        _ => return Some(StreakReminderWait::IshaReminder),
    }
    settings
        .location
        .is_none()
        .then_some(StreakReminderWait::Location)
}

/// Plans `days` local dates including today. Zero returns an empty plan.
/// Keeps the current minute; omits earlier minutes. Unknown or deleted deeds are ignored.
/// `offset_at` takes a date and elapsed minutes from that date's local midnight,
/// like the app's Fajr lookup. It must be deterministic and include daylight saving.
/// Without location, clock reminders use the civil day, like the app.
/// A prayer that does not occur skips only that slot reminder on that date.
/// Invalid slot rules, invalid dates and other calculation failures return errors.
/// If Fajr does not occur, the civil day is used, like the app.
pub fn schedule(
    owner: &OwnerData,
    now: LocalMoment,
    days: u8,
    offset_at: impl Fn(WerdyDay, u16) -> i32,
) -> Result<Plan, Error> {
    let mut plan = Plan::default();
    if days == 0 {
        return Ok(plan);
    }
    validate_slots(&owner.settings)?;
    let mut last = now.date;
    for _ in 1..days {
        last = last.next()?;
    }
    calendar_date(last)?;
    let planner = Planner {
        owner,
        records: owner.records(),
        finished_streak: RefCell::new(None),
        now,
        last,
        calendar: Calendar {
            settings: &owner.settings,
            offset_at: &offset_at,
        },
    };
    plan.prayer_slots_skipped_no_location = owner.settings.location.is_none()
        && owner
            .settings
            .reminders
            .slots
            .values()
            .any(|rule| matches!(rule, SlotReminder::Prayer { .. }));
    // A prayer plus its delay can cross midnight from the previous source date.
    let mut source = now.date.previous()?;
    loop {
        plan.notifications.extend(planner.on_date(source)?);
        if source == last {
            break;
        }
        source = source.next()?;
    }
    plan.notifications.sort_by(|left, right| {
        (left.date, left.minute, &left.id).cmp(&(right.date, right.minute, &right.id))
    });
    Ok(plan)
}
/// Prayer slots follow a prayer time; every other place, a slot or a group
/// (decision 0045), follows a clock time the owner picks.
fn validate_slots(settings: &Settings) -> Result<(), Error> {
    for (slot, rule) in &settings.reminders.slots {
        let prayer = werdy_core::Prayer::from_slot(slot).is_some();
        let valid = match rule {
            SlotReminder::Prayer { .. } => prayer,
            SlotReminder::Clock(_) => !prayer,
        };
        if !valid {
            return Err(Error::InvalidSlotRule(slot.clone()));
        }
    }
    Ok(())
}

struct Planner<'a, F> {
    owner: &'a OwnerData,
    records: OwnerRecords<'a>,
    /// The finished streak of the last werdy day the streak reminder asked
    /// about, so one plan walks the history once, not once per date (#448).
    finished_streak: RefCell<Option<(WerdyDay, FinishedStreak)>>,
    calendar: Calendar<'a, F>,
    now: LocalMoment,
    last: WerdyDay,
}

impl<F: Fn(WerdyDay, u16) -> i32> Planner<'_, F> {
    fn on_date(&self, source: WerdyDay) -> Result<Vec<Notification>, Error> {
        let mut notifications = Vec::new();
        for (slot, rule) in &self.owner.settings.reminders.slots {
            if let Some(minute) = self.slot_minute(source, slot, rule)? {
                notifications.extend(self.candidate(source, minute, Target::Slot(slot.clone()))?);
            }
        }
        if source >= self.now.date {
            for (id, time) in &self.owner.settings.reminders.deeds {
                notifications.extend(self.candidate(source, time.minutes(), Target::Deed(*id))?);
            }
        }
        notifications.extend(self.streak_reminder(source)?);
        Ok(notifications)
    }

    /// One "keep your streak" reminder an hour after the Isha reminder, on
    /// a day that does not count yet, when the streak through the day
    /// before is at least one day (0068). It needs the Isha reminder, so an
    /// owner who turned prayer reminders off gets no streak reminder either.
    fn streak_reminder(&self, source: WerdyDay) -> Result<Option<Notification>, Error> {
        let settings = &self.owner.settings;
        if !settings.reminders.streak
            || !settings.show_streak
            || streak_reminder_wait(settings).is_some()
        {
            return Ok(None);
        }
        let Some(SlotReminder::Prayer { offset_minutes }) = settings
            .reminders
            .slots
            .get(&werdy_core::Prayer::Isha.slot())
        else {
            return Ok(None);
        };
        let isha = match self.calendar.prayer(source, werdy_core::Prayer::Isha) {
            Ok(minute) => minute,
            Err(Error::Calendar(werdy_calendar::Error::IshaDoesNotOccur)) => return Ok(None),
            Err(error) => return Err(error),
        };
        // The day being judged is the werdy day of the Isha reminder. A
        // streak reminder that would land past the end of that day (late
        // Isha, a long delay, an early Fajr) is dropped, so it never speaks
        // about a day that has just begun.
        let at = |minute: u16| -> Result<(WerdyDay, u16), Error> {
            Ok(if minute >= 1440 {
                (source.next()?, minute % 1440)
            } else {
                (source, minute)
            })
        };
        let reminder = isha + u16::from(u8::from(*offset_minutes));
        let (isha_date, isha_minute) = at(reminder)?;
        let werdy_day = self.calendar.werdy_day(isha_date, isha_minute)?;
        let (date, minute) = at(reminder + STREAK_REMINDER_DELAY_MINUTES)?;
        if (date, minute) < (self.now.date, self.now.minute) || date > self.last {
            return Ok(None);
        }
        if self.calendar.werdy_day(date, minute)? != werdy_day {
            return Ok(None);
        }
        let records = &self.records;
        let streak = self.streak_on(werdy_day);
        // Before today counts, the current streak is the run through the
        // day before. A day that already counts needs no nudge.
        if streak.today_counts || streak.current == 0 {
            return Ok(None);
        }
        // The same deeds the streak counts: due, with no mark and no note
        // with credit. A day with nothing left to fill needs no nudge.
        let mut deeds = werdy_core::DayFill::unfilled(records, werdy_day);
        deeds.sort_unstable();
        deeds.dedup();
        if deeds.is_empty() {
            return Ok(None);
        }
        Ok(Some(Notification {
            id: notification_id(source, &Target::Streak),
            date,
            minute,
            werdy_day,
            target: Target::Streak,
            deeds,
        }))
    }

    /// The same streak as `werdy_core::streak` on `today`. The finished part
    /// walks on from the last day asked about, so dates in order cost one
    /// walk in all. It walks again from the start only for an earlier day.
    fn streak_on(&self, today: WerdyDay) -> werdy_core::Streak {
        let mut cached = self.finished_streak.borrow_mut();
        let finished = match cached.take() {
            Some((walked_to, mut finished)) if walked_to <= today => {
                finished.advance(&self.records, today);
                finished
            }
            _ => FinishedStreak::through(&self.records, today),
        };
        let streak = finished.with_today(today, werdy_core::DayFill::on(&self.records, today));
        *cached = Some((today, finished));
        streak
    }

    fn slot_minute(
        &self,
        source: WerdyDay,
        slot: &SlotKey,
        rule: &SlotReminder,
    ) -> Result<Option<u16>, Error> {
        match rule {
            SlotReminder::Clock(time) => Ok((source >= self.now.date).then_some(time.minutes())),
            SlotReminder::Prayer { offset_minutes } => {
                let delay = u16::from(u8::from(*offset_minutes));
                if self.owner.settings.location.is_none() || (source < self.now.date && delay == 0)
                {
                    return Ok(None);
                }
                let prayer = werdy_core::Prayer::from_slot(slot)
                    .ok_or_else(|| Error::InvalidSlotRule(slot.clone()))?;
                match self.calendar.prayer(source, prayer) {
                    Ok(minute) => Ok(Some(minute + delay)),
                    Err(Error::Calendar(
                        werdy_calendar::Error::FajrDoesNotOccur
                        | werdy_calendar::Error::SunriseDoesNotOccur
                        | werdy_calendar::Error::DhuhrDoesNotOccur
                        | werdy_calendar::Error::AsrDoesNotOccur
                        | werdy_calendar::Error::MaghribDoesNotOccur
                        | werdy_calendar::Error::IshaDoesNotOccur,
                    )) => Ok(None),
                    Err(error) => Err(error),
                }
            }
        }
    }

    fn candidate(
        &self,
        source: WerdyDay,
        minute: u16,
        target: Target,
    ) -> Result<Option<Notification>, Error> {
        let date = if minute >= 1440 {
            source.next()?
        } else {
            source
        };
        let minute = minute % 1440;
        if (date, minute) < (self.now.date, self.now.minute) || date > self.last {
            return Ok(None);
        }
        let werdy_day = self.calendar.werdy_day(date, minute)?;
        let deeds = self.pending_deeds(werdy_day, &target);
        if deeds.is_empty() {
            return Ok(None);
        }
        Ok(Some(Notification {
            id: notification_id(source, &target),
            date,
            minute,
            werdy_day,
            target,
            deeds,
        }))
    }

    fn pending_deeds(&self, day: WerdyDay, target: &Target) -> Vec<DeedId> {
        let mut deeds: Vec<_> = self
            .owner
            .deeds
            .iter()
            .filter(|deed| {
                let rule = deed.rule_on(day);
                // The cheap target check comes first, so a deed reminder
                // does not work out the status of every other deed (#448).
                let targeted = match target {
                    Target::Deed(id) => deed.id == *id,
                    Target::Slot(slot) => rule.is_some_and(|rule| rule.slot == *slot),
                    // The streak reminder builds its own list in
                    // `streak_reminder`, as the streak counts deeds.
                    Target::Streak => false,
                };
                targeted
                    && !self.owner.deleted_deeds.contains(&deed.id)
                    && deed
                        .status_on(day, &self.owner.settings.calendar, &self.owner.marks)
                        .is_expected()
                    && !self
                        .owner
                        .marks
                        .get(&(deed.id, day))
                        .is_some_and(|entry| is_completed(entry.mark, rule))
            })
            .map(|deed| deed.id)
            .collect();
        deeds.sort();
        deeds.dedup();
        deeds
    }
}

/// A deed is finished when its mark scores as full, the same rule the score
/// uses (#446). An expected deed always has a rule; without one only Done
/// counts, as before.
fn is_completed(mark: Mark, rule: Option<&DeedRule>) -> bool {
    match rule {
        Some(rule) => mark.is_complete(rule),
        None => mark == Mark::Done,
    }
}

fn notification_id(source: WerdyDay, target: &Target) -> String {
    let (year, month, day) = source.date_parts();
    let key = match target {
        Target::Slot(slot) => format!("slot:{}", slot.0),
        Target::Deed(id) => format!("deed:{}", id.0),
        Target::Streak => "streak".to_owned(),
    };
    format!("{year:04}-{month:02}-{day:02}:{key}")
}
struct Calendar<'a, F> {
    settings: &'a Settings,
    offset_at: &'a F,
}

impl<F: Fn(WerdyDay, u16) -> i32> Calendar<'_, F> {
    fn method(&self) -> Method {
        self.settings.prayer_method.into()
    }

    fn prayer(&self, day: WerdyDay, prayer: werdy_core::Prayer) -> Result<u16, Error> {
        let midnight_offset = (self.offset_at)(day, 0);
        let first = self.prayer_at_offset(day, prayer, midnight_offset)?;
        let actual_offset = (self.offset_at)(day, first);
        if actual_offset == midnight_offset {
            return Ok(first);
        }
        self.prayer_at_offset(day, prayer, actual_offset)
    }

    fn prayer_at_offset(
        &self,
        day: WerdyDay,
        prayer: werdy_core::Prayer,
        offset: i32,
    ) -> Result<u16, Error> {
        use werdy_core::Prayer;
        let location = self
            .settings
            .location
            .as_ref()
            .ok_or_else(|| Error::InvalidSlotRule(prayer.slot()))?;
        let (latitude, longitude) = location.coordinates();
        let place = Place::new(latitude, longitude, offset)?;
        let date = calendar_date(day)?;
        let time = match prayer {
            Prayer::Fajr => werdy_calendar::fajr(date, place, self.method()),
            Prayer::Dhuhr => werdy_calendar::dhuhr(date, place),
            Prayer::Asr => werdy_calendar::asr(date, place, AsrSchool::default()),
            Prayer::Maghrib => werdy_calendar::maghrib(date, place),
            Prayer::Isha => {
                let hijri = day.hijri(self.settings.calendar.offset_on(day))?;
                if hijri.is_ramadan() {
                    werdy_calendar::isha_in_ramadan(date, place, self.method())
                } else {
                    werdy_calendar::isha(date, place, self.method())
                }
            }
        }?;
        Ok(time.minutes_since_midnight())
    }

    fn werdy_day(&self, date: WerdyDay, minute: u16) -> Result<WerdyDay, Error> {
        if self.settings.location.is_none() {
            return Ok(date);
        }
        let fajr = match self.prayer(date, werdy_core::Prayer::Fajr) {
            Ok(fajr) => fajr,
            Err(Error::Calendar(werdy_calendar::Error::FajrDoesNotOccur)) => return Ok(date),
            Err(error) => return Err(error),
        };
        if minute < fajr {
            Ok(date.previous()?)
        } else {
            Ok(date)
        }
    }
}

fn calendar_date(day: WerdyDay) -> Result<Date, Error> {
    let (year, month, date) = day.date_parts();
    let year = u16::try_from(year).map_err(|_| werdy_calendar::Error::InvalidDate)?;
    Ok(Date::new(year, month, date)?)
}
