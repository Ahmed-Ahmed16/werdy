mod adhkar;
mod quran;
mod quran_log;
mod reminders;
mod stale_edits;

use std::cell::Cell;
use std::collections::BTreeSet;
use werdy_core::{
    Amount, CategoryKey, DayNote, Deed, DeedId, DeedRule, Error, ExcuseCredit, HijriOffset, Mark,
    Period, Schedule, SlotKey, Target, WerdyDay,
};
use werdy_store::{
    Digits, Location, MemoryStore, OwnerData, PrayerMethod, Store, StoreError, Theme,
};

use super::marks::{set_counted, tapped, tapped_counted};
use super::navigation::viewing_after_today_change;
use super::{
    AppState, EditorDraft, EditorError, LocationRequest, SaveStatus, Screen, SettingsPage, Tap,
    is_on, is_on_counted,
};
use crate::starter::{five_prayers, slot_order};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn place_request_finds_then_accepts_location() -> TestResult {
    let mut request = LocationRequest::default();
    let id = request.start().ok_or("location request did not start")?;
    assert!(request.is_finding());
    assert!(request.start().is_none());
    assert!(request.succeed(id));
    assert!(!request.is_finding());
    assert_eq!(request.error_key(), None);
    Ok(())
}

#[test]
fn place_request_error_shows_alert_and_retry_clears_it() -> TestResult {
    let mut request = LocationRequest::default();
    let id = request.start().ok_or("location request did not start")?;
    assert!(request.fail(id));
    assert!(!request.is_finding());
    assert_eq!(request.error_key(), Some("location-error"));
    assert!(request.start().is_some());
    assert!(request.is_finding());
    assert_eq!(request.error_key(), None);
    Ok(())
}

#[test]
fn manual_choice_in_another_tab_cancels_pending_detection() -> TestResult {
    use werdy_store::LocationChoice;
    let store = MemoryStore::default();
    let mut first = AppState::start(&store, today()?, slot_order());
    first.show_screen(Screen::FirstRunLocation);
    first.choose_first_run_location(LocationChoice::Automatic);
    first.save_to(&store);
    let id = first
        .location_request
        .start()
        .ok_or("request did not start")?;
    let mut second = AppState::start(&store, today()?, slot_order());
    second.choose_first_run_location(LocationChoice::Manual);
    second.save_to(&store);
    first.reload_from(&store);
    assert_eq!(
        first.data.setup.first_run.location_choice,
        LocationChoice::Manual
    );
    let gps = Location::new(None, None, 31.0, 32.0).ok_or("bad GPS place")?;
    assert!(!first.accept_location(id, gps)?);
    assert!(!first.location_request.fail(id));
    Ok(())
}

#[test]
fn a_method_chosen_while_gps_is_pending_survives_the_reply_and_restart() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let id = state
        .location_request
        .start()
        .ok_or("request did not start")?;
    state.set_prayer_method(PrayerMethod::UmmAlQura);
    let gps = Location::new(None, None, 30.0, 31.0).ok_or("bad place")?;
    assert!(state.accept_location(id, gps.clone())?);
    state.save_to(&store);
    let settings = started(&store)?.data.settings.clone();
    assert_eq!(settings.location, Some(gps));
    assert_eq!(settings.prayer_method, PrayerMethod::UmmAlQura);
    Ok(())
}

#[test]
fn chosen_city_ignores_late_place_answer() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let id = state
        .location_request
        .start()
        .ok_or("request did not start")?;
    let city = Location::new(
        Some("cairo".to_owned()),
        Some("EG".to_owned()),
        30.04,
        31.24,
    )
    .ok_or("bad city")?;
    state.location_request.cancel();
    state.set_location(city.clone())?;
    let gps = Location::new(None, None, 31.0, 32.0).ok_or("bad GPS place")?;
    assert!(!state.accept_location(id, gps)?);
    assert!(!state.location_request.fail(id));
    assert_eq!(state.data.settings.location, Some(city));
    assert_eq!(state.location_request.error_key(), None);
    Ok(())
}

/// Store whose load and save always fail, like blocked browser storage.
struct BrokenStore;

impl Store for BrokenStore {
    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        Err(StoreError::Corrupt(werdy_store::Corruption::Json(
            "test".to_owned(),
        )))
    }

    fn save(&self, _data: &OwnerData) -> Result<(), StoreError> {
        Err(StoreError::Backend("test".to_owned()))
    }
}

fn today() -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 10, 27)
}

fn started(store: &dyn Store) -> Result<AppState, Error> {
    if store.load().ok().flatten().is_none()
        && let Ok(data) = five_prayers(today()?)
    {
        let _ = store.save(&data);
    }
    Ok(AppState::start(store, today()?, slot_order()))
}

fn sheet_ids(state: &AppState) -> Vec<DeedId> {
    state
        .sheet_on_screen()
        .slots
        .iter()
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect()
}

#[test]
fn unmarked_filter_shows_only_open_deeds_today_and_turns_off_again() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let all = sheet_ids(&state);
    state.tap(DeedId(1), Tap::Done);
    state.tap(DeedId(2), Tap::Missed);

    state.toggle_unmarked();
    assert!(state.showing_unmarked());
    let open = sheet_ids(&state);
    assert!(!open.contains(&DeedId(1)) && !open.contains(&DeedId(2)));
    assert_eq!(open.len(), all.len() - 2);
    assert_eq!(open.len(), state.summary().open);

    state.toggle_unmarked();
    assert!(!state.showing_unmarked());
    assert_eq!(sheet_ids(&state), all);
    Ok(())
}

#[test]
fn unmarked_filter_stays_off_when_today_moves_forward_and_back() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.toggle_unmarked();
    assert!(state.showing_unmarked());

    state.update_today(today()?.next()?);
    state.update_today(today()?);

    assert!(!state.showing_unmarked());
    Ok(())
}

#[test]
fn unmarked_filter_belongs_to_today_only() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.toggle_unmarked();
    state.show_previous_day();
    assert!(!state.showing_unmarked());
    state.toggle_unmarked();
    assert!(!state.showing_unmarked());

    state.show_today();
    state.update_today(today()?.next()?);
    assert!(!state.showing_unmarked());
    Ok(())
}

#[test]
fn whats_new_first_run_records_version_and_stays_hidden_after_finish() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    state.show_whats_new_on_open(&store);
    assert!(state.whats_new.is_empty());
    assert_eq!(
        store
            .load()?
            .ok_or("missing records")?
            .seen
            .last_seen_version
            .as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    state.finish_first_run(Screen::Sheet);
    state.show_whats_new_on_open(&store);
    assert!(state.whats_new.is_empty());
    Ok(())
}
#[test]
fn whats_new_legacy_user_sees_notes_until_dismissed() -> TestResult {
    let store = MemoryStore::default();
    store.save(&five_prayers(today()?)?)?;
    let mut state = started(&store)?;
    state.show_whats_new_on_open(&store);
    assert!(!state.whats_new.is_empty());
    assert_eq!(state.data.seen.last_seen_version, None);
    state.dismiss_whats_new(&store);
    assert!(state.whats_new.is_empty());
    let mut next = started(&store)?;
    next.show_whats_new_on_open(&store);
    assert!(next.whats_new.is_empty());
    assert_eq!(
        next.data.seen.last_seen_version.as_deref(),
        Some(env!("CARGO_PKG_VERSION"))
    );
    Ok(())
}
#[test]
fn whats_new_newer_seen_version_is_never_lowered() -> TestResult {
    for complete in [false, true] {
        let store = MemoryStore::default();
        let mut data = five_prayers(today()?)?;
        data.setup.first_run_complete = complete;
        data.seen.last_seen_version = Some("99.0.0".into());
        store.save(&data)?;
        let mut state = started(&store)?;
        state.show_whats_new_on_open(&store);
        assert!(state.whats_new.is_empty());
        state.dismiss_whats_new(&store);
        assert_eq!(
            store
                .load()?
                .ok_or("missing records")?
                .seen
                .last_seen_version
                .as_deref(),
            Some("99.0.0")
        );
    }
    Ok(())
}
#[test]
fn welcome_is_saved_once_per_day_after_gap() -> TestResult {
    let store = MemoryStore::default();
    let mut data = five_prayers(today()?)?;
    let first = WerdyDay::new(2026, 10, 20)?;
    for deed in &mut data.deeds {
        if let Some(rule) = deed.rule_on(today()?).cloned() {
            *deed = werdy_core::Deed::new(deed.id, first, rule);
        }
    }
    data.set_mark(
        DeedId(1),
        first,
        Some(werdy_core::MarkEntry::new(Mark::Missed, first)),
        1,
    );
    store.save(&data)?;
    let mut first_open = started(&store)?;
    first_open.show_welcome_on_open(&store);
    assert!(first_open.welcome_visible);
    let mut second_open = started(&store)?;
    second_open.show_welcome_on_open(&store);
    assert!(!second_open.welcome_visible);
    assert_eq!(second_open.data.seen.last_welcome_day, Some(today()?));
    Ok(())
}

#[test]
fn kept_day_milestone_can_be_dismissed_across_openings() -> TestResult {
    let store = MemoryStore::default();
    let mut data = five_prayers(today()?)?;
    let first = WerdyDay::new(2026, 10, 20)?;
    for deed in &mut data.deeds {
        if let Some(rule) = deed.rule_on(today()?).cloned() {
            *deed = werdy_core::Deed::new(deed.id, first, rule);
        }
    }
    for number in 20..=26 {
        let day = WerdyDay::new(2026, 10, number)?;
        for deed in &data.deeds {
            data.marks.insert(
                (deed.id, day),
                werdy_core::MarkEntry::new(Mark::Missed, day),
            );
        }
    }
    store.save(&data)?;
    let mut app = started(&store)?;
    assert_eq!(app.milestone_notice(), Some(7));
    app.dismiss_milestone(7);
    app.save_to(&store);
    assert_eq!(started(&store)?.milestone_notice(), None);
    Ok(())
}

#[test]
fn new_records_from_elsewhere_drop_the_cached_streak() -> TestResult {
    let store = MemoryStore::default();
    let mut data = five_prayers(today()?)?;
    let yesterday = today()?.previous()?;
    let first = yesterday.previous()?;
    for deed in &mut data.deeds {
        if let Some(rule) = deed.rule_on(today()?).cloned() {
            *deed = werdy_core::Deed::new(deed.id, first, rule);
        }
    }
    store.save(&data)?;
    let mut app = started(&store)?;
    let before = app.streak();
    assert_eq!(before.current, 0);
    for deed in &data.deeds {
        data.marks.insert(
            (deed.id, yesterday),
            werdy_core::MarkEntry::new(Mark::Done, yesterday),
        );
    }
    app.replace_data(data);
    assert_eq!(app.streak().current, 1);
    Ok(())
}

/// Five prayer deeds from `days` days ago, all Done on every past day in
/// `marked` (counted back from yesterday).
fn prayers_marked_back(days: i64, marked: i64) -> Result<OwnerData, Box<dyn std::error::Error>> {
    let today = today()?;
    let mut data = five_prayers(today)?;
    let mut first = today;
    for _ in 0..days {
        first = first.previous()?;
    }
    for deed in &mut data.deeds {
        if let Some(rule) = deed.rule_on(today).cloned() {
            *deed = werdy_core::Deed::new(deed.id, first, rule);
        }
    }
    let mut on = today;
    for _ in 0..marked {
        on = on.previous()?;
        for deed in &data.deeds {
            data.marks
                .insert((deed.id, on), werdy_core::MarkEntry::new(Mark::Done, on));
        }
    }
    Ok(data)
}

fn mark_today_done(app: &mut AppState) {
    let today = app.today;
    let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
    for id in ids {
        app.data
            .marks
            .insert((id, today), werdy_core::MarkEntry::new(Mark::Done, today));
    }
}

#[test]
fn badges_earned_before_the_feature_ran_are_celebrated_silently() -> TestResult {
    let store = MemoryStore::default();
    store.save(&prayers_marked_back(5, 5)?)?;
    let mut app = started(&store)?;
    assert_eq!(app.data.seen.celebrated_badges, None);
    assert_eq!(
        app.badge_moment(),
        None,
        "an old badge stays quiet before the first settle"
    );
    app.settle_badges_on_open(&store);
    assert_eq!(
        app.data.seen.celebrated_badges,
        Some(["record-3".to_owned()].into())
    );
    assert_eq!(app.badge_moment(), None);
    let reopened = started(&store)?;
    assert_eq!(
        reopened.data.seen.celebrated_badges,
        app.data.seen.celebrated_badges
    );
    Ok(())
}

#[test]
fn badges_from_history_that_arrives_later_open_calmly() -> TestResult {
    let store = MemoryStore::default();
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);
    assert_eq!(app.data.seen.celebrated_badges, Some(BTreeSet::new()));

    // The account's history lands after the first settle, as after a
    // sign in on a new device: record-3 was earned three days ago.
    let celebrated = app.data.seen.celebrated_badges.clone();
    *app.data = prayers_marked_back(5, 5)?;
    app.data.seen.celebrated_badges = celebrated;
    app.invalidate_kept_days();
    assert!(
        app.badges()
            .iter()
            .any(|badge| badge.kind.id == "record-3" && badge.earned())
    );
    assert_eq!(app.badge_moment(), None);
    Ok(())
}

/// A store whose signed in account can change while the app is open.
#[derive(Default)]
struct SwitchingStore {
    inner: MemoryStore,
    generation: Cell<u64>,
    /// The next load finds that another account signed in.
    switches_on_load: Cell<bool>,
}

impl Store for SwitchingStore {
    fn owner_generation(&self) -> u64 {
        self.generation.get()
    }

    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        if self.switches_on_load.take() {
            self.generation.set(self.generation.get() + 1);
        }
        self.inner.load()
    }

    fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
        self.inner.save(data)
    }
}

#[test]
fn another_account_mid_session_still_gets_its_new_badges() -> TestResult {
    let store = SwitchingStore::default();
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);

    // Another account signs in on this device. Its data never ran the
    // badges, and record-3 was earned days ago.
    store.inner.save(&prayers_marked_back(6, 6)?)?;
    store.generation.set(1);
    app.reload_from(&store);
    assert_eq!(
        store
            .inner
            .load()?
            .and_then(|data| data.seen.celebrated_badges),
        Some(["record-3".to_owned()].into()),
        "the arrived history is settled and saved"
    );
    assert_eq!(app.badge_moment(), None, "the old badge stays quiet");

    // record-7, earned today later in the same session, gets its moment.
    mark_today_done(&mut app);
    app.invalidate_kept_days();
    assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-7"));
    app.celebrate_badge("record-7");
    assert_eq!(app.badge_moment(), None);
    Ok(())
}

#[test]
fn history_that_arrives_with_sign_in_opens_calmly() -> TestResult {
    let store = SwitchingStore::default();
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);

    // A new device signs in. The account's history arrives after the
    // first settle, and record-3 was earned only yesterday.
    store.inner.save(&prayers_marked_back(3, 3)?)?;
    store.generation.set(1);
    app.reload_from(&store);
    let yesterday = today()?.previous()?;
    assert!(
        app.badges()
            .iter()
            .any(|badge| badge.kind.id == "record-3" && badge.earned_on == Some(yesterday))
    );
    assert_eq!(app.badge_moment(), None, "it was there before this device");

    // Saved at once: a tab that closes now still opens calmly.
    let reopened = started(&store)?;
    assert_eq!(reopened.badge_moment(), None);
    Ok(())
}

#[test]
fn history_that_arrives_in_a_later_session_opens_calmly() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    first.settle_badges_on_open(&store);
    assert_eq!(first.data.seen.celebrated_badges, Some(BTreeSet::new()));

    // The app closes. Next time it opens, sign in brings the history.
    let mut later = started(&store)?;
    later.settle_badges_on_open(&store);
    let mut pulled = prayers_marked_back(3, 3)?;
    pulled.seen.celebrated_badges = None;
    store.save(&pulled)?;
    later.reload_from(&store);
    assert_eq!(later.badge_moment(), None);
    assert_eq!(
        store.load()?.and_then(|data| data.seen.celebrated_badges),
        Some(["record-3".to_owned()].into())
    );
    Ok(())
}

#[test]
fn only_a_settled_empty_device_waits_for_its_history() {
    let mut data = OwnerData {
        seen: werdy_store::SeenState {
            celebrated_badges: Some(BTreeSet::new()),
            ..Default::default()
        },
        ..OwnerData::default()
    };
    assert!(super::settled_before_history(&data));
    data.seen.celebrated_badges = None;
    assert!(!super::settled_before_history(&data), "never settled");
}

#[test]
fn history_that_a_sync_merges_in_opens_calmly() -> TestResult {
    let store = MemoryStore::default();
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);

    // The first pull for the signed in account lands in storage, and
    // the next save merges it in.
    let mut pulled = prayers_marked_back(3, 3)?;
    pulled.seen.celebrated_badges = None;
    store.save(&pulled)?;
    app.save_to(&store);
    assert!(!app.data.marks.is_empty());
    assert!(
        app.badges()
            .iter()
            .any(|badge| badge.kind.id == "record-3" && badge.earned())
    );
    assert_eq!(app.badge_moment(), None);
    Ok(())
}

#[test]
fn a_device_that_starts_its_own_history_keeps_its_moments() -> TestResult {
    let store = MemoryStore::default();
    store.save(&prayers_marked_back(2, 0)?)?;
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);
    assert!(app.data.marks.is_empty());

    // The owner marks days here first; the third earns record-3.
    let mut on = app.today;
    for _ in 0..2 {
        on = on.previous()?;
        let ids: Vec<_> = app.data.deeds.iter().map(|deed| deed.id).collect();
        for id in ids {
            app.data
                .marks
                .insert((id, on), werdy_core::MarkEntry::new(Mark::Done, on));
        }
    }
    app.save_to(&store);
    mark_today_done(&mut app);
    app.invalidate_kept_days();
    app.save_to(&store);
    assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));
    Ok(())
}

#[test]
fn a_new_hijri_offset_drops_the_cached_badges() -> TestResult {
    let store = MemoryStore::default();
    let mut app = started(&store)?;
    let _ = app.badges();
    assert!(app.badges_cache.borrow().is_some());
    app.set_hijri_offset(werdy_core::HijriOffset::new(-1)?)?;
    assert!(
        app.badges_cache.borrow().is_none(),
        "the Ramadan badge is read again"
    );
    Ok(())
}

#[test]
fn a_starter_key_from_another_tab_drops_the_cached_badges() -> TestResult {
    let store = MemoryStore::default();
    store.save(&prayers_marked_back(2, 2)?)?;
    let mut app = started(&store)?;
    let _ = app.badges();
    assert!(app.badges_cache.borrow().is_some());

    // Another tab tags a deed as a fard prayer and saves only that.
    let mut other = store.load()?.ok_or("saved data")?;
    let deed = other.deeds.first().ok_or("a deed")?.id;
    other
        .setup
        .starter_keys
        .insert(deed, "fajr-other-tab".to_owned());
    store.save(&other)?;

    app.save_to(&store);
    assert_eq!(
        app.data.setup.starter_keys.get(&deed).map(String::as_str),
        Some("fajr-other-tab")
    );
    assert!(
        app.badges_cache.borrow().is_none(),
        "the prayer badges are read again"
    );
    Ok(())
}

#[test]
fn a_badge_earned_in_one_tab_shows_only_there() -> TestResult {
    let store = MemoryStore::default();
    store.save(&prayers_marked_back(2, 2)?)?;
    let mut first = started(&store)?;
    first.settle_badges_on_open(&store);
    let mut second = started(&store)?;

    mark_today_done(&mut first);
    first.save_to(&store);
    assert_eq!(first.badge_moment().map(|kind| kind.id), Some("record-3"));

    second.reload_from_another_tab(&store);
    assert!(
        second
            .badges()
            .iter()
            .any(|badge| badge.kind.id == "record-3" && badge.earned())
    );
    assert_eq!(second.badge_moment(), None, "the other tab shows it");
    Ok(())
}

#[test]
fn a_badge_waiting_here_still_shows_after_another_tab_saves() -> TestResult {
    let store = MemoryStore::default();
    store.save(&prayers_marked_back(2, 2)?)?;
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);
    mark_today_done(&mut app);
    app.save_to(&store);
    assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));

    app.reload_from_another_tab(&store);
    assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));
    Ok(())
}

#[test]
fn a_new_badge_shows_once_and_is_remembered() -> TestResult {
    let store = MemoryStore::default();
    store.save(&prayers_marked_back(2, 2)?)?;
    let mut app = started(&store)?;
    app.settle_badges_on_open(&store);
    assert_eq!(app.badge_moment(), None);

    mark_today_done(&mut app);
    let moment = app.badge_moment().map(|kind| kind.id);
    assert_eq!(moment, Some("record-3"));

    app.set_show_streak(false);
    assert_eq!(
        app.badge_moment(),
        None,
        "no moment while the streak is off"
    );
    app.set_show_streak(true);

    app.celebrate_badge("record-3");
    app.save_to(&store);
    assert_eq!(app.badge_moment(), None);
    let mut reopened = started(&store)?;
    reopened.settle_badges_on_open(&store);
    assert_eq!(reopened.badge_moment(), None);
    Ok(())
}

/// Days back from today, as a werdy day.
fn days_back(n: i64) -> Result<WerdyDay, Error> {
    let mut on = today()?;
    for _ in 0..n {
        on = on.previous()?;
    }
    Ok(on)
}

/// Five prayers from `days` days ago, Done on every past day except the
/// `gaps` (each counted back from today).
fn prayers_with_gaps(days: i64, gaps: &[i64]) -> Result<OwnerData, Box<dyn std::error::Error>> {
    let mut data = prayers_marked_back(days, days)?;
    for gap in gaps {
        let on = days_back(*gap)?;
        data.marks.retain(|(_, day), _| *day != on);
    }
    Ok(data)
}

fn opened_with(
    data: &OwnerData,
    store: &MemoryStore,
) -> Result<AppState, Box<dyn std::error::Error>> {
    store.save(data)?;
    let mut app = started(store)?;
    app.settle_badges_on_open(store);
    Ok(app)
}

