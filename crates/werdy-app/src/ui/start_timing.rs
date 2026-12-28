//! Cold start timings with a three year history (#444). They print and do
//! not fail, so run them by hand to compare two versions of the code:
//! `cargo test --release -p werdy-app start_timing -- --ignored --nocapture`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::rc::Rc;
use std::time::{Duration, Instant};

use werdy_store::{MemoryStore, OwnerData, Store};
use werdy_sync::Session;

use super::start_app_state;
use crate::account::{AccountStore, storage::MemoryVault};
use crate::platform::DataMode;

const RUNS: u32 = 5;

/// The large history, opened the way a normal day opens: badges settled,
/// this version seen and today's welcome shown, so the start writes nothing.
fn history() -> OwnerData {
    let mut records = werdy_bench::history(werdy_bench::Scale::LARGE).unwrap();
    let today = crate::platform::today().unwrap();
    let scratch = MemoryStore::default();
    scratch.save(&records).unwrap();
    let mut state = crate::state::AppState::start(&scratch, today, crate::starter::slot_order());
    state.settle_badges_on_open(&scratch);
    records
        .seen
        .celebrated_badges
        .clone_from(&state.data.seen.celebrated_badges);
    records.seen.last_seen_version = Some(crate::whats_new::CURRENT_VERSION.to_owned());
    records.seen.last_welcome_day = Some(today);
    records
}

fn session() -> Session {
    Session {
        access_token: "access".into(),
        refresh_token: "refresh".into(),
        expires_at: u64::MAX / 2,
        user_id: "00000000-0000-4000-8000-000000000444".into(),
        email: None,
    }
}

/// The fastest of the runs. Each run sets up its storage first and times
/// only what `work` measures and returns.
fn best(mut work: impl FnMut() -> Duration) -> Duration {
    (0..RUNS).map(|_| work()).min().unwrap_or_default()
}

fn print(name: &str, time: Duration) {
    println!("{name:<48} {:>12.3} ms", time.as_secs_f64() * 1000.0);
}

#[test]
#[ignore = "a timing to run by hand, see the module comment"]
fn start_timing() {
    let records = history();

    let signed_out = best(|| {
        let saved = Rc::new(MemoryStore::default());
        saved.save(&records).unwrap();
        let start = Instant::now();
        let store = AccountStore::open(saved, Rc::new(MemoryVault::default()), true);
        let state = start_app_state(DataMode::Normal, &store).unwrap();
        let took = start.elapsed();
        assert_eq!(state.data.deeds.len(), records.deeds.len());
        took
    });

    let vault = Rc::new(MemoryVault::default());
    let first = AccountStore::open(Rc::new(MemoryStore::default()), vault.clone(), true);
    first.sign_in(session(), &records).unwrap();
    let signed_in = best(|| {
        let start = Instant::now();
        let store = AccountStore::open(Rc::new(MemoryStore::default()), vault.clone(), true);
        let state = start_app_state(DataMode::Normal, &store).unwrap();
        let took = start.elapsed();
        assert_eq!(state.data.deeds.len(), records.deeds.len());
        took
    });

    print("start: signed out, open and first state", signed_out);
    print("start: signed in, open and first state", signed_in);
}
