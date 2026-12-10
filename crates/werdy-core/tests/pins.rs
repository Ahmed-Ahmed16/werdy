use werdy_core::{
    CategoryKey, Deed, DeedId, DeedRule, Error, Pin, PinEvent, Schedule, SlotKey, Weight, WerdyDay,
    pinned_by, project_pins,
};

fn day(n: i64) -> Result<WerdyDay, Error> {
    WerdyDay::from_unix_days(n)
}

fn weight(n: u8) -> Result<Weight, Error> {
    Weight::new(n)
}

fn rule(n: u8) -> Result<DeedRule, Error> {
    Ok(DeedRule {
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new("any_time"),
        schedule: Schedule::EveryDay,
        target: None,
        weight: weight(n)?,
        catch_up: true,
    })
}

fn owner() -> Result<Deed, Error> {
    Ok(Deed::new(DeedId(1), day(1)?, rule(1)?))
}

fn event(
    from_day: WerdyDay,
    by: &str,
    at: u64,
    weight: Option<Pin<Weight>>,
    catch_up: Option<Pin<bool>>,
) -> PinEvent {
    PinEvent {
        from_day,
        by: by.into(),
        at,
        weight,
        catch_up,
    }
}

#[test]
fn pin_splits_history_and_release_restores_latest_owner_rule() -> Result<(), Error> {
    let mut owner = owner()?;
    let mut edited = rule(2)?;
    edited.slot = SlotKey::new("night");
    owner.change_rule(day(4)?, edited).unwrap();
    let events = [
        event(
            day(3)?,
            "mentor",
            60,
            Some(Pin::Set(weight(5)?)),
            Some(Pin::Set(false)),
        ),
        event(day(5)?, "mentor", 70, Some(Pin::Release), None),
        event(day(7)?, "mentor", 90, None, Some(Pin::Release)),
    ];
    let projection = project_pins(&owner, &events);
    assert!(projection.ignored.is_empty());
    let versions: Vec<_> = projection
        .deed
        .rule_versions()
        .map(|(day, rule)| (day, rule.weight.get(), rule.catch_up))
        .collect();
    assert_eq!(
        versions,
        vec![
            (day(1)?, 1, true),
            (day(3)?, 5, false),
            (day(4)?, 5, false),
            (day(5)?, 2, false),
            (day(7)?, 2, true)
        ]
    );
    assert_eq!(
        projection.deed.rule_on(day(4)?).unwrap().slot,
        SlotKey::new("night")
    );
    assert_eq!(projection.deed.rule_on(day(2)?), owner.rule_on(day(2)?));
    Ok(())
}

#[test]
fn latest_eligible_stream_row_wins_even_when_dates_or_clocks_disagree() -> Result<(), Error> {
    let events = [
        event(
            day(4)?,
            "first",
            90,
            Some(Pin::Set(weight(4)?)),
            Some(Pin::Set(false)),
        ),
        event(day(3)?, "second", 80, Some(Pin::Set(weight(3)?)), None),
    ];
    let owner = owner()?;
    let projection = project_pins(&owner, &events);
    assert_eq!(projection.deed.rule_on(day(4)?).unwrap().weight, weight(3)?);
    let (w, c) = pinned_by(day(1)?, &events, day(4)?);
    let w = w.unwrap();
    assert_eq!((w.by.as_str(), w.at, w.value), ("second", 80, weight(3)?));
    assert_eq!(c.unwrap().by, "first");
    assert_eq!(pinned_by(day(1)?, &events, day(2)?), (None, None));
    Ok(())
}

#[test]
fn former_mentors_pin_remains_until_current_mentor_releases_it() -> Result<(), Error> {
    let mut events = vec![event(day(2)?, "former", 1, None, Some(Pin::Set(false)))];
    assert!(
        !project_pins(&owner()?, &events)
            .deed
            .rule_on(day(80)?)
            .unwrap()
            .catch_up
    );
    events.push(event(day(81)?, "current", 2, None, Some(Pin::Release)));
    assert!(
        project_pins(&owner()?, &events)
            .deed
            .rule_on(day(81)?)
            .unwrap()
            .catch_up
    );
    assert!(pinned_by(day(1)?, &events, day(81)?).1.is_none());
    Ok(())
}

#[test]
fn invalid_rows_are_reported_without_hiding_valid_events() -> Result<(), Error> {
    let events = [
        event(day(0)?, "early", 2, Some(Pin::Set(weight(5)?)), None),
        event(day(2)?, "empty", 3, None, None),
        event(day(3)?, "valid", 4, None, Some(Pin::Set(false))),
    ];
    let projection = project_pins(&owner()?, &events);
    assert_eq!(projection.ignored, vec![0, 1]);
    let effective = projection.deed.rule_on(day(3)?).unwrap();
    assert_eq!((effective.weight, effective.catch_up), (weight(1)?, false));
    assert!(pinned_by(day(1)?, &events, day(3)?).0.is_none());
    Ok(())
}

#[test]
fn owner_edit_order_does_not_affect_projection_and_empty_events_preserve_history()
-> Result<(), Error> {
    let mut first = owner()?;
    first.change_rule(day(2)?, rule(2)?).unwrap();
    first.change_rule(day(8)?, rule(3)?).unwrap();
    let mut second = owner()?;
    second.change_rule(day(8)?, rule(3)?).unwrap();
    second
        .change_rule_until_next_version(day(2)?, rule(2)?)
        .unwrap();
    for deed in [&mut first, &mut second] {
        deed.archive(day(5)?).unwrap();
        deed.restore(day(7)?).unwrap();
    }
    assert_eq!(project_pins(&first, &[]).deed, first);
    let events = [event(
        day(6)?,
        "mentor",
        7,
        Some(Pin::Set(weight(4)?)),
        None,
    )];
    let projected = project_pins(&first, &events).deed;
    assert!(projected.is_archived_on(day(6)?));
    assert_eq!(projected, project_pins(&second, &events).deed);
    Ok(())
}
