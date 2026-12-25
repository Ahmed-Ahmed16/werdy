use std::sync::Arc;

use werdy_core::{Amount, DeedId, PrayerPeriod, WerdyDay};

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
    let records: Vec<_> = students.iter().map(|student| &*student.records).collect();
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
    let steady = prayer_block(&[&*steady.records], PrayerPeriod::Week, today()?)?;
    let lapsed = prayer_block(&[&*lapsed.records], PrayerPeriod::Week, today()?)?;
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
    Arc::make_mut(&mut students[1].records).marks.clear();
    Arc::make_mut(&mut students[1].records).day_notes.clear();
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
fn every_demo_student_has_day_times_and_the_silent_ones_are_flagged() -> Result {
    use werdy_core::FlagState;

    let source = demo()?;
    let context = source.demo_flag_context();
    let students = source.students("cohort-1");
    let rows = super::dashboard_rows(&students, today()?, context.as_ref());
    let flagged: Vec<_> = rows
        .iter()
        .filter(|row| row.flag == FlagState::Flagged)
        .map(|row| (row.name.as_str(), row.under_logged_days))
        .collect();
    // The two students the demo leaves silent, for 4 and 2 days.
    assert_eq!(flagged, [("خالد", 4), ("يوسف", 2)]);
    assert!(rows.iter().all(|row| row.flag != FlagState::Unknown));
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
        student.records = Arc::new(OwnerData {
            deeds: (1..=due)
                .map(|id| Deed::new(DeedId(id), yesterday, rule.clone()))
                .collect(),
            ..OwnerData::default()
        });
    }
    Arc::make_mut(&mut students[0].records).marks.insert(
        (DeedId(1), yesterday),
        MarkEntry::new(Mark::Missed, yesterday),
    );
    Arc::make_mut(&mut students[0].records).marks.insert(
        (DeedId(2), yesterday),
        MarkEntry::new(Mark::Done, yesterday),
    );
    Arc::make_mut(&mut students[1].records)
        .marks
        .insert((DeedId(1), day), MarkEntry::new(Mark::Done, day));
    Arc::make_mut(&mut students[3].records).marks.insert(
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
        .filter(|deed| {
            info.records
                .setup
                .starter_keys
                .get(&deed.id)
                .map(String::as_str)
                == Some(key)
        })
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

/// The prayers card as it was built before #449: every day scored again for
/// each prayer line. Kept here to prove the new build gives the same card.
fn prayer_block_scored_per_line(
    students: &[&werdy_store::OwnerData],
    period: PrayerPeriod,
    today: WerdyDay,
) -> Result<super::PrayerBlock> {
    use std::collections::BTreeMap;
    use werdy_core::{
        ScoreBands, SlotKey, build_report, pooled_score, prayers_score, sunnah_score,
    };

    use crate::starter::{fard_prayer_sources, sunnah_sources};

    let days = period.days(today);
    let mut by_slot: BTreeMap<SlotKey, Vec<Vec<werdy_core::Score>>> = BTreeMap::new();
    let mut sunnah = Vec::new();
    for records in students {
        let report = build_report(
            &records.records(),
            period.report_period(),
            0,
            today,
            ScoreBands::default(),
        )?;
        for (slot, score) in
            prayers_score(&report, &fard_prayer_sources(records), &days)?.per_prayer
        {
            let cells = by_slot
                .entry(slot.clone())
                .or_insert_with(|| vec![Vec::new(); days.len() + 1]);
            cells[days.len()].push(score);
            for (index, day) in days.iter().enumerate() {
                let day_score = prayers_score(&report, &fard_prayer_sources(records), &[*day])?
                    .per_prayer
                    .into_iter()
                    .find(|(key, _)| *key == slot)
                    .map(|(_, score)| score);
                cells[index].extend(day_score);
            }
        }
        sunnah.push(sunnah_score(&report, &sunnah_sources(records), &days)?.total);
    }
    let order: Vec<SlotKey> = crate::editor_data::catalog()?
        .fard_prayers
        .iter()
        .map(|prayer| SlotKey::new(&prayer.slot))
        .collect();
    let mut lines = Vec::new();
    let mut totals = Vec::new();
    for slot in order {
        let Some(columns) = by_slot.get(&slot) else {
            continue;
        };
        let total = pooled_score(&columns[days.len()])?;
        totals.push(total);
        let mut cells = Vec::new();
        for column in &columns[..days.len()] {
            cells.push(pooled_score(column)?.percent);
        }
        lines.push(super::PrayerLine {
            slot,
            percent: total.percent,
            cells,
        });
    }
    Ok(super::PrayerBlock {
        lines,
        total: pooled_score(&totals)?.percent,
        sunnah: pooled_score(&sunnah)?.percent,
    })
}

#[test]
fn scoring_each_day_once_gives_the_same_prayers_card() -> Result {
    let source = demo()?;
    let mut groups: Vec<Vec<super::StudentInfo>> = vec![
        source.students("cohort-1"),
        source.students("cohort-2"),
        // A student with no prayer deeds: the card has no lines.
        vec![super::StudentInfo {
            records: Arc::new(werdy_store::OwnerData::default()),
            ..source.students("cohort-1")[0].clone()
        }],
    ];
    groups.extend(
        source
            .students("cohort-1")
            .into_iter()
            .map(|student| vec![student]),
    );
    for students in &groups {
        let records: Vec<_> = students.iter().map(|student| &*student.records).collect();
        for period in [
            PrayerPeriod::Yesterday,
            PrayerPeriod::ThreeDays,
            PrayerPeriod::Week,
            PrayerPeriod::Month,
        ] {
            assert_eq!(
                prayer_block(&records, period, today()?)?,
                prayer_block_scored_per_line(&records, period, today()?)?
            );
        }
    }
    Ok(())
}

#[test]
fn a_student_list_shares_the_records_instead_of_copying_them() -> Result {
    let source = demo()?;
    let first = source.students("cohort-1");
    let second = source.students("cohort-1");
    assert!(
        first
            .iter()
            .zip(&second)
            .all(|(one, two)| Arc::ptr_eq(&one.records, &two.records))
    );
    Ok(())
}

#[test]
fn the_student_count_matches_the_student_list() -> Result {
    let source = demo()?;
    for cohort in ["cohort-1", "cohort-2", "unknown"] {
        assert_eq!(source.student_count(cohort), source.students(cohort).len());
    }
    assert_eq!(source.student_count("cohort-1"), 6);
    Ok(())
}

#[test]
fn dashboard_rows_are_kept_until_their_data_changes() -> Result {
    use std::cell::Cell;

    let mut source = demo()?;
    let today = today()?;
    let mut memo = super::RowsMemo::default();
    let builds = Cell::new(0);
    let mut rows_for = |source: &FakeCohorts, version: u32, day: WerdyDay| {
        let students = source.students("cohort-1");
        memo.get(version, day, (), &students, || {
            builds.set(builds.get() + 1);
            super::dashboard_rows(&students, day, None)
        })
    };

    let first = rows_for(&source, 1, today);
    assert_eq!(builds.get(), 1);
    assert_eq!(
        *first,
        super::dashboard_rows(&source.students("cohort-1"), today, None)
    );
    // A render with the same data gets the same rows and scores no one.
    let again = rows_for(&source, 1, today);
    assert!(std::rc::Rc::ptr_eq(&first, &again));
    assert_eq!(builds.get(), 1);
    // A new data version or a new day builds them again.
    rows_for(&source, 2, today);
    assert_eq!(builds.get(), 2);
    rows_for(&source, 2, today.next()?);
    assert_eq!(builds.get(), 3);
    rows_for(&source, 2, today);
    assert_eq!(builds.get(), 4);

    // A change to one student's records builds them again, even under the
    // same version, and the new rows show the change.
    let student = source.students("cohort-1")[0].id.clone();
    let deed = source.students("cohort-1")[0].records.deeds[0].id;
    source
        .archive_deed(&student, deed, today.previous()?.previous()?)
        .map_err(|error| format!("{error:?}"))?;
    let changed = rows_for(&source, 2, today);
    assert_eq!(builds.get(), 5);
    assert_eq!(
        *changed,
        super::dashboard_rows(&source.students("cohort-1"), today, None)
    );
    assert_ne!(*changed, *again);
    Ok(())
}

#[test]
fn the_cohort_prayers_card_is_kept_per_period() -> Result {
    let source = demo()?;
    let today = today()?;
    let students = source.students("cohort-1");
    let records: Vec<_> = students.iter().map(|student| &*student.records).collect();
    let mut memo = super::BlockMemo::default();
    let mut builds = 0;
    let mut card = |period: PrayerPeriod| {
        memo.get(1, today, period, &students, || {
            builds += 1;
            prayer_block(&records, period, today).ok()
        })
    };
    let week = card(PrayerPeriod::Week);
    assert!(std::rc::Rc::ptr_eq(&week, &card(PrayerPeriod::Week)));
    let month = card(PrayerPeriod::Month);
    assert_eq!(
        *month,
        prayer_block(&records, PrayerPeriod::Month, today).ok()
    );
    assert_ne!(*week, *month);
    drop(card);
    assert_eq!(builds, 2);
    Ok(())
}

#[test]
fn a_student_without_a_row_is_named_not_dropped() -> Result {
    let source = demo()?;
    let students = source.students("cohort-1");
    let today = today()?;
    let mut rows = super::dashboard_rows(&students, today, None);
    assert_eq!(rows.len(), students.len());
    assert!(super::students_without_rows(&students, &rows).is_empty());

    let missing = rows.remove(1);
    let named = super::students_without_rows(&students, &rows);
    let student = students
        .iter()
        .find(|student| student.id == missing.id)
        .ok_or("student missing")?;
    assert_eq!(named, vec![(student.id.clone(), student.name.clone())]);
    assert!(super::students_without_rows(&students, &[]).len() == students.len());
    Ok(())
}

fn draft(name: &str) -> super::CustomDeedDraft {
    super::CustomDeedDraft {
        name: name.into(),
        weekdays: None,
        goal: None,
    }
}

#[test]
fn a_custom_deed_with_no_choices_is_daily_without_a_goal() -> Result {
    let deed = draft("  درس الأسبوع ")
        .deed()
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(deed.name, werdy_store::DeedName::Text("درس الأسبوع".into()));
    assert_eq!(deed.rule.schedule, werdy_core::Schedule::EveryDay);
    assert_eq!(deed.rule.target, None);
    assert_eq!(deed.starter_key, None);
    Ok(())
}

#[test]
fn a_custom_deed_keeps_its_days_and_count_goal() -> Result {
    use werdy_core::Weekday;
    let mut wanted = draft("تكرار");
    wanted.weekdays = Some([Weekday::Friday, Weekday::Saturday].into_iter().collect());
    wanted.goal = Some((Amount::whole(10), "times".into()));
    let deed = wanted.deed().map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        deed.rule.schedule,
        werdy_core::Schedule::Weekdays([Weekday::Friday, Weekday::Saturday].into_iter().collect())
    );
    assert_eq!(
        deed.rule.target,
        Some(werdy_core::Target::new(10, "times")?)
    );
    Ok(())
}

