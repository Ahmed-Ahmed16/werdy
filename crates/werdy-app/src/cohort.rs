//! Cohorts for the Support screens (decision 0053): the data the screens
//! read and write, and the numbers they show.
//!
//! The screens only know the `CohortSource` trait. The demo uses
//! `FakeCohorts`; the Supabase backed source plugs in behind the same trait.
//! Every number comes from a pure function in `werdy-core` (golden rule 2).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::{Arc, Weak};

use werdy_core::{
    Amount, Band, CalendarSettings, CategoryKey, DeedId, DeedRule, Error, FlagSettings, FlagState,
    Mark, PrayerPeriod, Report, Schedule, Score, ScoreBands, SeriesEntry, SlotKey, Target, Weekday,
    WerdyDay, build_report, flag_progress, pooled_score, prayers_score, sunnah_score,
};
use werdy_store::{DeedName, OwnerData};
use werdy_sync::CohortFlagContext;

use crate::starter::{fard_prayer_sources, sunnah_sources};

/// A cohort a Support person follows.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CohortInfo {
    pub id: String,
    pub name: String,
}

/// One student and what a Support person may read of them.
#[derive(Clone, Debug, PartialEq)]
pub struct StudentInfo {
    pub id: String,
    pub name: String,
    pub cohort: String,
    /// Shared with the source, so a list of students copies no history.
    pub records: Arc<OwnerData>,
    /// Deeds a Support person added. The student can not change them.
    pub support_deeds: BTreeSet<DeedId>,
}

/// Who a new deed is for.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DeedScope {
    /// Every student of the cohort, each with their own copy.
    Cohort(String),
    /// One student.
    Student(String),
}

/// A deed a Support person adds.
#[derive(Clone, Debug, PartialEq)]
pub struct NewDeed {
    pub name: DeedName,
    pub rule: DeedRule,
    /// The catalog key when it comes from a starter deed.
    pub starter_key: Option<String>,
}

/// What a Support person filled in on the "deed with the name and schedule
/// you want" form, before it becomes a [`NewDeed`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CustomDeedDraft {
    pub name: String,
    /// `None` for every day; otherwise the days it is due.
    pub weekdays: Option<BTreeSet<Weekday>>,
    /// The daily count goal and its unit key, when the deed counts.
    pub goal: Option<(Amount, String)>,
}

/// Why the custom deed form can not add its deed yet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CustomDeedError {
    EmptyName,
    NoWeekday,
    InvalidGoal,
}

impl CustomDeedDraft {
    /// The deed to add: any time, in the "other" category, with the chosen
    /// days and count goal.
    pub fn deed(&self) -> Result<NewDeed, CustomDeedError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(CustomDeedError::EmptyName);
        }
        let schedule = match &self.weekdays {
            None => Schedule::EveryDay,
            Some(days) if days.is_empty() => return Err(CustomDeedError::NoWeekday),
            Some(days) => Schedule::Weekdays(days.clone()),
        };
        let target = self
            .goal
            .as_ref()
            .map(|(amount, unit)| Target::new(*amount, unit))
            .transpose()
            .map_err(|_| CustomDeedError::InvalidGoal)?;
        Ok(NewDeed {
            name: DeedName::Text(name.to_owned()),
            rule: DeedRule {
                schedule,
                target,
                category: CategoryKey::new("other"),
                slot: SlotKey::new("any_time"),
            },
            starter_key: None,
        })
    }
}

/// Why a Support change did not happen.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CohortError {
    Unavailable,
    UnknownStudent,
    UnknownDeed,
    EmptyName,
    /// A targeted student already tracks this starter deed, so a second copy
    /// would count twice.
    AlreadyTracked,
    Day(Error),
}

/// Whether the student has a deed from this starter key that is not archived
/// on `day`. A ready pick is refused then, so the deed counts once.
pub fn tracks_starter(records: &OwnerData, key: &str, day: WerdyDay) -> bool {
    records.deeds.iter().any(|deed| {
        deed.created_on() <= day
            && !deed.is_archived_on(day)
            && records.setup.starter_keys.get(&deed.id).map(String::as_str) == Some(key)
    })
}

