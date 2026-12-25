//! A save from an editor or a tab that opened before another change keeps
//! that change (#411).

use std::collections::BTreeSet;

use werdy_core::{
    Amount, CategoryKey, DeedId, DeedRule, Schedule, SlotKey, Target, Weekday, WerdyDay,
};
use werdy_store::{ClockTime, DeedName, MemoryStore, OwnerData, Store};

use super::{AppState, EditorDraft, FailOnceStore, SaveStatus, old_dhuhr_sheet};
use crate::starter::slot_order;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const DHUHR: DeedId = DeedId(1);

fn thursday() -> Result<WerdyDay, werdy_core::Error> {
    WerdyDay::new(2026, 12, 10)
}

/// A store with one Dhuhr deed, due every day since before `today`.
fn dhuhr_store(today: WerdyDay) -> TestResult<MemoryStore> {
    let store = MemoryStore::default();
    store.save(&old_dhuhr_sheet(today.previous()?))?;
    Ok(store)
}

fn open_editor(state: &AppState) -> TestResult<EditorDraft> {
    Ok(state.draft_for(DHUHR).ok_or("missing Dhuhr draft")?)
}

fn with_target(mut draft: EditorDraft) -> EditorDraft {
    draft.target_enabled = true;
    draft.target_amount = Amount::whole(4);
    draft.target_unit = "rakah".to_owned();
    draft
}

fn four_rakahs() -> Result<Option<Target>, werdy_core::Error> {
    Target::new(4, "rakah").map(Some)
}

fn saved(store: &dyn Store) -> TestResult<OwnerData> {
    Ok(store.load()?.ok_or("missing sheet")?)
}

fn rule_on(data: &OwnerData, day: WerdyDay) -> TestResult<DeedRule> {
    Ok(data
        .deeds
        .iter()
        .find(|deed| deed.id == DHUHR)
        .and_then(|deed| deed.rule_on(day))
        .ok_or("missing Dhuhr rule")?
        .clone())
}

fn skips_friday(rule: &DeedRule) -> bool {
    matches!(&rule.schedule, Schedule::Weekdays(days) if !days.contains(&Weekday::Friday))
}

#[test]
fn a_new_target_keeps_the_friday_exclusion_made_while_the_editor_was_open() -> TestResult {
    let today = thursday()?;
    let store = dhuhr_store(today)?;
    let mut state = AppState::start(&store, today, slot_order());
    let draft = open_editor(&state)?;
    state.apply_friday_jumuah(&store, &BTreeSet::new());

    state.save_deed(Some(DHUHR), &with_target(draft))?;
    state.save_to(&store);

    let rule = rule_on(&saved(&store)?, today)?;
    assert_eq!(rule.target, four_rakahs()?);
    assert!(skips_friday(&rule), "{:?}", rule.schedule);
    Ok(())
}

#[test]
fn a_stale_tabs_new_target_keeps_the_friday_exclusion_another_tab_saved() -> TestResult {
    let today = thursday()?;
    let store = dhuhr_store(today)?;
    let mut stale = AppState::start(&store, today, slot_order());
    let mut current = AppState::start(&store, today, slot_order());
    let draft = open_editor(&stale)?;
    current.apply_friday_jumuah(&store, &BTreeSet::new());

    stale.save_deed(Some(DHUHR), &with_target(draft))?;
    stale.save_to(&store);

    let data = saved(&store)?;
    let rule = rule_on(&data, today)?;
    assert_eq!(rule.target, four_rakahs()?);
    assert!(skips_friday(&rule), "{:?}", rule.schedule);
    assert_eq!(stale.data, data);
    Ok(())
}

