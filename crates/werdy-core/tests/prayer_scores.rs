//! The prayers score and the sunnah score (#244, decision 0053): two pure
//! scores over the five fard prayers and their sunnah, per prayer and total,
//! for the periods a mentor looks at.

use std::collections::BTreeMap;

use werdy_core::{
    CalendarSettings, CategoryKey, DayNote, Deed, DeedId, DeedRule, Error, ExcuseCredit, Mark,
    MarkEntry, OwnerRecords, Period, PrayerPeriod, PrayerSource, Report, Schedule, ScoreBands,
    SlotKey, SunnahSource, Weight, WerdyDay, build_report, pooled_score, prayers_score,
    sunnah_score,
};

const TODAY: (u8, u8) = (10, 27);

fn day(month: u8, number: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, month, number)
}

fn today() -> Result<WerdyDay, Error> {
    day(TODAY.0, TODAY.1)
}

fn deed(id: u64, slot: &str, schedule: Schedule) -> Result<Deed, Error> {
    Ok(Deed::new(
        DeedId(id),
        day(9, 1)?,
        DeedRule {
            schedule,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new(slot),
            weight: Weight::DEFAULT,
            catch_up: true,
        },
    ))
}

/// Deeds 1 and 2 are the fard prayers fajr and dhuhr, 3 and 4 their sunnah,
/// 5 is any other deed.
struct Student {
    deeds: Vec<Deed>,
    marks: BTreeMap<(DeedId, WerdyDay), MarkEntry>,
    notes: BTreeMap<WerdyDay, DayNote>,
}

impl Student {
    fn new() -> Result<Self, Error> {
        Ok(Self {
            deeds: vec![
                deed(1, "fajr", Schedule::EveryDay)?,
                deed(2, "dhuhr", Schedule::EveryDay)?,
                deed(3, "fajr", Schedule::EveryDay)?,
                deed(4, "dhuhr", Schedule::EveryDay)?,
                deed(5, "any_time", Schedule::EveryDay)?,
            ],
            marks: BTreeMap::new(),
            notes: BTreeMap::new(),
        })
    }

    fn mark(&mut self, id: u64, on: WerdyDay, mark: Mark) {
        self.marks
            .insert((DeedId(id), on), MarkEntry::new(mark, on));
    }

    fn report(&self) -> Result<Report, Error> {
        build_report(
            &OwnerRecords {
                deeds: &self.deeds,
                marks: &self.marks,
                day_notes: &self.notes,
                deed_notes: &[],
                calendar: CalendarSettings::default(),
            },
            PrayerPeriod::Month.report_period(),
            0,
            today()?,
            ScoreBands::default(),
        )
    }
}

fn fard() -> Vec<PrayerSource> {
    [("fajr", 1), ("dhuhr", 2)]
        .into_iter()
        .map(|(slot, id)| PrayerSource {
            prayer: SlotKey::new(slot),
            congregation: Vec::new(),
            binary_congregation: None,
            on_time: Some(DeedId(id)),
        })
        .collect()
}

fn sunnah() -> Vec<SunnahSource> {
    [("fajr", 3), ("dhuhr", 4)]
        .into_iter()
        .map(|(slot, id)| SunnahSource {
            prayer: SlotKey::new(slot),
            deeds: vec![DeedId(id)],
        })
        .collect()
}

#[test]
fn periods_are_yesterday_three_days_a_week_and_a_month() -> Result<(), Error> {
    let today = today()?;
    assert_eq!(PrayerPeriod::Yesterday.days(today), [day(10, 26)?]);
    assert_eq!(
        PrayerPeriod::ThreeDays.days(today),
        [day(10, 24)?, day(10, 25)?, day(10, 26)?]
    );
    assert_eq!(PrayerPeriod::Week.days(today).len(), 7);
    assert_eq!(PrayerPeriod::Month.days(today).len(), 30);
    assert_eq!(PrayerPeriod::Month.days(today)[29], day(10, 26)?);
    assert_eq!(PrayerPeriod::Week.report_period(), Period::Week);
    Ok(())
}

#[test]
fn only_fard_deeds_count_in_the_prayers_score() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::Yesterday.days(today()?);
    student.mark(1, days[0], Mark::Done);
    student.mark(2, days[0], Mark::Missed);
    student.mark(5, days[0], Mark::Done);
    student.mark(3, days[0], Mark::Missed);
    let scores = prayers_score(&student.report()?, &fard(), &days)?;
    assert_eq!(scores.total.due, 2);
    assert_eq!(scores.total.percent, Some(50));
    assert_eq!(scores.per_prayer[0].0, SlotKey::new("fajr"));
    assert_eq!(scores.per_prayer[0].1.percent, Some(100));
    assert_eq!(scores.per_prayer[1].1.percent, Some(0));
    Ok(())
}

#[test]
fn partial_counts_its_fraction() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::Yesterday.days(today()?);
    student.mark(1, days[0], Mark::partial_without_target());
    student.mark(2, days[0], Mark::Done);
    let scores = prayers_score(&student.report()?, &fard(), &days)?;
    assert_eq!(scores.per_prayer[0].1.percent, Some(50));
    assert_eq!(scores.total.percent, Some(75));
    Ok(())
}

