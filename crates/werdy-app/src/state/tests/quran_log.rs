//! What logging on the Quran page does to the day's deeds (#530): the rules
//! that protect the numbers.

use werdy_core::{
    Amount, DeedId, Direction, Fill, HalfAyahs, Mark, MarkEntry, QuranLogKind, WerdyDay,
};
use werdy_store::{MemoryStore, Store, merge_records};

use super::{BrokenStore, SwitchingStore, TestResult, started, today};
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

/// Saves the plan from a sheet opened just now.
fn save_plan(state: &mut AppState, store: &dyn Store, plan: &PlanView) -> bool {
    let opened = state.quran_plan_view();
    let saved = state.save_quran_plan(store, &opened, plan);
    state.save_to(store);
    saved
}

/// Five prayers and a saved plan of one new page a day.
fn planned(store: &dyn Store) -> Result<(AppState, DeedId), Box<dyn std::error::Error>> {
    let mut state = started(store)?;
    state.write_decimals = true;
    assert!(save_plan(&mut state, store, &plan(Some(100))));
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
    assert!(save_plan(&mut state, &store, &plan(None)));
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

/// The pages target of a job's deed today.
fn target(state: &AppState, job: Job) -> Option<Amount> {
    let id = state.quran_deed(job)?;
    let deed = state.data.deeds.iter().find(|deed| deed.id == id)?;
    let rule = deed.rule_on(state.today)?;
    rule.target.as_ref().map(|target| target.amount())
}

#[test]
fn a_plan_sheet_writes_only_what_was_changed_on_it() -> TestResult {
    let store = MemoryStore::default();
    let (mut here, _) = planned(&store)?;
    let mut there = here.clone();
    let opened = here.quran_plan_view();

    // Another phone lowers the revision and pauses while the sheet is open.
    let newer = PlanView {
        new: None,
        revise: Amount::whole(5),
        ..opened.clone()
    };
    assert!(save_plan(&mut there, &store, &newer));

    let chosen = PlanView {
        direction: "from_faatiha".into(),
        ..opened.clone()
    };
    // The sync brings it here while the sheet is still open.
    here.reload_from(&store);
    assert!(here.save_quran_plan(&store, &opened, &chosen));
    here.save_to(&store);
    assert_eq!(target(&here, Job::Revise), Some(Amount::whole(5)));
    let view = here.quran_plan_view();
    assert_eq!((view.direction.as_str(), view.new), ("from_faatiha", None));
    Ok(())
}

// The sheet shows the way the answer implies. Only showing it never writes it
// over a plan saved meanwhile.
#[test]
fn an_untouched_direction_does_not_write_over_a_newer_plan() -> TestResult {
    let data = crate::quran::data().ok_or("no data")?;
    let store = MemoryStore::default();
    let mut here = started(&store)?;
    let answer = data.mushaf.surah_run(Direction::FromStart, 2);
    here.save_memorised_before(&store, None, answer);
    here.save_to(&store);
    let mut there = here.clone();
    let opened = here.quran_plan_view();
    assert_eq!(opened.direction, "from_faatiha");

    let newer = PlanView {
        direction: "from_naas".into(),
        ..opened.clone()
    };
    assert!(save_plan(&mut there, &store, &newer));
    assert!(here.save_quran_plan(&store, &opened, &opened));
    assert_eq!(here.quran_plan_view().direction, "from_naas");
    Ok(())
}

// The first plan writes the way it showed, touched or not.
#[test]
fn a_first_plan_keeps_the_direction_it_showed() -> TestResult {
    let data = crate::quran::data().ok_or("no data")?;
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let answer = data.mushaf.surah_run(Direction::FromStart, 2);
    state.save_memorised_before(&store, None, answer);
    state.save_to(&store);
    let opened = state.quran_plan_view();
    assert!(state.save_quran_plan(&store, &opened, &opened));
    assert_eq!(
        state.data.settings.quran_plan.direction.as_deref(),
        Some("from_faatiha")
    );
    Ok(())
}

// The plan turns a done mark from a log into what the logs add up to.
#[test]
fn a_plan_set_after_a_log_counts_only_what_was_logged() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.write_decimals = true;
    state.toggle_set("quran")?;
    state.save_to(&store);
    let deed = state.quran_deed(Job::Memorise).ok_or("no deed")?;
    let undo = state.log_quran(&store, &memorised(0, state.today));
    state.save_to(&store);
    assert_eq!(mark(&state, deed), Some(Mark::Done));

    assert!(save_plan(&mut state, &store, &plan(Some(200))));
    assert_eq!(mark(&state, deed), count(50));
    // A log later that day counts too.
    state.log_quran(&store, &memorised(1, state.today));
    state.save_to(&store);
    assert_eq!(mark(&state, deed), count(100));

    let second = state.data.quran_logs.iter().map(|entry| entry.id());
    let second = second.filter(|id| Some(*id) != undo.as_ref().map(|undo| undo.id));
    let second: Vec<_> = second.collect();
    state.delete_quran(&store, second[0]);
    state.undo_quran(&store, &undo.ok_or("not logged")?);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), None);
    Ok(())
}

