use std::collections::{BTreeMap, BTreeSet};

use crate::{Amount, CalendarSettings, Error, HijriRange, MarkEntry, Weekday, WerdyDay};

const ALL_WEEKDAYS: [Weekday; 7] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
    Weekday::Sunday,
];

/// Rule that says which calendar days a deed is due.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
pub enum Schedule {
    /// Due every day.
    EveryDay,
    /// Due on the listed weekdays.
    Weekdays(BTreeSet<Weekday>),
    /// Due on the Hijri days of this range.
    Hijri(HijriRange),
    /// Due on one day of each Saturday to Friday week: the first day it has a
    /// mark, or Friday when the week has none (decision 0047).
    OnceAWeek,
    /// Due only on a day it has a mark. Unmarked, it is never Missed (decision 0047).
    WhenItComesUp,
}

impl Schedule {
    /// Removes one weekday from a daily or weekday schedule if another due day remains.
    /// Returns `None` when removing the weekday would leave the schedule unchanged or empty.
    pub fn without_weekday(&self, weekday: Weekday) -> Option<Self> {
        let mut days: BTreeSet<_> = match self {
            Self::EveryDay => ALL_WEEKDAYS.into(),
            Self::Weekdays(days) if days.len() > 1 && days.contains(&weekday) => days.clone(),
            _ => return None,
        };
        days.remove(&weekday);
        Some(Self::Weekdays(days))
    }

    /// Says whether a calendar schedule includes this day under the owner's
    /// calendar settings. A schedule whose due day follows the owner's marks,
    /// such as once a week, includes no day here; `Deed::status_on` decides it.
    fn includes(&self, day: WerdyDay, calendar: &CalendarSettings) -> bool {
        match self {
            Self::EveryDay => true,
            Self::Weekdays(weekdays) => weekdays.contains(&day.weekday()),
            Self::Hijri(range) => day
                .hijri(calendar.offset_on(day))
                .is_ok_and(|date| range.contains(date)),
            Self::OnceAWeek | Self::WhenItComesUp => false,
        }
    }
}

/// Marks keyed by deed and werdy day.
pub type Marks = BTreeMap<(DeedId, WerdyDay), MarkEntry>;

/// How a deed stands on one werdy day.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DayStatus {
    /// Not on that day's sheet and not scored that day.
    NotDue,
    /// On the sheet and scored that day. Left unmarked, the finished day counts it as Missed.
    Due,
    /// A once a week deed with no mark yet this week, on a day before Friday.
    /// It is on the sheet and open, but it is not scored that day and is never Missed.
    OpenThisWeek,
    /// A when it comes up deed with no mark that day. It is on the sheet, but
    /// it is not scored, not open in today's line, and never Missed.
    IfItComesUp,
}

impl DayStatus {
    /// Says whether the deed shows on that day's sheet.
    pub fn is_on_sheet(self) -> bool {
        self != Self::NotDue
    }

    /// Says whether the owner is expected to mark the deed that day, so an
    /// unmarked one is open in today's line and in its section's count.
    pub fn is_expected(self) -> bool {
        matches!(self, Self::Due | Self::OpenThisWeek)
    }
}

/// Stable identity for a deed.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct DeedId(pub u64);

/// Key for a category stored as deed data.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct CategoryKey(pub String);

impl CategoryKey {
    /// Creates a category key from stored text.
    pub fn new(key: &str) -> Self {
        Self(key.to_owned())
    }
}

/// Key for a time slot stored as deed data, such as `fajr` or `any_time`.
/// The order of slots on the sheet is data too, given by the caller.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct SlotKey(pub String);

impl SlotKey {
    /// Creates a time slot key from stored text.
    pub fn new(key: &str) -> Self {
        Self(key.to_owned())
    }
}

/// Positive daily amount with a short unit key, not translated UI text.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "crate::stored::TargetData"))]
pub struct Target {
    amount: Amount,
    unit: String,
}