#[test]
fn a_grace_day_shows_once_and_stays_dismissed() -> TestResult {
    let store = MemoryStore::default();
    let mut app = opened_with(&prayers_with_gaps(10, &[2])?, &store)?;
    let day = days_back(2)?;
    assert_eq!(
        app.streak_moment(),
        Some(super::StreakMoment::Grace { day, current: 9 })
    );

    app.dismiss_streak_moment(day);
    assert_eq!(app.streak_moment(), None);
    app.save_to(&store);
    let reopened = started(&store)?;
    assert_eq!(
        reopened.streak_moment(),
        None,
        "dismissed survives a reload"
    );
    Ok(())
}

#[test]
fn a_fresh_start_shows_the_length_and_the_best() -> TestResult {
    let store = MemoryStore::default();
    let app = opened_with(&prayers_with_gaps(8, &[2, 1])?, &store)?;
    assert_eq!(
        app.streak_moment(),
        Some(super::StreakMoment::FreshStart {
            day: days_back(1)?,
            length: 6,
            best: 6,
        })
    );
    Ok(())
}

#[test]
fn a_fresh_start_hides_once_a_new_streak_is_under_way() -> TestResult {
    let store = MemoryStore::default();
    let mut app = opened_with(&prayers_with_gaps(8, &[2, 1])?, &store)?;
    assert!(matches!(
        app.streak_moment(),
        Some(super::StreakMoment::FreshStart { .. })
    ));
    mark_today_done(&mut app);
    assert_eq!(
        app.streak_moment(),
        None,
        "today's fill started a new streak"
    );

    let later = MemoryStore::default();
    let app = opened_with(&prayers_with_gaps(9, &[3, 2])?, &later)?;
    assert!(matches!(
        app.finished_streak().last_event(),
        Some(werdy_core::StreakEvent::Ended { .. })
    ));
    assert_eq!(app.streak_moment(), None, "yesterday started a new streak");
    Ok(())
}

#[test]
fn the_streak_line_waits_while_a_badge_moment_can_open() -> TestResult {
    let store = MemoryStore::default();
    let mut data = prayers_with_gaps(4, &[2])?;
    data.seen.celebrated_badges = Some(BTreeSet::new());
    data.setup.first_run_complete = true;
    store.save(&data)?;
    let mut app = started(&store)?;
    assert_eq!(app.badge_moment().map(|kind| kind.id), Some("record-3"));
    assert_eq!(app.streak_moment(), None, "the badge goes first");

    app.celebrate_badge("record-3");
    assert_eq!(
        app.streak_moment(),
        Some(super::StreakMoment::Grace {
            day: days_back(2)?,
            current: 3,
        })
    );

    data.setup.first_run_complete = false;
    let unfinished = MemoryStore::default();
    unfinished.save(&data)?;
    let app = started(&unfinished)?;
    assert!(
        app.streak_moment().is_some(),
        "a badge that cannot open yet holds nothing back"
    );
    Ok(())
}

#[test]
fn the_grace_line_counts_today_like_the_streak_card() -> TestResult {
    let store = MemoryStore::default();
    let mut app = opened_with(&prayers_with_gaps(10, &[2])?, &store)?;
    mark_today_done(&mut app);
    let card = app.streak().current;
    assert_eq!(
        app.streak_moment(),
        Some(super::StreakMoment::Grace {
            day: days_back(2)?,
            current: card,
        })
    );
    assert_eq!(card, 10);
    Ok(())
}

#[test]
fn a_streak_moment_shows_for_six_days_and_not_a_week() -> TestResult {
    let store = MemoryStore::default();
    let app = opened_with(&prayers_with_gaps(14, &[6])?, &store)?;
    assert!(app.streak_moment().is_some(), "six days old is still news");
    let older = MemoryStore::default();
    let app = opened_with(&prayers_with_gaps(14, &[7])?, &older)?;
    assert_eq!(app.streak_moment(), None, "a week old is history");
    Ok(())
}

#[test]
fn the_newest_turn_wins_and_its_dismissal_covers_older_ones() -> TestResult {
    let store = MemoryStore::default();
    let mut app = opened_with(&prayers_with_gaps(12, &[6, 2, 1])?, &store)?;
    let moment = app.streak_moment();
    let Some(super::StreakMoment::FreshStart { day, .. }) = moment else {
        return Err(format!("expected a fresh start, got {moment:?}").into());
    };
    assert_eq!(day, days_back(2)?, "the end after the grace day wins");
    app.dismiss_streak_moment(day);
    assert_eq!(app.streak_moment(), None, "the older grace day stays away");
    Ok(())
}

#[test]
fn no_streak_moment_while_the_streak_is_off_or_for_old_news() -> TestResult {
    let store = MemoryStore::default();
    let mut app = opened_with(&prayers_with_gaps(10, &[2])?, &store)?;
    app.set_show_streak(false);
    assert_eq!(app.streak_moment(), None);

    let old = MemoryStore::default();
    let app = opened_with(&prayers_with_gaps(20, &[10])?, &old)?;
    assert_eq!(
        app.streak_moment(),
        None,
        "a turn older than a week is history"
    );
    Ok(())
}

#[test]
fn a_streak_switch_made_here_survives_the_next_pull() {
    let pending = super::PendingSettings {
        show_streak: Some(false),
        ..super::PendingSettings::default()
    };
    let mut pulled = werdy_store::Settings::default();
    pending.apply_to(&mut pulled);
    assert!(!pulled.show_streak);
}

#[test]
fn turning_the_streak_off_brings_back_the_kept_day_milestone() -> TestResult {
    let store = MemoryStore::default();
    let mut data = five_prayers(today()?)?;
    let first = WerdyDay::new(2026, 10, 20)?;
    for deed in &mut data.deeds {
        if let Some(rule) = deed.rule_on(today()?).cloned() {
            *deed = werdy_core::Deed::new(deed.id, first, rule);
        }
    }
    for number in 20..=26 {
        let day = WerdyDay::new(2026, 10, number)?;
        for deed in &data.deeds {
            data.marks.insert(
                (deed.id, day),
                werdy_core::MarkEntry::new(Mark::Missed, day),
            );
        }
    }
    store.save(&data)?;
    let mut app = started(&store)?;
    assert!(app.streak_shown());
    assert_eq!(app.sheet_milestone(), None);
    app.show_screen(Screen::Reports);
    app.show_screen(Screen::Streak);
    assert_eq!(app.streak_parent, Screen::Reports);
    app.set_show_streak(false);
    assert_eq!(app.screen, Screen::Reports);
    app.show_screen(Screen::Streak);
    assert_eq!(app.screen, Screen::Reports);
    assert_eq!(app.sheet_milestone(), Some(7));
    app.save_to(&store);
    let again = started(&store)?;
    assert!(!again.streak_shown());
    assert_eq!(again.sheet_milestone(), Some(7));
    Ok(())
}

#[test]
fn milestone_count_reuses_today_cache_and_rechecks_changed_history() -> TestResult {
    let store = MemoryStore::default();
    let mut data = five_prayers(today()?)?;
    let first = WerdyDay::new(2026, 10, 20)?;
    for deed in &mut data.deeds {
        if let Some(rule) = deed.rule_on(today()?).cloned() {
            *deed = werdy_core::Deed::new(deed.id, first, rule);
        }
    }
    for number in 20..=26 {
        let day = WerdyDay::new(2026, 10, number)?;
        for deed in &data.deeds {
            if number != 26 || deed.id != DeedId(1) {
                data.marks.insert(
                    (deed.id, day),
                    werdy_core::MarkEntry::new(Mark::Missed, day),
                );
            }
        }
    }
    store.save(&data)?;
    let mut app = started(&store)?;
    assert_eq!(app.milestone_notice(), None);
    assert_eq!(*app.kept_days_cache.borrow(), Some((today()?, 6)));
    app.tap(DeedId(1), Tap::Done);
    assert_eq!(*app.kept_days_cache.borrow(), Some((today()?, 6)));
    app.show_previous_day();
    app.tap(DeedId(1), Tap::Missed);
    assert_eq!(*app.kept_days_cache.borrow(), None);
    assert_eq!(app.milestone_notice(), Some(7));
    app.save_day_note(app.viewing, "Rested", ExcuseCredit::None)?;
    assert_eq!(*app.kept_days_cache.borrow(), None);
    assert_eq!(app.milestone_notice(), Some(7));
    app.delete_day_note(app.viewing);
    assert_eq!(*app.kept_days_cache.borrow(), None);
    assert_eq!(app.milestone_notice(), Some(7));
    app.update_today(app.today.next()?);
    assert_eq!(*app.kept_days_cache.borrow(), None);
    Ok(())
}

#[test]
fn the_streak_hides_the_milestone_notice_on_the_sheet() -> TestResult {
    let store = MemoryStore::default();
    let app = started(&store)?;
    assert_eq!(app.sheet_milestone(), None);
    Ok(())
}

#[test]
fn the_finished_streak_is_kept_until_a_day_or_deed_changes() -> TestResult {
    let store = MemoryStore::default();
    let mut app = started(&store)?;
    let first = app.streak();
    assert!(app.streak_cache.borrow().is_some());
    assert_eq!(app.streak(), first);
    app.save_day_note(app.today, "Rested", ExcuseCredit::None)?;
    assert!(app.streak_cache.borrow().is_some());
    app.save_day_note(app.today.previous()?, "Rested", ExcuseCredit::None)?;
    assert!(app.streak_cache.borrow().is_none());
    assert_eq!(app.streak(), first);
    app.update_today(app.today.next()?);
    assert!(app.streak_cache.borrow().is_none());
    Ok(())
}

#[test]
fn dismissed_milestones_skip_kept_day_count() -> TestResult {
    let store = MemoryStore::default();
    let mut app = started(&store)?;
    app.data.seen.dismissed_milestones.extend([7, 30, 100]);
    assert_eq!(app.milestone_notice(), None);
    assert_eq!(*app.kept_days_cache.borrow(), None);
    Ok(())
}

#[test]
fn settings_save_restart_and_keep_past_hijri_offset() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let yesterday = state.today.previous()?;
    let original = state.data.settings.calendar.offset_on(yesterday);
    state.set_language("en");
    state.set_digits(Digits::ArabicIndic);
    state.set_theme(Theme::Dark);
    state.set_palette(werdy_store::Palette::from_code("cream").ok_or("no cream")?);
    state.set_show_streak(false);
    state.set_location(
        Location::new(
            Some("cairo".to_owned()),
            Some("EG".to_owned()),
            30.04,
            31.24,
        )
        .ok_or("bad place")?,
    )?;
    state.set_prayer_method(PrayerMethod::MuslimWorldLeague);
    state.set_hijri_offset(HijriOffset::new(-1)?)?;
    state.save_to(&store);
    let again = started(&store)?;
    assert_eq!(again.data.settings.language, "en");
    assert_eq!(again.data.settings.digits, Digits::ArabicIndic);
    assert_eq!(again.data.settings.theme, Theme::Dark);
    assert_eq!(again.data.settings.palette.code(), "cream");
    assert!(!again.data.settings.show_streak);
    assert_eq!(again.data.settings.location, state.data.settings.location);
    assert_eq!(
        again.data.settings.prayer_method,
        PrayerMethod::MuslimWorldLeague
    );
    assert_eq!(again.data.settings.calendar.offset_on(yesterday), original);
    assert_eq!(again.data.settings.calendar.offset_on(today()?).days(), -1);
    state.set_hijri_offset(HijriOffset::new(0)?)?;
    state.save_to(&store);
    let again = started(&store)?;
    assert_eq!(again.data.settings.calendar.offset_on(yesterday), original);
    assert_eq!(again.data.settings.calendar.offset_on(today()?).days(), 0);
    Ok(())
}

#[test]
fn upgraded_mosque_prayer_set_restores_jumuah_when_selected_again() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let dhuhr = DeedId(1);
    let mut old = OwnerData {
        setup: werdy_store::SetupState {
            chosen_sets: ["mosque_prayer".to_owned()].into(),
            first_run_complete: true,
            ..Default::default()
        },
        last_deed_id: dhuhr.0,
        ..OwnerData::default()
    };
    old.deeds.push(Deed::new(
        dhuhr,
        friday.previous()?,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new("dhuhr"),
        },
    ));
    old.names.insert(
        dhuhr,
        werdy_store::DeedName::Key("deed-dhuhr-congregation".into()),
    );
    old.setup
        .starter_keys
        .insert(dhuhr, "dhuhr_congregation".into());
    let store = MemoryStore::default();
    store.save(&old)?;
    let mut state = AppState::start(&store, friday.previous()?, slot_order());
    state.accept_successful_sync(old, &store, &BTreeSet::new());
    state.update_today(friday);
    let jumuah = starter_id(&state.data, "jumuah_prayer")?;
    state.tap(jumuah, Tap::Done);
    assert_eq!(state.mark(jumuah), Some(Mark::Done));

    state.toggle_set("mosque_prayer")?;
    assert!(
        state
            .sheet()
            .slots
            .iter()
            .all(|slot| slot.slot.0 != "dhuhr")
    );

    state.toggle_set("mosque_prayer")?;
    let sheet = state.sheet();
    let row_ids: Vec<_> = sheet
        .slots
        .iter()
        .filter(|slot| slot.slot.0 == "dhuhr")
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect();
    let takbir = starter_id(&state.data, "jumuah_opening_takbir")?;
    assert_eq!(row_ids, [jumuah, takbir]);
    assert_eq!(state.mark(jumuah), Some(Mark::Done));
    Ok(())
}

#[test]
fn mosque_set_reselected_after_a_friday_upgrade_uses_jumuah_that_day() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = friday.previous()?;
    let wednesday = thursday.previous()?;
    let saturday = friday.next()?;
    let dhuhr = DeedId(1);
    let first_row = DeedId(2);
    let ghusl = DeedId(3);
    let mut old = old_dhuhr_sheet(wednesday.previous()?);
    old.setup.chosen_sets = ["friday".into(), "mosque_prayer".into()].into();
    old.setup
        .starter_keys
        .insert(dhuhr, "dhuhr_congregation".into());
    old.deeds[0].archive(wednesday)?;
    old.deeds[0].restore(thursday)?;
    let legacy_rule = old.deeds[0]
        .rule_on(thursday)
        .ok_or("missing rule")?
        .clone();
    old.deeds
        .push(Deed::new(first_row, thursday, legacy_rule.clone()));
    old.setup
        .starter_keys
        .insert(first_row, "dhuhr_first_row".into());
    old.names.insert(
        first_row,
        werdy_store::DeedName::Key("deed-dhuhr-first-row".into()),
    );
    let previous_friday = WerdyDay::new(2026, 12, 4)?;
    let ghusl_rule = DeedRule {
        slot: SlotKey::new("any_time"),
        schedule: Schedule::Weekdays([werdy_core::Weekday::Friday].into()),
        ..legacy_rule
    };
    old.deeds
        .push(Deed::new(ghusl, previous_friday, ghusl_rule));
    old.setup.starter_keys.insert(ghusl, "friday_ghusl".into());
    old.names.insert(
        ghusl,
        werdy_store::DeedName::Key("deed-friday-ghusl".into()),
    );
    old.last_deed_id = ghusl.0;
    let store = MemoryStore::default();
    store.save(&old)?;
    let mut state = AppState::start(&store, friday, slot_order());
    state.accept_successful_sync(old, &store, &BTreeSet::new());
    let saturday_rule = state.data.deeds[0]
        .rule_on(saturday)
        .ok_or("missing Saturday rule")?
        .clone();

    for _ in 0..2 {
        state.toggle_set("mosque_prayer")?;
        state.toggle_set("friday")?;
        assert!(state.data.deeds[0].is_archived_on(saturday));
        state.toggle_set("friday")?;
        state.toggle_set("mosque_prayer")?;
    }
    state.save_to(&store);
    let mut state = AppState::start(&store, friday, slot_order());
    let restored = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == dhuhr)
        .ok_or("missing restored congregation deed")?;
    for day in [thursday, saturday] {
        assert!(restored.is_due_on(day, &state.data.settings.calendar, &state.data.marks));
    }
    assert!(!restored.is_due_on(friday, &state.data.settings.calendar, &state.data.marks));
    assert_eq!(restored.rule_on(saturday), Some(&saturday_rule));
    assert_eq!(restored.past_archives(), [(wednesday, thursday)]);
    let sheet = state.sheet();
    assert!(
        !sheet
            .slots
            .iter()
            .flat_map(|slot| &slot.rows)
            .any(|row| row.deed_id == first_row)
    );
    let ghusl_slot = sheet
        .slots
        .iter()
        .find(|slot| slot.rows.iter().any(|row| row.deed_id == ghusl))
        .ok_or("missing restored ghusl")?;
    assert_eq!(ghusl_slot.slot.0, "jumuah");

    let jumuah = starter_id(&state.data, "jumuah_prayer")?;
    state.tap(jumuah, Tap::Done);
    state.update_today(saturday);
    let sources = crate::starter::fard_prayer_sources(&state.data);
    let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
    let row = grid
        .iter()
        .find(|row| row.prayer.0 == "dhuhr")
        .ok_or("missing Dhuhr report row")?;
    assert_eq!(row.days[0].deed_id, Some(jumuah));
    assert_eq!(row.tally().done, 1);
    Ok(())
}

fn starter_id(data: &OwnerData, key: &str) -> Result<DeedId, &'static str> {
    data.setup
        .starter_keys
        .iter()
        .find_map(|(id, stored)| (stored == key).then_some(*id))
        .ok_or("missing starter deed")
}

#[test]
fn mosque_set_reselected_on_friday_keeps_dhuhr_if_jumuah_starts_later() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let dhuhr = DeedId(1);
    let mut old = old_dhuhr_sheet(friday.previous()?);
    old.setup.chosen_sets = ["five_prayers".into(), "mosque_prayer".into()].into();
    old.setup
        .starter_keys
        .insert(dhuhr, "dhuhr_congregation".into());
    let store = MemoryStore::default();
    store.save(&old)?;
    let mut state = AppState::start(&store, friday, slot_order());
    state.accept_successful_sync(old, &store, &BTreeSet::new());

    state.toggle_set("mosque_prayer")?;
    state.toggle_set("mosque_prayer")?;
    let row_ids: Vec<_> = state
        .sheet()
        .slots
        .iter()
        .filter(|slot| slot.slot.0 == "dhuhr")
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect();
    let jumuah = starter_id(&state.data, "jumuah_prayer")?;
    assert!(row_ids.contains(&dhuhr));
    assert!(!row_ids.contains(&jumuah));
    // The section still holds plain Dhuhr, so it keeps the Dhuhr name.
    assert!(!state.sheet_sections().1);
    Ok(())
}

#[test]
fn pre_upgrade_mosque_set_uses_jumuah_when_restored_on_friday() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = friday.previous()?;
    let dhuhr = DeedId(1);
    let sunnah = DeedId(2);
    let mut old = old_dhuhr_sheet(thursday.previous()?);
    old.setup
        .starter_keys
        .insert(dhuhr, "dhuhr_congregation".into());
    old.names.insert(
        dhuhr,
        werdy_store::DeedName::Key("deed-dhuhr-congregation".into()),
    );
    let sunnah_rule = old.deeds[0]
        .rule_on(thursday)
        .ok_or("missing legacy rule")?
        .clone();
    old.deeds[0].archive(thursday)?;
    old.deeds.push(Deed::new(sunnah, thursday, sunnah_rule));
    old.setup
        .starter_keys
        .insert(sunnah, "sunnah_before_dhuhr".into());
    old.names.insert(
        sunnah,
        werdy_store::DeedName::Key("deed-sunnah-before-dhuhr".into()),
    );
    old.setup.chosen_sets.insert("sunnah_prayers".into());
    old.last_deed_id = sunnah.0;
    let store = MemoryStore::default();
    store.save(&old)?;
    let mut state = AppState::start(&store, friday, slot_order());
    state.accept_successful_sync(old, &store, &[sunnah].into());

    state.toggle_set("mosque_prayer")?;
    state.save_to(&store);
    let mut state = AppState::start(&store, friday, slot_order());
    let restored = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == dhuhr)
        .ok_or("missing restored congregation deed")?;
    assert!(!restored.is_archived_on(friday));
    assert!(restored.is_archived_on(thursday));
    assert!(!restored.is_due_on(friday, &state.data.settings.calendar, &state.data.marks));
    let untouched = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == sunnah)
        .ok_or("missing legacy sunnah deed")?;
    assert!(untouched.is_due_on(friday, &state.data.settings.calendar, &state.data.marks));

    let jumuah = starter_id(&state.data, "jumuah_prayer")?;
    state.tap(jumuah, Tap::Done);
    state.update_today(friday.next()?);
    let sources = crate::starter::fard_prayer_sources(&state.data);
    let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
    let row = grid
        .iter()
        .find(|row| row.prayer.0 == "dhuhr")
        .ok_or("missing Dhuhr report row")?;
    assert_eq!(row.days[0].deed_id, Some(jumuah));
    assert_eq!(row.tally().done, 1);
    Ok(())
}

#[test]
fn dhuhr_habit_scores_use_the_due_deeds_on_thursday_and_friday() -> TestResult {
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let store = MemoryStore::default();
    store.save(&five_prayers(thursday)?)?;
    let mut state = AppState::start(&store, thursday, slot_order());
    for set in ["mosque_prayer", "with_every_prayer", "sunnah_prayers"] {
        state.toggle_set(set)?;
    }
    // Keep the same marks on both days so only the due schedules can change the scores.
    for (key, mark) in [
        ("dhuhr_opening_takbir", Mark::Done),
        ("jumuah_opening_takbir", Mark::Missed),
        ("dhuhr_dua_before_iqama", Mark::Missed),
        ("jumuah_dua_between", Mark::Done),
        ("sunnah_before_dhuhr", Mark::Count(Amount::whole(4))),
        ("sunnah_after_dhuhr", Mark::Done),
        ("sunnah_after_jumuah", Mark::Count(Amount::whole(2))),
    ] {
        let id = starter_id(&state.data, key)?;
        for day in [thursday, friday] {
            state
                .data
                .marks
                .insert((id, day), werdy_core::MarkEntry::new(mark, day));
        }
    }
    state.update_today(friday.next()?);
    let report = state.report()?;
    let habits = crate::starter::habit_sources(&state.data);
    for (day, expected) in [
        (
            thursday,
            [
                ("opening_takbir", 1, 100),
                ("rawatib", 2, 100),
                ("dua_between", 1, 0),
            ],
        ),
        (
            friday,
            [
                ("opening_takbir", 1, 0),
                ("rawatib", 1, 50),
                ("dua_between", 1, 100),
            ],
        ),
    ] {
        let scored = werdy_core::habit_scores(&report, &habits, &[day])?;
        let dhuhr: Vec<_> = scored
            .iter()
            .filter_map(|(key, habit)| {
                let (_, score) = habit
                    .per_prayer
                    .iter()
                    .find(|(slot, _)| slot.0 == "dhuhr")?;
                Some((key.as_str(), score.due, score.percent?))
            })
            .collect();
        assert_eq!(dhuhr, expected);
    }
    Ok(())
}