/// The data seam between the Support screens and wherever cohorts live.
///
/// A Support person never writes marks and never hard deletes (decision
/// 0053), so this trait has no method for either.
pub trait CohortSource {
    /// Cohorts this person follows. Empty means no Support tab.
    fn cohorts(&self) -> Vec<CohortInfo>;
    fn students(&self, cohort: &str) -> Vec<StudentInfo>;
    /// How many students `students` returns, without building the list.
    fn student_count(&self, cohort: &str) -> usize {
        self.students(cohort).len()
    }
    /// Adds a deed. Returns how many current students are targeted.
    fn add_deed(
        &mut self,
        scope: &DeedScope,
        deed: NewDeed,
        today: WerdyDay,
    ) -> Result<usize, CohortError>;
    fn rename_deed(&mut self, student: &str, deed: DeedId, name: &str) -> Result<(), CohortError>;
    /// Archives a deed from this day on. Past scores never move (0020).
    fn archive_deed(
        &mut self,
        student: &str,
        deed: DeedId,
        today: WerdyDay,
    ) -> Result<(), CohortError>;
    /// The deeds of the signed in person that a Support person added.
    fn locked_deeds(&self, own: &OwnerData) -> BTreeSet<DeedId>;
    /// Day times a source holds by itself, without a server. Only the demo
    /// does: a live cohort reads them from its snapshot.
    fn demo_flag_context(&self) -> Option<CohortFlagContext> {
        None
    }
    /// The signed in person's own cohort, if a Support person follows them.
    fn my_cohort(&self) -> Option<String>;
    /// The ids of the mentors of that cohort. Empty when there is none.
    fn my_cohort_mentors(&self) -> Vec<String> {
        Vec::new()
    }
    /// Whether cohort data has loaded. A demo source is always loaded.
    fn loaded(&self) -> bool {
        true
    }
    /// The ids of every student in the cohorts I support, from the roster,
    /// whether or not their records have loaded.
    fn roster_ids(&self) -> Vec<String> {
        self.cohorts()
            .iter()
            .flat_map(|cohort| self.students(&cohort.id))
            .map(|student| student.id)
            .collect()
    }
}

/// How a prayer or a day looks in a block cell.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tone {
    Good,
    Mid,
    Low,
    /// Nothing was due.
    Empty,
}

impl Tone {
    pub fn of(percent: Option<u8>) -> Self {
        match percent.map(|value| ScoreBands::default().band(value)) {
            Some(Band::Good) => Self::Good,
            Some(Band::Mid) => Self::Mid,
            Some(Band::Low) => Self::Low,
            None => Self::Empty,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Good => "good",
            Self::Mid => "mid",
            Self::Low => "low",
            Self::Empty => "empty",
        }
    }
}

/// One prayer of the block: the percent over the period and a cell per day.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrayerLine {
    pub slot: SlotKey,
    pub percent: Option<u8>,
    pub cells: Vec<Option<u8>>,
}

/// The prayers card: five lines, their total, and the sunnah under it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PrayerBlock {
    pub lines: Vec<PrayerLine>,
    pub total: Option<u8>,
    pub sunnah: Option<u8>,
}

fn report_of(records: &OwnerData, period: PrayerPeriod, today: WerdyDay) -> Result<Report, Error> {
    build_report(
        &records.records(),
        period.report_period(),
        0,
        today,
        ScoreBands::default(),
    )
}