#[test]
fn fields_the_person_did_not_touch_keep_their_newer_values() -> TestResult {
    let today = thursday()?;
    // The screen's editor records the name it shows; `draft_for` alone does not.
    for shown_by_screen in [false, true] {
        let store = dhuhr_store(today)?;
        let mut first = AppState::start(&store, today, slot_order());
        let mut second = AppState::start(&store, today, slot_order());
        let mut open = open_editor(&first)?;
        if shown_by_screen {
            open.original_name = Some(open.name.clone());
        }
        let mut newer = with_target(open_editor(&second)?);
        newer.name = "Dhuhr at my mosque".to_owned();
        newer.reminder = Some(ClockTime::new(12, 30)?);
        second.save_deed(Some(DHUHR), &newer)?;
        second.save_to(&store);
        first.reload_from(&store);

        open.slot = SlotKey::new("asr");
        first.save_deed(Some(DHUHR), &open)?;
        first.save_to(&store);

        let data = saved(&store)?;
        assert_eq!(data.names[&DHUHR], DeedName::Text(newer.name.clone()));
        assert_eq!(
            data.settings.reminders.deeds.get(&DHUHR).copied(),
            newer.reminder
        );
        let rule = rule_on(&data, today)?;
        assert_eq!(
            (rule.slot, rule.target),
            (SlotKey::new("asr"), four_rakahs()?)
        );
    }
    Ok(())
}

#[test]
fn a_stale_tabs_edit_today_keeps_the_rule_queued_for_saturday() -> TestResult {
    let friday = thursday()?.next()?;
    let saturday = friday.next()?;
    let store = dhuhr_store(friday)?;
    let mut stale = AppState::start(&store, friday, slot_order());
    let mut current = AppState::start(&store, friday, slot_order());
    let draft = open_editor(&stale)?;
    current.apply_friday_jumuah(&store, &BTreeSet::new());

    stale.save_deed(Some(DHUHR), &with_target(draft))?;
    stale.save_to(&store);

    assert_eq!(stale.save_status, SaveStatus::Saved);
    let data = saved(&store)?;
    let today = rule_on(&data, friday)?;
    assert_eq!(
        (today.schedule, today.target),
        (Schedule::EveryDay, four_rakahs()?)
    );
    let queued = rule_on(&data, saturday)?;
    assert!(skips_friday(&queued), "{:?}", queued.schedule);
    assert_eq!(queued.target, four_rakahs()?);
    Ok(())
}

#[test]
fn two_edits_before_storage_accepts_them_keep_another_tabs_change() -> TestResult {
    let today = thursday()?;
    let store = FailOnceStore::default();
    store.save(&old_dhuhr_sheet(today.previous()?))?;
    let mut stale = AppState::start(&store, today, slot_order());
    let mut current = AppState::start(&store, today, slot_order());
    let mut moved = open_editor(&current)?;
    moved.slot = SlotKey::new("asr");
    current.save_deed(Some(DHUHR), &moved)?;
    current.save_to(&store);

    stale.save_deed(Some(DHUHR), &with_target(open_editor(&stale)?))?;
    store.fail_next.set(true);
    stale.save_to(&store);
    assert_eq!(stale.save_status, SaveStatus::SaveFailed);
    let mut recategorised = open_editor(&stale)?;
    recategorised.category = CategoryKey::new("other");
    stale.save_deed(Some(DHUHR), &recategorised)?;
    stale.save_to(&store);

    let rule = rule_on(&saved(&store)?, today)?;
    assert_eq!(
        (rule.slot, rule.target, rule.category),
        (
            SlotKey::new("asr"),
            four_rakahs()?,
            CategoryKey::new("other")
        )
    );
    Ok(())
}

#[test]
fn a_stale_tabs_edit_keeps_a_deed_archived_by_another_tab() -> TestResult {
    let today = thursday()?;
    let store = dhuhr_store(today)?;
    let mut stale = AppState::start(&store, today, slot_order());
    let mut current = AppState::start(&store, today, slot_order());
    current.archive_deed(DHUHR)?;
    current.save_to(&store);

    stale.save_deed(Some(DHUHR), &with_target(open_editor(&stale)?))?;
    stale.save_to(&store);

    let data = saved(&store)?;
    assert!(data.deeds.iter().all(|deed| deed.is_archived_on(today)));
    assert_eq!(rule_on(&data, today)?.target, four_rakahs()?);
    Ok(())
}