#[test]
fn friday_sheet_uses_jumuah_for_both_prayer_sources() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let data = five_prayers(friday)?;
    let dhuhr = starter_id(&data, "dhuhr_on_time")?;
    let jumuah = starter_id(&data, "jumuah_prayer")?;
    let due: Vec<_> = data
        .deeds
        .iter()
        .filter(|d| d.is_due_on(friday, &data.settings.calendar, &data.marks))
        .map(|d| d.id)
        .collect();
    assert_eq!(due.len(), 5);
    assert!(!due.contains(&dhuhr));
    assert!(due.contains(&jumuah));
    assert!(
        crate::starter::fard_prayer_sources(&data)
            .iter()
            .any(|p| p.prayer.0 == "dhuhr" && p.congregation.contains(&jumuah))
    );

    let store = MemoryStore::default();
    store.save(&data)?;
    let mut state = AppState::start(&store, friday, slot_order());
    state.tap(jumuah, Tap::Partial);
    assert_eq!(state.mark(jumuah), None);
    state.tap(jumuah, Tap::Done);
    assert_eq!(state.mark(jumuah), Some(Mark::Done));
    state.tap(jumuah, Tap::Missed);
    assert_eq!(state.mark(jumuah), Some(Mark::Missed));
    state.toggle_set("sunnah_prayers")?;
    let sunnah = starter_id(&state.data, "sunnah_after_jumuah")?;
    assert!(
        crate::starter::sunnah_sources(&state.data)
            .iter()
            .any(|p| p.prayer.0 == "dhuhr" && p.deeds.contains(&sunnah))
    );
    state.toggle_set("friday")?;
    let sheet = state.sheet();
    let pair = sheet
        .slots
        .windows(2)
        .find(|pair| pair[0].slot.0 == "dhuhr" && pair[1].slot.0 == "jumuah")
        .ok_or("expected Jumuah group directly after Dhuhr")?;
    let takbir = starter_id(&state.data, "jumuah_opening_takbir")?;
    let dua = starter_id(&state.data, "jumuah_dua_between")?;
    assert_eq!(pair[0].rows[0].deed_id, jumuah);
    assert_eq!(
        pair[0]
            .rows
            .iter()
            .map(|row| row.deed_id)
            .collect::<BTreeSet<_>>(),
        [jumuah, sunnah, takbir, dua].into()
    );
    let ghusl = starter_id(&state.data, "friday_ghusl")?;
    assert!(pair[1].rows.iter().any(|row| row.deed_id == ghusl));
    // The screen shows both as one Jumuah section, prayer deeds first.
    let joined: Vec<_> = pair[0].rows.iter().chain(&pair[1].rows).cloned().collect();
    let shown = state.sheet_on_screen();
    assert!(shown.slots.iter().all(|slot| slot.slot.0 != "jumuah"));
    let section = shown
        .slots
        .iter()
        .find(|slot| slot.slot.0 == "dhuhr")
        .ok_or("missing Jumuah section")?;
    assert_eq!(section.rows, joined);
    assert!(state.sheet_sections().1);
    state.update_today(friday.next()?);
    let sources = crate::starter::fard_prayer_sources(&state.data);
    let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
    let row = grid
        .iter()
        .find(|row| row.prayer.0 == "dhuhr")
        .ok_or("missing Dhuhr report row")?;
    assert_eq!(row.days[0].deed_id, Some(jumuah));
    assert_eq!(row.tally().missed, 1);
    Ok(())
}

#[test]
fn friday_upgrade_on_open_ends_like_the_full_upgrade() -> TestResult {
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let saturday = friday.next()?;
    let mut cases = Vec::new();
    for (start, today) in [
        (thursday.previous()?, thursday),
        (thursday, friday),
        (friday, friday),
        (friday, saturday),
    ] {
        let sheet = old_dhuhr_sheet(start);
        // The same sheet once more, as a later open finds it.
        let store = MemoryStore::default();
        store.save(&sheet)?;
        AppState::start(&store, today, slot_order()).apply_friday_jumuah(&store, &BTreeSet::new());
        let upgraded = store.load()?.ok_or("missing upgraded sheet")?;
        cases.push((sheet, today));
        cases.push((upgraded, today));
    }
    for (sheet, today) in cases {
        let full_store = MemoryStore::default();
        full_store.save(&sheet)?;
        let mut full = AppState::start(&full_store, today, slot_order());
        full.apply_friday_jumuah(&full_store, &BTreeSet::new());
        let open_store = MemoryStore::default();
        open_store.save(&sheet)?;
        let mut open = AppState::start(&open_store, today, slot_order());
        open.apply_friday_jumuah_on_open(&open_store, &BTreeSet::new());

        assert_eq!(open.data, full.data, "on {today:?}");
        assert_eq!(open_store.load()?, full_store.load()?, "on {today:?}");
        assert_eq!(open.save_status, full.save_status);
        assert_eq!(open.screen, full.screen);
        assert!(!open.has_unsaved_changes());
    }
    Ok(())
}

fn old_dhuhr_sheet(start: WerdyDay) -> OwnerData {
    let id = DeedId(1);
    let mut old = OwnerData {
        setup: werdy_store::SetupState {
            first_run_complete: true,
            ..Default::default()
        },
        last_deed_id: id.0,
        ..OwnerData::default()
    };
    old.deeds.push(Deed::new(
        id,
        start,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new("dhuhr"),
        },
    ));
    old.names
        .insert(id, werdy_store::DeedName::Key("deed-dhuhr-on-time".into()));
    old.setup.starter_keys.insert(id, "dhuhr_on_time".into());
    old
}

#[test]
fn toggling_unrelated_set_before_first_sync_keeps_the_open_friday_dhuhr_mark() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let saturday = friday.next()?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    let mut old = old_dhuhr_sheet(friday.previous()?);
    old.setup.chosen_sets.insert("five_prayers".into());
    let store = MemoryStore::default();
    store.save(&old)?;
    let mut state = AppState::start(&store, friday, slot_order());
    let dhuhr = starter_id(&state.data, "dhuhr_on_time")?;
    state.tap(dhuhr, Tap::Done);
    state.toggle_set("quran")?;
    state.save_to(&store);
    state.toggle_set("quran")?;
    state.save_to(&store);

    let synced = store.load()?.ok_or("missing sheet before sync")?;
    state.accept_successful_sync(synced, &store, &BTreeSet::new());
    state.update_today(saturday);
    let sources = crate::starter::fard_prayer_sources(&state.data);
    let grid = werdy_core::prayer_grid(&*state.report()?, &sources, &[friday])?;
    let row = grid
        .iter()
        .find(|row| row.prayer.0 == "dhuhr")
        .ok_or("missing Dhuhr report row")?;
    assert_eq!(row.days[0].deed_id, Some(dhuhr));
    assert_eq!(row.days[0].dot, werdy_core::DayDot::Done);

    let jumuah = starter_id(&state.data, "jumuah_prayer")?;
    let deed = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == jumuah)
        .ok_or("missing Jumuah deed")?;
    assert_eq!(deed.created_on(), saturday);
    let is_due = |day| deed.is_due_on(day, &state.data.settings.calendar, &state.data.marks);
    let mut day = friday;
    while day < next_friday {
        assert!(!is_due(day), "Jumuah was due on {day:?}");
        day = day.next()?;
    }
    assert!(is_due(next_friday));
    Ok(())
}

#[test]
fn older_tab_can_mark_dhuhr_on_friday_after_the_upgrade() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let saturday = friday.next()?;
    let store = MemoryStore::default();
    store.save(&old_dhuhr_sheet(friday))?;
    let mut older_tab = AppState::start(&store, friday, slot_order());
    let dhuhr = starter_id(&older_tab.data, "dhuhr_on_time")?;
    let mut newer_tab = AppState::start(&store, friday, slot_order());
    newer_tab.apply_friday_jumuah(&store, &BTreeSet::new());
    assert_eq!(newer_tab.save_status, SaveStatus::Saved);

    older_tab.tap(dhuhr, Tap::Done);
    older_tab.save_to(&store);
    assert_eq!(older_tab.save_status, SaveStatus::Saved);

    let report = AppState::start(&store, saturday, slot_order()).report()?;
    assert_eq!(report.days.last(), Some(&friday));
    assert_eq!(report.overall.due, 1);
    assert_eq!(report.overall.percent, Some(100));
    assert_eq!(report.per_deed.get(&dhuhr), Some(&report.overall));
    Ok(())
}

#[test]
fn friday_upgrade_allows_renaming_dhuhr_without_a_rule_change() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let saturday = friday.next()?;
    let store = MemoryStore::default();
    store.save(&old_dhuhr_sheet(friday.previous()?))?;
    let mut state = AppState::start(&store, friday, slot_order());
    state.apply_friday_jumuah(&store, &BTreeSet::new());
    let id = starter_id(&state.data, "dhuhr_on_time")?;
    let upgraded = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .ok_or("missing Dhuhr deed")?
        .clone();
    assert_eq!(
        upgraded.rule_versions().last().map(|(day, _)| day),
        Some(saturday)
    );

    let mut draft = state.draft_for(id).ok_or("missing Dhuhr draft")?;
    draft.name = "Dhuhr at my mosque".to_owned();
    draft.reminder = Some(werdy_store::ClockTime::new(12, 30)?);
    assert_eq!(state.save_deed(Some(id), &draft), Ok(id));
    state.save_to(&store);

    let saved = store.load()?.ok_or("missing sheet")?;
    assert_eq!(
        saved.names[&id],
        werdy_store::DeedName::Text(draft.name.clone())
    );
    assert_eq!(
        saved.settings.reminders.deeds.get(&id).copied(),
        draft.reminder
    );
    assert_eq!(
        saved.deeds.iter().find(|deed| deed.id == id),
        Some(&upgraded)
    );

    draft.schedule = Schedule::OnceAWeek;
    assert_eq!(
        state.save_deed(Some(id), &draft),
        Err(EditorError::RuleChange)
    );
    Ok(())
}

#[test]
fn stale_friday_upgrade_keeps_one_replacement_and_its_owner_edits() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    let store = MemoryStore::default();
    store.save(&old_dhuhr_sheet(friday.previous()?))?;
    let mut first = AppState::start(&store, friday, slot_order());
    let mut second = AppState::start(&store, friday, slot_order());
    first.apply_friday_jumuah(&store, &BTreeSet::new());
    let id = starter_id(&first.data, "jumuah_prayer")?;
    first.update_today(next_friday);
    let mut draft = first.draft_for(id).ok_or("missing replacement")?;
    draft.name = "Friday at my mosque".into();
    first.save_deed(Some(id), &draft)?;
    first.tap(id, Tap::Done);
    first.save_to(&store);

    second.apply_friday_jumuah(&store, &BTreeSet::new());
    let saved = store.load()?.ok_or("missing sheet")?;
    let due: Vec<_> = saved
        .deeds
        .iter()
        .filter(|deed| deed.is_due_on(next_friday, &saved.settings.calendar, &saved.marks))
        .map(|deed| deed.id)
        .collect();
    assert_eq!(due, [id]);
    assert_eq!(saved.names[&id], werdy_store::DeedName::Text(draft.name));
    assert_eq!(saved.marks[&(id, next_friday)].mark, Mark::Done);
    assert_eq!(second.data, saved);
    Ok(())
}

#[test]
fn failed_friday_upgrade_retries_after_reloading_the_sheet() -> TestResult {
    let day = WerdyDay::new(2026, 12, 11)?;
    let store = FailOnceStore::default();
    store.save(&old_dhuhr_sheet(day.previous()?))?;
    let mut state = AppState::start(&store, day, slot_order());
    store.fail_next.set(true);
    state.apply_friday_jumuah(&store, &BTreeSet::new());
    assert_eq!(state.save_status, SaveStatus::SaveFailed);

    state.reload_from(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);
    let saved = store.load()?.ok_or("missing sheet")?;
    assert_eq!(saved.deeds.len(), 2);
    assert_eq!(starter_id(&saved, "jumuah_prayer")?, saved.deeds[1].id);
    Ok(())
}

#[test]
fn failed_friday_upgrade_waits_for_new_hold_and_preserves_the_merged_edit() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let yesterday = friday.previous()?;
    let mut sheet = old_dhuhr_sheet(yesterday.previous()?.previous()?);
    let kept = starter_id(&sheet, "dhuhr_on_time")?;
    let store = FailOnceStore::default();
    store.save(&sheet)?;
    let mut state = AppState::start(&store, friday, slot_order());
    store.fail_next.set(true);
    state.apply_friday_jumuah(&store, &BTreeSet::new());
    assert_eq!(state.save_status, SaveStatus::SaveFailed);

    let copy = sheet.next_deed_id();
    let rule = sheet.deeds[0]
        .rule_on(yesterday)
        .cloned()
        .ok_or("missing Dhuhr rule")?;
    sheet.last_deed_id = copy.0;
    sheet
        .deeds
        .push(Deed::new(copy, yesterday.previous()?, rule.clone()));
    sheet.names.insert(copy, sheet.names[&kept].clone());
    sheet
        .setup
        .starter_keys
        .insert(copy, "dhuhr_on_time".into());
    store.save(&sheet)?;
    store.held_deed_ids.replace([copy].into());
    state.reload_from(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);
    let mut released = store.load()?.ok_or("missing held sheet")?;
    assert_eq!(released.deeds, sheet.deeds);

    let owner_edit = DeedRule {
        target: Some(Target::new(4, "rakah")?),
        ..rule
    };
    released.deeds[1].change_rule(yesterday, owner_edit.clone())?;
    store.held_deed_ids.borrow_mut().clear();
    assert!(released.merge_duplicate_starters(&BTreeSet::new(), &store.held_deed_ids()));
    store.save(&released)?;
    state.accept_successful_sync(released, &store, &store.held_deed_ids());
    let saved = store.load()?.ok_or("missing sheet")?;
    assert_eq!(saved.deeds.len(), 2);
    assert_eq!(saved.deeds[0].id, kept);
    assert_eq!(saved.deeds[0].rule_on(yesterday), Some(&owner_edit));
    assert_eq!(starter_id(&saved, "jumuah_prayer")?, saved.deeds[1].id);
    Ok(())
}

#[test]
fn later_sync_applies_friday_rules_after_the_starter_hold_clears() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let saturday = friday.next()?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    let old = old_dhuhr_sheet(friday.previous()?);
    let dhuhr = starter_id(&old, "dhuhr_on_time")?;
    let store = CountingStore::default();
    store.save(&old)?;
    let mut state = AppState::start(&store, friday, slot_order());

    state.accept_successful_sync(old.clone(), &store, &[dhuhr].into());
    assert_eq!(state.data, old);
    assert_eq!(store.writes.get(), 1);

    state.accept_successful_sync(old.clone(), &store, &BTreeSet::new());
    let saved = store.load()?.ok_or("missing records")?;
    assert_eq!(saved.deeds.len(), 2);
    assert!(saved.deeds[0].is_due_on(friday, &saved.settings.calendar, &saved.marks));
    assert_eq!(
        saved.deeds[0].rule_versions().last().map(|(day, _)| day),
        Some(saturday)
    );
    let added = saved.deeds[1].id;
    assert_eq!(saved.setup.starter_keys[&added], "jumuah_prayer");
    assert_eq!(saved.deeds[1].created_on(), saturday);
    assert_eq!(
        saved.deeds[1]
            .rule_on(saturday)
            .ok_or("missing Jumuah rule")?
            .slot
            .0,
        "dhuhr"
    );
    assert!(!saved.setup.level_group_move_handled.contains(&added));
    assert_eq!(saved.setup.friday_upgrade_handled, [dhuhr, added].into());
    let due_next_friday: Vec<_> = saved
        .deeds
        .iter()
        .filter(|deed| deed.is_due_on(next_friday, &saved.settings.calendar, &saved.marks))
        .map(|deed| deed.id)
        .collect();
    assert_eq!(due_next_friday, [added]);
    assert_eq!(state.data, saved);
    assert_eq!(store.writes.get(), 2);

    state.accept_successful_sync(old, &store, &BTreeSet::new());
    assert_eq!(state.data, saved);
    assert_eq!(store.writes.get(), 2);
    Ok(())
}

#[test]
fn opening_moves_a_level_deed_into_its_group_and_saves_it_as_a_deed_edit() -> TestResult {
    let store = MemoryStore::default();
    let start = today()?.previous()?;
    let mut data = five_prayers(start)?;
    let id = data.next_deed_id();
    data.last_deed_id = id.0;
    data.deeds.push(werdy_core::Deed::new(
        id,
        start,
        werdy_core::DeedRule {
            schedule: werdy_core::Schedule::EveryDay,
            target: None,
            category: werdy_core::CategoryKey::new("family"),
            slot: werdy_core::SlotKey::new("any_time"),
        },
    ));
    data.names
        .insert(id, werdy_store::DeedName::Key("deed-lv-parents".to_owned()));
    data.setup.starter_keys.insert(id, "lv_parents".to_owned());
    store.save(&data)?;

    let mut state = AppState::start(&store, today()?, slot_order());
    state.move_level_deeds_to_groups(&store, &BTreeSet::new());
    assert_eq!(state.save_status, SaveStatus::Saved);
    let place = |state: &AppState, day| {
        state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .and_then(|deed| deed.rule_on(day))
            .map(|rule| rule.slot.0.clone())
    };
    let reloaded = AppState::start(&store, today()?, slot_order());
    assert_eq!(
        place(&reloaded, today()?).as_deref(),
        Some("heart_and_character")
    );
    assert_eq!(place(&reloaded, start).as_deref(), Some("any_time"));

    let mut edited = reloaded;
    let mut draft = edited.draft_for(id).ok_or("missing deed draft")?;
    draft.slot = SlotKey::new("any_time");
    edited.save_deed(Some(id), &draft)?;
    edited.save_to(&store);

    let mut reopened = AppState::start(&store, today()?, slot_order());
    reopened.move_level_deeds_to_groups(&store, &BTreeSet::new());
    assert_eq!(place(&reopened, today()?).as_deref(), Some("any_time"));
    Ok(())
}

#[test]
fn a_new_level_deed_can_move_from_its_group_to_any_time() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.toggle_set("level_1")?;
    let id = state
        .data
        .setup
        .starter_keys
        .iter()
        .find_map(|(id, key)| (key == "lv_parents").then_some(*id))
        .ok_or("missing parents deed")?;
    let mut draft = state.draft_for(id).ok_or("missing deed draft")?;
    assert_eq!(draft.slot.0, "heart_and_character");
    draft.slot = SlotKey::new("any_time");
    state.save_deed(Some(id), &draft)?;
    state.save_to(&store);

    let mut reopened = AppState::start(&store, today()?, slot_order());
    reopened.move_level_deeds_to_groups(&store, &BTreeSet::new());
    let draft = reopened.draft_for(id).ok_or("missing deed draft")?;
    assert_eq!(draft.slot.0, "any_time");
    Ok(())
}

#[test]
fn when_it_comes_up_deed_saves_and_comes_back() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let draft = EditorDraft {
        name: "Istikhara".to_owned(),
        schedule: Schedule::WhenItComesUp,
        ..EditorDraft::default()
    };
    let id = state.save_deed(None, &draft)?;
    state.save_to(&store);

    let saved = started(&store)?;
    let deed = saved
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .ok_or("missing deed")?;
    assert_eq!(
        deed.rule_on(today()?).map(|rule| &rule.schedule),
        Some(&Schedule::WhenItComesUp)
    );
    Ok(())
}

#[test]
fn a_custom_deed_in_a_group_sits_after_the_slots_and_before_any_time() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    for place in ["any_time", "dua", "night", "quran"] {
        let draft = EditorDraft {
            name: place.to_owned(),
            slot: werdy_core::SlotKey::new(place),
            ..EditorDraft::default()
        };
        state.save_deed(None, &draft)?;
    }
    state.save_to(&store);
    let order = |state: &AppState| -> Vec<String> {
        state
            .sheet()
            .slots
            .into_iter()
            .map(|slot| slot.slot.0)
            .collect()
    };
    let expected = [
        "fajr", "dhuhr", "asr", "maghrib", "isha", "night", "quran", "dua", "any_time",
    ];
    assert_eq!(order(&state), expected);
    let resumed = AppState::start(&store, today()?, slot_order());
    assert_eq!(order(&resumed), expected);
    Ok(())
}

#[test]
fn once_a_week_deed_saves_and_comes_back() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let draft = EditorDraft {
        name: "Visiting graves".to_owned(),
        schedule: Schedule::OnceAWeek,
        ..EditorDraft::default()
    };
    let id = state.save_deed(None, &draft)?;
    state.save_to(&store);

    let saved = started(&store)?;
    let deed = saved
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .ok_or("missing deed")?;
    assert_eq!(
        deed.rule_on(today()?).map(|rule| &rule.schedule),
        Some(&Schedule::OnceAWeek)
    );
    Ok(())
}

