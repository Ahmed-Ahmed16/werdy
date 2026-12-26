//! Times the cohort dashboard for 30 students with a year of history each
//! (#449). It checks the rows too, so it is a real test, and it prints the
//! time. For numbers worth comparing run it in release:
//! `cargo test --release -p werdy-app --bin werdy-app dashboard_for_thirty -- --nocapture`.

use std::time::{Duration, Instant};

use werdy_core::{DeedId, PrayerPeriod};
use werdy_store::OwnerData;
use werdy_sync::{Cohort, CohortStudent};

use super::live::{LiveCohorts, Snapshot};
use super::{
    BlockMemo, CohortSource, RowsMemo, StudentInfo, cohort_summary, dashboard_rows, prayer_block,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const STUDENTS: usize = 30;
/// A medium history: a year, 20 deeds, 100 notes.
const SCALE: werdy_bench::Scale = werdy_bench::Scale {
    deeds: 20,
    days: 365,
    notes: 100,
};
/// The first ten made up deeds stand in for the prayers and their sunnah, so
/// the prayers card has real work.
const STARTER_KEYS: [&str; 10] = [
    "fajr_on_time",
    "dhuhr_on_time",
    "asr_on_time",
    "maghrib_on_time",
    "isha_on_time",
    "sunnah_before_fajr",
    "sunnah_before_dhuhr",
    "sunnah_after_dhuhr",
    "sunnah_after_maghrib",
    "sunnah_after_isha",
];

fn history() -> Result<OwnerData> {
    let mut records = werdy_bench::history(SCALE).map_err(|error| error.0)?;
    for (id, key) in (1..).zip(STARTER_KEYS) {
        records
            .setup
            .starter_keys
            .insert(DeedId(id), key.to_owned());
    }
    Ok(records)
}

fn cohort_of_thirty() -> Result<LiveCohorts> {
    let records = history()?;
    let ids: Vec<String> = (0..STUDENTS).map(|index| format!("s{index:02}")).collect();
    Ok(LiveCohorts {
        snapshot: Snapshot {
            cohorts: vec![Cohort {
                id: "c".into(),
                name: "Group".into(),
                watchers: vec![],
                students: ids
                    .iter()
                    .map(|id| CohortStudent {
                        id: id.clone(),
                        email: Some(format!("{id}@example.test")),
                        created_at: 1,
                    })
                    .collect(),
            }],
            records: ids
                .iter()
                .map(|id| (id.clone(), records.clone().into()))
                .collect(),
            ..Snapshot::default()
        },
        loaded: true,
        ..LiveCohorts::default()
    })
}

fn records_of(student: &StudentInfo) -> &OwnerData {
    &student.records
}

/// What one render of the Support dashboard computes: the students, the
/// prayers card, a row per student and the summary tiles.
fn render(source: &LiveCohorts) -> Result<usize> {
    let today = werdy_bench::today()?;
    let students = source.students("c");
    let records: Vec<&OwnerData> = students.iter().map(records_of).collect();
    let block = prayer_block(&records, PrayerPeriod::Yesterday, today)?;
    let rows = dashboard_rows(&students, today, None);
    let summary = cohort_summary(&rows)?;
    assert_eq!(block.lines.len(), 5);
    assert_eq!(summary.students, STUDENTS);
    Ok(rows.len())
}

/// A later render with the same data: the screen asks the kept rows and the
/// kept prayers card, as `CohortHandle` does.
fn render_kept(source: &LiveCohorts, rows: &mut RowsMemo, block: &mut BlockMemo) -> Result<usize> {
    let today = werdy_bench::today()?;
    let students = source.students("c");
    let card = block.get(1, today, PrayerPeriod::Yesterday, &students, || {
        let records: Vec<&OwnerData> = students.iter().map(records_of).collect();
        prayer_block(&records, PrayerPeriod::Yesterday, today).ok()
    });
    let rows = rows.get(1, today, (), &students, || {
        dashboard_rows(&students, today, None)
    });
    let summary = cohort_summary(&rows)?;
    assert_eq!(card.as_ref().as_ref().map(|card| card.lines.len()), Some(5));
    assert_eq!(summary.students, STUDENTS);
    Ok(rows.len())
}

fn best_of(runs: u32, mut work: impl FnMut() -> Result<usize>) -> Result<Duration> {
    let mut best = Duration::MAX;
    for _ in 0..runs {
        let start = Instant::now();
        assert_eq!(work()?, STUDENTS);
        best = best.min(start.elapsed());
    }
    Ok(best)
}

#[test]
fn dashboard_for_thirty_students_with_a_year_each() -> Result {
    let source = cohort_of_thirty()?;
    let render_time = best_of(3, || render(&source))?;
    let students_time = best_of(3, || Ok(source.students("c").len()))?;
    let (mut rows, mut block) = (RowsMemo::default(), BlockMemo::default());
    render_kept(&source, &mut rows, &mut block)?;
    let kept_time = best_of(3, || render_kept(&source, &mut rows, &mut block))?;
    let students = source.students("c");
    let records: Vec<&OwnerData> = students.iter().map(records_of).collect();
    let today = werdy_bench::today()?;
    let month_time = best_of(3, || {
        let block = prayer_block(&records, PrayerPeriod::Month, today)?;
        assert!(block.lines.iter().all(|line| line.cells.len() == 30));
        Ok(records.len())
    })?;
    let saved_kb = werdy_store::to_json(&history()?)?.len() / 1024;
    println!("one student's history saved as JSON: {saved_kb} KB");
    println!(
        "cohort dashboard, {STUDENTS} students, {SCALE:?}: one render {:.3} ms, \
         students() alone {:.3} ms, month prayers card {:.3} ms, \
         a later render with kept rows {:.3} ms",
        render_time.as_secs_f64() * 1000.0,
        students_time.as_secs_f64() * 1000.0,
        month_time.as_secs_f64() * 1000.0,
        kept_time.as_secs_f64() * 1000.0,
    );
    Ok(())
}
