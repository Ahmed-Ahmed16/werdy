//! What logging on the Quran page does to the day's deeds (#530): the rules
//! that protect the numbers.

use werdy_core::{Amount, DeedId, Fill, HalfAyahs, Mark, MarkEntry, QuranLogKind, WerdyDay};
use werdy_store::{MemoryStore, Store, merge_records};

use super::{TestResult, started, today};
use crate::state::{AppState, Effect, Job, NewLog, PlanView, Removal, Tap};

fn pages(hundredths: u64) -> Amount {
    Amount::from_hundredths(hundredths).unwrap_or(Amount::MAX)
}

/// Some half pages of Al Mulk, each half a page.
fn half_page(nth: u32) -> HalfAyahs {
    let data = crate::quran::data().map(|data| &data.mushaf);
    let half = if nth.is_multiple_of(2) {
        werdy_core::PageHalf::First
    } else {
        werdy_core::PageHalf::Second
    };
    HalfAyahs::new(data.and_then(|mushaf| mushaf.half_page(562 + nth / 2, half)))
}

fn memorised(nth: u32, day: WerdyDay) -> NewLog {
    NewLog {
        kind: QuranLogKind::Memorised,
        ranges: half_page(nth),
        day,
        reading: false,
    }
}

fn plan(new: Option<u64>) -> PlanView {
    PlanView {
        direction: "from_naas".into(),
        new: new.map(pages),
        revise: Amount::whole(20),
    }
}

/// Five prayers and a saved plan of one new page a day.
fn planned(store: &MemoryStore) -> Result<(AppState, DeedId), Box<dyn std::error::Error>> {
    let mut state = started(store)?;
    state.write_decimals = true;
    assert!(state.save_quran_plan(&plan(Some(100))));
    state.save_to(store);
    let deed = state.quran_deed(Job::Memorise).ok_or("no deed")?;
    Ok((state, deed))
}

fn entry(state: &AppState, deed: DeedId, day: WerdyDay) -> Option<MarkEntry> {
    state.data.marks.get(&(deed, day)).copied()
}

fn mark(state: &AppState, deed: DeedId) -> Option<Mark> {
    entry(state, deed, state.today).map(|entry| entry.mark)
}

fn count(hundredths: u64) -> Option<Mark> {
    Some(Mark::Count(pages(hundredths)))
}

#[test]
fn saving_a_plan_adds_the_deeds_with_their_targets_from_today() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    let revise = state.quran_deed(Job::Revise).ok_or("no deed")?;
    let target = |state: &AppState, id: DeedId, day: WerdyDay| {
        let deed = state.data.deeds.iter().find(|deed| deed.id == id);
        deed.and_then(|deed| deed.rule_on(day))
            .and_then(|rule| rule.target.as_ref().map(|target| target.amount()))
    };
    assert_eq!(target(&state, deed, state.today), Some(Amount::whole(1)));
    assert_eq!(target(&state, revise, state.today), Some(Amount::whole(20)));
    assert_eq!(target(&state, deed, state.today.previous()?), None);
    assert_eq!(state.quran_plan_view(), plan(Some(100)));

    // Pausing keeps the deed and its target.
    assert!(state.save_quran_plan(&plan(None)));
    state.save_to(&store);
    assert_eq!(state.quran_plan_view().new, None);
    assert_eq!(target(&state, deed, state.today), Some(Amount::whole(1)));
    assert!(
        store
            .load()?
            .ok_or("nothing")?
            .settings
            .quran_plan
            .new_paused
    );

    // A set chosen or dropped later does not take the added deed away.
    state.toggle_set("sunnah_prayers")?;
    assert_eq!(state.quran_deed(Job::Memorise), Some(deed));
    let held = state.data.deeds.iter().find(|held| held.id == deed);
    assert!(held.is_some_and(|held| !held.is_archived_on(state.today)));
    Ok(())
}

#[test]
fn a_confirm_adds_the_pages_and_undo_puts_the_exact_marks_back() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    state.set_count(deed, pages(25));
    state.save_to(&store);
    let earlier = entry(&state, deed, state.today);
    let log = memorised(0, state.today);
    assert_eq!(
        state.quran_lines(&log)[0].effect,
        Effect::Fill(Fill::Count {
            before: pages(25),
            after: pages(75)
        })
    );

    let undo = state.log_quran(&store, &log).ok_or("not logged")?;
    state.save_to(&store);
    assert_eq!(mark(&state, deed), count(75));
    assert_eq!(state.data.quran_logs.len(), 1);
    assert_eq!(state.data.quran_logs[0].filled(), [deed]);

    state.undo_quran(&store, &undo);
    state.save_to(&store);
    assert_eq!(entry(&state, deed, state.today), earlier);
    assert!(state.data.quran_logs.is_empty());
    assert!(store.load()?.ok_or("nothing")?.quran_logs.is_empty());
    Ok(())
}