#[test]
fn add_and_edit_deed_save_rules_from_today_without_moving_past_due_days() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let mut draft = EditorDraft {
        name: "Reading".to_owned(),
        ..EditorDraft::default()
    };
    let id = state.save_deed(None, &draft)?;
    state.save_to(&store);
    let created = today()?;
    assert!(
        state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .is_some_and(|deed| deed.is_due_on(
                created,
                &state.data.settings.calendar,
                &state.data.marks
            ))
    );
    let later = today()?.next()?;
    state.update_today(later);
    draft.name = "Friday reading".to_owned();
    draft.weekdays();
    draft.toggle_weekday(werdy_core::Weekday::Friday);
    state.save_deed(Some(id), &draft)?;
    state.save_to(&store);
    let saved = started(&store)?;
    let deed = saved
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .ok_or("missing deed")?;
    assert!(deed.is_due_on(today()?, &saved.data.settings.calendar, &saved.data.marks));
    assert_eq!(
        deed.rule_on(later).map(|rule| &rule.schedule),
        Some(&draft.schedule)
    );
    assert_eq!(
        saved.data.names.get(&id),
        Some(&werdy_store::DeedName::Text("Friday reading".to_owned()))
    );
    Ok(())
}

#[test]
fn support_lock_blocks_deed_changes_and_preserves_marks() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let id = DeedId(1);
    state.data.sync.cohort_locked_deeds.insert(id);
    state.tap(id, Tap::Done);
    assert_eq!(state.mark(id), Some(Mark::Done));
    let mut draft = state.draft_for(id).ok_or("missing deed draft")?;
    draft.name = "Student edit".to_owned();
    let before = state.data.clone();

    assert_eq!(
        state.save_deed(Some(id), &draft),
        Err(EditorError::LockedDeed)
    );
    assert_eq!(state.archive_deed(id), Err(EditorError::LockedDeed));
    assert_eq!(
        state.delete_deed_confirmed(id, true),
        Err(EditorError::LockedDeed)
    );
    assert!(state.data == before);

    state.data.sync.cohort_locked_deeds.remove(&id);
    state.update_today(today()?.next()?);
    state.archive_deed(id)?;
    state.data.sync.cohort_locked_deeds.insert(id);
    let archived = state.data.clone();
    assert_eq!(state.restore_deed(id), Err(EditorError::LockedDeed));
    assert!(state.data == archived);
    Ok(())
}

#[test]
fn restoring_an_unlocked_support_starter_keeps_the_local_score_single() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let personal = DeedId(1);
    let support = state.save_deed(
        None,
        &EditorDraft {
            name: "Support reading".into(),
            ..EditorDraft::default()
        },
    )?;
    for id in [personal, support] {
        state
            .data
            .setup
            .starter_keys
            .insert(id, "quran_reading".into());
    }
    state.data.sync.deed_keys.insert(
        support,
        werdy_store::DeedKey {
            install: "cohort_mentor".into(),
            sequence: 1,
        },
    );
    state.tap(personal, Tap::Done);
    state.archive_deed(support)?;
    let today = today()?;
    let tomorrow = today.next()?;
    let before = werdy_core::score(&state.data.records(), &[today], tomorrow)?;

    assert_eq!(
        state.restore_deed(support),
        Err(EditorError::StarterAlreadyTracked)
    );
    state.restore_selected_deeds(&BTreeSet::from(["quran_reading".into()]))?;
    assert_eq!(
        werdy_core::score(&state.data.records(), &[today], tomorrow)?,
        before
    );
    assert_eq!(state.mark(personal), Some(Mark::Done));

    state.update_today(tomorrow);
    state.archive_deed(personal)?;
    state.restore_deed(support)?;
    assert!(
        !state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == support)
            .ok_or("missing Support deed")?
            .is_archived_on(tomorrow)
    );
    assert_eq!(state.data.marks[&(personal, today)].mark, Mark::Done);
    Ok(())
}

#[test]
fn restoring_a_personal_starter_beside_an_active_support_copy_keeps_one_due() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let personal = DeedId(1);
    let support = state.save_deed(
        None,
        &EditorDraft {
            name: "Support reading".into(),
            ..EditorDraft::default()
        },
    )?;
    for id in [personal, support] {
        state
            .data
            .setup
            .starter_keys
            .insert(id, "quran_reading".into());
    }
    state.data.sync.deed_keys.insert(
        support,
        werdy_store::DeedKey {
            install: "cohort_mentor".into(),
            sequence: 1,
        },
    );
    state.archive_deed(personal)?;
    let tomorrow = today()?.next()?;
    state.update_today(tomorrow);
    let due_tomorrow = |state: &AppState| {
        state
            .data
            .deeds
            .iter()
            .filter(|deed| [personal, support].contains(&deed.id))
            .filter(|deed| {
                deed.is_due_on(tomorrow, &state.data.settings.calendar, &state.data.marks)
            })
            .count()
    };

    assert_eq!(
        state.restore_deed(personal),
        Err(EditorError::StarterAlreadyTracked)
    );
    state.restore_selected_deeds(&BTreeSet::from(["quran_reading".into()]))?;
    assert_eq!(due_tomorrow(&state), 1);

    state.data.sync.cohort_locked_deeds.insert(support);
    assert_eq!(
        state.restore_deed(personal),
        Err(EditorError::StarterAlreadyTracked)
    );
    assert_eq!(due_tomorrow(&state), 1);
    Ok(())
}

#[test]
fn restoring_a_personal_starter_while_a_support_copy_is_briefly_archived_is_refused() -> TestResult
{
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let personal = DeedId(1);
    let today = today()?;
    let tomorrow = today.next()?;
    let rule = state.data.deeds[0]
        .rule_on(today)
        .ok_or("missing rule")?
        .clone();
    let support = state.data.next_deed_id();
    let mut support_deed = Deed::new(support, today, rule);
    // A restore synced from a phone already on tomorrow.
    support_deed.archive(today)?;
    support_deed.restore(tomorrow)?;
    state.data.deeds.push(support_deed);
    for id in [personal, support] {
        state
            .data
            .setup
            .starter_keys
            .insert(id, "quran_reading".into());
    }
    state.data.sync.deed_keys.insert(
        support,
        werdy_store::DeedKey {
            install: "cohort_mentor".into(),
            sequence: 1,
        },
    );
    state.archive_deed(personal)?;

    assert_eq!(
        state.restore_deed(personal),
        Err(EditorError::StarterAlreadyTracked)
    );
    state.update_today(tomorrow);
    let due = state
        .data
        .deeds
        .iter()
        .filter(|deed| [personal, support].contains(&deed.id))
        .filter(|deed| deed.is_due_on(tomorrow, &state.data.settings.calendar, &state.data.marks))
        .count();
    assert_eq!(due, 1);
    Ok(())
}

#[test]
fn restoring_a_personal_starter_before_a_support_copy_starts_keeps_one_due() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let personal = DeedId(1);
    let today = today()?;
    let tomorrow = today.next()?;
    let rule = state.data.deeds[0]
        .rule_on(today)
        .ok_or("missing rule")?
        .clone();
    let support = state.data.next_deed_id();
    state.data.deeds.push(Deed::new(support, tomorrow, rule));
    for id in [personal, support] {
        state
            .data
            .setup
            .starter_keys
            .insert(id, "quran_reading".into());
    }
    state.data.sync.deed_keys.insert(
        support,
        werdy_store::DeedKey {
            install: "cohort_mentor".into(),
            sequence: 1,
        },
    );
    state.archive_deed(personal)?;

    assert_eq!(
        state.restore_deed(personal),
        Err(EditorError::StarterAlreadyTracked)
    );
    state.update_today(tomorrow);
    let due = state
        .data
        .deeds
        .iter()
        .filter(|deed| [personal, support].contains(&deed.id))
        .filter(|deed| deed.is_due_on(tomorrow, &state.data.settings.calendar, &state.data.marks))
        .count();
    assert_eq!(due, 1);
    Ok(())
}

#[test]
fn archive_restore_and_confirmed_delete_change_due_days_and_remove_marks() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let id = DeedId(1);
    state.tap(id, Tap::Done);
    let archived = today()?.next()?;
    state.update_today(archived);
    state.archive_deed(id)?;
    state.save_to(&store);
    assert!(!state.data.deeds[0].is_due_on(
        archived,
        &state.data.settings.calendar,
        &state.data.marks
    ));
    let restored = archived.next()?;
    state.update_today(restored);
    state.restore_deed(id)?;
    state.save_to(&store);
    let loaded = started(&store)?;
    let deed = &loaded.data.deeds[0];
    assert!(deed.is_due_on(today()?, &loaded.data.settings.calendar, &loaded.data.marks));
    assert!(!deed.is_due_on(archived, &loaded.data.settings.calendar, &loaded.data.marks));
    assert!(deed.is_due_on(restored, &loaded.data.settings.calendar, &loaded.data.marks));
    assert_eq!(
        state.delete_deed_confirmed(id, false),
        Err(EditorError::DeleteNotConfirmed)
    );
    assert!(state.data.marks.contains_key(&(id, today()?)));
    state.delete_deed_confirmed(id, true)?;
    state.save_to(&store);
    let loaded = started(&store)?;
    assert!(!loaded.data.deeds.iter().any(|deed| deed.id == id));
    assert!(!loaded.data.marks.keys().any(|(deed_id, _)| *deed_id == id));
    assert!(!loaded.data.names.contains_key(&id));
    Ok(())
}

#[test]
fn stale_tab_cannot_restore_marks_for_a_deleted_deed() -> TestResult {
    let store = MemoryStore::default();
    let mut deleting = started(&store)?;
    let mut stale = started(&store)?;
    let id = DeedId(1);
    deleting.delete_deed_confirmed(id, true)?;
    deleting.save_to(&store);
    stale.tap(id, Tap::Done);
    stale.save_to(&store);

    let saved = started(&store)?;
    assert!(!saved.data.deeds.iter().any(|deed| deed.id == id));
    assert!(!saved.data.marks.keys().any(|(deed_id, _)| *deed_id == id));
    Ok(())
}

#[derive(Default)]
struct FailOnceStore {
    inner: MemoryStore,
    fail_next: Cell<bool>,
    held_deed_ids: std::cell::RefCell<BTreeSet<DeedId>>,
}

impl Store for FailOnceStore {
    fn held_deed_ids(&self) -> BTreeSet<DeedId> {
        self.held_deed_ids.borrow().clone()
    }

    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        self.inner.load()
    }

    fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
        if self.fail_next.replace(false) {
            Err(StoreError::Backend("test".to_owned()))
        } else {
            self.inner.save(data)
        }
    }
}

#[test]
fn failed_deed_save_retry_keeps_another_tabs_deed_and_mark() -> TestResult {
    let store = FailOnceStore::default();
    let mut first = started(&store)?;
    let mut second = started(&store)?;
    let local = first.save_deed(
        None,
        &EditorDraft {
            name: "Local".to_owned(),
            ..EditorDraft::default()
        },
    )?;
    first.tap(local, Tap::Missed);
    store.fail_next.set(true);
    first.save_to(&store);
    assert_eq!(first.save_status, SaveStatus::SaveFailed);
    let other = second.save_deed(
        None,
        &EditorDraft {
            name: "Other".to_owned(),
            ..EditorDraft::default()
        },
    )?;
    second.tap(other, Tap::Done);
    second.save_to(&store);
    first.save_to(&store);
    let saved = started(&store)?;
    assert_eq!(
        saved.data.names.get(&other),
        Some(&werdy_store::DeedName::Text("Other".to_owned()))
    );
    assert_eq!(saved.mark(other), Some(Mark::Done));
    let local_id = saved
        .data
        .names
        .iter()
        .find_map(|(id, name)| {
            (name == &werdy_store::DeedName::Text("Local".to_owned())).then_some(*id)
        })
        .ok_or("missing local deed")?;
    assert_ne!(local_id, other);
    assert_eq!(saved.mark(local_id), Some(Mark::Missed));
    Ok(())
}

#[test]
fn local_edit_does_not_undo_another_tabs_delete() -> TestResult {
    let store = MemoryStore::default();
    let mut deleting = started(&store)?;
    let mut editing = started(&store)?;
    deleting.delete_deed_confirmed(DeedId(5), true)?;
    deleting.save_to(&store);
    let mut draft = editing.draft_for(DeedId(1)).ok_or("missing draft")?;
    draft.name = "Changed".to_owned();
    editing.save_deed(Some(DeedId(1)), &draft)?;
    editing.save_to(&store);
    assert!(
        !started(&store)?
            .data
            .deeds
            .iter()
            .any(|deed| deed.id == DeedId(5))
    );
    Ok(())
}

#[test]
fn deleting_unsaved_deed_does_not_delete_another_tabs_new_deed() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut second = started(&store)?;
    let unused = first.save_deed(
        None,
        &EditorDraft {
            name: "Unused".to_owned(),
            ..EditorDraft::default()
        },
    )?;
    first.delete_deed_confirmed(unused, true)?;
    let other = second.save_deed(
        None,
        &EditorDraft {
            name: "Other".to_owned(),
            ..EditorDraft::default()
        },
    )?;
    second.save_to(&store);
    first.save_to(&store);
    assert_eq!(
        started(&store)?.data.names.get(&other),
        Some(&werdy_store::DeedName::Text("Other".to_owned()))
    );
    Ok(())
}

/// One log saved with a phone clock that runs fast, held by two windows.
/// Window one then stores what a sync brought, at the server's earlier time,
/// and window two, with no edits of its own, reloads. Returns the logs left.
fn logs_after_an_idle_window_reloads(
    synced_log: Option<std::ops::Range<u32>>,
) -> Result<Vec<werdy_core::QuranLogEntry>, Box<dyn std::error::Error>> {
    use werdy_core::{HalfAyahs, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind};

    let id = QuranLogId(9);
    let entry = |range: std::ops::Range<u32>| -> Result<QuranLogEntry, werdy_core::Error> {
        let log = QuranLog {
            kind: QuranLogKind::Memorised,
            day: Some(today()?),
            ranges: HalfAyahs::new(std::iter::once(range)),
        };
        QuranLogEntry::new(id, log, Vec::new(), today()?)
    };
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    first
        .data
        .replace_quran_log(id, Some(entry(0..10)?), 5_000)?;
    first.save_to(&store);
    let mut second = started(&store)?;

    let mut synced = store.load()?.ok_or("no saved data")?;
    let synced_entry = synced_log.map(entry).transpose()?;
    synced.replace_quran_log(id, synced_entry, 2_000)?;
    store.save(&synced)?;
    second.reload_from(&store);

    let saved = store.load()?.ok_or("no saved data")?;
    assert_eq!(second.data.quran_logs, saved.quran_logs);
    Ok(saved.quran_logs)
}

#[test]
fn an_idle_window_does_not_bring_back_a_quran_log_deleted_by_sync() -> TestResult {
    assert_eq!(logs_after_an_idle_window_reloads(None)?, []);
    Ok(())
}

#[test]
fn an_idle_window_does_not_undo_a_quran_log_edit_brought_by_sync() -> TestResult {
    let logs = logs_after_an_idle_window_reloads(Some(0..20))?;

    let ranges: Vec<_> = logs.iter().map(|log| log.log().ranges.pairs()).collect();
    assert_eq!(ranges, [vec![(0, 20)]]);
    Ok(())
}

#[test]
fn a_quran_log_follows_a_deed_renumbered_by_another_tab() -> TestResult {
    use werdy_core::{HalfAyahs, QuranLog, QuranLogEntry, QuranLogId, QuranLogKind};

    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut second = started(&store)?;
    let draft = |name: &str| EditorDraft {
        name: name.to_owned(),
        ..EditorDraft::default()
    };
    first.save_deed(None, &draft("First"))?;
    first.save_to(&store);
    let mine = second.save_deed(None, &draft("Second"))?;
    let log = QuranLog {
        kind: QuranLogKind::Memorised,
        day: Some(today()?),
        ranges: HalfAyahs::new(std::iter::once(0..10)),
    };
    let entry = QuranLogEntry::new(QuranLogId(9), log, vec![mine], today()?)?;
    second
        .data
        .replace_quran_log(QuranLogId(9), Some(entry), 1)?;
    second.save_to(&store);

    let loaded = started(&store)?;
    let second_name = werdy_store::DeedName::Text("Second".to_owned());
    let renumbered = loaded
        .data
        .names
        .iter()
        .find_map(|(id, name)| (*name == second_name).then_some(*id))
        .ok_or("the second deed was lost")?;
    assert_ne!(renumbered, mine);
    assert_eq!(loaded.data.quran_logs[0].filled(), [renumbered]);
    Ok(())
}

#[test]
fn deleting_highest_id_does_not_attach_stale_mark_to_new_deed() -> TestResult {
    let store = MemoryStore::default();
    let mut deleting = started(&store)?;
    let mut stale = started(&store)?;
    deleting.delete_deed_confirmed(DeedId(5), true)?;
    deleting.save_to(&store);
    let new_id = deleting.save_deed(
        None,
        &EditorDraft {
            name: "New".to_owned(),
            ..EditorDraft::default()
        },
    )?;
    deleting.save_to(&store);
    stale.tap(DeedId(5), Tap::Done);
    stale.save_to(&store);
    let saved = started(&store)?;
    assert_ne!(new_id, DeedId(5));
    assert!(!saved.data.marks.keys().any(|(id, _)| *id == new_id));
    Ok(())
}

#[test]
fn unchanged_starter_name_stays_a_key() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let mut draft = state.draft_for(DeedId(1)).ok_or("missing draft")?;
    draft.name = "Translated name".to_owned();
    draft.original_name = Some(draft.name.clone());
    state.save_deed(Some(DeedId(1)), &draft)?;
    state.save_to(&store);
    assert!(matches!(
        started(&store)?.deed_name(DeedId(1)),
        Some(werdy_store::DeedName::Key(_))
    ));
    Ok(())
}

#[test]
fn target_edit_converts_todays_mark_and_keeps_past_mark() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let id = DeedId(1);
    state.tap(id, Tap::Done);
    state.save_to(&store);
    let past = today()?;
    state.update_today(past.next()?);
    state.tap(id, Tap::Done);
    let mut draft = state.draft_for(id).ok_or("missing draft")?;
    draft.target_enabled = true;
    draft.target_amount = Amount::whole(5);
    state.save_deed(Some(id), &draft)?;
    assert_eq!(state.mark(id), Some(Mark::Count(Amount::whole(5))));
    assert_eq!(state.data.marks[&(id, past)].mark, Mark::Done);
    state.save_to(&store);
    assert_eq!(
        started(&store)?.data.marks[&(id, past.next()?)].mark,
        Mark::Count(Amount::whole(5))
    );
    Ok(())
}

#[test]
fn renaming_a_deed_keeps_its_decimal_target() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let id = DeedId(1);
    let amount = Amount::from_hundredths(2050).ok_or("amount above the maximum")?;
    let rule = DeedRule {
        target: Some(Target::new(amount, "pages")?),
        ..state.data.deeds[0]
            .rule_on(today()?)
            .ok_or("missing rule")?
            .clone()
    };
    state.data.deeds[0] = Deed::new(id, today()?, rule.clone());

    let mut draft = state.draft_for(id).ok_or("missing draft")?;
    draft.name = "Review".to_owned();
    state.save_deed(Some(id), &draft)?;

    assert_eq!(state.data.deeds[0].rule_on(today()?), Some(&rule));
    Ok(())
}

#[test]
fn adding_a_pages_target_to_a_half_done_deed_writes_half_a_page() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let id = DeedId(1);
    state.tap(id, Tap::Partial);
    let mut draft = state.draft_for(id).ok_or("missing draft")?;
    draft.target_enabled = true;
    draft.target_amount = Amount::whole(1);
    draft.target_unit = "pages".to_owned();

    state.save_deed(Some(id), &draft)?;

    assert_eq!(state.mark(id), Amount::from_hundredths(50).map(Mark::Count));
    Ok(())
}

#[test]
fn editor_validation_keeps_bad_changes_out_of_state() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let original = state.data.clone();
    assert_eq!(
        state.save_deed(None, &EditorDraft::default()),
        Err(EditorError::EmptyName)
    );
    let mut draft = EditorDraft {
        name: "Reading".to_owned(),
        ..EditorDraft::default()
    };
    draft.weekdays();
    assert_eq!(state.save_deed(None, &draft), Err(EditorError::NoWeekday));
    assert_eq!(state.data, original);
    Ok(())
}

#[test]
fn a_tap_sets_the_mark_and_a_second_tap_clears_it() {
    assert_eq!(tapped(None, Tap::Done), Some(Mark::Done));
    assert_eq!(tapped(Some(Mark::Done), Tap::Done), None);
    assert_eq!(
        tapped(None, Tap::Partial),
        Some(Mark::partial_without_target())
    );
    assert_eq!(
        tapped(Some(Mark::partial_without_target()), Tap::Partial),
        None
    );
    assert_eq!(tapped(Some(Mark::Missed), Tap::Missed), None);
}

#[test]
fn a_tap_on_another_button_switches_the_mark() {
    assert_eq!(tapped(Some(Mark::Done), Tap::Missed), Some(Mark::Missed));
    assert_eq!(
        tapped(Some(Mark::Count(Amount::whole(3))), Tap::Missed),
        Some(Mark::Missed)
    );
    assert_eq!(
        tapped(Some(Mark::Count(Amount::whole(0))), Tap::Missed),
        None
    );
}

#[test]
fn done_on_a_counted_deed_stores_the_target_and_a_second_tap_clears_it() {
    // ADR 0040: done stores the target as the count.
    assert_eq!(
        tapped_counted(None, Tap::Done, Amount::whole(100)),
        Some(Mark::Count(Amount::whole(100)))
    );
    assert_eq!(
        tapped_counted(
            Some(Mark::Count(Amount::whole(40))),
            Tap::Done,
            Amount::whole(100)
        ),
        Some(Mark::Count(Amount::whole(100)))
    );
    assert_eq!(
        tapped_counted(Some(Mark::Missed), Tap::Done, Amount::whole(100)),
        Some(Mark::Count(Amount::whole(100)))
    );
    // A count at or above the target already shows as done, so a tap clears it.
    assert_eq!(
        tapped_counted(
            Some(Mark::Count(Amount::whole(100))),
            Tap::Done,
            Amount::whole(100)
        ),
        None
    );
    assert_eq!(
        tapped_counted(
            Some(Mark::Count(Amount::whole(120))),
            Tap::Done,
            Amount::whole(100)
        ),
        None
    );
}

