//! Quran logs and the Quran plan across devices and watchers (#530).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// A set of one range is meant, not the numbers in it.
#![allow(clippy::single_range_in_vec_init)]

use std::collections::BTreeSet;
use std::future::Future;
use std::ops::Range;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use serde_json::{Value, json};
use werdy_core::{
    CategoryKey, Deed, DeedId, DeedRule, HalfAyahs, Mark, MarkEntry, QuranLog, QuranLogEntry,
    QuranLogId, QuranLogKind, Schedule, SlotKey, WerdyDay,
};
use werdy_store::{DeedName, OwnerData, QuranPlan};
use werdy_sync::{
    Backend, Batch, BatchRow, Change, FakeBackend, RowError, Setting, Sync, SyncError, WatchView,
};

const FIRST: QuranLogId = QuranLogId(0xa);
const SECOND: QuranLogId = QuranLogId(0xb);

// These tests use in memory backends whose futures finish on the first poll.
fn run<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(output) => output,
        Poll::Pending => panic!("test backend unexpectedly suspended"),
    }
}

fn day() -> WerdyDay {
    WerdyDay::new(2026, 12, 20).unwrap()
}

fn deed(id: u64) -> Deed {
    let rule = DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("quran"),
        slot: SlotKey::new("any_time"),
    };
    Deed::new(DeedId(id), day(), rule)
}

fn history(name: &str) -> OwnerData {
    let mut records = OwnerData {
        last_deed_id: 1,
        deeds: vec![deed(1)],
        ..OwnerData::default()
    };
    records
        .names
        .insert(DeedId(1), DeedName::Text(name.to_owned()));
    records.set_mark(DeedId(1), day(), Some(MarkEntry::new(Mark::Done, day())), 1);
    records
}

fn entry(id: QuranLogId, range: Range<u32>, filled: &[DeedId]) -> QuranLogEntry {
    let log = QuranLog {
        kind: QuranLogKind::Memorised,
        day: Some(day()),
        ranges: HalfAyahs::new([range]),
    };
    QuranLogEntry::new(id, log, filled.to_vec(), day()).unwrap()
}

fn log(records: &mut OwnerData, id: QuranLogId, range: Range<u32>, filled: &[DeedId]) {
    records
        .replace_quran_log(id, Some(entry(id, range, filled)), 1)
        .unwrap();
}

fn before(records: &mut OwnerData, range: Range<u32>) {
    let log = QuranLog {
        kind: QuranLogKind::Before,
        day: None,
        ranges: HalfAyahs::new([range]),
    };
    let entry = QuranLogEntry::new(QuranLogId::BEFORE, log, Vec::new(), day()).unwrap();
    records
        .replace_quran_log(QuranLogId::BEFORE, Some(entry), 1)
        .unwrap();
}

fn ids(records: &OwnerData) -> Vec<QuranLogId> {
    records.quran_logs.iter().map(QuranLogEntry::id).collect()
}

fn sync(engine: &mut Sync, backend: &mut impl Backend, records: &mut OwnerData) {
    run(engine.sync(backend, records, || 1_000)).unwrap();
}

/// Two devices of one account, both up to date on one deed.
fn two_devices() -> (FakeBackend, [(Sync, OwnerData); 2]) {
    let mut backend = FakeBackend::new(1_000);
    let mut first = (Sync::new("first").unwrap(), history("shared"));
    sync(&mut first.0, &mut backend, &mut first.1);
    let mut second = (Sync::new("second").unwrap(), OwnerData::default());
    sync(&mut second.0, &mut backend, &mut second.1);
    (backend, [first, second])
}

fn plan_rows(outbox: &[werdy_sync::Pending]) -> Vec<&QuranPlan> {
    outbox
        .iter()
        .filter_map(|pending| match &pending.change {
            Change::Setting(Setting::QuranPlan(plan)) => Some(plan),
            _ => None,
        })
        .collect()
}

#[test]
fn two_devices_that_log_offline_keep_both_logs() {
    let (mut backend, [(mut first, mut a), (mut second, mut b)]) = two_devices();
    log(&mut a, FIRST, 0..10, &[]);
    log(&mut b, SECOND, 20..30, &[]);

    sync(&mut first, &mut backend, &mut a);
    sync(&mut second, &mut backend, &mut b);
    sync(&mut first, &mut backend, &mut a);

    assert_eq!(ids(&a), [FIRST, SECOND]);
    assert_eq!(a.quran_logs, b.quran_logs);
}