#[test]
fn a_custom_deed_needs_a_name_a_day_and_a_real_goal() {
    use super::CustomDeedError;
    assert_eq!(draft("   ").deed(), Err(CustomDeedError::EmptyName));
    let mut no_day = draft("تكرار");
    no_day.weekdays = Some(Default::default());
    assert_eq!(no_day.deed(), Err(CustomDeedError::NoWeekday));
    let mut zero = draft("تكرار");
    zero.goal = Some((Amount::whole(0), "times".into()));
    assert_eq!(zero.deed(), Err(CustomDeedError::InvalidGoal));
}

#[test]
fn a_cohort_deed_with_a_count_goal_reaches_every_student_with_its_goal() -> Result {
    let mut source = demo()?;
    let mut wanted = draft("تكرار");
    wanted.goal = Some((Amount::whole(10), "times".into()));
    let deed = wanted.deed().map_err(|e| format!("{e:?}"))?;
    source
        .add_deed(&DeedScope::Cohort("cohort-1".into()), deed, today()?)
        .map_err(|error| format!("{error:?}"))?;
    for student in source.students("cohort-1") {
        let newest = student.records.deeds.last().ok_or("no deed")?;
        let rule = newest.rule_on(today()?).ok_or("no rule")?;
        assert_eq!(rule.target, Some(werdy_core::Target::new(10, "times")?));
    }
    Ok(())
}