#[test]
fn missed_on_a_counted_deed_stores_missed_and_a_second_tap_clears_it() {
    assert_eq!(
        tapped_counted(None, Tap::Missed, Amount::whole(100)),
        Some(Mark::Missed)
    );
    assert_eq!(
        tapped_counted(
            Some(Mark::Count(Amount::whole(120))),
            Tap::Missed,
            Amount::whole(100)
        ),
        Some(Mark::Missed)
    );
    assert_eq!(
        tapped_counted(Some(Mark::Missed), Tap::Missed, Amount::whole(100)),
        None
    );
    assert_eq!(
        tapped_counted(
            Some(Mark::Count(Amount::whole(0))),
            Tap::Missed,
            Amount::whole(100)
        ),
        None
    );
}

#[test]
fn done_or_missed_with_the_count_field_open_sets_the_mark_and_never_clears_it() {
    // #353: the typed draft gives way to the tapped button, even when that
    // button already showed as on when the field opened.
    for (current, done, missed) in [
        (None, Mark::Count(Amount::whole(100)), Mark::Missed),
        (
            Some(Mark::Count(Amount::whole(0))),
            Mark::Count(Amount::whole(100)),
            Mark::Count(Amount::whole(0)),
        ),
        (
            Some(Mark::Count(Amount::whole(40))),
            Mark::Count(Amount::whole(100)),
            Mark::Missed,
        ),
        (
            Some(Mark::Count(Amount::whole(100))),
            Mark::Count(Amount::whole(100)),
            Mark::Missed,
        ),
        (
            Some(Mark::Count(Amount::whole(150))),
            Mark::Count(Amount::whole(150)),
            Mark::Missed,
        ),
        (
            Some(Mark::Missed),
            Mark::Count(Amount::whole(100)),
            Mark::Missed,
        ),
    ] {
        assert_eq!(
            set_counted(current, Tap::Done, Amount::whole(100)),
            Some(done),
            "{current:?}"
        );
        assert_eq!(
            set_counted(current, Tap::Missed, Amount::whole(100)),
            Some(missed),
            "{current:?}"
        );
    }
}

#[test]
fn set_counted_leaves_partial_alone() {
    assert_eq!(
        set_counted(
            Some(Mark::Count(Amount::whole(40))),
            Tap::Partial,
            Amount::whole(100)
        ),
        Some(Mark::Count(Amount::whole(40)))
    );
    assert_eq!(set_counted(None, Tap::Partial, Amount::whole(100)), None);
}

#[test]
fn counted_buttons_show_as_on_by_count_against_target() {
    for (mark, done, missed) in [
        (None, false, false),
        (Some(Mark::Count(Amount::whole(0))), false, true),
        (Some(Mark::Missed), false, true),
        (Some(Mark::Count(Amount::whole(99))), false, false),
        (Some(Mark::Count(Amount::whole(100))), true, false),
        (Some(Mark::Count(Amount::whole(120))), true, false),
    ] {
        assert_eq!(
            is_on_counted(mark, Tap::Done, Amount::whole(100)),
            done,
            "{mark:?}"
        );
        assert_eq!(
            is_on_counted(mark, Tap::Missed, Amount::whole(100)),
            missed,
            "{mark:?}"
        );
    }
}

#[test]
fn typed_count_accepts_only_whole_numbers_in_range() {
    use super::parse_count;
    // Boundaries: empty, whitespace, zero, max, overflow, signs, decimals, Arabic digits.
    for (text, expected) in [
        ("", None),
        ("   ", None),
        (" 7 ", Some(7)),
        ("0", Some(0)),
        ("٠١٢٣٤٥٦٧٨٩", Some(123456789)),
        ("١0٢", Some(102)),
        ("4294967295", Some(u32::MAX)),
        ("4294967296", None),
        ("99999999999999999999999999", None),
        ("-1", None),
        ("+1", None),
        ("1.5", None),
        ("1e2", None),
        ("1 2", None),
    ] {
        assert_eq!(parse_count(text), expected, "{text:?}");
    }
}

#[test]
fn typed_count_keeps_the_real_number_and_scores_capped_at_one() -> TestResult {
    use werdy_core::{Deed, DeedRule, Target};
    // ADR 0040: 120 of 100 stays 120 but is worth one; 0 is an explicit miss.
    for (count, value) in [(0, 0.0), (1, 0.01), (99, 0.99), (100, 1.0), (120, 1.0)] {
        let store = MemoryStore::default();
        let mut state = started(&store)?;
        let id = state.data.deeds[0].id;
        let rule = DeedRule {
            target: Some(Target::new(100, "times")?),
            ..state.data.deeds[0]
                .rule_on(today()?)
                .ok_or("missing rule")?
                .clone()
        };
        state.data.deeds[0] = Deed::new(id, today()?, rule.clone());
        assert!(state.type_count(id, &count.to_string()));
        assert_eq!(state.mark(id), Some(Mark::Count(Amount::whole(count))));
        assert_eq!(state.mark(id).map(|mark| mark.value(&rule)), Some(value));
        state.save_to(&store);
        let restored = AppState::start(&store, today()?, slot_order());
        assert_eq!(restored.mark(id), Some(Mark::Count(Amount::whole(count))));
    }
    Ok(())
}

#[test]
fn invalid_typed_count_keeps_old_mark() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let id = state.data.deeds[0].id;
    assert!(state.type_count(id, "1"));
    for text in ["", "-1", "1.5", "4294967296"] {
        assert!(!state.type_count(id, text));
        assert_eq!(state.mark(id), Some(Mark::Count(Amount::whole(1))));
    }
    assert!(state.type_count(id, "4294967295"));
    assert_eq!(state.mark(id), Some(Mark::Count(Amount::whole(u32::MAX))));
    Ok(())
}

#[test]
fn only_the_matching_button_shows_as_on() {
    assert!(is_on(Some(Mark::Done), Tap::Done));
    assert!(!is_on(Some(Mark::Done), Tap::Partial));
    assert!(is_on(Some(Mark::partial_without_target()), Tap::Partial));
    assert!(is_on(Some(Mark::Count(Amount::whole(0))), Tap::Missed));
    assert!(!is_on(None, Tap::Missed));
}

#[test]
fn first_run_opens_setup_without_adding_deeds() -> TestResult {
    let store = MemoryStore::default();
    let state = AppState::start(&store, today()?, slot_order());
    assert_eq!(state.screen, Screen::FirstRunSets);
    assert!(state.data.deeds.is_empty());
    assert_eq!(state.save_status, SaveStatus::Saved);
    assert_eq!(store.load()?, None);
    Ok(())
}

#[test]
fn first_run_next_keeps_a_typed_deed_that_was_not_added() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    state.finish_first_run_own_deeds("Morning walk", "any_time")?;
    assert_eq!(state.screen, Screen::FirstRunLocation);
    assert_eq!(state.data.setup.first_run.own_deed_ids.len(), 1);
    let id = *state
        .data
        .setup
        .first_run
        .own_deed_ids
        .iter()
        .next()
        .ok_or("no deed")?;
    assert_eq!(
        state.deed_name(id),
        Some(&werdy_store::DeedName::Text("Morning walk".to_owned()))
    );
    Ok(())
}

#[test]
fn first_run_next_with_an_empty_box_adds_nothing() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    state.finish_first_run_own_deeds("   ", "any_time")?;
    assert_eq!(state.screen, Screen::FirstRunLocation);
    assert!(state.data.setup.first_run.own_deed_ids.is_empty());
    Ok(())
}

#[test]
fn first_run_next_stays_when_the_typed_deed_is_refused() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    assert!(
        state
            .finish_first_run_own_deeds("Walk", "no_such_slot")
            .is_err()
    );
    assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
    assert!(state.data.setup.first_run.own_deed_ids.is_empty());
    Ok(())
}

#[test]
fn first_run_watcher_routes_location_and_summary() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    state.continue_first_run_own_deeds();
    state.continue_first_run_location(true);
    assert_eq!(state.screen, Screen::FirstRunWatcher);
    state.back_first_run_watcher();
    assert_eq!(state.screen, Screen::FirstRunLocation);
    state.skip_first_run_location(true);
    assert_eq!(state.screen, Screen::FirstRunWatcher);
    state.continue_first_run_watcher();
    assert_eq!(state.screen, Screen::FirstRunSummary);
    state.back_first_run_summary(true);
    assert_eq!(state.screen, Screen::FirstRunWatcher);
    Ok(())
}

#[test]
fn first_run_without_accounts_skips_watcher() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    state.continue_first_run_own_deeds();
    state.continue_first_run_location(false);
    assert_eq!(state.screen, Screen::FirstRunSummary);
    state.back_first_run_summary(false);
    assert_eq!(state.screen, Screen::FirstRunLocation);
    state.skip_first_run_location(false);
    assert_eq!(state.screen, Screen::FirstRunSummary);
    Ok(())
}

#[test]
fn first_run_watcher_step_survives_restart() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    state.continue_first_run_sets();
    state.continue_first_run_own_deeds();
    state.continue_first_run_location(true);
    state.save_to(&store);
    let resumed = AppState::start(&store, today()?, slot_order());
    assert_eq!(resumed.screen, Screen::FirstRunWatcher);
    assert_eq!(resumed.data.setup.first_run.step, "watcher");
    Ok(())
}

#[test]
fn first_run_watch_only_removes_all_sets_and_own_deeds() -> TestResult {
    let mut empty = AppState::start(&MemoryStore::default(), today()?, slot_order());
    empty.watch_only_first_run()?;
    assert!(empty.data.deeds.is_empty());
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    pick_first_run_sets(&mut state, &["five_prayers", "fasting_seasons"])?;
    assert!(state.data.setup.chosen_sets.contains("five_prayers"));
    assert!(state.data.setup.chosen_sets.contains("fasting_seasons"));
    state.add_first_run_deed("Walk", "morning")?;
    state.save_to(&store);
    state.back_first_run_own_deeds();
    assert_eq!(state.screen, Screen::FirstRunSets);
    state.watch_only_first_run()?;
    assert!(state.data.setup.first_run_complete);
    assert_eq!(state.screen, Screen::Settings);
    assert!(state.data.setup.chosen_sets.is_empty());
    assert!(state.data.deeds.is_empty());
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);
    let loaded = AppState::start(&store, today()?, slot_order());
    assert!(loaded.data.setup.first_run_complete);
    assert!(loaded.data.setup.chosen_sets.is_empty());
    assert!(loaded.data.deeds.is_empty());
    Ok(())
}

#[test]
fn first_run_watch_only_keeps_marked_own_deeds() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    state.continue_first_run_sets();
    let id = state
        .add_first_run_deed("Walk", "morning")?
        .ok_or("missing deed")?;
    state.tap(id, Tap::Done);
    state.back_first_run_own_deeds();
    state.watch_only_first_run()?;
    state.save_to(&store);
    let loaded = AppState::start(&store, today()?, slot_order());
    assert!(loaded.data.setup.first_run_complete);
    assert!(loaded.data.deeds.iter().any(|deed| deed.id == id));
    assert_eq!(loaded.mark(id), Some(Mark::Done));
    Ok(())
}

#[test]
fn first_run_watch_only_rolls_back_all_changes_on_error() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
    state.add_first_run_deed("Walk", "morning")?;
    state.back_first_run_own_deeds();
    state.data.setup.chosen_sets.insert("unknown_set".into());
    let previous = state.clone();
    assert_eq!(state.watch_only_first_run(), Err(EditorError::RuleChange));
    assert_eq!(state.data, previous.data);
    assert_eq!(state.screen, previous.screen);
    assert_eq!(state.deed_changes, previous.deed_changes);
    assert_eq!(state.sets_dirty, previous.sets_dirty);
    assert_eq!(state.first_run_dirty, previous.first_run_dirty);
    Ok(())
}

#[test]
fn finishing_old_setup_preserves_the_friday_prayer_schedule() -> TestResult {
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let friday = thursday.next()?;
    let last_friday = WerdyDay::new(2026, 12, 4)?;
    let next_friday = WerdyDay::new(2026, 12, 18)?;
    for (upgrade_day, marked_history) in [(thursday, false), (thursday, true), (friday, false)] {
        let mut old = old_dhuhr_sheet(last_friday);
        old.setup.first_run_complete = false;
        let dhuhr = starter_id(&old, "dhuhr_on_time")?;
        if marked_history {
            old.marks.insert(
                (dhuhr, last_friday),
                werdy_core::MarkEntry::new(Mark::Done, last_friday),
            );
        }
        old.setup.chosen_sets.insert("five_prayers".into());
        old.setup.first_run.setup_deed_ids.insert(dhuhr);
        let store = MemoryStore::default();
        store.save(&old)?;
        let mut state = AppState::start(&store, upgrade_day, slot_order());
        state.apply_friday_jumuah(&store, &BTreeSet::new());
        let jumuah = starter_id(&state.data, "jumuah_prayer")?;
        assert!(state.data.setup.first_run.setup_deed_ids.contains(&jumuah));
        state.finish_first_run(Screen::Sheet);
        state.save_to(&store);

        let saved = store.load()?.ok_or("missing completed setup")?;
        for day in [last_friday, friday, next_friday] {
            let due: Vec<_> = saved
                .deeds
                .iter()
                .filter(|deed| deed.is_due_on(day, &saved.settings.calendar, &saved.marks))
                .map(|deed| deed.id)
                .collect();
            // An untouched day before setup counts nowhere (#170).
            if day == last_friday && !marked_history {
                assert_eq!(due, [], "Friday {day:?}");
                continue;
            }
            let expected = if (day == last_friday && marked_history)
                || (upgrade_day == friday && day <= friday)
            {
                dhuhr
            } else {
                jumuah
            };
            assert_eq!(due, [expected], "Friday {day:?}");
        }
    }
    Ok(())
}

#[test]
fn first_run_old_save_redates_only_unmarked_active_setup_deeds() -> TestResult {
    let store = MemoryStore::default();
    let start = today()?;
    let mut state = AppState::start(&store, start, slot_order());
    let outside = state.save_deed(
        None,
        &EditorDraft {
            name: "Outside setup".into(),
            ..EditorDraft::default()
        },
    )?;
    pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
    let own = state
        .add_first_run_deed("Walk", "morning")?
        .ok_or("missing own deed")?;
    let marked = state
        .add_first_run_deed("Read", "night")?
        .ok_or("missing marked deed")?;
    state.tap(marked, Tap::Done);
    let archived = state
        .add_first_run_deed("Rest", "night")?
        .ok_or("missing archived deed")?;
    state.archive_deed(archived)?;
    let setup_ids = state.data.setup.first_run.setup_deed_ids.clone();
    state.data.setup.first_run.setup_deed_ids.clear();
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);
    assert!(
        store
            .load()?
            .ok_or("missing old save")?
            .setup
            .first_run
            .setup_deed_ids
            .is_empty()
    );
    let mut loaded = AppState::start(&store, start, slot_order());
    assert_eq!(loaded.data.setup.first_run.setup_deed_ids, setup_ids);
    assert!(loaded.first_run_dirty);
    loaded.save_to(&store);
    assert_eq!(loaded.save_status, SaveStatus::Saved);
    assert_eq!(
        store
            .load()?
            .ok_or("missing recovered save")?
            .setup
            .first_run
            .setup_deed_ids,
        setup_ids
    );
    let next = start.next()?;
    loaded.update_today(next);
    assert_eq!(
        loaded
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == own)
            .ok_or("missing own deed")?
            .created_on(),
        next
    );
    for deed in &loaded.data.deeds {
        let expected = if [outside, marked, archived].contains(&deed.id) {
            start
        } else {
            next
        };
        assert_eq!(deed.created_on(), expected, "deed {:?}", deed.id);
    }
    assert_eq!(loaded.data.setup.first_run.setup_deed_ids, setup_ids);
    loaded.save_to(&store);
    assert_eq!(loaded.save_status, SaveStatus::Saved);
    let saved = store.load()?.ok_or("missing saved data")?;
    assert_eq!(saved.setup.first_run.setup_deed_ids, setup_ids);
    assert_eq!(saved.deeds, loaded.data.deeds);
    Ok(())
}

#[test]
fn first_run_old_save_added_deeds_do_not_block_redating() -> TestResult {
    for source in ["start", "reload", "sync"] {
        let store = MemoryStore::default();
        let start = today()?;
        let mut state = AppState::start(&store, start, slot_order());
        let outside = state.save_deed(
            None,
            &EditorDraft {
                name: "Outside setup".into(),
                ..EditorDraft::default()
            },
        )?;
        pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
        state.add_first_run_deed("Walk", "morning")?;
        let marked = state
            .add_first_run_deed("Read", "night")?
            .ok_or("missing marked deed")?;
        state.tap(marked, Tap::Done);
        let mut setup_ids = state.data.setup.first_run.setup_deed_ids.clone();
        state.data.setup.first_run.setup_deed_ids.clear();
        state.save_to(&store);
        assert_eq!(state.save_status, SaveStatus::Saved);

        let mut loaded = if source == "start" {
            AppState::start(&store, start, slot_order())
        } else {
            let mut loaded = AppState::start(&MemoryStore::default(), start, slot_order());
            if source == "reload" {
                loaded.reload_from(&store);
            } else {
                loaded.accept_sync(store.load()?.ok_or("missing old save")?, &BTreeSet::new());
            }
            loaded
        };
        assert!(!loaded.data.setup.first_run_complete);
        let new = loaded
            .add_first_run_deed("Rest", "night")?
            .ok_or("missing new deed")?;
        setup_ids.insert(new);
        loaded.toggle_set("ramadan")?;
        setup_ids.extend(loaded.data.setup.starter_keys.keys().copied());
        let next = start.next()?;
        loaded.update_today(next);
        loaded.finish_first_run(Screen::Sheet);
        loaded.save_to(&store);
        assert_eq!(loaded.save_status, SaveStatus::Saved);
        let saved = AppState::start(&store, next, slot_order());
        assert!(saved.data.setup.first_run_complete);
        for id in setup_ids.iter().copied().chain([outside]) {
            let deed = saved
                .data
                .deeds
                .iter()
                .find(|deed| deed.id == id)
                .ok_or("missing saved deed")?;
            let expected = if [outside, marked].contains(&id) {
                start
            } else {
                werdy_core::first_markable_day(next)
            };
            assert_eq!(deed.created_on(), expected, "{source}: deed {id:?}");
        }
        assert_eq!(saved.data.marks[&(marked, start)].mark, Mark::Done);
    }
    Ok(())
}

#[test]
fn first_run_full_path_counts_live_deeds_and_finishes_on_current_day() -> TestResult {
    let start = today()?;
    let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
    assert_eq!(state.screen, Screen::FirstRunSets);
    pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
    assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
    state.back_first_run_own_deeds();
    assert_eq!(state.screen, Screen::FirstRunSets);
    state.continue_first_run_sets();
    let own = state
        .add_first_run_deed("Walk", "night")?
        .ok_or("missing deed")?;
    state.continue_first_run_own_deeds();
    assert_eq!(state.screen, Screen::FirstRunLocation);
    state.continue_first_run_location(false);
    assert_eq!(state.screen, Screen::FirstRunSummary);
    let rows = state.first_run_summary_rows()?;
    assert_eq!(
        rows,
        vec![
            ("five_prayers".to_owned(), 6),
            ("quran".to_owned(), 4),
            ("first-run-own-row".to_owned(), 1),
        ]
    );
    assert_eq!(
        rows.iter().map(|row| row.1).sum::<usize>(),
        state.data.deeds.len()
    );
    assert!(
        state
            .sheet()
            .slots
            .iter()
            .any(|slot| slot.rows.iter().any(|row| row.deed_id == own))
    );
    state.update_today(start.next()?);
    state.finish_first_run(Screen::Sheet);
    assert_eq!(state.screen, Screen::Sheet);
    assert!(
        state
            .data
            .deeds
            .iter()
            .all(|deed| deed.created_on() == werdy_core::first_markable_day(state.today))
    );
    Ok(())
}

#[test]
fn first_run_sync_keeps_imported_deed_history_after_finish_and_restart() -> TestResult {
    let store = MemoryStore::default();
    let start = today()?;
    let finish = start.next()?;
    // Before the late sign up week, so only the imported deed is due.
    let created = WerdyDay::from_unix_days(start.days_since_unix_epoch() - 12)?;
    let changed = WerdyDay::from_unix_days(created.days_since_unix_epoch() + 3)?;
    let past_due = created.next()?;
    let mut state = AppState::start(&store, start, slot_order());
    pick_first_run_sets(&mut state, &["five_prayers", "quran"])?;
    let own_id = state
        .add_first_run_deed("Walk", "night")?
        .ok_or("missing own deed")?;
    state.continue_first_run_own_deeds();
    state.continue_first_run_location(true);
    assert_eq!(state.screen, Screen::FirstRunWatcher);
    let setup_ids: BTreeSet<_> = state.data.deeds.iter().map(|deed| deed.id).collect();
    assert!(setup_ids.contains(&own_id));
    state.save_to(&store);
    let mut state = AppState::start(&store, start, slot_order());
    assert_eq!(state.screen, Screen::FirstRunWatcher);
    assert_eq!(state.data.setup.first_run.setup_deed_ids, setup_ids);
    state.update_today(finish);

    let imported_id = DeedId(state.data.next_deed_id().0);
    let first_rule = DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("health"),
        slot: SlotKey::new("morning"),
    };
    let mut imported = Deed::new(imported_id, created, first_rule.clone());
    let mut later_rule = first_rule.clone();
    later_rule.target = Some(Target::new(5, "page")?);
    imported.change_rule(changed, later_rule.clone())?;
    let mut synced = OwnerData::clone(&state.data);
    synced.deeds.push(imported);
    synced
        .names
        .insert(imported_id, werdy_store::DeedName::Text("Read".into()));
    synced.last_deed_id = imported_id.0;
    store.save(&synced)?;
    state.accept_sync(synced, &BTreeSet::new());
    assert_eq!(state.screen, Screen::FirstRunWatcher);
    state.finish_first_run(Screen::Sheet);
    state.save_to(&store);
    let mut resumed = AppState::start(&store, finish, slot_order());
    let imported = resumed
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == imported_id)
        .ok_or("missing imported deed")?;
    assert_eq!(imported.created_on(), created);
    assert_eq!(
        imported.rule_versions().collect::<Vec<_>>(),
        vec![(created, &first_rule), (changed, &later_rule)]
    );
    assert!(imported.is_due_on(
        past_due,
        &resumed.data.settings.calendar,
        &resumed.data.marks
    ));
    assert!(setup_ids.iter().all(|id| {
        resumed
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == *id)
            .is_some_and(|deed| deed.created_on() == werdy_core::first_markable_day(finish))
    }));
    resumed.viewing = past_due;
    assert_eq!(resumed.summary().missed, 1);
    Ok(())
}