/// The prayers card for one student, or for a whole cohort when given many.
/// Many students are pooled: a student with more due prayers weighs more.
pub fn prayer_block(
    students: &[&OwnerData],
    period: PrayerPeriod,
    today: WerdyDay,
) -> Result<PrayerBlock, Error> {
    let days = period.days(today);
    let mut by_slot: BTreeMap<SlotKey, Vec<Vec<Score>>> = BTreeMap::new();
    let mut sunnah = Vec::new();
    for records in students {
        let report = report_of(records, period, today)?;
        let sources = fard_prayer_sources(records);
        let per_prayer = prayers_score(&report, &sources, &days)?.per_prayer;
        // Each day is scored once, then each prayer line takes its cell.
        let per_day = if per_prayer.is_empty() {
            Vec::new()
        } else {
            days.iter()
                .map(|day| Ok(prayers_score(&report, &sources, &[*day])?.per_prayer))
                .collect::<Result<Vec<_>, Error>>()?
        };
        for (slot, score) in per_prayer {
            let cells = by_slot
                .entry(slot.clone())
                .or_insert_with(|| vec![Vec::new(); days.len() + 1]);
            cells[days.len()].push(score);
            for (index, day_prayers) in per_day.iter().enumerate() {
                let day_score = day_prayers
                    .iter()
                    .find(|(key, _)| *key == slot)
                    .map(|(_, score)| *score);
                cells[index].extend(day_score);
            }
        }
        sunnah.push(sunnah_score(&report, &sunnah_sources(records), &days)?.total);
    }
    let mut lines = Vec::new();
    let mut totals = Vec::new();
    for slot in slot_day_order() {
        let Some(columns) = by_slot.get(&slot) else {
            continue;
        };
        let total = pooled_score(&columns[days.len()])?;
        totals.push(total);
        let mut cells = Vec::new();
        for column in &columns[..days.len()] {
            cells.push(pooled_score(column)?.percent);
        }
        lines.push(PrayerLine {
            slot,
            percent: total.percent,
            cells,
        });
    }
    Ok(PrayerBlock {
        lines,
        total: pooled_score(&totals)?.percent,
        sunnah: pooled_score(&sunnah)?.percent,
    })
}

fn slot_day_order() -> Vec<SlotKey> {
    crate::editor_data::catalog().map_or_else(
        |_| Vec::new(),
        |catalog| {
            catalog
                .fard_prayers
                .iter()
                .map(|prayer| SlotKey::new(&prayer.slot))
                .collect()
        },
    )
}

/// One student on the cohort dashboard.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StudentRow {
    pub id: String,
    pub name: String,
    /// Yesterday's five prayers, in day order.
    pub yesterday: Vec<(SlotKey, Tone)>,
    pub prayers: Option<u8>,
    pub sunnah: Option<u8>,
    /// All deeds over the last week.
    pub week: Score,
    pub logged_yesterday: bool,
    pub flag: FlagState,
    pub under_logged_days: u64,
    pub run_may_continue: bool,
}

pub fn student_row(student: &StudentInfo, today: WerdyDay) -> Result<StudentRow, Error> {
    let block = prayer_block(&[&*student.records], PrayerPeriod::Yesterday, today)?;
    let week = report_of(&student.records, PrayerPeriod::Week, today)?;
    let yesterday = today.previous().ok();
    Ok(StudentRow {
        id: student.id.clone(),
        name: student.name.clone(),
        yesterday: block
            .lines
            .into_iter()
            .map(|line| (line.slot, Tone::of(line.cells.first().copied().flatten())))
            .collect(),
        prayers: block.total,
        sunnah: block.sunnah,
        week: week.overall,
        logged_yesterday: student
            .records
            .marks
            .keys()
            .any(|(_, day)| Some(*day) == yesterday),
        flag: FlagState::Unknown,
        under_logged_days: 0,
        run_may_continue: false,
    })
}

pub fn dashboard_rows(
    students: &[StudentInfo],
    today: WerdyDay,
    context: Option<&CohortFlagContext>,
) -> Vec<StudentRow> {
    let mut rows: Vec<_> = students
        .iter()
        .filter_map(|student| match dashboard_row(student, today, context) {
            Ok(row) => Some(row),
            Err(error) => {
                // The dashboard lists this student with an error instead
                // (students_without_rows); the cause goes to the log.
                dioxus::prelude::warn!("Could not build a dashboard row: {error}");
                None
            }
        })
        .collect();
    rows.sort_by(|left, right| {
        (left.flag != FlagState::Flagged, &left.name, &left.id).cmp(&(
            right.flag != FlagState::Flagged,
            &right.name,
            &right.id,
        ))
    });
    rows
}

/// Students the dashboard has no row for, because building it failed, as
/// (id, name) in the order given. The dashboard lists them with an error, so
/// nobody silently drops off the list.
pub fn students_without_rows(
    students: &[StudentInfo],
    rows: &[StudentRow],
) -> Vec<(String, String)> {
    let shown: std::collections::BTreeSet<&str> = rows.iter().map(|row| row.id.as_str()).collect();
    students
        .iter()
        .filter(|student| !shown.contains(student.id.as_str()))
        .map(|student| (student.id.clone(), student.name.clone()))
        .collect()
}

