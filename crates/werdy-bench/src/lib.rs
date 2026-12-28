//! A large made up history for one owner, and timings for the paths that
//! grow with history (#442). The numbers are for comparing two versions of
//! the code on the same machine, not limits on their own.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use werdy_core::{
    Amount, CategoryKey, Deed, DeedId, DeedNote, DeedRule, Error, ExcuseCredit, HalfAyahs, Mark,
    MarkEntry, NoteId, Period, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind, Schedule,
    ScoreBands, SlotKey, Target, Weekday, WerdyDay, build_report, streak,
};
use werdy_store::{
    ClockTime, DeedName, Location, OwnerData, PrayerDelay, SlotReminder, TextWatch, from_json,
    merge_records, to_json,
};

/// The size of a made up history.
#[derive(Clone, Copy, Debug)]
pub struct Scale {
    /// Number of deeds.
    pub deeds: u64,
    /// Number of days with marks, ending the day before `today`.
    pub days: u32,
    /// Number of deed notes, spread over the days.
    pub notes: u32,
}

impl Scale {
    /// Three years, 60 deeds and 1000 notes: the size named in #442.
    pub const LARGE: Self = Self {
        deeds: 60,
        days: 3 * 365,
        notes: 1000,
    };

    /// A medium history for checks in tests that walk many days.
    pub const MEDIUM: Self = Self {
        deeds: 20,
        days: 400,
        notes: 300,
    };

    /// A small history for quick checks in tests.
    pub const SMALL: Self = Self {
        deeds: 6,
        days: 30,
        notes: 10,
    };
}

const SLOTS: [&str; 8] = [
    "fajr", "morning", "dhuhr", "asr", "maghrib", "isha", "night", "any",
];
const PRAYERS: [&str; 5] = ["fajr", "dhuhr", "asr", "maghrib", "isha"];
const CATEGORIES: [&str; 5] = ["prayer", "quran", "adhkar", "study", "health"];

/// The last finished day of every made up history.
pub fn today() -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 12, 12)
}

fn first_day(scale: Scale) -> Result<WerdyDay, Error> {
    let mut day = today()?;
    for _ in 0..scale.days {
        day = day.previous()?;
    }
    Ok(day)
}

fn rule(index: u64) -> Result<DeedRule, Error> {
    let position = usize::try_from(index).unwrap_or(0);
    let schedule = match index % 10 {
        7 => Schedule::Weekdays(BTreeSet::from([Weekday::Monday, Weekday::Thursday])),
        8 => Schedule::OnceAWeek,
        9 => Schedule::WhenItComesUp,
        _ => Schedule::EveryDay,
    };
    let target = if index % 4 == 3 {
        Some(Target::new(5, "pages")?)
    } else {
        None
    };
    Ok(DeedRule {
        schedule,
        target,
        category: CategoryKey::new(CATEGORIES[position % CATEGORIES.len()]),
        slot: SlotKey::new(SLOTS[position % SLOTS.len()]),
    })
}

/// A cheap, repeatable stand in for randomness.
fn pick(deed: u64, day: u32, modulus: u64) -> u64 {
    (deed.wrapping_mul(2_654_435_761) ^ u64::from(day).wrapping_mul(40_503)) % modulus
}