#[test]
fn first_run_summary_counts_weekday_deeds_when_not_due() -> TestResult {
    let day = WerdyDay::new(2026, 10, 27)?;
    let mut state = AppState::start(&MemoryStore::default(), day, slot_order());
    pick_first_run_sets(&mut state, &["fasting_seasons"])?;
    let fasting_id = *state
        .data
        .setup
        .starter_keys
        .iter()
        .find_map(|(id, key)| (key == "fasting_monday_thursday").then_some(id))
        .ok_or("missing weekday deed")?;
    assert!(!sheet_ids(&state).contains(&fasting_id));
    let set = crate::editor_data::catalog()?
        .set("fasting_seasons")
        .ok_or("missing set")?
        .deeds
        .len();
    let rows = state.first_run_summary_rows()?;
    assert_eq!(rows, vec![("fasting_seasons".to_owned(), set)]);
    assert_eq!(
        rows.iter().map(|row| row.1).sum::<usize>(),
        state.data.deeds.len()
    );
    Ok(())
}

#[test]
fn first_run_own_deeds_blank_remove_and_back_paths() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
    assert!(state.data.deeds.is_empty());
    assert_eq!(state.add_first_run_deed("   ", "any_time")?, None);
    let id = state
        .add_first_run_deed("Walk", "morning")?
        .ok_or("missing deed")?;
    let rule = state
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == id)
        .and_then(|deed| deed.rule_on(state.today))
        .ok_or("missing rule")?;
    assert_eq!(rule.schedule, werdy_core::Schedule::EveryDay);
    assert_eq!(rule.slot, werdy_core::SlotKey::new("morning"));
    assert!(rule.target.is_none());
    let store = MemoryStore::default();
    state.save_to(&store);
    state.remove_first_run_deed(id)?;
    assert!(!state.data.deeds.iter().any(|deed| deed.id == id));
    assert!(state.data.deleted_deeds.contains(&id));
    state.back_first_run_own_deeds();
    assert_eq!(state.screen, Screen::FirstRunSets);
    state.continue_first_run_sets();
    state.continue_first_run_own_deeds();
    state.back_first_run_location();
    assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
    state.continue_first_run_own_deeds();
    state.skip_first_run_location(false);
    state.back_first_run_summary(false);
    assert_eq!(state.screen, Screen::FirstRunLocation);
    Ok(())
}

#[test]
fn first_run_restart_keeps_step_and_chosen_sets() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    pick_first_run_sets(&mut state, &["quran"])?;
    state.save_to(&store);
    let resumed = AppState::start(&store, today()?, slot_order());
    assert_eq!(resumed.screen, Screen::FirstRunOwnDeeds);
    assert_eq!(
        resumed.data.setup.chosen_sets,
        BTreeSet::from(["quran".into()])
    );
    Ok(())
}

#[derive(Default)]
struct CountingStore {
    inner: MemoryStore,
    writes: Cell<usize>,
}

impl Store for CountingStore {
    fn load(&self) -> Result<Option<OwnerData>, StoreError> {
        self.inner.load()
    }

    fn save(&self, data: &OwnerData) -> Result<(), StoreError> {
        self.inner.save(data)?;
        self.writes.set(self.writes.get() + 1);
        Ok(())
    }
}

#[test]
fn first_run_tabs_adopt_saved_step_and_stop_writing() -> TestResult {
    let store = CountingStore::default();
    let mut initial = AppState::start(&store, today()?, slot_order());
    initial.toggle_first_run_set("quran")?;
    initial.save_to(&store);
    let mut first = AppState::start(&store, today()?, slot_order());
    let mut second = AppState::start(&store, today()?, slot_order());
    first.continue_first_run_sets();
    first.save_to(&store);
    second.set_language("en");
    let mut settled = false;
    for _ in 0..5 {
        let writes = store.writes.get();
        second.reload_from(&store);
        first.reload_from(&store);
        if store.writes.get() == writes {
            settled = true;
            break;
        }
    }
    assert!(settled, "tabs kept writing on reload");
    assert_eq!(first.screen, Screen::FirstRunOwnDeeds);
    assert_eq!(second.screen, first.screen);
    assert_eq!(second.data.setup.chosen_sets, first.data.setup.chosen_sets);
    assert_eq!(store.load()?.ok_or("missing data")?.settings.language, "en");
    let writes = store.writes.get();
    first.reload_from(&store);
    second.reload_from(&store);
    assert_eq!(store.writes.get(), writes);
    Ok(())
}

#[test]
fn first_run_local_step_change_wins_on_reload() -> TestResult {
    let store = CountingStore::default();
    let mut initial = AppState::start(&store, today()?, slot_order());
    initial.toggle_first_run_set("quran")?;
    initial.save_to(&store);
    let mut local = AppState::start(&store, today()?, slot_order());
    let mut other = AppState::start(&store, today()?, slot_order());
    local.continue_first_run_sets();
    other.set_language("en");
    other.save_to(&store);
    local.reload_from(&store);
    assert_eq!(local.screen, Screen::FirstRunOwnDeeds);
    assert_eq!(local.data.setup.first_run.step, "own_deeds");
    assert_eq!(
        store.load()?.ok_or("missing data")?.setup.first_run.step,
        "own_deeds"
    );
    Ok(())
}

#[test]
fn first_run_own_deed_survives_id_rebase_and_restart() -> TestResult {
    let store = MemoryStore::default();
    let mut first = AppState::start(&store, today()?, slot_order());
    let mut stale = AppState::start(&store, today()?, slot_order());
    first.continue_first_run_sets();
    stale.continue_first_run_sets();
    let first_id = first
        .add_first_run_deed("Walk", "morning")?
        .ok_or("missing first deed")?;
    first.save_to(&store);
    let old_id = stale
        .add_first_run_deed("Read", "night")?
        .ok_or("missing second deed")?;
    assert_eq!(old_id, first_id);
    stale.save_to(&store);
    let mut resumed = AppState::start(&store, today()?, slot_order());
    assert_eq!(resumed.screen, Screen::FirstRunOwnDeeds);
    let own_id = *resumed
        .data
        .setup
        .first_run
        .own_deed_ids
        .iter()
        .next()
        .ok_or("missing saved own deed")?;
    assert_ne!(own_id, first_id);
    assert!(
        resumed
            .data
            .setup
            .first_run
            .setup_deed_ids
            .contains(&own_id)
    );
    assert!(
        !resumed
            .data
            .setup
            .first_run
            .setup_deed_ids
            .contains(&old_id)
    );
    resumed.remove_first_run_deed(own_id)?;
    resumed.save_to(&store);
    let after = AppState::start(&store, today()?, slot_order());
    assert!(!after.data.deeds.iter().any(|deed| deed.id == own_id));
    assert!(!after.data.setup.first_run.setup_deed_ids.contains(&own_id));
    assert!(after.data.deeds.iter().any(|deed| deed.id == first_id));
    Ok(())
}

#[test]
fn first_run_unknown_or_old_saved_step_opens_sets() -> TestResult {
    let store = MemoryStore::default();
    let mut data = OwnerData::default();
    // "level" and "extras" were steps before #422.
    for step in ["future_step", "level", "extras"] {
        data.setup.first_run.step = step.to_owned();
        store.save(&data)?;
        assert_eq!(
            AppState::start(&store, today()?, slot_order()).screen,
            Screen::FirstRunSets
        );
    }
    Ok(())
}

#[test]
fn first_run_saved_mid_level_resumes_with_its_sets() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    state.toggle_set("level_1")?;
    state.toggle_set("quran")?;
    state.data.setup.first_run.pending_level = Some("level_1".to_owned());
    state.show_screen(Screen::FirstRunOwnDeeds);
    state.save_to(&store);
    let resumed = AppState::start(&store, today()?, slot_order());
    assert_eq!(resumed.screen, Screen::FirstRunOwnDeeds);
    assert_eq!(
        resumed.data.setup.chosen_sets,
        BTreeSet::from(["level_1".into(), "quran".into()])
    );
    assert_quran_active_on_sheet(&resumed)
}

#[test]
fn first_run_old_extras_save_shows_its_level_and_can_remove_or_add_it() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    state.toggle_set("level_1")?;
    state.toggle_set("five_prayers")?;
    state.data.setup.first_run.step = "extras".to_owned();
    state.data.setup.first_run.pending_level = Some("level_1".to_owned());
    state.save_to(&store);
    let mut resumed = AppState::start(&store, today()?, slot_order());
    assert_eq!(resumed.screen, Screen::FirstRunSets);
    resumed.toggle_first_run_set("level_1")?;
    assert_eq!(
        resumed.data.setup.chosen_sets,
        BTreeSet::from(["five_prayers".into()])
    );
    // Levels are offered on the sets step again (#496), so it can come back.
    resumed.toggle_first_run_set("level_1")?;
    assert!(resumed.data.setup.chosen_sets.contains("level_1"));
    let catalog = werdy_data::builtin()?;
    assert_eq!(
        resumed
            .data
            .setup
            .starter_keys
            .values()
            .cloned()
            .collect::<BTreeSet<_>>(),
        crate::starter::selected_deeds(&catalog, &resumed.data.setup.chosen_sets)
    );
    Ok(())
}

#[test]
fn first_run_set_removed_on_a_later_day_is_deleted_not_archived() -> TestResult {
    let store = MemoryStore::default();
    let first_day = today()?;
    let mut state = AppState::start(&store, first_day, slot_order());
    state.toggle_first_run_set("quran")?;
    state.save_to(&store);
    let quran_ids: Vec<_> = state.data.deeds.iter().map(|deed| deed.id).collect();
    assert_eq!(quran_ids.len(), 4);

    let mut next_day = AppState::start(&store, first_day.next()?, slot_order());
    assert_eq!(next_day.screen, Screen::FirstRunSets);
    next_day.toggle_first_run_set("quran")?;
    assert!(next_day.data.setup.chosen_sets.is_empty());
    assert!(next_day.data.deeds.is_empty());
    assert!(next_day.data.setup.first_run.setup_deed_ids.is_empty());
    for id in quran_ids {
        assert!(next_day.data.deleted_deeds.contains(&id));
    }
    Ok(())
}

#[test]
fn first_run_set_removal_keeps_a_marked_setup_deed() -> TestResult {
    let store = MemoryStore::default();
    let first_day = today()?;
    let mut state = AppState::start(&store, first_day, slot_order());
    state.toggle_first_run_set("quran")?;
    let marked = *state
        .data
        .deeds
        .first()
        .map(|deed| &deed.id)
        .ok_or("no deed")?;
    state.tap(marked, Tap::Done);
    state.save_to(&store);

    let mut next_day = AppState::start(&store, first_day.next()?, slot_order());
    next_day.toggle_first_run_set("quran")?;
    let kept = next_day
        .data
        .deeds
        .iter()
        .find(|deed| deed.id == marked)
        .ok_or("marked deed lost")?;
    assert!(kept.is_archived_on(next_day.today));
    assert_eq!(next_day.data.deeds.len(), 1);
    Ok(())
}

#[test]
fn first_run_sets_step_adds_and_removes_ready_sets() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.toggle_first_run_set("quran")?;
    assert_eq!(state.screen, Screen::FirstRunSets);
    assert_eq!(
        state.data.setup.chosen_sets,
        BTreeSet::from(["quran".into()])
    );
    assert_eq!(state.data.deeds.len(), 4);
    assert_eq!(
        state.data.setup.first_run.setup_deed_ids.len(),
        state.data.deeds.len()
    );
    assert_quran_active_on_sheet(&state)?;
    let quran_ids: Vec<_> = state.data.deeds.iter().map(|deed| deed.id).collect();
    state.toggle_first_run_set("quran")?;
    assert!(state.data.setup.chosen_sets.is_empty());
    assert!(state.data.deeds.is_empty());
    assert!(state.data.setup.first_run.setup_deed_ids.is_empty());
    // Never saved, so they leave no tombstone to sync.
    for id in quran_ids {
        assert!(!state.data.deleted_deeds.contains(&id));
        assert!(!state.data.setup.starter_keys.contains_key(&id));
    }
    Ok(())
}

#[test]
fn first_run_sets_step_refuses_unknown_sets_and_other_screens() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    assert_eq!(
        state.toggle_first_run_set("unknown_set"),
        Err(EditorError::RuleChange)
    );
    state.continue_first_run_sets();
    assert_eq!(
        state.toggle_first_run_set("quran"),
        Err(EditorError::RuleChange)
    );
    assert!(state.data.setup.chosen_sets.is_empty());
    assert!(state.data.deeds.is_empty());
    Ok(())
}

#[test]
fn first_run_quran_only_path_has_four_quran_deeds() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    pick_first_run_sets(&mut state, &["quran"])?;
    state.continue_first_run_own_deeds();
    state.skip_first_run_location(true);
    state.continue_first_run_watcher();
    assert_eq!(state.screen, Screen::FirstRunSummary);
    assert_eq!(
        state.first_run_summary_rows()?,
        vec![("quran".to_owned(), 4)]
    );
    state.finish_first_run(Screen::Sheet);
    assert_eq!(state.screen, Screen::Sheet);
    assert_quran_active_on_sheet(&state)
}

/// Adds ready sets on the first run sets step, then opens own deeds.
fn pick_first_run_sets(state: &mut AppState, keys: &[&str]) -> TestResult {
    for key in keys {
        state.toggle_first_run_set(key)?;
    }
    state.continue_first_run_sets();
    Ok(())
}

#[test]
fn location_opened_from_the_sheet_returns_to_the_sheet() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.show_screen(Screen::Sheet);
    state.show_screen(Screen::FirstRunLocation);
    assert_eq!(state.location_return, Screen::Sheet);
    Ok(())
}

#[test]
fn managed_location_still_returns_to_settings() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.finish_first_run(Screen::Settings);
    state.show_screen(Screen::FirstRunLocation);
    assert_eq!(state.location_return, Screen::Settings);
    state.show_screen(state.location_return);
    assert_eq!(state.screen, Screen::Settings);
    Ok(())
}

#[test]
fn first_run_empty_sheet_opens_own_deeds_without_sets_or_deeds() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.continue_first_run_sets();
    assert_eq!(state.screen, Screen::FirstRunOwnDeeds);
    assert!(state.data.deeds.is_empty());
    assert!(state.data.setup.chosen_sets.is_empty());
    Ok(())
}

fn assert_quran_active_on_sheet(state: &AppState) -> TestResult {
    let catalog = werdy_data::builtin()?;
    let quran = catalog.set("quran").ok_or("missing Quran set")?;
    let sheet_ids: BTreeSet<_> = state
        .sheet()
        .slots
        .iter()
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect();
    for key in &quran.deeds {
        let id = *state
            .data
            .setup
            .starter_keys
            .iter()
            .find(|(_, saved_key)| *saved_key == key)
            .map(|(id, _)| id)
            .ok_or("missing Quran deed")?;
        assert!(
            sheet_ids.contains(&id),
            "Quran deed {key} missing from sheet"
        );
        assert!(
            state
                .data
                .deeds
                .iter()
                .any(|deed| { deed.id == id && !deed.is_archived_on(state.today) })
        );
    }
    Ok(())
}

#[test]
fn first_run_location_and_set_choice_survive_restart() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    assert_eq!(state.screen, Screen::FirstRunSets);
    state.continue_first_run_sets();
    let place = Location::new(
        Some("cairo".to_owned()),
        Some("EG".to_owned()),
        30.04,
        31.24,
    )
    .ok_or("bad test place")?;
    state.set_location(place)?;
    assert_eq!(
        state.data.settings.prayer_method,
        PrayerMethod::EgyptianGeneralAuthority
    );
    state.show_screen(Screen::SetPicker);
    state.toggle_set("five_prayers")?;
    state.save_to(&store);
    state.finish_first_run(Screen::Sheet);
    state.save_to(&store);

    let again = AppState::start(&store, today()?, slot_order());
    assert_eq!(again.screen, Screen::Sheet);
    assert_eq!(again.data.deeds.len(), 6);
    assert!(again.data.setup.chosen_sets.contains("five_prayers"));
    assert_eq!(again.data.settings.location, state.data.settings.location);
    Ok(())
}

#[test]
fn removing_set_keeps_unmarked_past_due_prayers_in_score() -> TestResult {
    let yesterday = today()?;
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, yesterday, slot_order());
    state.toggle_set("five_prayers")?;
    state.finish_first_run(Screen::Sheet);
    let id = *state
        .data
        .setup
        .starter_keys
        .keys()
        .next()
        .ok_or("no prayer")?;
    state.tap(id, Tap::Done);
    state.save_to(&store);
    state.update_today(yesterday.next()?);
    state.show_previous_day();
    let before = state.summary();
    assert_eq!(before.done, 1);
    assert_eq!(before.missed, 4);
    state.toggle_set("five_prayers")?;
    state.save_to(&store);
    assert_eq!(state.summary(), before);
    assert_eq!(state.save_status, SaveStatus::Saved);
    assert_eq!(
        state
            .sheet_on_screen()
            .slots
            .iter()
            .map(|slot| slot.rows.len())
            .sum::<usize>(),
        5
    );
    let mut loaded = AppState::start(&store, state.today, slot_order());
    loaded.show_previous_day();
    assert_eq!(loaded.summary(), before);
    Ok(())
}

#[test]
fn stale_set_add_rebases_after_custom_deed() -> TestResult {
    let store = MemoryStore::default();
    let mut custom = AppState::start(&store, today()?, slot_order());
    let mut stale = AppState::start(&store, today()?, slot_order());
    let custom_id = custom.save_deed(
        None,
        &EditorDraft {
            name: "Reading".to_owned(),
            ..EditorDraft::default()
        },
    )?;
    custom.tap(custom_id, Tap::Done);
    custom.save_to(&store);
    stale.toggle_set("five_prayers")?;
    let prayer_id = *stale
        .data
        .setup
        .starter_keys
        .keys()
        .next()
        .ok_or("no prayer")?;
    stale.tap(prayer_id, Tap::Missed);
    stale.save_to(&store);
    let loaded = AppState::start(&store, today()?, slot_order());
    assert_eq!(loaded.data.deeds.len(), 7);
    assert_eq!(loaded.data.setup.starter_keys.len(), 6);
    assert!(!loaded.data.setup.starter_keys.contains_key(&custom_id));
    assert_eq!(loaded.data.marks[&(custom_id, today()?)].mark, Mark::Done);
    let rebased_prayer = loaded
        .data
        .setup
        .starter_keys
        .iter()
        .find_map(|(id, key)| (key == "fajr_on_time").then_some(*id))
        .ok_or("missing Fajr")?;
    assert_ne!(rebased_prayer, custom_id);
    assert!(
        !loaded
            .data
            .setup
            .first_run
            .setup_deed_ids
            .contains(&custom_id)
    );
    assert_eq!(
        loaded.data.setup.first_run.setup_deed_ids,
        loaded.data.setup.starter_keys.keys().copied().collect()
    );
    assert_eq!(
        loaded.data.marks[&(rebased_prayer, today()?)].mark,
        Mark::Missed
    );
    Ok(())
}

#[test]
fn stale_language_save_does_not_restore_deleted_starter_key() -> TestResult {
    let store = MemoryStore::default();
    let mut initial = AppState::start(&store, today()?, slot_order());
    initial.toggle_set("five_prayers")?;
    initial.save_to(&store);
    let id = *initial
        .data
        .setup
        .starter_keys
        .keys()
        .next()
        .ok_or("no prayer")?;
    let mut deleting = AppState::start(&store, today()?, slot_order());
    let mut stale = AppState::start(&store, today()?, slot_order());
    deleting.delete_deed_confirmed(id, true)?;
    deleting.save_to(&store);
    stale.set_language("en");
    stale.save_to(&store);
    let saved = store.load()?.ok_or("no saved data")?;
    let loaded = werdy_store::from_json(&werdy_store::to_json(&saved)?)?;
    assert!(!loaded.setup.starter_keys.contains_key(&id));
    assert!(!loaded.deeds.iter().any(|deed| deed.id == id));
    assert_eq!(loaded.settings.language, "en");
    Ok(())
}

#[test]
fn stale_language_reload_does_not_restore_deleted_starter_key() -> TestResult {
    let store = MemoryStore::default();
    let mut initial = AppState::start(&store, today()?, slot_order());
    initial.toggle_set("five_prayers")?;
    initial.save_to(&store);
    let id = *initial
        .data
        .setup
        .starter_keys
        .keys()
        .next()
        .ok_or("no prayer")?;
    let mut deleting = AppState::start(&store, today()?, slot_order());
    let mut stale = AppState::start(&store, today()?, slot_order());
    deleting.delete_deed_confirmed(id, true)?;
    deleting.save_to(&store);
    stale.set_language("en");
    stale.reload_from(&store);
    let saved = store.load()?.ok_or("no saved data")?;
    let loaded = werdy_store::from_json(&werdy_store::to_json(&saved)?)?;
    assert!(!loaded.setup.starter_keys.contains_key(&id));
    assert!(!loaded.deeds.iter().any(|deed| deed.id == id));
    assert_eq!(loaded.settings.language, "en");
    Ok(())
}