#[test]
fn a_deleted_log_stays_deleted_on_both() {
    let (mut backend, [(mut first, mut a), (mut second, mut b)]) = two_devices();
    log(&mut a, FIRST, 0..10, &[]);
    sync(&mut first, &mut backend, &mut a);
    sync(&mut second, &mut backend, &mut b);
    assert_eq!(ids(&b), [FIRST]);

    a.replace_quran_log(FIRST, None, 2).unwrap();
    sync(&mut first, &mut backend, &mut a);
    // The second device still has the log when it next syncs.
    b.settings.quran_plan.new_paused = true;
    sync(&mut second, &mut backend, &mut b);
    sync(&mut first, &mut backend, &mut a);
    sync(&mut second, &mut backend, &mut b);

    for records in [&a, &b] {
        assert!(records.quran_logs.is_empty());
        assert!(records.cleared_quran_logs.contains_key(&FIRST));
    }
}

#[test]
fn a_log_dropped_from_the_records_is_sent_as_deleted() {
    let (mut backend, [(mut first, mut a), _]) = two_devices();
    log(&mut a, FIRST, 0..10, &[]);
    sync(&mut first, &mut backend, &mut a);
    a.quran_logs.clear();
    a.quran_log_revisions.clear();

    first.capture(&a).unwrap();

    assert_eq!(
        first
            .outbox()
            .iter()
            .map(|row| &row.change)
            .collect::<Vec<_>>(),
        [&Change::QuranLog {
            id: FIRST,
            log: None
        }]
    );
}

#[test]
fn memorised_before_is_one_row_for_the_account() {
    let (mut backend, [(mut first, mut a), (mut second, mut b)]) = two_devices();
    before(&mut a, 0..10);
    before(&mut b, 0..20);

    sync(&mut first, &mut backend, &mut a);
    sync(&mut second, &mut backend, &mut b);
    sync(&mut first, &mut backend, &mut a);

    assert_eq!(ids(&a), [QuranLogId::BEFORE]);
    assert_eq!(a.quran_logs, b.quran_logs);
    assert_eq!(a.quran_logs[0].log().ranges.pairs(), [(0, 20)]);
}

#[test]
fn a_log_names_a_deed_by_its_lasting_key() {
    let mut backend = FakeBackend::new(1_000);
    let mut first = (Sync::new("first").unwrap(), history("first"));
    log(&mut first.1, FIRST, 0..10, &[DeedId(1)]);
    sync(&mut first.0, &mut backend, &mut first.1);
    // The second device has its own deed 1.
    let mut second = history("second");
    sync(&mut Sync::new("second").unwrap(), &mut backend, &mut second);

    let filled = second.quran_logs[0].filled()[0];

    assert_ne!(filled, DeedId(1));
    assert_eq!(second.names[&filled], DeedName::Text("first".to_owned()));
    assert_eq!(second.sync.deed_keys[&filled].install, "first");
}

#[test]
fn a_log_of_a_merged_starter_copy_follows_the_kept_deed() {
    let mut backend = FakeBackend::new(1_000);
    let mut first = Sync::new("first").unwrap();
    let mut a = OwnerData {
        last_deed_id: 2,
        deeds: vec![deed(1), deed(2)],
        ..OwnerData::default()
    };
    for id in [1, 2] {
        a.setup
            .starter_keys
            .insert(DeedId(id), "quran_memorising".to_owned());
    }
    sync(&mut first, &mut backend, &mut a);
    let mut second = Sync::new("second").unwrap();
    let mut b = OwnerData::default();
    sync(&mut second, &mut backend, &mut b);
    // The second device logs on the copy while the first one merges the copies.
    log(&mut b, FIRST, 0..10, &[DeedId(2)]);
    a.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new());
    sync(&mut first, &mut backend, &mut a);

    sync(&mut second, &mut backend, &mut b);
    sync(&mut first, &mut backend, &mut a);

    let kept = b.deeds[0].id;
    assert_eq!(b.deeds.len(), 1);
    assert_eq!(b.quran_logs[0].filled(), [kept]);
    assert_eq!(a.quran_logs[0].filled(), [a.deeds[0].id]);
}