#[test]
fn an_unmarked_due_day_counts_as_missed() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::ThreeDays.days(today()?);
    student.mark(1, days[0], Mark::Done);
    let scores = prayers_score(&student.report()?, &fard(), &days)?;
    assert_eq!(scores.per_prayer[0].1.due, 3);
    assert_eq!(scores.per_prayer[0].1.percent, Some(33));
    assert_eq!(scores.total.due, 6);
    assert_eq!(scores.total.percent, Some(17));
    Ok(())
}

#[test]
fn an_excuse_credit_lifts_the_day() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::Yesterday.days(today()?);
    student
        .notes
        .insert(days[0], DayNote::new("sick", ExcuseCredit::Full, days[0])?);
    let scores = prayers_score(&student.report()?, &fard(), &days)?;
    assert_eq!(scores.total.percent, Some(100));
    Ok(())
}

#[test]
fn days_when_no_prayer_is_due_score_nothing_not_zero() -> Result<(), Error> {
    let mut student = Student::new()?;
    student.deeds = vec![deed(1, "fajr", Schedule::EveryDay)?];
    let report = student.report()?;
    let none_due = [day(8, 1)?];
    let scores = prayers_score(&report, &fard(), &none_due)?;
    assert_eq!(scores.total.percent, None);
    assert_eq!(scores.total.due, 0);
    Ok(())
}

#[test]
fn a_student_with_no_prayer_deeds_has_no_prayers_score() -> Result<(), Error> {
    let student = Student::new()?;
    let days = PrayerPeriod::Week.days(today()?);
    let scores = prayers_score(&student.report()?, &[], &days)?;
    assert!(scores.per_prayer.is_empty());
    assert_eq!(scores.total.percent, None);
    Ok(())
}

#[test]
fn the_sunnah_score_uses_only_the_sunnah_deeds() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::Yesterday.days(today()?);
    student.mark(1, days[0], Mark::Missed);
    student.mark(3, days[0], Mark::Done);
    student.mark(4, days[0], Mark::Missed);
    let scores = sunnah_score(&student.report()?, &sunnah(), &days)?;
    assert_eq!(scores.total.due, 2);
    assert_eq!(scores.total.percent, Some(50));
    assert_eq!(scores.per_prayer[0].1.percent, Some(100));
    assert_eq!(scores.per_prayer[1].1.percent, Some(0));
    Ok(())
}

#[test]
fn several_sunnah_deeds_of_one_prayer_add_up() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::Yesterday.days(today()?);
    student.mark(3, days[0], Mark::Done);
    student.mark(4, days[0], Mark::Missed);
    let both = [SunnahSource {
        prayer: SlotKey::new("fajr"),
        deeds: vec![DeedId(3), DeedId(4)],
    }];
    let scores = sunnah_score(&student.report()?, &both, &days)?;
    assert_eq!(scores.per_prayer.len(), 1);
    assert_eq!(scores.total.due, 2);
    assert_eq!(scores.total.percent, Some(50));
    Ok(())
}

#[test]
fn a_student_with_no_sunnah_deeds_shows_none() -> Result<(), Error> {
    let mut student = Student::new()?;
    student.deeds.retain(|deed| deed.id.0 <= 2);
    let days = PrayerPeriod::Week.days(today()?);
    let scores = sunnah_score(&student.report()?, &sunnah(), &days)?;
    assert!(scores.per_prayer.is_empty());
    assert_eq!(scores.total.percent, None);
    Ok(())
}

#[test]
fn a_sunnah_deed_that_is_not_due_is_skipped() -> Result<(), Error> {
    let mut student = Student::new()?;
    student.deeds[2] = deed(
        3,
        "fajr",
        Schedule::Weekdays(std::collections::BTreeSet::new()),
    )?;
    let days = PrayerPeriod::Week.days(today()?);
    let one = [SunnahSource {
        prayer: SlotKey::new("fajr"),
        deeds: vec![DeedId(3)],
    }];
    let scores = sunnah_score(&student.report()?, &one, &days)?;
    assert_eq!(scores.total.percent, None);
    Ok(())
}

#[test]
fn pooling_weighs_by_due_count_and_empty_pools_have_no_percent() -> Result<(), Error> {
    let mut student = Student::new()?;
    let days = PrayerPeriod::ThreeDays.days(today()?);
    for day in &days {
        student.mark(1, *day, Mark::Done);
    }
    let full = prayers_score(&student.report()?, &fard()[..1], &days)?.total;
    let none = prayers_score(&Student::new()?.report()?, &fard()[..1], &days[..1])?.total;
    assert_eq!(full.percent, Some(100));
    assert_eq!(none.percent, Some(0));
    let pooled = pooled_score(&[full, none])?;
    assert_eq!(pooled.due, 4);
    assert_eq!(pooled.percent, Some(75));
    assert_eq!(pooled_score(&[])?.percent, None);
    Ok(())
}