#[test]
fn finishing_setup_lets_the_days_before_the_finish_day_be_filled() -> TestResult {
    let start = today()?;
    let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
    state.toggle_set("five_prayers")?;
    let finish = start.next()?;
    state.update_today(finish);
    state.finish_first_run(Screen::Sheet);
    assert_eq!(state.summary().open, 5);
    let first = werdy_core::first_markable_day(finish);
    assert!(
        state
            .data
            .deeds
            .iter()
            .all(|deed| deed.created_on() == first)
    );
    let calendar = &state.data.settings.calendar;
    let due_on = |day| {
        state
            .data
            .deeds
            .iter()
            .filter(|deed| deed.is_due_on(day, calendar, &state.data.marks))
            .count()
    };
    // Untouched, the window counts nowhere; the sheet still shows its deeds.
    assert_eq!(due_on(first), 0);
    assert_eq!(due_on(first.previous()?), 0);
    state.select_day(first);
    let rows: Vec<_> = state
        .sheet()
        .slots
        .iter()
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect();
    assert_eq!(rows.len(), 5);

    // One mark fills the day, so every setup deed is due there.
    state.set_mark(rows[0], Some(Mark::Done));
    let calendar = &state.data.settings.calendar;
    let due_on = |day| {
        state
            .data
            .deeds
            .iter()
            .filter(|deed| deed.is_due_on(day, calendar, &state.data.marks))
            .count()
    };
    assert_eq!(due_on(first), 5);
    assert_eq!(due_on(first.next()?), 0);

    // Clearing that mark drops the day out again.
    state.set_mark(rows[0], None);
    let calendar = &state.data.settings.calendar;
    assert!(state.data.deeds.iter().all(|deed| !deed.is_due_on(
        first,
        calendar,
        &state.data.marks
    )));
    Ok(())
}

#[test]
fn setup_day_moving_back_keeps_new_deeds_due() -> TestResult {
    let start = today()?;
    let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
    state.toggle_set("five_prayers")?;
    let earlier = start.previous()?;
    state.update_today(earlier);
    assert_eq!(state.summary().open, 5);
    assert!(
        state
            .data
            .deeds
            .iter()
            .all(|deed| deed.created_on() == earlier)
    );
    Ok(())
}

#[test]
fn finishing_setup_does_not_restore_archived_deed() -> TestResult {
    let start = today()?;
    let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
    state.toggle_set("five_prayers")?;
    let id = *state
        .data
        .setup
        .starter_keys
        .keys()
        .next()
        .ok_or("no prayer")?;
    state.archive_deed(id)?;
    state.finish_first_run(Screen::Sheet);
    assert_eq!(state.summary().open, 4);
    assert!(
        state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .is_some_and(|deed| deed.is_archived_on(state.today))
    );
    Ok(())
}

#[test]
fn older_prayer_sheet_migrates_without_duplicate_deeds() -> TestResult {
    let day = today()?;
    let mut old = five_prayers(day)?;
    old.deeds
        .retain(|d| old.setup.starter_keys[&d.id] != "jumuah_prayer");
    old.names
        .retain(|id, _| old.setup.starter_keys[id] != "jumuah_prayer");
    old.setup.starter_keys.clear();
    old.setup.chosen_sets.clear();
    for name in old.names.values_mut() {
        if let werdy_store::DeedName::Key(key) = name {
            *key = key.replacen("deed-", "starter-", 1);
        }
    }
    let id = old.deeds[0].id;
    old.set_mark(
        id,
        day,
        Some(werdy_core::MarkEntry::new(Mark::Done, day)),
        1,
    );
    let later = day.next()?;
    let mut changed_rule = old.deeds[0].rule_on(day).ok_or("no rule")?.clone();
    changed_rule.slot = werdy_core::SlotKey::new("morning");
    old.deeds[0].change_rule(later, changed_rule)?;
    let mut json: serde_json::Value = serde_json::from_str(&werdy_store::to_json(&old)?)?;
    json["schema_version"] = 6.into();
    json.as_object_mut()
        .ok_or("invalid file")?
        .remove("starter_keys");
    json.as_object_mut()
        .ok_or("invalid file")?
        .remove("chosen_sets");
    let store = MemoryStore::default();
    store.save(&werdy_store::from_json(&json.to_string())?)?;
    let mut state = AppState::start(&store, later, slot_order());
    assert!(state.data.setup.chosen_sets.contains("five_prayers"));
    assert_eq!(state.data.setup.starter_keys.len(), 5);
    state.toggle_set("five_prayers")?;
    state.save_to(&store);
    let mut state = AppState::start(&store, later, slot_order());
    assert!(!state.data.setup.chosen_sets.contains("five_prayers"));
    state.toggle_set("five_prayers")?;
    assert_eq!(state.data.deeds.len(), 6);
    assert_eq!(state.data.marks[&(id, day)].mark, Mark::Done);
    assert_eq!(
        state.data.deeds[0].rule_on(later),
        old.deeds[0].rule_on(later)
    );
    Ok(())
}

#[test]
fn skipping_location_clears_saved_place() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, today()?, slot_order());
    state.set_location(Location::new(None, Some("EG".to_owned()), 30.04, 31.24).ok_or("place")?)?;
    state.clear_location();
    state.save_to(&store);
    assert!(store.load()?.ok_or("no data")?.settings.location.is_none());
    Ok(())
}

#[test]
fn removing_one_overlapping_set_keeps_shared_deeds() -> TestResult {
    let catalog = werdy_data::builtin()?;
    let first = catalog
        .sets
        .iter()
        .find(|a| {
            catalog
                .sets
                .iter()
                .any(|b| a.key != b.key && a.deeds.iter().any(|key| b.deeds.contains(key)))
        })
        .ok_or("no overlap")?;
    let second = catalog
        .sets
        .iter()
        .find(|b| first.key != b.key && first.deeds.iter().any(|key| b.deeds.contains(key)))
        .ok_or("no second set")?;
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.toggle_set(&first.key)?;
    state.toggle_set(&second.key)?;
    let shared = first
        .deeds
        .iter()
        .find(|key| second.deeds.contains(key))
        .ok_or("no shared deed")?;
    assert_eq!(
        state
            .data
            .setup
            .starter_keys
            .values()
            .filter(|key| *key == shared)
            .count(),
        1
    );
    state.toggle_set(&first.key)?;
    assert_eq!(
        state
            .data
            .setup
            .starter_keys
            .values()
            .filter(|key| *key == shared)
            .count(),
        1
    );
    Ok(())
}

#[test]
fn changing_an_unrelated_set_keeps_unlocked_support_starters() -> TestResult {
    let store = MemoryStore::default();
    let first_day = today()?;
    let mut state = AppState::start(&store, first_day, slot_order());
    let marked = state.save_deed(
        None,
        &EditorDraft {
            name: "Quran reading".into(),
            ..EditorDraft::default()
        },
    )?;
    state.tap(marked, Tap::Done);
    state.update_today(first_day.next()?);
    let unmarked = state.save_deed(
        None,
        &EditorDraft {
            name: "Duha".into(),
            ..EditorDraft::default()
        },
    )?;
    for (id, starter) in [(marked, "quran_reading"), (unmarked, "duha")] {
        state.data.setup.starter_keys.insert(id, starter.into());
        state.data.sync.deed_keys.insert(
            id,
            werdy_store::DeedKey {
                install: "cohort_mentor".into(),
                sequence: id.0,
            },
        );
    }
    state.save_to(&store);

    state.toggle_set("five_prayers")?;

    let active = [marked, unmarked].map(|id| {
        state
            .data
            .deeds
            .iter()
            .any(|deed| deed.id == id && !deed.is_archived_on(state.today))
    });
    assert_eq!(active, [true, true]);
    assert_eq!(state.data.marks[&(marked, first_day)].mark, Mark::Done);
    assert!(state.data.setup.chosen_sets.contains("five_prayers"));
    Ok(())
}

#[test]
fn removing_a_marked_set_preserves_history_and_readding_restores_deeds() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.toggle_set("five_prayers")?;
    let id = *state
        .data
        .setup
        .starter_keys
        .iter()
        .find(|(_, key)| *key == "fajr_on_time")
        .map(|(id, _)| id)
        .ok_or("missing Fajr")?;
    state.tap(id, Tap::Done);
    state.toggle_set("five_prayers")?;
    assert!(
        state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .is_some_and(|deed| deed.is_archived_on(state.today))
    );
    state.toggle_set("five_prayers")?;
    assert_eq!(state.data.deeds.len(), 6);
    assert_eq!(state.mark(id), Some(Mark::Done));
    assert!(
        state
            .data
            .deeds
            .iter()
            .find(|deed| deed.id == id)
            .is_some_and(|deed| !deed.is_archived_on(state.today))
    );
    Ok(())
}

#[test]
fn a_mark_is_saved_and_comes_back_on_the_next_start() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;

    state.tap(DeedId(1), Tap::Done);
    state.save_to(&store);
    let again = started(&store)?;

    assert_eq!(again.mark(DeedId(1)), Some(Mark::Done));
    assert_eq!(again.summary().done, 1);
    assert_eq!(again.summary().open, 4);
    Ok(())
}

#[test]
fn unreadable_saved_data_is_never_written_over() -> TestResult {
    let store = MemoryStore::default();
    let mut state = AppState::start(&BrokenStore, today()?, slot_order());

    state.finish_first_run(Screen::Sheet);
    state.save_to(&store);

    assert_eq!(state.save_status, SaveStatus::LoadFailed);
    assert!(state.data.deeds.is_empty());
    assert_eq!(store.load()?, None);
    Ok(())
}

#[test]
fn a_failed_save_is_reported() -> TestResult {
    let mut state = started(&MemoryStore::default())?;

    state.tap(DeedId(1), Tap::Done);
    state.save_to(&BrokenStore);

    assert_eq!(state.save_status, SaveStatus::SaveFailed);
    Ok(())
}

#[test]
fn the_next_day_stops_at_today() -> TestResult {
    let mut state = started(&MemoryStore::default())?;

    state.show_next_day();
    assert_eq!(state.viewing, today()?);

    state.show_previous_day();
    state.show_previous_day();
    state.show_next_day();
    assert_eq!(state.viewing, today()?.previous()?);
    assert!(!state.is_today());

    state.show_today();
    assert!(state.is_today());
    Ok(())
}

#[test]
fn a_mark_on_a_past_day_records_today_as_its_entry_day() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.show_previous_day();
    let yesterday = state.viewing;

    state.tap(DeedId(2), Tap::Missed);

    let entry = state.data.marks.get(&(DeedId(2), yesterday));
    assert_eq!(entry.map(|entry| entry.entered_on), Some(today()?));
    Ok(())
}

#[test]
fn marking_yesterday_changes_its_score() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.update_today(today()?.next()?);
    state.show_previous_day();
    assert_eq!(
        state.viewing_score()?.and_then(|score| score.percent),
        Some(0)
    );
    state.tap(DeedId(1), Tap::Done);
    assert_eq!(
        state.viewing_score()?.and_then(|score| score.percent),
        Some(20)
    );
    Ok(())
}

#[test]
fn picker_lists_only_partial_deeds_of_that_day() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.update_today(today()?.next()?);
    state.tap(DeedId(1), Tap::Partial);
    state.show_previous_day();
    state.tap(DeedId(2), Tap::Partial);
    state.tap(DeedId(3), Tap::Done);
    state.tap(DeedId(4), Tap::Missed);
    assert_eq!(state.note_candidates(state.viewing), vec![DeedId(2)]);
    Ok(())
}

#[test]
fn picker_lists_a_missed_then_caught_up_deed() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.tap(DeedId(2), Tap::Missed);
    assert!(state.note_candidates(state.viewing).is_empty());
    state.tap(DeedId(2), Tap::Partial);
    assert_eq!(state.note_candidates(state.viewing), vec![DeedId(2)]);
    Ok(())
}

#[test]
fn add_second_note_on_same_day_keeps_the_first() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let day = state.viewing;
    state.tap(DeedId(2), Tap::Partial);
    let first = state.save_deed_note(day, None, "Ill", ExcuseCredit::Half, vec![DeedId(2)])?;
    let second = state.save_deed_note(day, None, "Travel", ExcuseCredit::None, vec![DeedId(2)])?;
    state.save_to(&store);
    let restored = started(&store)?;
    assert_ne!(first, second);
    assert_eq!(restored.deed_notes_on(day).count(), 2);
    assert!(
        restored
            .deed_notes_on(day)
            .any(|note| note.id() == first && note.text() == "Ill")
    );
    Ok(())
}

#[test]
fn edit_credit_of_one_note_leaves_the_other() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let dhuhr = starter_id(&state.data, "dhuhr_on_time")?;
    let asr = starter_id(&state.data, "asr_on_time")?;
    let day = state.viewing;
    state.tap(dhuhr, Tap::Partial);
    state.tap(asr, Tap::Partial);
    let first = state.save_deed_note(day, None, "Ill", ExcuseCredit::Half, vec![dhuhr, asr])?;
    let second = state.save_deed_note(day, None, "Travel", ExcuseCredit::None, vec![dhuhr])?;
    state.tap(asr, Tap::Missed);
    state.save_deed_note(day, Some(first), "Ill", ExcuseCredit::Full, vec![asr])?;
    let first_note = state
        .deed_notes_on(day)
        .find(|note| note.id() == first)
        .ok_or("first note missing")?;
    assert_eq!(first_note.credit(), ExcuseCredit::Full);
    assert_eq!(first_note.deeds(), &[asr]);
    let second_note = state
        .deed_notes_on(day)
        .find(|note| note.id() == second)
        .ok_or("second note missing")?;
    assert_eq!(second_note.credit(), ExcuseCredit::None);
    assert_eq!(second_note.deeds(), &[dhuhr]);
    Ok(())
}

#[test]
fn legacy_note_stays_editable_and_keeps_its_score() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.update_today(today()?.next()?);
    state.show_previous_day();
    let day = state.viewing;
    state
        .data
        .set_day_note(day, Some(DayNote::new("Ill", ExcuseCredit::Half, day)?), 1);
    state.save_day_note(day, "Fever", ExcuseCredit::Half)?;
    assert_eq!(state.viewing_note().map(DayNote::text), Some("Fever"));
    assert_eq!(
        state.viewing_score()?.and_then(|score| score.percent),
        Some(50)
    );
    Ok(())
}

#[test]
fn note_added_three_days_late_shows_added_later() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let day = state.viewing;
    state.tap(DeedId(2), Tap::Partial);
    state.update_today(day.next()?.next()?.next()?);
    state.save_deed_note(day, None, "Ill", ExcuseCredit::Half, vec![DeedId(2)])?;
    assert!(state.note_signs(day).late);
    assert!(state.recent_week()?.late_noted_days.contains(&day));
    Ok(())
}

fn with_prompt_note(
    state: &mut AppState,
) -> Result<werdy_core::NoteId, Box<dyn std::error::Error>> {
    state.tap(DeedId(1), Tap::Partial);
    Ok(state.save_deed_note(
        state.viewing,
        None,
        "Ill",
        ExcuseCredit::Full,
        vec![DeedId(1)],
    )?)
}

#[test]
fn marking_yellow_on_a_day_with_a_note_prompts() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    with_prompt_note(&mut state)?;
    state.tap(DeedId(2), Tap::Partial);
    let prompt = state.note_prompt().ok_or("missing prompt")?;
    assert_eq!(prompt.deed, DeedId(2));
    assert_eq!(prompt.day, state.viewing);
    Ok(())
}

#[test]
fn marking_green_or_red_does_not_prompt() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    with_prompt_note(&mut state)?;
    for tap in [Tap::Done, Tap::Missed] {
        state.tap(DeedId(2), tap);
        assert!(state.note_prompt().is_none());
    }
    Ok(())
}

#[test]
fn no_prompt_when_day_has_only_a_legacy_note() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.save_day_note(state.viewing, "Ill", ExcuseCredit::Half)?;
    state.tap(DeedId(2), Tap::Partial);
    assert!(state.note_prompt().is_none());
    Ok(())
}

#[test]
fn no_prompt_when_deed_already_in_a_note() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    with_prompt_note(&mut state)?;
    state.tap(DeedId(1), Tap::Missed);
    state.tap(DeedId(1), Tap::Partial);
    assert!(state.note_prompt().is_none());
    Ok(())
}

#[test]
fn saying_no_leaves_the_deed_scored_by_its_mark() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.update_today(today()?.next()?);
    state.show_previous_day();
    with_prompt_note(&mut state)?;
    state.tap(DeedId(2), Tap::Partial);
    assert!(state.note_prompt().is_some());
    state.dismiss_note_prompt();
    assert!(state.note_prompt().is_none());
    assert_eq!(
        state.viewing_score()?.and_then(|score| score.percent),
        Some(30)
    );
    Ok(())
}

#[test]
fn prompt_is_cleared_when_the_owner_changes_day_or_screen() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let dhuhr = starter_id(&state.data, "dhuhr_on_time")?;
    let asr = starter_id(&state.data, "asr_on_time")?;
    state.update_today(today()?.next()?);
    with_prompt_note(&mut state)?;
    state.tap(dhuhr, Tap::Partial);
    assert!(state.note_prompt().is_some());
    state.show_previous_day();
    state.show_today();
    assert!(state.note_prompt().is_none(), "day change kept the prompt");

    state.tap(asr, Tap::Partial);
    assert!(state.note_prompt().is_some());
    state.show_screen(Screen::Reports);
    assert!(
        state.note_prompt().is_none(),
        "screen change showed the prompt"
    );
    state.show_screen(Screen::Sheet);
    assert!(
        state.note_prompt().is_none(),
        "the prompt came back on return"
    );
    Ok(())
}

#[test]
fn note_covering_and_yellow_without_note_follow_the_day_notes() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let day = state.viewing;
    let note = with_prompt_note(&mut state)?;
    state.tap(DeedId(2), Tap::Partial);
    state.dismiss_note_prompt();
    assert_eq!(state.note_covering(day, DeedId(1)), Some(note));
    assert_eq!(state.note_covering(day, DeedId(2)), None);
    assert_eq!(state.yellow_without_note(day), vec![DeedId(2)]);
    state.tap(DeedId(2), Tap::Done);
    assert!(state.yellow_without_note(day).is_empty());
    Ok(())
}

#[test]
fn saying_yes_with_two_notes_adds_to_the_chosen_one() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let first = with_prompt_note(&mut state)?;
    let day = state.viewing;
    let second = state.save_deed_note(day, None, "Travel", ExcuseCredit::None, vec![DeedId(1)])?;
    state.tap(DeedId(2), Tap::Partial);
    let prompt = state.note_prompt().ok_or("missing prompt")?;
    state.add_prompted_deed(prompt, second)?;
    assert!(state.note_prompt().is_none());
    let notes: std::collections::BTreeMap<_, _> = state
        .deed_notes_on(day)
        .map(|note| (note.id(), note.deeds()))
        .collect();
    assert_eq!(notes[&first], &[DeedId(1)]);
    assert_eq!(notes[&second], &[DeedId(1), DeedId(2)]);
    Ok(())
}

#[test]
fn half_credit_changes_yesterdays_score_and_keeps_entry_day() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.update_today(today()?.next()?);
    state.show_previous_day();
    let yesterday = state.viewing;
    state.save_day_note(yesterday, "Ill", ExcuseCredit::Half)?;
    assert_eq!(
        state.viewing_score()?.and_then(|score| score.percent),
        Some(50)
    );
    assert_eq!(
        state.viewing_note().map(|note| note.entered_on()),
        Some(state.today)
    );
    assert!(state.data.marks.is_empty());
    assert!(state.data.day_notes.contains_key(&yesterday));
    Ok(())
}

#[test]
fn unchanged_note_keeps_original_entry_day_and_is_not_late() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let day = state.viewing;
    state.save_day_note(day, "Ill", ExcuseCredit::Half)?;
    state.update_today(today()?.next()?.next()?.next()?);
    state.save_day_note(day, "Ill", ExcuseCredit::Half)?;
    let note = state.data.day_notes.get(&day).ok_or("missing note")?;
    assert_eq!(note.entered_on(), day);
    assert!(!note.is_late_for(day));
    Ok(())
}

#[test]
fn edited_note_records_edit_day() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let day = state.viewing;
    state.save_day_note(day, "Ill", ExcuseCredit::Half)?;
    state.update_today(today()?.next()?.next()?.next()?);
    state.save_day_note(day, "Ill", ExcuseCredit::Full)?;
    let note = state.data.day_notes.get(&day).ok_or("missing note")?;
    assert_eq!(note.entered_on(), state.today);
    assert!(note.is_late_for(day));
    Ok(())
}

#[test]
fn empty_note_without_credit_leaves_day_unchanged() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    assert_eq!(
        state.save_day_note(state.viewing, "", ExcuseCredit::None),
        Err(super::NoteError::Invalid(Error::EmptyDayNote))
    );
    assert!(state.viewing_note().is_none());
    Ok(())
}

#[test]
fn oversized_note_and_deed_name_leave_records_unchanged() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let before = state.data.clone();
    assert_eq!(
        state.save_day_note(state.today, &"ن".repeat(4097), ExcuseCredit::None),
        Err(super::NoteError::TooLong)
    );
    assert_eq!(state.data, before);
    let draft = EditorDraft {
        name: "ن".repeat(513),
        ..EditorDraft::default()
    };
    assert_eq!(state.save_deed(None, &draft), Err(EditorError::NameTooLong));
    assert_eq!(state.data, before);
    state.save_day_note(state.today, &"ن".repeat(4096), ExcuseCredit::None)?;
    state.save_deed(
        None,
        &EditorDraft {
            name: "ن".repeat(512),
            ..EditorDraft::default()
        },
    )?;
    Ok(())
}

#[test]
fn applying_new_deed_restores_its_identity_and_duplicate_identity_refuses_save() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    let id = state.save_deed(
        None,
        &EditorDraft {
            name: "New".into(),
            ..EditorDraft::default()
        },
    )?;
    let key = werdy_store::DeedKey {
        install: "phone".into(),
        sequence: 1,
    };
    state.data.sync.deed_keys.insert(id, key.clone());
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::Saved);
    let saved = store.load()?.ok_or("missing records")?;
    assert_eq!(saved.sync.deed_keys.get(&id), Some(&key));
    assert_eq!(
        werdy_store::from_json(&werdy_store::to_json(&saved)?)?,
        saved
    );
    let other = state.save_deed(
        None,
        &EditorDraft {
            name: "Other".into(),
            ..EditorDraft::default()
        },
    )?;
    state.data.sync.deed_keys.insert(other, key);
    state.save_to(&store);
    assert_eq!(state.save_status, SaveStatus::SaveFailed);
    assert_eq!(store.load()?.ok_or("missing records")?, saved);
    Ok(())
}