#[test]
fn a_log_keeps_its_deed_after_an_install_collision() {
    let mut backend = FakeBackend::new(1_000);
    let mut first = Sync::new("shared").unwrap();
    let mut second = first.clone();
    let mut a = history("first");
    let mut b = history("second");
    log(&mut b, FIRST, 0..10, &[DeedId(1)]);
    sync(&mut first, &mut backend, &mut a);
    let Err(SyncError::Collision(collision)) = run(second.sync(&mut backend, &mut b, || 1_000))
    else {
        panic!("expected an operation collision");
    };
    second
        .recover_collision(&collision, "fresh", &mut b)
        .unwrap();
    sync(&mut second, &mut backend, &mut b);

    let mut reader = OwnerData::default();
    sync(&mut Sync::new("reader").unwrap(), &mut backend, &mut reader);

    let filled = reader.quran_logs[0].filled()[0];
    assert_eq!(reader.names[&filled], DeedName::Text("second".to_owned()));
}

#[test]
fn an_account_with_no_logs_sends_the_same_rows_as_before() {
    let mut engine = Sync::new("phone").unwrap();

    engine.capture(&history("shared")).unwrap();

    assert_eq!(
        serde_json::to_string(engine.outbox()).unwrap(),
        concat!(
            r#"[{"install":"phone","operation":1,"change":{"Deed":{"id":{"install":"phone","sequence":1},"#,
            r#""row":{"created_on":20807,"archived_from":null,"past_archives":[],"#,
            r#""name":{"text":"shared"},"starter_key":null}}}},"#,
            r#"{"install":"phone","operation":2,"change":{"Rule":{"id":{"install":"phone","sequence":1},"#,
            r#""from_day":20807,"rule":{"schedule":"every_day","target":null,"#,
            r#""category":"quran","slot":"any_time"}}}},"#,
            r#"{"install":"phone","operation":3,"change":{"Mark":{"id":{"install":"phone","sequence":1},"#,
            r#""day":20807,"entry":{"mark":"done","entered_on":20807}}}}]"#
        )
    );
}

#[test]
fn an_engine_saved_before_the_plan_setting_pushes_nothing_new() {
    let (_, [(first, a), _]) = two_devices();
    let mut saved: Value = serde_json::to_value(&first).unwrap();
    saved["observed"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["Setting"].get("QuranPlan").is_none());
    let mut upgraded: Sync = serde_json::from_value(saved).unwrap();

    upgraded.capture(&a).unwrap();

    assert!(upgraded.outbox().is_empty());
}

#[test]
fn the_plan_reaches_the_other_device_and_so_does_going_back() {
    let (mut backend, [(mut first, mut a), (mut second, mut b)]) = two_devices();
    let chosen = QuranPlan {
        direction: Some("from_faatiha".to_owned()),
        new_paused: true,
    };
    a.settings.quran_plan = chosen.clone();
    sync(&mut first, &mut backend, &mut a);
    sync(&mut second, &mut backend, &mut b);
    assert_eq!(b.settings.quran_plan, chosen);

    b.settings.quran_plan = QuranPlan::default();
    second.capture(&b).unwrap();
    assert_eq!(plan_rows(second.outbox()), [&QuranPlan::default()]);
    sync(&mut second, &mut backend, &mut b);
    sync(&mut first, &mut backend, &mut a);

    assert_eq!(a.settings.quran_plan, QuranPlan::default());
}

#[test]
fn a_new_device_keeps_the_account_plan() {
    let (mut backend, [(mut first, mut a), _]) = two_devices();
    a.settings.quran_plan.new_paused = true;
    sync(&mut first, &mut backend, &mut a);

    let mut fresh = OwnerData::default();
    sync(&mut Sync::new("third").unwrap(), &mut backend, &mut fresh);

    assert!(fresh.settings.quran_plan.new_paused);
}

#[test]
fn a_watcher_reads_the_logs_and_the_plan() {
    let (mut backend, [(mut first, mut a), _]) = two_devices();
    before(&mut a, 0..10);
    log(&mut a, FIRST, 10..12, &[DeedId(1)]);
    a.settings.quran_plan.new_paused = true;
    sync(&mut first, &mut backend, &mut a);
    let mut view = WatchView::new().unwrap();

    view.apply(run(backend.pull(0)).unwrap()).unwrap();

    let seen = view.records();
    assert_eq!(ids(seen), [QuranLogId::BEFORE, FIRST]);
    let watched = seen.quran_logs[1].filled()[0];
    assert_eq!(seen.names[&watched], DeedName::Text("shared".to_owned()));
    assert!(seen.settings.quran_plan.new_paused);
    let restored = WatchView::restore(&view.save().unwrap()).unwrap();
    assert!(restored == view);
}

fn wire_log(id: &str, log: Value) -> Value {
    json!({"QuranLog": {"id": id, "log": log}})
}

fn wire_body(ranges: Value) -> Value {
    json!({"kind": "memorised", "day": 20807, "ranges": ranges, "filled": [], "entered_on": 20807})
}