/// Builds the history: every deed from the first day, most days marked with a
/// mix of done, half, missed and counts, and notes spread across the days.
pub fn history(scale: Scale) -> Result<OwnerData, BenchError> {
    let start = first_day(scale).map_err(fail)?;
    let mut records = OwnerData {
        setup: werdy_store::SetupState {
            first_run_complete: true,
            ..Default::default()
        },
        last_deed_id: scale.deeds,
        ..OwnerData::default()
    };
    for index in 1..=scale.deeds {
        let id = DeedId(index);
        records
            .deeds
            .push(Deed::new(id, start, rule(index).map_err(fail)?));
        records
            .names
            .insert(id, DeedName::Text(format!("Deed {index}")));
    }
    add_reminders(&mut records)?;
    let mut day = start;
    let mut stamp = 1_u64;
    for number in 0..scale.days {
        for index in 1..=scale.deeds {
            let roll = pick(index, number, 100);
            let mark = match roll {
                0..=9 => continue,
                10..=19 => Mark::Missed,
                20..=29 if index % 4 == 3 => Mark::Count(Amount::whole(2)),
                20..=29 => Mark::Partial(werdy_core::Fraction::new(0.5).map_err(fail)?),
                _ if index % 4 == 3 => Mark::Count(Amount::whole(5)),
                _ => Mark::Done,
            };
            records.set_mark(DeedId(index), day, Some(MarkEntry::new(mark, day)), stamp);
            stamp += 1;
        }
        day = day.next().map_err(fail)?;
    }
    let mut day = start;
    let step = (scale.days / scale.notes.max(1)).max(1);
    for number in 0..scale.notes {
        let deed = DeedId(u64::from(number) % scale.deeds + 1);
        let note = DeedNote::new(
            NoteId(u128::from(number) + 1),
            day,
            "travel",
            ExcuseCredit::Half,
            vec![deed],
            day,
        )
        .map_err(fail)?;
        records
            .set_deed_note(NoteId(u128::from(number) + 1), Some(note), stamp)
            .map_err(fail)?;
        stamp += 1;
        if number % step == step - 1 {
            day = day.next().map_err(fail)?;
        }
    }
    Ok(records)
}

/// A clock reminder on every slot and on the first ten deeds, so the
/// planner, and its streak reminder after Isha, has work to do.
fn add_reminders(records: &mut OwnerData) -> Result<(), BenchError> {
    records.settings.location = Location::new(None, Some("EG".to_owned()), 30.03, 31.47);
    for (hour, slot) in (5_u8..).zip(SLOTS) {
        let reminder = if PRAYERS.contains(&slot) {
            SlotReminder::Prayer {
                offset_minutes: PrayerDelay::default(),
            }
        } else {
            SlotReminder::Clock(ClockTime::new(hour, 30).map_err(fail)?)
        };
        records
            .settings
            .reminders
            .slots
            .insert(SlotKey::new(slot), reminder);
    }
    for index in 1..=10 {
        let time = ClockTime::new(20, 0).map_err(fail)?;
        records.settings.reminders.deeds.insert(DeedId(index), time);
    }
    Ok(())
}

/// One timed step.
#[derive(Debug)]
pub struct Timing {
    /// What was timed.
    pub name: &'static str,
    /// The fastest of the runs.
    pub best: Duration,
}

fn time<T>(name: &'static str, runs: u32, mut work: impl FnMut() -> T) -> Timing {
    let mut best = Duration::MAX;
    for _ in 0..runs.max(1) {
        let start = Instant::now();
        std::hint::black_box(work());
        best = best.min(start.elapsed());
    }
    Timing { name, best }
}

/// A failed step while timing.
#[derive(Debug)]
pub struct BenchError(pub String);

fn fail(error: impl std::fmt::Debug) -> BenchError {
    BenchError(format!("{error:?}"))
}