impl Target {
    /// Creates a target with a positive amount and a nonempty unit key.
    pub fn new(amount: impl Into<Amount>, unit: &str) -> Result<Self, Error> {
        let amount = amount.into();
        if amount == Amount::ZERO {
            return Err(Error::InvalidTargetAmount);
        }
        if unit.is_empty() {
            return Err(Error::EmptyTargetUnit);
        }
        Ok(Self {
            amount,
            unit: unit.to_owned(),
        })
    }

    /// Returns the daily amount.
    pub fn amount(&self) -> Amount {
        self.amount
    }

    /// Returns the unit key for later Fluent lookup.
    pub fn unit(&self) -> &str {
        &self.unit
    }
}

/// Raises a target amount by one without overflow.
pub fn increase_target_amount(amount: Amount) -> Amount {
    amount.saturating_add(Amount::whole(1))
}

/// Lowers a target amount by one. An amount of one or less stays as it is.
pub fn decrease_target_amount(amount: Amount) -> Amount {
    if amount > Amount::whole(1) {
        amount.saturating_sub(Amount::whole(1))
    } else {
        amount
    }
}

/// Fields that may change for a deed.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DeedRule {
    /// Days when this deed is due.
    pub schedule: Schedule,
    /// Daily target, if this deed uses counts.
    pub target: Option<Target>,
    /// Category in force for this rule version.
    pub category: CategoryKey,
    /// Time slot in force for this rule version.
    pub slot: SlotKey,
}

impl DeedRule {
    /// This rule with each field that differs between `before` and `after`
    /// taken from `after`. The other fields keep this rule's value.
    pub fn with_changes(&self, before: &Self, after: &Self) -> Self {
        fn pick<T: Clone + PartialEq>(own: &T, before: &T, after: &T) -> T {
            if before == after { own } else { after }.clone()
        }
        Self {
            schedule: pick(&self.schedule, &before.schedule, &after.schedule),
            target: pick(&self.target, &before.target, &after.target),
            category: pick(&self.category, &before.category, &after.category),
            slot: pick(&self.slot, &before.slot, &after.slot),
        }
    }

    /// This rule with an editor's change from `before` to `after` put on it.
    /// Like `with_changes`, except that when all three schedules are sets of
    /// weekdays, only the days the edit added or removed change. A day that
    /// another change added or removed meanwhile, such as the Friday upgrade,
    /// stays as that change left it (#526). A result with no day left can not
    /// be saved, so the edit's own schedule wins then, as it does for a
    /// schedule that is not a set of weekdays.
    pub fn with_edit(&self, before: &Self, after: &Self) -> Self {
        let mut edited = self.with_changes(before, after);
        if self.schedule != before.schedule
            && before.schedule != after.schedule
            && let Some(schedule) =
                merged_weekdays(&self.schedule, &before.schedule, &after.schedule)
        {
            edited.schedule = schedule;
        }
        edited
    }
}

/// The days of a schedule that is a set of weekdays.
fn weekday_set(schedule: &Schedule) -> Option<BTreeSet<Weekday>> {
    match schedule {
        Schedule::EveryDay => Some(ALL_WEEKDAYS.into()),
        Schedule::Weekdays(days) => Some(days.clone()),
        _ => None,
    }
}

/// `own` with the days added from `before` to `after` and without the days
/// removed. `None` when a schedule is not a set of weekdays or no day is left.
fn merged_weekdays(own: &Schedule, before: &Schedule, after: &Schedule) -> Option<Schedule> {
    let (own, before, after) = (weekday_set(own)?, weekday_set(before)?, weekday_set(after)?);
    let removed: BTreeSet<Weekday> = before.difference(&after).copied().collect();
    let added = after.difference(&before);
    schedule_of(own.difference(&removed).chain(added).copied().collect())
}

/// The schedule for a set of weekdays. `None` for an empty set, which can not
/// be saved.
fn schedule_of(days: BTreeSet<Weekday>) -> Option<Schedule> {
    if days.is_empty() {
        None
    } else if days.len() == ALL_WEEKDAYS.len() {
        Some(Schedule::EveryDay)
    } else {
        Some(Schedule::Weekdays(days))
    }
}