#[test]
fn a_stale_tab_that_drops_a_weekday_keeps_the_friday_exclusion() -> TestResult {
    // #526 case 1: the schedule used to count as one field, so Friday came back.
    let today = thursday()?;
    let store = dhuhr_store(today)?;
    let mut stale = AppState::start(&store, today, slot_order());
    let mut current = AppState::start(&store, today, slot_order());
    let mut draft = open_editor(&stale)?;
    current.apply_friday_jumuah(&store, &BTreeSet::new());

    draft.schedule = Schedule::Weekdays(
        [
            Weekday::Monday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ]
        .into(),
    );
    stale.save_deed(Some(DHUHR), &draft)?;
    stale.save_to(&store);

    let rule = rule_on(&saved(&store)?, today)?;
    let Schedule::Weekdays(days) = &rule.schedule else {
        return Err(format!("{:?}", rule.schedule).into());
    };
    assert!(!days.contains(&Weekday::Friday), "{days:?}");
    assert!(!days.contains(&Weekday::Tuesday), "{days:?}");
    assert_eq!(days.len(), 5, "{days:?}");
    Ok(())
}

const COPY: DeedId = DeedId(2);

/// Two Dhuhr starter copies in storage, a tab with the editor open on the
/// copy, and then duplicate repair folding the copy into DHUHR in storage.
/// `kept_name` is written on the kept deed by the repair's device.
fn folded_copy(
    today: WerdyDay,
    kept_name: Option<DeedName>,
) -> TestResult<(MemoryStore, AppState, EditorDraft)> {
    let mut sheet = old_dhuhr_sheet(today.previous()?);
    let rule = rule_on(&sheet, today)?;
    sheet
        .deeds
        .push(werdy_core::Deed::new(COPY, today.previous()?, rule));
    sheet.names.insert(COPY, sheet.names[&DHUHR].clone());
    sheet
        .setup
        .starter_keys
        .insert(COPY, "dhuhr_on_time".into());
    sheet.last_deed_id = COPY.0;
    let store = MemoryStore::default();
    store.save(&sheet)?;
    let stale = AppState::start(&store, today, slot_order());
    let draft = stale.draft_for(COPY).ok_or("missing copy draft")?;

    let mut repaired = saved(&store)?;
    assert!(repaired.merge_duplicate_starters(&BTreeSet::new(), &BTreeSet::new()));
    assert_eq!(repaired.resolved_deed_id(COPY), DHUHR);
    if let Some(name) = kept_name {
        repaired.names.insert(DHUHR, name);
    }
    store.save(&repaired)?;
    Ok((store, stale, draft))
}

#[test]
fn a_stale_edit_of_a_folded_starter_copy_lands_on_the_kept_deed() -> TestResult {
    // #526 case 2: the copy was deleted by duplicate repair, and the edit was
    // dropped while the save said it worked.
    let today = thursday()?;
    let (store, mut stale, draft) = folded_copy(today, None)?;

    let mut draft = with_target(draft);
    draft.name = "Dhuhr at my mosque".to_owned();
    stale.save_deed(Some(COPY), &draft)?;
    stale.save_to(&store);

    assert_eq!(stale.save_status, SaveStatus::Saved);
    let data = saved(&store)?;
    assert!(data.deeds.iter().all(|deed| deed.id != COPY));
    assert_eq!(rule_on(&data, today)?.target, four_rakahs()?);
    assert_eq!(data.names[&DHUHR], DeedName::Text(draft.name.clone()));
    Ok(())
}

#[test]
fn a_name_typed_for_a_folded_copy_does_not_replace_the_kept_deeds_typed_name() -> TestResult {
    // As in the fold itself: the kept deed's typed name wins.
    let today = thursday()?;
    let typed = DeedName::Text("Dhuhr with family".to_owned());
    let (store, mut stale, draft) = folded_copy(today, Some(typed.clone()))?;

    let mut draft = with_target(draft);
    draft.name = "Dhuhr at work".to_owned();
    stale.save_deed(Some(COPY), &draft)?;
    stale.save_to(&store);

    let data = saved(&store)?;
    assert_eq!(data.names[&DHUHR], typed);
    assert_eq!(rule_on(&data, today)?.target, four_rakahs()?);
    Ok(())
}