fn dashboard_row(
    student: &StudentInfo,
    today: WerdyDay,
    context: Option<&CohortFlagContext>,
) -> Result<StudentRow, Error> {
    let mut row = student_row(student, today)?;
    let progress = context.and_then(|context| {
        let settings =
            FlagSettings::new(context.under_logged_percent, context.flag_run_days).ok()?;
        flag_progress(
            &student.records.records(),
            context.plans.get(&student.id),
            settings,
            context.now_ms,
        )
        .ok()
    });
    if let Some(progress) = progress {
        row.flag = progress.state;
        row.under_logged_days = progress.under_logged_days;
        row.run_may_continue = progress.run_may_continue;
    }
    Ok(row)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CohortSummary {
    pub students: usize,
    pub weekly_average: Option<u8>,
    pub needs_attention: usize,
    pub logged_yesterday: usize,
}

pub fn cohort_summary(rows: &[StudentRow]) -> Result<CohortSummary, Error> {
    let scores: Vec<_> = rows.iter().map(|row| row.week).collect();
    Ok(CohortSummary {
        students: rows.len(),
        weekly_average: pooled_score(&scores)?.percent,
        needs_attention: rows
            .iter()
            .filter(|row| Tone::of(row.week.percent) == Tone::Low)
            .count(),
        logged_yesterday: rows.iter().filter(|row| row.logged_yesterday).count(),
    })
}

/// A value computed from a list of students, kept between renders. It is
/// computed again only when the data version, the day, the extra key (such as
/// the period) or a student's records change, so a render that changes
/// nothing it depends on scores no one again.
pub struct StudentsMemo<E, T> {
    kept: Option<(StudentsKey, E, Rc<T>)>,
}

impl<E, T> Default for StudentsMemo<E, T> {
    fn default() -> Self {
        Self { kept: None }
    }
}

/// The dashboard rows of one cohort.
pub type RowsMemo = StudentsMemo<(), Vec<StudentRow>>;
/// The cohort prayers card for one period.
pub type BlockMemo = StudentsMemo<PrayerPeriod, Option<PrayerBlock>>;

struct StudentsKey {
    version: u32,
    today: WerdyDay,
    /// Each student's id, name and records, in order. The weak link holds the
    /// records' place in memory, so a changed copy never looks like the old
    /// one, while the old records themselves can be freed.
    students: Vec<(String, String, Weak<OwnerData>)>,
}

impl StudentsKey {
    fn new(version: u32, today: WerdyDay, students: &[StudentInfo]) -> Self {
        Self {
            version,
            today,
            students: students
                .iter()
                .map(|student| {
                    (
                        student.id.clone(),
                        student.name.clone(),
                        Arc::downgrade(&student.records),
                    )
                })
                .collect(),
        }
    }

    fn matches(&self, version: u32, today: WerdyDay, students: &[StudentInfo]) -> bool {
        self.version == version
            && self.today == today
            && self.students.len() == students.len()
            && self
                .students
                .iter()
                .zip(students)
                .all(|((id, name, records), student)| {
                    *id == student.id
                        && *name == student.name
                        && std::ptr::eq(records.as_ptr(), Arc::as_ptr(&student.records))
                })
    }
}

impl<E: PartialEq, T> StudentsMemo<E, T> {
    /// The value for these students, computed by `build` only when the kept
    /// value is for other data.
    pub fn get(
        &mut self,
        version: u32,
        today: WerdyDay,
        extra: E,
        students: &[StudentInfo],
        build: impl FnOnce() -> T,
    ) -> Rc<T> {
        if let Some((key, kept_extra, value)) = &self.kept
            && *kept_extra == extra
            && key.matches(version, today, students)
        {
            return Rc::clone(value);
        }
        let value = Rc::new(build());
        self.kept = Some((
            StudentsKey::new(version, today, students),
            extra,
            Rc::clone(&value),
        ));
        value
    }
}

/// A day of the month calendar on a student's page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CalendarDay {
    pub day: WerdyDay,
    pub percent: Option<u8>,
    /// The day has a note, so a missing score is not a silent day.
    pub noted: bool,
}