/// Times each hot path once per run and keeps the fastest run.
pub fn run(scale: Scale, runs: u32) -> Result<Vec<Timing>, BenchError> {
    let mut timings = Vec::new();
    let start = Instant::now();
    let records = history(scale)?;
    timings.push(Timing {
        name: "build the history",
        best: start.elapsed(),
    });
    let today = today().map_err(fail)?;
    let view = records.records();
    for (name, period) in [
        ("report: week", Period::Week),
        ("report: month", Period::Month),
        ("report: year", Period::Year),
    ] {
        let mut result = Ok(());
        timings.push(time(name, runs, || {
            result = build_report(&view, period, 0, today, ScoreBands::default()).map(drop);
        }));
        result.map_err(fail)?;
    }
    timings.push(time("streak", runs, || streak(&view, today)));
    let now = werdy_reminders::LocalMoment::new(today, 9, 0).map_err(fail)?;
    let mut result = Ok(());
    timings.push(time("reminders: plan 7 days", runs, || {
        result = werdy_reminders::schedule(&records, now, 7, |_, _| 0).map(drop);
    }));
    result.map_err(fail)?;
    let json = to_json(&records).map_err(fail)?;
    let mut result = Ok(());
    timings.push(time("save: to_json", runs, || {
        result = to_json(&records).map(drop);
    }));
    result.map_err(fail)?;
    let mut result = Ok(());
    timings.push(time("load: from_json", runs, || {
        result = from_json(&json).map(drop);
    }));
    result.map_err(fail)?;
    // What a tap does in place of from_json while the store still holds what
    // the screen saved last (#447): read the text and hash it.
    timings.push(time("load skipped: check the saved text", runs, || {
        TextWatch::default().read(Some(&json))
    }));
    let mut tapped = records.clone();
    tapped.set_mark(
        DeedId(1),
        today,
        Some(MarkEntry::new(Mark::Done, today)),
        u64::MAX / 2,
    );
    let mut result = Ok(());
    timings.push(time("merge after one tap", runs, || {
        result = merge_records(&records, &tapped).map(drop);
    }));
    result.map_err(fail)?;
    timings.extend(sync_timings(&records, &tapped, runs)?);
    timings.push(json_size(&json));
    Ok(timings)
}

fn sync_timings(
    records: &OwnerData,
    tapped: &OwnerData,
    runs: u32,
) -> Result<Vec<Timing>, BenchError> {
    let mut timings = Vec::new();
    let engine = werdy_sync::Sync::new("bench").map_err(fail)?;
    let mut result = Ok(());
    timings.push(time("sync: first capture", runs, || {
        let mut fresh = engine.clone();
        result = fresh.capture(records);
    }));
    result.map_err(fail)?;
    let mut captured = engine.clone();
    captured.capture(records).map_err(fail)?;
    let mut result = Ok(());
    timings.push(time("sync: capture after one tap", runs, || {
        let mut next = captured.clone();
        result = next.capture(tapped);
    }));
    result.map_err(fail)?;
    // A whole round trip after one tap: capture, push, pull and rebuilding
    // the records from the stream. The time includes copying the state.
    let mut backend = werdy_sync::FakeBackend::new(1_000);
    let mut synced = engine.clone();
    let mut copy = records.clone();
    finish(synced.sync(&mut backend, &mut copy, || 1_000))?.map_err(fail)?;
    let mut result = Ok(());
    timings.push(time("sync: sync after one tap", runs, || {
        let (mut next, mut server, mut local) = (synced.clone(), backend.clone(), tapped.clone());
        result = finish(next.sync(&mut server, &mut local, || 1_000)).and_then(|done| {
            done.map_err(fail)?;
            Ok(())
        });
    }));
    result?;
    timings.push(watch_timing(&mut backend, runs)?);
    Ok(timings)
}

/// Rows per page when a watcher reads the stream, like the server's pages.
const WATCH_PAGE: usize = 1_000;

/// A watcher reading the whole stream page by page (#445).
fn watch_timing(backend: &mut werdy_sync::FakeBackend, runs: u32) -> Result<Timing, BenchError> {
    use werdy_sync::Backend as _;
    let stream = finish(backend.pull(0))?.map_err(fail)?;
    let pages: Vec<werdy_sync::Batch> = stream
        .changes
        .chunks(WATCH_PAGE)
        .map(|rows| werdy_sync::Batch {
            cursor: rows.last().map_or(0, |row| row.stamp().sequence),
            changes: rows.to_vec(),
        })
        .collect();
    // Each run gets its own pages and an empty view, made before timing.
    let mut inputs: Vec<_> = (0..runs.max(1))
        .map(|_| werdy_sync::WatchView::new().map(|view| (view, pages.clone())))
        .collect::<Result<_, _>>()
        .map_err(fail)?;
    let mut result = Ok(());
    let timing = time("watch: read the stream in pages of 1000", runs, || {
        let Some((mut view, pages)) = inputs.pop() else {
            result = Err(werdy_sync::SyncError::Exhausted);
            return None;
        };
        result = pages.into_iter().try_for_each(|page| view.apply(page));
        Some(view)
    });
    result.map_err(fail)?;
    Ok(timing)
}