#[test]
fn note_dialog_day_survives_today_rolling_over() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let opened_day = state.viewing;
    let entry_day = opened_day.next()?;
    state.update_today(entry_day);
    state.save_day_note(opened_day, "Ill", ExcuseCredit::None)?;
    assert_eq!(
        state
            .data
            .day_notes
            .get(&opened_day)
            .map(|note| note.entered_on()),
        Some(entry_day)
    );
    assert!(!state.data.day_notes.contains_key(&entry_day));
    Ok(())
}

#[test]
fn stale_tab_keeps_note_edit_and_deletion() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut stale = started(&store)?;
    first.show_previous_day();
    let day = first.viewing;
    first.save_day_note(day, "Ill", ExcuseCredit::Half)?;
    first.save_to(&store);
    stale.tap(DeedId(1), Tap::Done);
    stale.save_to(&store);
    assert_eq!(
        stale.data.day_notes.get(&day).map(|note| note.credit()),
        Some(ExcuseCredit::Half)
    );
    first.delete_day_note(day);
    first.save_to(&store);
    stale.save_to(&store);
    assert!(!started(&store)?.data.day_notes.contains_key(&day));
    Ok(())
}

#[test]
fn moving_today_follows_only_when_viewing_old_today() -> TestResult {
    let old = today()?;
    let new = old.next()?;
    assert_eq!(viewing_after_today_change(old, new, old), new);
    assert_eq!(
        viewing_after_today_change(old, new, old.previous()?),
        old.previous()?
    );
    assert_eq!(viewing_after_today_change(new, old, new), old);
    Ok(())
}

#[test]
fn current_slot_uses_local_clock_boundaries() {
    assert_eq!(super::current_slot(3, 59), "night");
    assert_eq!(super::current_slot(4, 0), "fajr");
    assert_eq!(super::current_slot(6, 0), "morning");
    assert_eq!(super::current_slot(12, 0), "dhuhr");
    assert_eq!(super::current_slot(15, 30), "asr");
    assert_eq!(super::current_slot(18, 0), "maghrib");
    assert_eq!(super::current_slot(19, 30), "isha");
    assert_eq!(super::current_slot(22, 0), "night");
}

#[test]
fn period_arrows_step_whole_windows_and_stop_at_latest() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.show_screen(Screen::Reports);
    assert_eq!(state.screen, Screen::Reports);
    let latest = state.report()?.days.clone();
    state.show_next_period();
    assert_eq!(state.report()?.days, latest);
    state.show_previous_period();
    assert_eq!(
        state.report()?.days.last(),
        latest.first().and_then(|day| day.previous().ok()).as_ref()
    );
    state.show_next_period();
    assert_eq!(state.report()?.days, latest);
    state.select_report_period(Period::Month);
    assert_eq!(state.report_steps_back, 0);
    assert_eq!(state.report()?.days.len(), 30);
    Ok(())
}

#[test]
fn trend_uses_the_same_exact_score_as_the_preceding_report() -> TestResult {
    let sample = crate::demo::demo_records(today()?)?;
    let store = MemoryStore::default();
    store.save(&sample)?;
    let mut state = started(&store)?;
    for period in [
        Period::ThreeDays,
        Period::Week,
        Period::Month,
        Period::SixMonths,
        Period::Year,
    ] {
        state.select_report_period(period);
        for _ in 0..2 {
            let trend = state.previous_report_score()?;
            state.show_previous_period();
            assert_eq!(trend, state.report()?.overall);
        }
    }
    state.report_steps_back = usize::MAX;
    assert_eq!(state.previous_report_score()?.percent, None);
    Ok(())
}

#[test]
fn screens_share_navigation_without_losing_report_period() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    assert_eq!(state.screen, Screen::Sheet);
    state.show_screen(Screen::Reports);
    state.select_report_period(Period::Month);
    state.show_screen(Screen::Deeds);
    assert_eq!(state.screen, Screen::Deeds);
    state.show_screen(Screen::Editor(None));
    assert_eq!(state.screen, Screen::Editor(None));
    state.show_screen(Screen::Reports);
    assert_eq!(state.report_period, Period::Month);
    state.show_screen(Screen::Settings);
    state.show_screen(Screen::FirstRunLocation);
    assert_eq!(state.location_return, Screen::Settings);
    state.show_screen(Screen::Deeds);
    state.show_screen(Screen::FirstRunLocation);
    assert_eq!(state.location_return, Screen::Deeds);
    Ok(())
}

#[test]
fn city_picker_returns_to_the_settings_page_it_was_opened_from() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let page = Screen::SettingsPage(SettingsPage::Location);
    state.show_screen(page);
    state.show_screen(Screen::FirstRunLocation);
    assert_eq!(state.location_return, page);
    state.show_screen(state.location_return);
    assert_eq!(state.screen, page);
    Ok(())
}

#[test]
fn daily_week_strip_stays_on_latest_week_when_report_period_changes() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let latest = state.recent_week()?.days.clone();
    assert_eq!(latest.len(), 7);
    state.select_report_period(Period::Month);
    state.show_previous_period();
    assert_eq!(state.recent_week()?.days, latest);
    Ok(())
}

#[test]
fn empty_report_has_no_percent_or_missed_deeds() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.data.deeds.clear();
    let report = state.report()?;
    assert_eq!(report.overall.due, 0);
    assert_eq!(report.overall.percent, None);
    assert!(report.missed.is_empty());
    Ok(())
}

#[test]
fn date_change_moves_sheet_and_refreshes_counts() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.tap(DeedId(1), Tap::Done);
    assert_eq!(state.summary().done, 1);

    let new_today = today()?.next()?;
    state.update_today(new_today);
    assert_eq!(state.viewing, new_today);
    assert_eq!(state.summary().done, 0);
    assert_eq!(state.summary().open, 5);
    Ok(())
}

#[test]
fn unmarked_due_deeds_on_a_past_day_show_as_missed() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    state.update_today(today()?.next()?);
    state.show_previous_day();

    assert_eq!(state.summary().open, 0);
    assert_eq!(state.summary().missed, 5);
    Ok(())
}

#[test]
fn a_mark_refreshes_today_but_keeps_a_chosen_past_day() -> TestResult {
    let mut state = started(&MemoryStore::default())?;
    let old_today = state.today;
    let new_today = old_today.next()?;

    assert!(state.change_on_day(Ok(new_today), |state| state.tap(DeedId(1), Tap::Done)));
    assert_eq!(state.viewing, new_today);
    assert_eq!(
        state.data.marks[&(DeedId(1), new_today)].entered_on,
        new_today
    );
    assert!(!state.data.marks.contains_key(&(DeedId(1), old_today)));

    state.show_previous_day();
    assert!(state.change_on_day(Ok(new_today.next()?), |state| {
        state.tap(DeedId(2), Tap::Done)
    }));
    assert_eq!(state.viewing, old_today);
    assert_eq!(
        state.data.marks[&(DeedId(2), old_today)].entered_on,
        new_today.next()?
    );
    Ok(())
}

#[test]
fn a_mark_is_skipped_when_today_cannot_be_read() -> TestResult {
    let mut state = started(&MemoryStore::default())?;

    assert!(!state.change_on_day(Err(Error::InvalidDate), |state| {
        state.tap(DeedId(1), Tap::Done);
    }));

    assert_eq!(state.save_status, SaveStatus::DateFailed);
    assert!(state.data.marks.is_empty());
    Ok(())
}

#[test]
fn stale_tab_save_keeps_other_tabs_mark_and_clear() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut stale = started(&store)?;
    first.tap(DeedId(1), Tap::Done);
    first.save_to(&store);
    stale.tap(DeedId(2), Tap::Missed);
    stale.save_to(&store);
    assert_eq!(stale.mark(DeedId(1)), Some(Mark::Done));
    assert_eq!(stale.mark(DeedId(2)), Some(Mark::Missed));

    first.reload_from(&store);
    assert_eq!(first.mark(DeedId(2)), Some(Mark::Missed));
    first.tap(DeedId(1), Tap::Done);
    first.save_to(&store);
    stale.save_to(&store);
    let saved = started(&store)?;
    assert_eq!(saved.mark(DeedId(1)), None);
    assert_eq!(saved.mark(DeedId(2)), Some(Mark::Missed));
    Ok(())
}

#[test]
fn stale_mark_save_keeps_language_change_from_other_tab() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut stale = started(&store)?;
    first.set_language("en");
    first.save_to(&store);

    stale.tap(DeedId(1), Tap::Done);
    stale.save_to(&store);
    assert_eq!(stale.data.settings.language, "en");

    stale.set_language("ar");
    stale.save_to(&store);
    assert_eq!(started(&store)?.data.settings.language, "ar");
    Ok(())
}

#[test]
fn stale_theme_save_keeps_other_tabs_hijri_history() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut stale = started(&store)?;
    let yesterday = today()?.previous()?;
    let original = first.data.settings.calendar.offset_on(yesterday);

    first.set_hijri_offset(HijriOffset::new(-1)?)?;
    first.save_to(&store);
    stale.set_theme(Theme::Dark);
    stale.save_to(&store);

    let saved = started(&store)?.data.settings.clone();
    assert_eq!(saved.theme, Theme::Dark);
    assert_eq!(saved.calendar.offset_on(yesterday), original);
    assert_eq!(saved.calendar.offset_on(today()?).days(), -1);
    Ok(())
}

#[test]
fn stale_offset_change_keeps_other_tabs_earlier_history() -> TestResult {
    let store = MemoryStore::default();
    let mut first = started(&store)?;
    let mut stale = started(&store)?;
    let next_day = today()?.next()?;

    first.set_hijri_offset(HijriOffset::new(-1)?)?;
    first.save_to(&store);
    stale.update_today(next_day);
    stale.set_hijri_offset(HijriOffset::new(0)?)?;
    stale.save_to(&store);

    let saved = started(&store)?.data.settings.clone();
    assert_eq!(saved.calendar.offset_on(today()?).days(), -1);
    assert_eq!(saved.calendar.offset_on(next_day).days(), 0);
    Ok(())
}

#[test]
fn unsaved_edits_lay_over_a_merge_until_they_are_cleared() -> TestResult {
    let store = MemoryStore::default();
    let mut state = started(&store)?;
    state.set_language("en");
    state.set_theme(Theme::Dark);
    let merged = state.merged_with(OwnerData::default())?;
    assert_eq!(merged.settings.language, "en");
    assert_eq!(merged.settings.theme, Theme::Dark);
    assert!(state.has_unsaved_changes());

    state.clear_pending_edits();
    let merged = state.merged_with(OwnerData::default())?;
    assert_eq!(merged.settings, OwnerData::default().settings);
    Ok(())
}

#[test]
fn the_sign_up_window_survives_saving_over_a_stored_setup() -> TestResult {
    let start = today()?;
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, start, slot_order());
    state.toggle_set("five_prayers")?;
    state.save_to(&store);
    state.finish_first_run(Screen::Sheet);
    state.save_to(&store);
    assert!(state.data.setup.sign_up_window.is_some());

    let mut state = AppState::start(&store, start, slot_order());
    assert!(state.data.setup.sign_up_window.is_some());
    state.select_day(start.previous()?);
    let rows: usize = state.sheet().slots.iter().map(|slot| slot.rows.len()).sum();
    assert_eq!(rows, 5);
    Ok(())
}

#[test]
fn a_partial_mark_that_opens_a_window_day_still_asks_for_the_note() -> TestResult {
    let start = today()?;
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, start, slot_order());
    state.toggle_set("five_prayers")?;
    state.finish_first_run(Screen::Sheet);
    let day = start.previous()?;
    let deeds: Vec<DeedId> = state.data.deeds.iter().map(|deed| deed.id).collect();
    let (first, second) = (deeds[0], deeds[1]);
    // A note left on the second deed after its mark was cleared: the day is
    // untouched again, so it does not count.
    state.data.deed_notes.push(werdy_core::DeedNote::new(
        werdy_core::NoteId(1),
        day,
        "travel",
        ExcuseCredit::None,
        vec![second],
        start,
    )?);
    state.select_day(day);
    state.tap(first, Tap::Partial);
    assert!(
        state.pending_note_prompt.is_some(),
        "the mark opened the day, so the note prompt shows"
    );
    Ok(())
}

#[test]
fn a_tab_saving_older_marks_keeps_the_day_another_tab_filled() -> TestResult {
    let start = today()?;
    let store = MemoryStore::default();
    let mut first = AppState::start(&store, start, slot_order());
    first.toggle_set("five_prayers")?;
    first.finish_first_run(Screen::Sheet);
    first.save_to(&store);
    let mut second = AppState::start(&store, start, slot_order());
    let deed = first.data.deeds[0].id;
    let (older, newer) = (start.previous()?.previous()?, start.previous()?);

    first.select_day(older);
    first.tap(deed, Tap::Done);
    first.save_to(&store);
    second.select_day(newer);
    second.tap(deed, Tap::Done);
    second.save_to(&store);

    let after = AppState::start(&store, start, slot_order());
    let stored = after
        .data
        .deeds
        .iter()
        .find(|candidate| candidate.id == deed)
        .ok_or("deed missing")?;
    for day in [older, newer] {
        assert!(
            !stored
                .past_archives()
                .iter()
                .any(|(from, until)| *from <= day && day < *until),
            "{day:?} was filled in one of the tabs, so it counts"
        );
    }
    Ok(())
}

#[test]
fn a_window_day_filled_on_another_device_still_counts_after_a_reload() -> TestResult {
    let start = today()?;
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, start, slot_order());
    state.toggle_set("five_prayers")?;
    state.finish_first_run(Screen::Sheet);
    let deed = state.data.deeds[0].id;
    // A history of its own on this device, so the sync settle step does not
    // save by itself.
    state.tap(deed, Tap::Done);
    state.save_to(&store);
    let day = start.previous()?;

    // The account brings a mark from another device on a window day, with
    // the periods that device had before it filled the day.
    let mut synced = OwnerData::clone(&state.data);
    synced
        .marks
        .insert((deed, day), werdy_core::MarkEntry::new(Mark::Done, start));
    // Not the first sync: the one time starter check, which saves, already ran.
    state.checked_starter_rules_after_sync = true;
    // The account writes the synced records as the stored copy first.
    store.save(&synced)?;
    state.accept_successful_sync(synced, &store, &BTreeSet::new());

    let reloaded = AppState::start(&store, start, slot_order());
    let stored = reloaded
        .data
        .deeds
        .iter()
        .find(|candidate| candidate.id == deed)
        .ok_or("deed missing")?;
    assert!(
        !stored
            .past_archives()
            .iter()
            .any(|(from, until)| *from <= day && day < *until),
        "the synced mark filled the day, and the saved copy keeps it counting"
    );
    Ok(())
}

/// Finishes setup with the five prayers, so a window exists, on `start`.
fn finished_with_prayers(start: WerdyDay) -> Result<AppState, Box<dyn std::error::Error>> {
    let mut state = AppState::start(&MemoryStore::default(), start, slot_order());
    state.toggle_set("five_prayers")?;
    state.finish_first_run(Screen::Sheet);
    Ok(state)
}

/// The deeds of a set, by their starter keys.
fn deeds_of(
    state: &AppState,
    set: &str,
) -> Result<Vec<werdy_core::DeedId>, Box<dyn std::error::Error>> {
    let catalog = werdy_data::builtin()?;
    let keys: BTreeSet<String> = catalog
        .set(set)
        .ok_or("no set")?
        .deeds
        .iter()
        .cloned()
        .collect();
    Ok(state
        .data
        .setup
        .starter_keys
        .iter()
        .filter(|(_, key)| keys.contains(*key))
        .map(|(id, _)| *id)
        .collect())
}

fn is_due(state: &AppState, id: werdy_core::DeedId, day: WerdyDay) -> bool {
    state.data.deeds.iter().any(|deed| {
        deed.id == id && deed.is_due_on(day, &state.data.settings.calendar, &state.data.marks)
    })
}

#[test]
fn a_level_added_after_setup_can_be_filled_on_the_window_days() -> TestResult {
    let start = today()?;
    let mut state = finished_with_prayers(start)?;
    state.toggle_set("level_1")?;
    let level = deeds_of(&state, "level_1")?;
    assert!(!level.is_empty());
    let day = start.previous()?.previous()?;
    // Untouched, the day still counts nowhere, but the sheet shows the level.
    assert!(level.iter().all(|id| !is_due(&state, *id, day)));
    state.select_day(day);
    let rows: BTreeSet<_> = state
        .sheet()
        .slots
        .iter()
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect();
    let shown: Vec<_> = level
        .iter()
        .copied()
        .filter(|id| rows.contains(id))
        .collect();
    assert!(!shown.is_empty());
    // One mark fills the day, so the level counts there like the prayers.
    state.set_mark(shown[0], Some(Mark::Done));
    assert!(shown.iter().all(|id| is_due(&state, *id, day)));
    Ok(())
}

#[test]
fn a_set_added_after_a_saved_setup_stays_in_the_window_after_saving() -> TestResult {
    let start = today()?;
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, start, slot_order());
    state.toggle_set("five_prayers")?;
    state.save_to(&store);
    state.finish_first_run(Screen::Sheet);
    state.save_to(&store);
    let filled = start.previous()?;
    state.select_day(filled);
    let prayers = deeds_of(&state, "five_prayers")?;
    state.set_mark(prayers[0], Some(Mark::Done));
    state.save_to(&store);

    state.toggle_set("quran")?;
    state.save_to(&store);
    let quran = deeds_of(&state, "quran")?;
    let window = state.data.setup.sign_up_window.clone().ok_or("no window")?;
    assert!(quran.iter().all(|id| window.deeds.contains(id)));
    assert!(quran.iter().all(|id| window.sit_out.contains_key(id)));

    // After a reload Quran still shows on an untouched window day, and still
    // sits out the day that was filled before it joined.
    let mut state = AppState::start(&store, start, slot_order());
    let window_day = filled.previous()?;
    state.select_day(window_day);
    let rows: BTreeSet<_> = state
        .sheet()
        .slots
        .iter()
        .flat_map(|slot| slot.rows.iter().map(|row| row.deed_id))
        .collect();
    assert!(quran.iter().any(|id| rows.contains(id)));
    assert!(quran.iter().all(|id| !is_due(&state, *id, filled)));
    Ok(())
}

#[test]
fn a_set_added_later_sits_out_the_days_already_filled() -> TestResult {
    let start = today()?;
    let mut state = finished_with_prayers(start)?;
    let prayers = deeds_of(&state, "five_prayers")?;
    let filled = start.previous()?;
    state.select_day(filled);
    state.set_mark(prayers[0], Some(Mark::Done));
    let due_count = |state: &AppState| {
        state
            .data
            .deeds
            .iter()
            .filter(|deed| is_due(state, deed.id, filled))
            .count()
    };
    let before = due_count(&state);

    state.toggle_set("quran")?;
    let quran = deeds_of(&state, "quran")?;
    // The filled day keeps its score: Quran is not Missed there.
    assert!(quran.iter().all(|id| !is_due(&state, *id, filled)));
    assert_eq!(due_count(&state), before);
    // Marking Quran on that day counts it there.
    state.set_mark(quran[0], Some(Mark::Done));
    assert!(is_due(&state, quran[0], filled));
    assert!(quran[1..].iter().all(|id| !is_due(&state, *id, filled)));

    // A day filled after joining counts the whole set, as any filled day.
    let later = filled.previous()?;
    state.select_day(later);
    state.set_mark(prayers[0], Some(Mark::Done));
    assert!(quran.iter().all(|id| is_due(&state, *id, later)));
    Ok(())
}

#[test]
fn a_set_added_days_after_sign_up_skips_the_days_since() -> TestResult {
    let start = today()?;
    let mut state = finished_with_prayers(start)?;
    let added_on = start.next()?.next()?.next()?;
    state.update_today(added_on);
    state.toggle_set("quran")?;
    let quran = deeds_of(&state, "quran")?;
    // The days since sign up were scored without it, and stay that way.
    let mut day = start;
    while day < added_on {
        assert!(quran.iter().all(|id| !is_due(&state, *id, day)));
        day = day.next()?;
    }
    assert!(quran.iter().any(|id| is_due(&state, *id, added_on)));
    // The window days before sign up can still be filled.
    let window_day = start.previous()?;
    state.select_day(window_day);
    state.set_mark(quran[0], Some(Mark::Done));
    assert!(quran.iter().all(|id| is_due(&state, *id, window_day)));
    Ok(())
}

#[test]
fn a_set_added_later_keeps_sitting_out_after_a_reload() -> TestResult {
    let start = today()?;
    let store = MemoryStore::default();
    let mut state = AppState::start(&store, start, slot_order());
    state.toggle_set("five_prayers")?;
    state.finish_first_run(Screen::Sheet);
    let prayers = deeds_of(&state, "five_prayers")?;
    let filled = start.previous()?;
    state.select_day(filled);
    state.set_mark(prayers[0], Some(Mark::Done));
    state.toggle_set("quran")?;
    state.save_to(&store);

    let mut reloaded = AppState::start(&store, start, slot_order());
    let quran = deeds_of(&reloaded, "quran")?;
    assert!(quran.iter().all(|id| !is_due(&reloaded, *id, filled)));
    // Any later mark rebuilds the window and still keeps it out.
    reloaded.select_day(filled);
    reloaded.set_mark(prayers[1], Some(Mark::Done));
    assert!(quran.iter().all(|id| !is_due(&reloaded, *id, filled)));
    Ok(())
}

#[test]
fn first_run_offers_and_adds_academy_levels_again() -> TestResult {
    let mut state = AppState::start(&MemoryStore::default(), today()?, slot_order());
    state.toggle_first_run_set("level_1")?;
    assert!(state.data.setup.chosen_sets.contains("level_1"));
    assert!(!deeds_of(&state, "level_1")?.is_empty());
    Ok(())
}