/// The last thirty finished days with their percent, oldest first, and the
/// average of the thirty.
pub fn month_calendar(
    records: &OwnerData,
    today: WerdyDay,
) -> Result<(Vec<CalendarDay>, Option<u8>), Error> {
    let report = report_of(records, PrayerPeriod::Month, today)?;
    let days = report
        .series
        .iter()
        .filter_map(|entry| match entry {
            SeriesEntry::Day { day, score, .. } => Some(CalendarDay {
                day: *day,
                percent: score.percent,
                noted: report.noted_days.contains(day),
            }),
            SeriesEntry::Month { .. } => None,
        })
        .collect();
    Ok((days, report.overall.percent))
}

/// How a deed went on one day, drawn read only for a Support person.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkKind {
    Done,
    Partial,
    Missed,
    /// No mark yet. Marks are the student's alone.
    Open,
}

/// A deed due on one day with its mark.
#[derive(Clone, Debug, PartialEq)]
pub struct DeedRow {
    pub id: DeedId,
    pub name: DeedName,
    pub mark: MarkKind,
    /// A Support person added it.
    pub by_support: bool,
    /// A prayer or its sunnah: these list first.
    pub prayer: bool,
}

/// The deeds due on `day`, prayers and sunnah first, then by sheet place.
pub fn deed_rows(student: &StudentInfo, day: WerdyDay) -> Vec<DeedRow> {
    let records = &student.records;
    let calendar: CalendarSettings = records.settings.calendar.clone();
    let prayer_ids: BTreeSet<DeedId> = fard_prayer_sources(records)
        .into_iter()
        .flat_map(|source| source.congregation.into_iter().chain(source.on_time))
        .chain(
            sunnah_sources(records)
                .into_iter()
                .flat_map(|source| source.deeds),
        )
        .collect();
    let order: Vec<SlotKey> = crate::starter::slot_order();
    let place = |rule: &DeedRule| {
        order
            .iter()
            .position(|slot| *slot == rule.slot)
            .unwrap_or(order.len())
    };
    let mut rows: Vec<(usize, DeedRow)> = records
        .deeds
        .iter()
        .filter(|deed| !deed.is_archived_on(day))
        .filter(|deed| deed.is_due_on(day, &calendar, &records.marks))
        .filter_map(|deed| {
            let rule = deed.rule_on(day)?;
            let mark = match records.marks.get(&(deed.id, day)).map(|entry| entry.mark) {
                None => MarkKind::Open,
                Some(Mark::Done) => MarkKind::Done,
                Some(mark) => {
                    let value = mark.value(rule);
                    if value >= 1.0 {
                        MarkKind::Done
                    } else if value <= 0.0 {
                        MarkKind::Missed
                    } else {
                        MarkKind::Partial
                    }
                }
            };
            Some((
                place(rule),
                DeedRow {
                    id: deed.id,
                    name: records.names.get(&deed.id).cloned()?,
                    mark,
                    by_support: student.support_deeds.contains(&deed.id),
                    prayer: prayer_ids.contains(&deed.id),
                },
            ))
        })
        .collect();
    rows.sort_by_key(|(place, row)| (!row.prayer, *place, row.id));
    rows.into_iter().map(|(_, row)| row).collect()
}

/// One group of ready deeds in the add deed sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct PickGroup {
    /// The group key; its title is the text `cohort-pick-<group>`.
    pub group: String,
    /// Each ready deed with its catalog key, as the sheet adds it.
    pub deeds: Vec<(String, NewDeed)>,
}

/// The ready deeds a Support person can add with one tap, from
/// `[[support_picks]]` in the data file. A key the catalog can not turn into
/// a rule is left out, never guessed.
pub fn support_picks(catalog: &werdy_data::Catalog) -> Vec<PickGroup> {
    catalog
        .support_picks
        .iter()
        .map(|picks| PickGroup {
            group: picks.group.clone(),
            deeds: picks
                .deeds
                .iter()
                .filter_map(|key| {
                    let deed = catalog.deed(key)?;
                    let rule = crate::starter::rule(deed)?;
                    Some((
                        key.clone(),
                        NewDeed {
                            name: DeedName::Key(deed.name.clone()),
                            rule,
                            starter_key: Some(key.clone()),
                        },
                    ))
                })
                .collect(),
        })
        .filter(|group| !group.deeds.is_empty())
        .collect()
}

mod fake;
pub mod live;
pub use fake::FakeCohorts;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod scale_tests;
#[cfg(test)]
mod tests;
