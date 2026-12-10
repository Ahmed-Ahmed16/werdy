use werdy_core::{DeedId, PrayerPeriod, WerdyDay};

use super::{
    CohortSource, DeedScope, FakeCohorts, MarkKind, NewDeed, Tone, deed_rows, month_calendar,
    prayer_block, student_row,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn today() -> Result<WerdyDay> {
    Ok(WerdyDay::new(2026, 11, 30)?)
}

fn demo() -> Result<FakeCohorts> {
    Ok(FakeCohorts::demo(today()?, false))
}

#[test]
fn a_person_who_follows_nobody_has_no_cohorts() -> Result {
    assert!(FakeCohorts::empty().cohorts().is_empty());
    assert_eq!(demo()?.cohorts().len(), 2);
    Ok(())
}

#[test]
fn the_prayers_card_has_five_lines_in_day_order_and_a_cell_per_day() -> Result {
    let source = demo()?;
    let students = source.students("cohort-1");
    let records: Vec<_> = students.iter().map(|student| &student.records).collect();
    for (period, days) in [
        (PrayerPeriod::Yesterday, 1),
        (PrayerPeriod::ThreeDays, 3),
        (PrayerPeriod::Week, 7),
        (PrayerPeriod::Month, 30),
    ] {
        let block = prayer_block(&records, period, today()?)?;
        let slots: Vec<_> = block
            .lines
            .iter()
            .map(|line| line.slot.0.as_str())
            .collect();
        assert_eq!(slots, ["fajr", "dhuhr", "asr", "maghrib", "isha"]);
        assert!(block.lines.iter().all(|line| line.cells.len() == days));
        assert!(block.total.is_some());
        assert!(block.sunnah.is_some());
    }
    Ok(())
}

#[test]
fn a_steady_student_scores_higher_than_a_lapsed_one() -> Result {
    let source = demo()?;
    let students = source.students("cohort-1");
    let by_name = |name: &str| students.iter().find(|student| student.name == name);
    let steady = by_name("مريم").ok_or("missing student")?;
    let lapsed = by_name("خالد").ok_or("missing student")?;
    let steady = prayer_block(&[&steady.records], PrayerPeriod::Week, today()?)?;
    let lapsed = prayer_block(&[&lapsed.records], PrayerPeriod::Week, today()?)?;
    assert!(steady.total > lapsed.total);
    Ok(())
}

#[test]
fn a_silent_student_shows_missed_prayers_yesterday() -> Result {
    let source = demo()?;
    let students = source.students("cohort-1");
    let silent = students
        .iter()
        .find(|student| student.name == "خالد")
        .ok_or("missing student")?;
    let row = student_row(silent, today()?)?;
    assert_eq!(row.yesterday.len(), 5);
    assert!(row.yesterday.iter().all(|(_, tone)| *tone == Tone::Low));
    Ok(())
}

#[test]
fn dashboard_puts_expired_boundary_runs_first_and_keeps_unseen_students_unknown() -> Result {
    use werdy_core::{DAY_MILLIS, DayBoundary, DayBoundaryPlan, FlagState};

    let source = demo()?;
    let mut students = source.students("cohort-1");
    let today = today()?;
    let first = today.previous()?.previous()?;
    let first_start = first.days_since_unix_epoch() * DAY_MILLIS;
    let plan = DayBoundaryPlan {
        first_day: first,
        boundaries: vec![DayBoundary {
            day: first,
            start_ms: first_start,
            end_ms: first_start + DAY_MILLIS,
        }],
    };
    students.truncate(2);
    students[0].name = "A unknown".to_owned();
    students[1].name = "B silent".to_owned();
    students[1].records.marks.clear();
    students[1].records.day_notes.clear();
    let flag_context = werdy_sync::CohortFlagContext {
        under_logged_percent: 50,
        flag_run_days: 2,
        now_ms: first_start + 2 * DAY_MILLIS,
        plans: [(students[1].id.clone(), plan)].into_iter().collect(),
    };

    let rows = super::dashboard_rows(&students, today, Some(&flag_context));
    assert_eq!(
        rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
        ["B silent", "A unknown"]
    );
    assert_eq!(rows[0].flag, FlagState::Flagged);
    assert_eq!(rows[0].under_logged_days, 2);
    assert_eq!(rows[0].prayers, Some(0));
    assert_eq!(rows[0].sunnah, Some(0));
    assert_eq!(rows[1].flag, FlagState::Unknown);
    Ok(())
}

#[test]
fn an_invalid_boundary_plan_keeps_the_students_scores_and_marks() -> Result {
    use werdy_core::{DayBoundaryPlan, FlagState};

    let source = demo()?;
    let students = source.students("cohort-1");
    let today = today()?;
    let context = werdy_sync::CohortFlagContext {
        under_logged_percent: 50,
        flag_run_days: 2,
        now_ms: 0,
        plans: [(
            students[0].id.clone(),
            DayBoundaryPlan {
                first_day: today,
                boundaries: vec![],
            },
        )]
        .into_iter()
        .collect(),
    };
    let original = student_row(&students[0], today)?;
    let rows = super::dashboard_rows(&students[..1], today, Some(&context));
    assert_eq!(rows, [original]);
    assert_eq!(rows[0].flag, FlagState::Unknown);
    Ok(())
}

#[test]
fn the_month_calendar_has_thirty_days_oldest_first() -> Result {
    let source = demo()?;
    let students = source.students("cohort-1");
    let (days, average) = month_calendar(&students[0].records, today()?)?;
    assert_eq!(days.len(), 30);
    assert!(days[0].day < days[29].day);
    assert_eq!(days[29].day, today()?.previous()?);
    assert!(average.is_some());
    Ok(())
}

#[test]
fn deed_rows_list_prayers_first_and_show_the_lock() -> Result {
    let source = demo()?;
    let student = &source.students("cohort-1")[2];
    let rows = deed_rows(student, today()?.previous()?);
    assert!(rows[0].prayer);
    let first_other = rows
        .iter()
        .position(|row| !row.prayer)
        .ok_or("no other deed")?;
    assert!(rows[..first_other].iter().all(|row| row.prayer));
    assert!(rows[first_other..].iter().all(|row| !row.prayer));
    assert!(rows.iter().any(|row| row.by_support));
    assert!(rows.iter().any(|row| row.mark != MarkKind::Open));
    Ok(())
}

#[test]
fn support_sees_the_lifted_mark_for_yesterday() -> Result {
    use werdy_core::{Fraction, Mark, MarkEntry, catch_up};
    let today = today()?;
    let day = today.previous()?;
    let mut student = demo()?.students("cohort-1").remove(0);
    let id = deed_rows(&student, day)
        .first()
        .ok_or("missing due deed")?
        .id;
    let records = &mut student.records;
    let deed = records
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .ok_or("missing deed")?;
    records
        .marks
        .insert((id, day), MarkEntry::new(Mark::Missed, day));
    let entry = catch_up(
        deed,
        &records.marks,
        day,
        today,
        &records.settings.calendar,
        Fraction::ONE,
        Fraction::ONE,
    )?;
    records.marks.insert((id, day), entry);
    let row = deed_rows(&student, day)
        .into_iter()
        .find(|row| row.id == id)
        .ok_or("missing row")?;
    assert_eq!(row.mark, MarkKind::Done);
    Ok(())
}

#[test]
fn adding_for_a_cohort_gives_every_student_a_locked_copy() -> Result {
    let mut source = demo()?;
    let before = source.students("cohort-1").len();
    let rule = source.students("cohort-1")[0].records.deeds[0]
        .rule_on(today()?)
        .cloned()
        .ok_or("missing rule")?;
    let added = source
        .add_deed(
            &DeedScope::Cohort("cohort-1".into()),
            NewDeed {
                name: werdy_store::DeedName::Text("درس الأسبوع".into()),
                rule,
                starter_key: None,
            },
            today()?,
        )
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(added, before);
    for student in source.students("cohort-1") {
        let newest = student.records.deeds.last().ok_or("no deed")?;
        assert!(student.support_deeds.contains(&newest.id));
    }
    assert!(
        source
            .students("cohort-2")
            .iter()
            .all(|student| student.support_deeds.len() == 2)
    );
    Ok(())
}

#[test]
fn support_can_rename_and_archive_but_marks_stay_the_students() -> Result {
    let mut source = demo()?;
    let student = source.students("cohort-1")[0].clone();
    let deed = student.records.deeds[10].id;
    source
        .rename_deed(&student.id, deed, "ورد جديد")
        .map_err(|error| format!("{error:?}"))?;
    source
        .archive_deed(&student.id, deed, today()?)
        .map_err(|error| format!("{error:?}"))?;
    let after = source.students("cohort-1")[0].clone();
    assert_eq!(after.records.marks, student.records.marks);
    assert!(
        after
            .records
            .deeds
            .iter()
            .any(|d| d.id == deed && d.archived_from().is_some())
    );
    assert!(source.rename_deed(&student.id, deed, "  ").is_err());
    assert!(source.archive_deed("nobody", DeedId(1), today()?).is_err());
    Ok(())
}

#[test]
fn the_student_side_lock_follows_the_support_deeds() -> Result {
    let source = demo()?;
    let own = &source.students("cohort-1")[0].records;
    assert_eq!(source.locked_deeds(own).len(), 2);
    Ok(())
}

#[test]
fn dashboard_pools_finished_scores_and_counts_explicit_yesterday_marks() -> Result {
    use werdy_core::{Deed, Mark, MarkEntry};
    use werdy_store::OwnerData;

    let day = today()?;
    let yesterday = day.previous()?;
    let mut students = demo()?.students("cohort-1");
    students.truncate(4);
    let rule = students[0].records.deeds[0]
        .rule_on(yesterday)
        .cloned()
        .ok_or("missing prayer rule")?;

    for (student, due) in students.iter_mut().zip([2, 3, 0, 1]) {
        student.records = OwnerData {
            deeds: (1..=due)
                .map(|id| Deed::new(DeedId(id), yesterday, rule.clone()))
                .collect(),
            ..OwnerData::default()
        };
    }
    students[0].records.marks.insert(
        (DeedId(1), yesterday),
        MarkEntry::new(Mark::Missed, yesterday),
    );
    students[0].records.marks.insert(
        (DeedId(2), yesterday),
        MarkEntry::new(Mark::Done, yesterday),
    );
    students[1]
        .records
        .marks
        .insert((DeedId(1), day), MarkEntry::new(Mark::Done, day));
    students[3].records.marks.insert(
        (DeedId(1), yesterday),
        MarkEntry::new(Mark::Missed, yesterday),
    );
    let rows = students
        .iter()
        .map(|student| student_row(student, day))
        .collect::<std::result::Result<Vec<_>, _>>()?;

    assert_eq!(
        super::cohort_summary(&rows)?,
        super::CohortSummary {
            students: 4,
            weekly_average: Some(17),
            needs_attention: 2,
            logged_yesterday: 2,
        }
    );
    Ok(())
}

#[test]
fn the_ready_picks_follow_the_data_file_and_keep_their_starter_keys() -> Result {
    let catalog = werdy_data::builtin()?;
    let groups = super::support_picks(&catalog);
    let wanted: Vec<_> = catalog
        .support_picks
        .iter()
        .map(|picks| (picks.group.clone(), picks.deeds.clone()))
        .collect();
    let got: Vec<_> = groups
        .iter()
        .map(|group| {
            let keys = group.deeds.iter().map(|(key, _)| key.clone()).collect();
            (group.group.clone(), keys)
        })
        .collect();
    assert_eq!(got, wanted);
    for (key, deed) in groups.iter().flat_map(|group| &group.deeds) {
        let catalog_deed = catalog.deed(key).ok_or("missing deed")?;
        assert_eq!(deed.starter_key.as_deref(), Some(key.as_str()));
        assert_eq!(
            deed.name,
            werdy_store::DeedName::Key(catalog_deed.name.clone())
        );
        assert_eq!(Some(deed.rule.clone()), crate::starter::rule(catalog_deed));
    }
    Ok(())
}

fn pick(key: &str) -> Result<NewDeed> {
    let catalog = werdy_data::builtin()?;
    super::support_picks(&catalog)
        .into_iter()
        .flat_map(|group| group.deeds)
        .find(|(found, _)| found == key)
        .map(|(_, deed)| deed)
        .ok_or_else(|| format!("no ready pick {key}").into())
}

fn tracked(source: &FakeCohorts, student: &str, key: &str) -> Result<usize> {
    let info = source
        .students("cohort-1")
        .into_iter()
        .find(|info| info.id == student)
        .ok_or("missing student")?;
    Ok(info
        .records
        .deeds
        .iter()
        .filter(|deed| !deed.is_archived_on(today().unwrap_or(deed.created_on())))
        .filter(|deed| info.records.starter_keys.get(&deed.id).map(String::as_str) == Some(key))
        .count())
}

#[test]
fn a_ready_pick_never_gives_a_student_a_second_copy_of_a_tracked_starter_deed() -> Result {
    use super::CohortError;
    let mut source = demo()?;
    let ids: Vec<_> = source
        .students("cohort-1")
        .into_iter()
        .map(|student| student.id)
        .collect();
    let (first, second) = (ids[0].clone(), ids[1].clone());

    // Every demo student already reads Quran.
    assert_eq!(
        source.add_deed(
            &DeedScope::Cohort("cohort-1".into()),
            pick("quran_reading")?,
            today()?
        ),
        Ok(0)
    );
    assert_eq!(tracked(&source, &first, "quran_reading")?, 1);

    // One student tracks Duha. The same cohort pick reaches everyone else.
    source
        .add_deed(&DeedScope::Student(first.clone()), pick("duha")?, today()?)
        .map_err(|error| format!("{error:?}"))?;
    assert_eq!(
        source.add_deed(
            &DeedScope::Cohort("cohort-1".into()),
            pick("duha")?,
            today()?
        ),
        Ok(ids.len() - 1)
    );
    assert_eq!(
        source.add_deed(&DeedScope::Student(first.clone()), pick("duha")?, today()?),
        Err(CohortError::AlreadyTracked)
    );
    assert_eq!(tracked(&source, &first, "duha")?, 1);
    assert_eq!(tracked(&source, &second, "duha")?, 1);
    Ok(())
}
#[test]
fn tuning_and_releasing_change_only_the_selected_students_effective_rule() -> Result {
    use werdy_core::{Pin, Weight};

    let today = today()?;
    let mut fake = demo()?;
    let students = fake.students("cohort-1");
    let student = &students[0];
    let deed = student.records.deeds[0].id;
    let owner_rule = student.records.deeds[0]
        .rule_on(today)
        .ok_or("missing owner rule")?;
    let weight = Weight::new(4)?;
    fake.tune_deed(
        &student.id,
        deed,
        today,
        Some(Pin::Set(weight)),
        Some(Pin::Set(false)),
    )
    .map_err(|_| "failed to pin")?;
    let tuned = fake.students("cohort-1");
    let rule = tuned[0].records.deeds[0]
        .rule_on(today)
        .ok_or("missing tuned rule")?;
    assert_eq!(rule.weight, weight);
    assert!(!rule.catch_up);
    assert_eq!(tuned[1].records, students[1].records);

    let tomorrow = today.next()?;
    fake.tune_deed(
        &student.id,
        deed,
        tomorrow,
        Some(Pin::Release),
        Some(Pin::Release),
    )
    .map_err(|_| "failed to release")?;
    let released = fake.students("cohort-1");
    let deed = &released[0].records.deeds[0];
    assert_eq!(deed.rule_on(today), Some(rule));
    assert_eq!(deed.rule_on(tomorrow), Some(owner_rule));
    Ok(())
}