/// What a watcher gets from a stream of this one change.
fn watched(change: Value) -> Result<WatchView, SyncError> {
    let page: Batch = serde_json::from_value(json!({
        "cursor": 1,
        "changes": [{
            "pending": {"install": "source", "operation": 1, "change": change},
            "stamp": {"received_at": 1000, "sequence": 1}
        }]
    }))
    .unwrap();
    let mut view = WatchView::new()?;
    view.apply(page)?;
    Ok(view)
}

#[test]
fn a_log_row_that_breaks_a_limit_is_an_error() {
    let id = "0000000000000000000000000000000a";
    let before_id = "00000000000000000000000000000001";
    let keys: Vec<Value> = (1..=9)
        .map(|sequence| json!({"install": "source", "sequence": sequence}))
        .collect();
    let many: Vec<[u32; 2]> = (0..201).map(|at| [at * 2, at * 2 + 1]).collect();
    let with = |key: &str, value: Value| {
        let mut body = wire_body(json!([[0, 2]]));
        body[key] = value;
        body
    };
    assert!(watched(wire_log(id, wire_body(json!([[0, 2]])))).is_ok());
    for (label, change) in [
        ("reversed", wire_log(id, wire_body(json!([[2, 0]])))),
        (
            "out of order",
            wire_log(id, wire_body(json!([[4, 6], [0, 2]]))),
        ),
        ("nothing memorised", wire_log(id, wire_body(json!([])))),
        ("past the end", wire_log(id, wire_body(json!([[0, 12473]])))),
        ("201 ranges", wire_log(id, wire_body(json!(many)))),
        ("nine deeds", wire_log(id, with("filled", json!(keys)))),
        (
            "a deed with no number",
            wire_log(
                id,
                with("filled", json!([{"install": "source", "sequence": 0}])),
            ),
        ),
        (
            "no id",
            wire_log(
                "00000000000000000000000000000000",
                wire_body(json!([[0, 2]])),
            ),
        ),
        (
            "before under this id",
            wire_log(id, with("kind", json!("before"))),
        ),
        (
            "a day on the before id",
            wire_log(before_id, wire_body(json!([[0, 2]]))),
        ),
    ] {
        assert!(
            matches!(watched(change), Err(SyncError::Invalid(_))),
            "{label}"
        );
    }
}

#[test]
fn a_plan_with_a_bad_direction_is_an_error() {
    let plan = |direction: &str| json!({"Setting": {"QuranPlan": {"direction": direction, "new_paused": false}}});
    assert!(watched(plan(&"a".repeat(128))).is_ok());
    for direction in [String::new(), "a".repeat(129)] {
        assert!(matches!(
            watched(plan(&direction)),
            Err(SyncError::Invalid(reason)) if reason == RowError::QuranDirection.into()
        ));
    }
}

#[test]
fn a_log_kind_this_build_does_not_know_is_kept_unread() {
    let mut body = wire_body(json!([[0, 2]]));
    body["kind"] = json!("listened");

    let view = watched(wire_log("0000000000000000000000000000000a", body)).unwrap();

    assert!(view.records().quran_logs.is_empty());
    assert_eq!(view.cursor(), 1);
}

#[test]
fn a_log_row_is_written_with_every_field() {
    let (mut backend, [(mut first, mut a), _]) = two_devices();
    log(&mut a, FIRST, 0..10, &[DeedId(1)]);
    before(&mut a, 20..30);
    a.settings.quran_plan.new_paused = true;
    first.capture(&a).unwrap();

    let sent: Vec<String> = first
        .outbox()
        .iter()
        .map(|row| serde_json::to_string(&row.change).unwrap())
        .collect();

    assert_eq!(
        sent,
        [
            concat!(
                r#"{"QuranLog":{"id":"00000000000000000000000000000001","log":{"kind":"before","#,
                r#""day":null,"ranges":[[20,30]],"filled":[],"entered_on":20807}}}"#
            ),
            concat!(
                r#"{"QuranLog":{"id":"0000000000000000000000000000000a","log":{"kind":"memorised","#,
                r#""day":20807,"ranges":[[0,10]],"filled":[{"install":"first","sequence":1}],"#,
                r#""entered_on":20807}}}"#
            ),
            r#"{"Setting":{"QuranPlan":{"direction":null,"new_paused":true}}}"#,
        ]
    );
    sync(&mut first, &mut backend, &mut a);
    assert!(matches!(
        run(backend.pull(0)).unwrap().changes.last(),
        Some(BatchRow::Readable(_))
    ));
}