#[test]
fn deleting_a_log_takes_its_pages_off_and_clears_at_zero() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    state.log_quran(&store, &memorised(0, state.today));
    let first = state.data.quran_logs[0].id();
    state.save_to(&store);
    state.log_quran(&store, &memorised(1, state.today));
    state.save_to(&store);
    assert_eq!(mark(&state, deed), count(100));

    assert_eq!(
        state.quran_removals(first),
        [Removal {
            deed,
            change: Some((Mark::Count(pages(100)), count(50)))
        }]
    );
    state.delete_quran(&store, first);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), count(50));

    let second = state.data.quran_logs[0].id();
    state.delete_quran(&store, second);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), None, "cleared, not missed");
    assert!(state.data.quran_logs.is_empty());
    Ok(())
}

#[test]
fn a_deed_without_a_target_stays_done_until_its_last_log_goes() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.write_decimals = true;
    state.toggle_set("quran")?;
    state.save_to(&store);
    let deed = state.quran_deed(Job::Memorise).ok_or("no deed")?;
    let log = |state: &mut AppState, nth| {
        let undo = state.log_quran(&store, &memorised(nth, state.today));
        state.save_to(&store);
        undo.ok_or("not logged")
    };
    let delete = |state: &mut AppState, id| {
        state.delete_quran(&store, id);
        state.save_to(&store);
    };
    let first = log(&mut state, 0)?.id;
    let second = log(&mut state, 1)?.id;
    assert_eq!(mark(&state, deed), Some(Mark::Done));

    delete(&mut state, first);
    assert_eq!(mark(&state, deed), Some(Mark::Done));
    delete(&mut state, second);
    assert_eq!(mark(&state, deed), None);

    // Taking back the log that marked it, after another one of the day came.
    let marked = log(&mut state, 2)?;
    let later = log(&mut state, 3)?;
    state.undo_quran(&store, &marked);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), Some(Mark::Done));
    state.undo_quran(&store, &later);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), None);
    Ok(())
}

#[test]
fn a_log_after_a_hand_done_leaves_the_mark_and_counts_once() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    state.tap_counted(deed, Tap::Done, Amount::whole(1));
    state.save_to(&store);
    let earlier = entry(&state, deed, state.today);

    state.log_quran(&store, &memorised(0, state.today));
    state.save_to(&store);
    assert_eq!(entry(&state, deed, state.today), earlier);
    assert_eq!(state.data.quran_logs[0].filled(), []);

    let id = state.data.quran_logs[0].id();
    state.delete_quran(&store, id);
    state.save_to(&store);
    assert_eq!(entry(&state, deed, state.today), earlier);
    Ok(())
}

#[test]
fn a_log_can_be_for_yesterday_and_no_earlier() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.write_decimals = true;
    state.toggle_set("quran")?;
    state.save_to(&store);
    let deed = state.quran_deed(Job::Memorise).ok_or("no deed")?;
    // A day later, so that the deed was there yesterday.
    state.update_today(today()?.next()?);
    let yesterday = today()?;

    assert!(state.log_quran(&store, &memorised(0, yesterday)).is_some());
    state.save_to(&store);
    let filled = entry(&state, deed, yesterday).ok_or("not filled")?;
    assert!(!filled.is_late_for(yesterday));
    assert_eq!(mark(&state, deed), None);

    let older = yesterday.previous()?;
    assert_eq!(state.log_quran(&store, &memorised(1, older)), None);
    assert_eq!(state.data.quran_logs.len(), 1);
    Ok(())
}

#[test]
fn reading_fills_its_deed_only_when_ticked_and_revising_adds_no_progress() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.write_decimals = true;
    state.toggle_set("quran")?;
    state.save_to(&store);
    let reading = state.quran_deed(Job::Reading).ok_or("no deed")?;
    let log = NewLog {
        kind: QuranLogKind::Revised,
        ..memorised(0, state.today)
    };
    state.log_quran(&store, &log);
    state.save_to(&store);
    assert_eq!(mark(&state, reading), None);
    assert!(state.quran_records().held.is_empty());

    let ticked = NewLog {
        reading: true,
        ..log
    };
    state.log_quran(&store, &ticked);
    state.save_to(&store);
    assert_eq!(mark(&state, reading), count(50));
    Ok(())
}

// Both phones log half a page while apart. Both logs stay, the later mark
// wins, and the page offers the count the logs add up to.
#[test]
fn two_devices_keep_both_logs_and_the_count_can_be_made_whole() -> TestResult {
    let store = MemoryStore::default();
    let (mut here, deed) = planned(&store)?;
    let other = MemoryStore::default();
    let mut there = here.clone();
    other.save(&store.load()?.ok_or("nothing")?)?;

    here.log_quran(&store, &memorised(0, here.today));
    here.save_to(&store);
    there.log_quran(&other, &memorised(1, there.today));
    there.save_to(&other);
    let merged = merge_records(
        &store.load()?.ok_or("nothing")?,
        &other.load()?.ok_or("nothing")?,
    )?;
    store.save(&merged)?;
    here.reload_from(&store);

    assert_eq!(here.data.quran_logs.len(), 2);
    assert_eq!(mark(&here, deed), count(50));
    let behind = here.quran_behind();
    assert_eq!(behind.len(), 1);
    assert_eq!((behind[0].count, behind[0].logged), (pages(50), pages(100)));

    here.make_count(&store, deed);
    here.save_to(&store);
    assert_eq!(mark(&here, deed), count(100));
    assert!(here.quran_behind().is_empty());
    Ok(())
}