#[test]
fn a_hand_done_after_a_log_survives_undo_and_delete() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    let undo = state.log_quran(&store, &memorised(0, state.today));
    state.save_to(&store);
    state.tap_counted(deed, Tap::Done, Amount::whole(1));
    state.save_to(&store);
    let by_hand = entry(&state, deed, state.today);
    let id = state.data.quran_logs[0].id();
    assert_eq!(state.quran_removals(id), []);

    let mut deleting = state.clone();
    state.undo_quran(&store, &undo.ok_or("not logged")?);
    assert_eq!(entry(&state, deed, state.today), by_hand);
    assert!(state.data.quran_logs.is_empty());

    deleting.delete_quran(&MemoryStore::default(), id);
    assert_eq!(entry(&deleting, deed, deleting.today), by_hand);
    Ok(())
}

#[test]
fn undo_takes_back_only_its_own_log_whatever_came_after() -> TestResult {
    // Another log, then a count typed by hand, then another tab.
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    let first = state.log_quran(&store, &memorised(0, state.today));
    let first = first.ok_or("not logged")?;
    state.log_quran(&store, &memorised(1, state.today));
    state.save_to(&store);
    state.undo_quran(&store, &first);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), count(50));
    assert_eq!(state.data.quran_logs.len(), 1);

    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    let undo = state.log_quran(&store, &memorised(0, state.today));
    state.set_count(deed, pages(70));
    state.save_to(&store);
    state.undo_quran(&store, &undo.ok_or("not logged")?);
    assert_eq!(mark(&state, deed), count(20));

    let store = MemoryStore::default();
    let (mut here, deed) = planned(&store)?;
    let undo = here.log_quran(&store, &memorised(0, here.today));
    here.save_to(&store);
    let mut there = here.clone();
    there.log_quran(&store, &memorised(1, there.today));
    there.save_to(&store);
    here.undo_quran(&store, &undo.ok_or("not logged")?);
    here.save_to(&store);
    assert_eq!(mark(&here, deed), count(50));
    let saved = store.load()?.ok_or("nothing")?;
    assert_eq!(saved.quran_logs.len(), 1);
    Ok(())
}

#[test]
fn a_plan_leaves_a_deed_a_cohort_locked() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    // The lock comes with the synced records.
    let mut records = store.load()?.ok_or("nothing")?;
    records.cohort_locked_deeds.insert(deed);
    store.save(&records)?;
    state.reload_from(&store);
    assert!(save_plan(&mut state, &store, &plan(Some(200))));
    assert_eq!(target(&state, Job::Memorise), Some(Amount::whole(1)));
    Ok(())
}

#[test]
fn nothing_is_logged_undone_or_deleted_into_another_account() -> TestResult {
    let store = SwitchingStore::default();
    let (mut state, _) = planned(&store)?;
    let undo = state.log_quran(&store, &memorised(0, state.today));
    let undo = undo.ok_or("not logged")?;
    state.save_to(&store);
    let records = store.inner.load()?;

    let switched = |state: &mut AppState, act: &dyn Fn(&mut AppState)| {
        store.switches_on_load.set(true);
        act(state);
    };
    let mut other = state.clone();
    switched(&mut other, &|app| {
        assert_eq!(app.log_quran(&store, &memorised(1, app.today)), None);
    });
    let mut other = state.clone();
    switched(&mut other, &|app| app.undo_quran(&store, &undo));
    assert_eq!(store.inner.load()?, records);
    let mut other = state.clone();
    switched(&mut other, &|app| app.delete_quran(&store, undo.id));
    assert_eq!(store.inner.load()?, records);
    Ok(())
}

#[test]
fn nothing_is_logged_undone_or_deleted_when_the_records_cannot_be_read() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    let undo = state.log_quran(&store, &memorised(0, state.today));
    let undo = undo.ok_or("not logged")?;
    state.save_to(&store);

    assert_eq!(
        state.log_quran(&BrokenStore, &memorised(1, state.today)),
        None
    );
    state.undo_quran(&BrokenStore, &undo);
    state.delete_quran(&BrokenStore, undo.id);
    assert_eq!(mark(&state, deed), count(50));
    assert_eq!(state.data.quran_logs.len(), 1);
    Ok(())
}

// A half page of memorising rarely covers exactly 0.5. Everything says 0.5.
#[test]
fn a_log_counts_the_same_amount_everywhere() -> TestResult {
    let store = MemoryStore::default();
    let (mut state, deed) = planned(&store)?;
    let mushaf = &crate::quran::data().ok_or("no data")?.mushaf;
    let mut held = HalfAyahs::new(mushaf.juz(30));
    let mut ids = Vec::new();
    while ids.len() < 2 {
        let next = mushaf.next_to_memorise(&held, werdy_core::Direction::FromEnd, pages(50));
        assert!(!next.is_empty(), "no portion off 0.5 was found");
        held = HalfAyahs::new([held.ranges(), next.ranges()].concat());
        if mushaf.amount(&next) == pages(50) || mushaf.log_amount(&next) != pages(50) {
            continue;
        }
        let log = NewLog {
            ranges: next,
            ..memorised(0, state.today)
        };
        ids.push(state.log_quran(&store, &log).ok_or("not logged")?.id);
        state.save_to(&store);
    }
    assert_eq!(mark(&state, deed), count(100));
    assert!(state.quran_behind().is_empty());
    state.delete_quran(&store, ids[0]);
    state.save_to(&store);
    assert_eq!(mark(&state, deed), count(50));
    Ok(())
}