/// Bytes of history in each copy a signed in device keeps (#530).
#[derive(Clone, Copy, Debug)]
pub struct CopySizes {
    /// Number of logs measured.
    pub logs: usize,
    /// The records, as saved on their own.
    pub records: usize,
    /// The records again, escaped inside the sync checkpoint.
    pub checkpoint_records: usize,
    /// The sync state inside the checkpoint.
    pub engine: usize,
}

impl CopySizes {
    /// All three copies together.
    #[must_use]
    pub fn total(&self) -> usize {
        self.records + self.checkpoint_records + self.engine
    }
}

const LOGS_PER_DAY: u32 = 3;

/// What three Quran logs a day add to each copy, after sync. Each log has one
/// range and one filled deed.
pub fn quran_log_sizes(days: u32) -> Result<CopySizes, BenchError> {
    let mut records = history(Scale {
        deeds: 1,
        days: 0,
        notes: 0,
    })?;
    let without = saved_copies(&records)?;
    let mut day = first_day(Scale {
        deeds: 1,
        days,
        notes: 0,
    })
    .map_err(fail)?;
    // Ids are random in the app, so they are spread over the whole width.
    let mut id = u128::MAX / 3;
    for number in 0..days * LOGS_PER_DAY {
        let start = number * 7 % 12_000;
        let log = QuranLog {
            kind: QuranLogKind::Revised,
            day: Some(day),
            ranges: HalfAyahs::from_saved(&[(start, start + 30)]).map_err(fail)?,
        };
        id += 1;
        let entry = QuranLogEntry::new(QuranLogId(id), log, vec![DeedId(1)], day).map_err(fail)?;
        records
            .replace_quran_log(QuranLogId(id), Some(entry), u64::from(number) + 1)
            .map_err(fail)?;
        if number % LOGS_PER_DAY == LOGS_PER_DAY - 1 {
            day = day.next().map_err(fail)?;
        }
    }
    let with = saved_copies(&records)?;
    Ok(CopySizes {
        logs: records.quran_logs.len(),
        records: with.records - without.records,
        checkpoint_records: with.checkpoint_records - without.checkpoint_records,
        engine: with.engine - without.engine,
    })
}

fn saved_copies(records: &OwnerData) -> Result<CopySizes, BenchError> {
    let mut backend = werdy_sync::FakeBackend::new(1_000);
    let mut engine = werdy_sync::Sync::new("0123456789abcdef0123456789abcdef").map_err(fail)?;
    let mut copy = records.clone();
    engine.capture(&copy).map_err(fail)?;
    // One round sends a batch, so go on until nothing waits to be sent.
    loop {
        finish(engine.sync(&mut backend, &mut copy, || 1_000))?.map_err(fail)?;
        if engine.outbox().is_empty() {
            break;
        }
    }
    let json = to_json(&copy).map_err(fail)?;
    Ok(CopySizes {
        logs: copy.quran_logs.len(),
        records: json.len(),
        checkpoint_records: serde_json::to_string(&json).map_err(fail)?.len(),
        engine: serde_json::to_string(&engine).map_err(fail)?.len(),
    })
}

/// Runs a future of the in memory backend, which never has to wait.
fn finish<F: std::future::Future>(future: F) -> Result<F::Output, BenchError> {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(output) => Ok(output),
        std::task::Poll::Pending => Err(BenchError("the in memory backend waited".to_owned())),
    }
}

fn json_size(json: &str) -> Timing {
    // Reported in the same table: the size in bytes, shown as microseconds.
    Timing {
        name: "saved JSON size (KB, shown in the time column)",
        best: Duration::from_millis(u64::try_from(json.len() / 1024).unwrap_or(u64::MAX)),
    }
}