/// The weekdays an edit of a rule added to or removed from its schedule, kept
/// while later rules are rewritten.
struct MovedDays {
    /// The days the edited rule had before the edit.
    current: BTreeSet<Weekday>,
    /// The days still carried forward.
    moved: BTreeSet<Weekday>,
}

impl MovedDays {
    /// `None` when a schedule is not a set of weekdays, so the schedule counts
    /// as one field.
    fn between(current: &Schedule, edited: &Schedule) -> Option<Self> {
        let current = weekday_set(current)?;
        let moved = current
            .symmetric_difference(&weekday_set(edited)?)
            .copied()
            .collect();
        Some(Self { current, moved })
    }

    /// A later rule's schedule with the carried days moved on it. A day the
    /// rule set for itself stops carrying from here on, and another kind of
    /// schedule ends the carry. A rule with no day left keeps its schedule.
    fn carry_to(&mut self, later: &Schedule) -> Schedule {
        let Some(days) = weekday_set(later) else {
            self.moved.clear();
            return later.clone();
        };
        self.moved
            .retain(|day| days.contains(day) == self.current.contains(day));
        if self.moved.is_empty() {
            return later.clone();
        }
        schedule_of(days.symmetric_difference(&self.moved).copied().collect())
            .unwrap_or_else(|| later.clone())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct RuleVersion {
    pub(crate) from_day: WerdyDay,
    pub(crate) rule: DeedRule,
}

/// Deed with dated rules and optional archive day.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(try_from = "crate::stored::DeedData"))]
pub struct Deed {
    /// Stable deed identity.
    pub id: DeedId,
    pub(crate) first_rule: RuleVersion,
    pub(crate) later_rules: Vec<RuleVersion>,
    pub(crate) archived_from: Option<WerdyDay>,
    pub(crate) past_archives: Vec<(WerdyDay, WerdyDay)>,
}

impl Deed {
    /// Merges dated rule edits into a copy, keeping other dates and archive periods.
    /// Returns `None` for an edit before creation. The last edit on a date wins.
    pub fn with_rule_edits(
        &self,
        edits: impl IntoIterator<Item = (WerdyDay, DeedRule)>,
    ) -> Option<Self> {
        let mut revised = self.clone();
        for (day, rule) in edits {
            if day < revised.created_on() {
                return None;
            }
            if day == revised.created_on() {
                revised.first_rule.rule = rule;
                continue;
            }
            let rules = &mut revised.later_rules;
            match rules.binary_search_by_key(&day, |version| version.from_day) {
                Ok(index) => rules[index].rule = rule,
                Err(index) => rules.insert(
                    index,
                    RuleVersion {
                        from_day: day,
                        rule,
                    },
                ),
            }
        }
        Some(revised)
    }

    /// Puts an edit that turned `before` into `after` onto this deed from
    /// `day`, changing only the fields that edit changed. A later rule takes
    /// a changed field while it still holds the value this deed had on `day`.
    /// Weekdays are taken one by one, so a rule that already dropped Friday
    /// still takes a removed Tuesday (#567). Later rules are never removed.
    /// Returns `None` for an edit before creation.
    pub fn with_field_edit(
        &self,
        day: WerdyDay,
        before: &DeedRule,
        after: &DeedRule,
    ) -> Option<Self> {
        let current = self.rule_on(day)?;
        let edited = current.with_edit(before, after);
        if edited == *current {
            return Some(self.clone());
        }
        let mut carried = edited.clone();
        let mut days = MovedDays::between(&current.schedule, &edited.schedule);
        let later = self
            .rule_versions()
            .filter(|(from, _)| *from > day)
            .map(|(from, rule)| {
                // A field this rule set for itself stops carrying from here on.
                carried = carried.with_changes(rule, current);
                let mut next = rule.with_changes(current, &carried);
                if let Some(days) = &mut days {
                    next.schedule = days.carry_to(&rule.schedule);
                }
                (from, next)
            });
        self.with_rule_edits(std::iter::once((day, edited)).chain(later))
    }

    /// Dated rules in ascending day order, for lossless sync and export.
    pub fn rule_versions(&self) -> impl Iterator<Item = (WerdyDay, &DeedRule)> {
        std::iter::once(&self.first_rule)
            .chain(&self.later_rules)
            .map(|version| (version.from_day, &version.rule))
    }

    /// Closed archive periods. The end day is active again.
    pub fn past_archives(&self) -> &[(WerdyDay, WerdyDay)] {
        &self.past_archives
    }

    /// Creates a deed with its first rule from its creation day.
    pub fn new(id: DeedId, created_on: WerdyDay, rule: DeedRule) -> Self {
        Self {
            id,
            first_rule: RuleVersion {
                from_day: created_on,
                rule,
            },
            later_rules: Vec::new(),
            archived_from: None,
            past_archives: Vec::new(),
        }
    }

    /// Returns the werdy day this deed was created.
    pub fn created_on(&self) -> WerdyDay {
        self.first_rule.from_day
    }

    /// Returns the day archiving starts, if any.
    pub fn archived_from(&self) -> Option<WerdyDay> {
        self.archived_from
    }

    /// Says whether an archive period covers this day.
    pub fn is_archived_on(&self, day: WerdyDay) -> bool {
        self.archived_from.is_some_and(|archived| day >= archived)
            || self
                .past_archives
                .iter()
                .any(|(start, end)| *start <= day && day < *end)
    }

    /// Says whether the deed has an active day on or after this day, counting
    /// from its creation day if that is later. An open archive covers every
    /// day from its start, but a past archive ends, so a deed inside one is
    /// active again from its end day.
    pub fn is_active_on_or_after(&self, day: WerdyDay) -> bool {
        let mut day = day.max(self.created_on());
        loop {
            if self.archived_from.is_some_and(|archived| day >= archived) {
                return false;
            }
            // Each step moves strictly forward, since a span covers the day
            // only when it ends after it.
            match self
                .past_archives
                .iter()
                .find(|(start, end)| *start <= day && day < *end)
            {
                Some((_, end)) => day = *end,
                None => return true,
            }
        }
    }

    /// Changes the rule from this day onward. Replaces an edit on the same day.
    /// Errors if the day precedes creation or the latest rule.
    pub fn change_rule(&mut self, from_day: WerdyDay, rule: DeedRule) -> Result<(), Error> {
        if from_day < self.created_on() {
            return Err(Error::RuleBeforeCreation);
        }
        let latest_day = self
            .later_rules
            .last()
            .map_or(self.created_on(), |version| version.from_day);
        if from_day < latest_day {
            return Err(Error::RuleBeforeLatest);
        }
        if from_day == latest_day {
            self.replace_latest_rule(rule);
        } else {
            self.later_rules.push(RuleVersion { from_day, rule });
        }
        Ok(())
    }

    fn replace_latest_rule(&mut self, rule: DeedRule) {
        if let Some(latest) = self.later_rules.last_mut() {
            latest.rule = rule;
        } else {
            self.first_rule.rule = rule;
        }
    }

    /// Stops this deed being due from this day.
    /// Errors before creation or if the deed is already archived.
    pub fn archive(&mut self, from_day: WerdyDay) -> Result<(), Error> {
        if from_day < self.created_on() {
            return Err(Error::ArchiveBeforeCreation);
        }
        if self.archived_from.is_some() {
            return Err(Error::AlreadyArchived);
        }
        if self
            .past_archives
            .last()
            .is_some_and(|(_, end)| from_day < *end)
        {
            return Err(Error::ArchiveBeforeCreation);
        }
        self.archived_from = Some(from_day);
        Ok(())
    }

    /// Ends an archive period today. Earlier days keep their due status.
    pub fn restore(&mut self, from_day: WerdyDay) -> Result<(), Error> {
        let start = self.archived_from.ok_or(Error::NotArchived)?;
        if from_day < start {
            return Err(Error::RestoreBeforeArchive);
        }
        if from_day > start {
            self.past_archives.push((start, from_day));
        }
        self.archived_from = None;
        Ok(())
    }

    /// Leaves the untouched days of a late sign up window out of every
    /// statistic. The window runs from this deed's creation day up to, but not
    /// including, `window_end`, the sign up day. Each run of days in it with
    /// no day in `filled` becomes a closed archive period, so it is not due
    /// and never Missed, exactly like a day before creation. A filled day is
    /// due as usual. Archive periods that start on or after `window_end` are
    /// the owner's own and stay as they are. Calling it again with a new
    /// `filled` set rebuilds the window, so a day whose marks are all cleared
    /// drops out again.
    pub fn leave_out_unfilled_days(&mut self, window_end: WerdyDay, filled: &BTreeSet<WerdyDay>) {
        let open_in_window = self.archived_from.is_some_and(|start| start < window_end);
        if open_in_window {
            // Only the owner can archive, and only from the sign up day on.
            return;
        }
        let mut periods = Vec::new();
        let mut run_start = None;
        let mut day = self.created_on();
        while day < window_end {
            match (filled.contains(&day), run_start) {
                (false, None) => run_start = Some(day),
                (true, Some(start)) => {
                    periods.push((start, day));
                    run_start = None;
                }
                _ => {}
            }
            let Ok(next) = day.next() else { break };
            day = next;
        }
        if let Some(start) = run_start {
            periods.push((start, window_end.max(start)));
        }
        periods.retain(|(start, end)| start < end);
        periods.extend(
            self.past_archives
                .iter()
                .copied()
                .filter(|(start, _)| *start >= window_end),
        );
        self.past_archives = periods;
    }

    /// A copy that starts on `window_start`, for a deed added after sign up
    /// that joins the late sign up window. The finished days from
    /// `window_end` up to the day it was added stay out, since they were
    /// already scored without it (0020). Pauses and an archive the owner
    /// made after it was added stay as they are: an account set up before
    /// the window existed joins deeds it has used for weeks (2026-12-16).
    /// `None` when the deed already starts before `window_end`.
    pub fn joined_to_window(&self, window_start: WerdyDay, window_end: WerdyDay) -> Option<Self> {
        let added_on = self.created_on();
        if added_on < window_end || window_start >= window_end {
            return None;
        }
        let mut joined = self.clone();
        joined.first_rule.from_day = window_start;
        if window_end < added_on {
            joined.past_archives.insert(0, (window_end, added_on));
        }
        Some(joined)
    }

    /// Reopens the days in this deed's past periods on which `other` was
    /// active. Two copies of one deed that sync merges into this one keep
    /// every day either copy counted, so a gap that only one copy had never
    /// hides the other copy's history.
    pub fn reopen_days_active_in(&mut self, other: &Deed) {
        let mut periods = Vec::new();
        for &(start, end) in &self.past_archives {
            let mut run_start = None;
            let mut day = start;
            while day < end {
                let other_active = day >= other.created_on() && !other.is_archived_on(day);
                match (other_active, run_start) {
                    (false, None) => run_start = Some(day),
                    (true, Some(from)) => {
                        periods.push((from, day));
                        run_start = None;
                    }
                    _ => {}
                }
                let Ok(next) = day.next() else { break };
                day = next;
            }
            if let Some(from) = run_start {
                periods.push((from, end));
            }
        }
        self.past_archives = periods;
    }

    /// A copy with the late sign up window open, for showing that window's
    /// sheet before any of its days is filled. Never use it for scores.
    pub fn with_window_open(&self, window_end: WerdyDay) -> Self {
        let mut open = self.clone();
        open.past_archives.retain(|(start, _)| *start >= window_end);
        open
    }

    /// Returns the rule in force on this day, if the deed existed.
    pub fn rule_on(&self, day: WerdyDay) -> Option<&DeedRule> {
        if day < self.created_on() {
            return None;
        }
        self.later_rules
            .iter()
            .rev()
            .find(|version| version.from_day <= day)
            .map(|version| &version.rule)
            .or(Some(&self.first_rule.rule))
    }

    /// Says whether this deed is due on this day under the owner's calendar
    /// settings. Marks matter for a once a week deed, whose due day is the
    /// first day it is marked that week.
    pub fn is_due_on(&self, day: WerdyDay, calendar: &CalendarSettings, marks: &Marks) -> bool {
        self.status_on(day, calendar, marks) == DayStatus::Due
    }

    /// Says how this deed stands on this day: due, open this week, or not due.
    pub fn status_on(
        &self,
        day: WerdyDay,
        calendar: &CalendarSettings,
        marks: &Marks,
    ) -> DayStatus {
        let Some(rule) = self.active_rule_on(day) else {
            return DayStatus::NotDue;
        };
        match &rule.schedule {
            Schedule::OnceAWeek => self.weekly_status_on(day, marks),
            Schedule::WhenItComesUp if marks.contains_key(&(self.id, day)) => DayStatus::Due,
            Schedule::WhenItComesUp => DayStatus::IfItComesUp,
            schedule if schedule.includes(day, calendar) => DayStatus::Due,
            _ => DayStatus::NotDue,
        }
    }

    /// Returns the rule if the deed is due on this day.
    pub(crate) fn due_rule_on(
        &self,
        day: WerdyDay,
        calendar: &CalendarSettings,
        marks: &Marks,
    ) -> Option<&DeedRule> {
        self.sheet_rule_on(day, calendar, marks)
            .filter(|(_, status)| *status == DayStatus::Due)
            .map(|(rule, _)| rule)
    }

    /// Returns the rule and status if the deed shows on this day's sheet.
    pub(crate) fn sheet_rule_on(
        &self,
        day: WerdyDay,
        calendar: &CalendarSettings,
        marks: &Marks,
    ) -> Option<(&DeedRule, DayStatus)> {
        let status = self.status_on(day, calendar, marks);
        if !status.is_on_sheet() {
            return None;
        }
        self.rule_on(day).map(|rule| (rule, status))
    }

    fn active_rule_on(&self, day: WerdyDay) -> Option<&DeedRule> {
        if self.is_archived_on(day) {
            return None;
        }
        self.rule_on(day)
    }

    /// The week's due day is the first day with a mark while the deed was once
    /// a week and active, or Friday when there is none.
    fn weekly_status_on(&self, day: WerdyDay, marks: &Marks) -> DayStatus {
        let since_saturday = day.days_since_saturday();
        let first_marked = (0..7)
            .filter_map(|offset| day.checked_add_days(offset - since_saturday))
            .find(|week_day| {
                marks.contains_key(&(self.id, *week_day))
                    && self
                        .active_rule_on(*week_day)
                        .is_some_and(|rule| rule.schedule == Schedule::OnceAWeek)
            });
        match first_marked {
            Some(due_day) if due_day == day => DayStatus::Due,
            Some(_) => DayStatus::NotDue,
            None if since_saturday == 6 => DayStatus::Due,
            None => DayStatus::OpenThisWeek,
        }
    }
}

/// Removes a deed and all its marks from caller owned collections.
pub fn delete_deed(
    deeds: &mut Vec<Deed>,
    marks: &mut BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    id: DeedId,
) {
    deeds.retain(|deed| deed.id != id);
    marks.retain(|(deed_id, _), _| *deed_id != id);
}

/// Number of deeds active on this day, including deeds not due today.
pub fn active_deed_count(deeds: &[Deed], day: WerdyDay) -> usize {
    deeds
        .iter()
        .filter(|deed| deed.created_on() <= day && !deed.is_archived_on(day))
        .count()
}

/// Number of deeds archived on this day.
pub fn archived_deed_count(deeds: &[Deed], day: WerdyDay) -> usize {
    deeds.iter().filter(|deed| deed.is_archived_on(day)).count()
}
