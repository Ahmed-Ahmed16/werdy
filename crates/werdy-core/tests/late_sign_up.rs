//! Late sign up window (#170): a person may mark the 90 days before the day
//! they sign up. Days before that window never count, not even as Missed, and
//! a day inside it counts only once it has a mark.

use std::collections::{BTreeMap, BTreeSet};

use werdy_core::{
    CalendarSettings, CategoryKey, Deed, DeedId, DeedRule, Error, LATE_SIGN_UP_DAYS, Mark,
    MarkEntry, OwnerRecords, Schedule, SlotKey, WerdyDay, first_markable_day, kept_days, score,
    streak,
};

fn november(day: u8) -> Result<WerdyDay, Error> {
    WerdyDay::new(2026, 11, day)
}

fn daily() -> DeedRule {
    DeedRule {
        schedule: Schedule::EveryDay,
        target: None,
        category: CategoryKey::new("prayer"),
        slot: SlotKey::new("fajr"),
    }
}

#[test]
fn the_ninety_days_before_sign_up_are_markable() -> Result<(), Error> {
    assert_eq!(LATE_SIGN_UP_DAYS, 90_u8);
    assert_eq!(
        first_markable_day(november(26)?),
        WerdyDay::new(2026, 8, 28)?
    );
    assert_eq!(first_markable_day(november(3)?), WerdyDay::new(2026, 8, 5)?);
    Ok(())
}

#[test]
fn the_first_markable_day_stops_at_the_earliest_day() -> Result<(), Error> {
    let earliest = WerdyDay::from_unix_days(i64::from(i32::MIN))?;
    assert_eq!(first_markable_day(earliest), earliest);
    let near = WerdyDay::from_unix_days(i64::from(i32::MIN) + 3)?;
    assert_eq!(first_markable_day(near), earliest);
    Ok(())
}

/// A person signs up on 26 November. Setup deeds start on 28 August.
/// Marks in the window count; days before it are not due at all.
#[test]
fn days_before_the_late_sign_up_window_are_not_missed() -> Result<(), Error> {
    let sign_up = november(26)?;
    let deed = Deed::new(DeedId(1), first_markable_day(sign_up), daily());
    let marks = BTreeMap::from([(
        (deed.id, november(20)?),
        MarkEntry::new(Mark::Done, sign_up),
    )]);
    let records = OwnerRecords {
        deeds: std::slice::from_ref(&deed),
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };

    let before_window = [WerdyDay::new(2026, 8, 20)?, WerdyDay::new(2026, 8, 27)?];
    let before = score(&records, &before_window, sign_up)?;
    assert_eq!((before.due, before.percent), (0, None));

    let week = [november(19)?, november(20)?];
    let in_week = score(&records, &week, sign_up)?;
    assert_eq!((in_week.due, in_week.percent), (2, Some(50)));
    Ok(())
}

fn window_deed(sign_up: WerdyDay, id: u64, filled: &BTreeSet<WerdyDay>) -> Deed {
    let mut deed = Deed::new(DeedId(id), first_markable_day(sign_up), daily());
    deed.leave_out_unfilled_days(sign_up, filled);
    deed
}

fn days(from: WerdyDay, to: WerdyDay) -> Result<Vec<WerdyDay>, Error> {
    let mut out = Vec::new();
    let mut day = from;
    while day <= to {
        out.push(day);
        day = day.next()?;
    }
    Ok(out)
}

/// Untouched days in the window count nowhere: the window adds nothing to a
/// score, a streak or the kept days, just as if the deeds started on the
/// sign up day (owner, 2026-12-15).
#[test]
fn an_untouched_window_counts_nowhere() -> Result<(), Error> {
    let sign_up = november(26)?;
    let today = november(30)?;
    let late = window_deed(sign_up, 1, &BTreeSet::new());
    let plain = Deed::new(DeedId(1), sign_up, daily());
    let marks = BTreeMap::from([
        (
            (DeedId(1), november(27)?),
            MarkEntry::new(Mark::Done, november(27)?),
        ),
        (
            (DeedId(1), november(28)?),
            MarkEntry::new(Mark::Done, november(28)?),
        ),
    ]);
    let all_days = days(WerdyDay::new(2026, 8, 1)?, november(29)?)?;
    let notes = BTreeMap::new();
    let records = |deed: &Deed| {
        (
            std::slice::from_ref(deed).to_vec(),
            CalendarSettings::default(),
        )
    };
    let (late_deeds, calendar) = records(&late);
    let (plain_deeds, _) = records(&plain);
    let late_records = OwnerRecords {
        deeds: &late_deeds,
        marks: &marks,
        day_notes: &notes,
        deed_notes: &[],
        calendar: calendar.clone(),
    };
    let plain_records = OwnerRecords {
        deeds: &plain_deeds,
        marks: &marks,
        day_notes: &notes,
        deed_notes: &[],
        calendar,
    };
    assert_eq!(
        score(&late_records, &all_days, today)?,
        score(&plain_records, &all_days, today)?
    );
    assert_eq!(streak(&late_records, today), streak(&plain_records, today));
    assert_eq!(
        kept_days(&late_records, today),
        kept_days(&plain_records, today)
    );
    Ok(())
}

/// A filled day counts in full: every setup deed is due that day, so a
/// deed left blank there is Missed and the day cannot look better than it was.
#[test]
fn a_filled_window_day_counts_every_deed() -> Result<(), Error> {
    let sign_up = november(26)?;
    let filled_day = WerdyDay::new(2026, 10, 1)?;
    let filled = BTreeSet::from([filled_day]);
    let deeds = vec![
        window_deed(sign_up, 1, &filled),
        window_deed(sign_up, 2, &filled),
    ];
    let marks = BTreeMap::from([((DeedId(1), filled_day), MarkEntry::new(Mark::Done, sign_up))]);
    let records = OwnerRecords {
        deeds: &deeds,
        marks: &marks,
        day_notes: &BTreeMap::new(),
        deed_notes: &[],
        calendar: CalendarSettings::default(),
    };
    let window = days(first_markable_day(sign_up), november(25)?)?;
    let counted = score(&records, &window, sign_up)?;
    assert_eq!((counted.due, counted.percent), (2, Some(50)));
    Ok(())
}

/// Clearing every mark of a day drops it out again, and the owner's own
/// archive after sign up stays as it was.
#[test]
fn the_window_rebuilds_and_keeps_later_archives() -> Result<(), Error> {
    let sign_up = november(26)?;
    let start = first_markable_day(sign_up);
    let filled_day = WerdyDay::new(2026, 10, 1)?;
    let mut deed = Deed::new(DeedId(1), start, daily());
    deed.archive(november(28)?)?;
    deed.restore(november(30)?)?;
    deed.leave_out_unfilled_days(sign_up, &BTreeSet::from([filled_day]));
    assert_eq!(
        deed.past_archives(),
        [
            (start, filled_day),
            (filled_day.next()?, sign_up),
            (november(28)?, november(30)?)
        ]
    );
    deed.leave_out_unfilled_days(sign_up, &BTreeSet::new());
    assert_eq!(
        deed.past_archives(),
        [(start, sign_up), (november(28)?, november(30)?)]
    );
    assert!(deed.with_window_open(sign_up).rule_on(filled_day).is_some());
    assert_eq!(
        deed.with_window_open(sign_up).past_archives(),
        [(november(28)?, november(30)?)]
    );
    Ok(())
}

/// Filling the first and the last day of the window leaves no empty period.
#[test]
fn filled_edges_leave_no_empty_period() -> Result<(), Error> {
    let sign_up = november(26)?;
    let start = first_markable_day(sign_up);
    let last = november(25)?;
    let deed = window_deed(sign_up, 1, &BTreeSet::from([start, last]));
    assert_eq!(deed.past_archives(), [(start.next()?, last)]);
    Ok(())
}

#[test]
fn a_deed_added_after_sign_up_joins_the_window_but_not_the_days_since() -> Result<(), Error> {
    let end = november(10)?;
    let start = first_markable_day(end);
    let added = Deed::new(DeedId(7), november(13)?, daily());
    let joined = added
        .joined_to_window(start, end)
        .ok_or(Error::InvalidDate)?;
    assert_eq!(joined.created_on(), start);
    // The days from sign up until it was added stay as they were scored.
    assert_eq!(joined.past_archives(), &[(end, november(13)?)]);
    assert!(joined.is_archived_on(november(12)?));
    assert!(!joined.is_archived_on(november(13)?));

    // Added on the sign up day itself, nothing in between is left out.
    let same_day = Deed::new(DeedId(8), end, daily()).joined_to_window(start, end);
    assert_eq!(
        same_day.map(|deed| deed.past_archives().to_vec()),
        Some(Vec::new())
    );

    // A deed already in the window does not move again.
    assert!(joined.joined_to_window(start, end).is_none());

    // An archive the owner made after adding it stays as it is.
    let mut archived = Deed::new(DeedId(9), november(13)?, daily());
    archived.archive(november(14)?)?;
    let moved = archived
        .joined_to_window(start, end)
        .ok_or(Error::InvalidDate)?;
    assert_eq!(moved.created_on(), start);
    assert_eq!(moved.past_archives(), &[(end, november(13)?)]);
    assert!(!moved.is_archived_on(november(13)?));
    assert!(moved.is_archived_on(november(14)?));
    Ok(())
}

#[test]
fn a_paused_deed_joins_the_window_and_keeps_its_pause() -> Result<(), Error> {
    let end = november(10)?;
    let start = first_markable_day(end);
    let mut paused = Deed::new(DeedId(10), end, daily());
    paused.archive(november(12)?)?;
    paused.restore(november(15)?)?;
    let held = paused.past_archives().to_vec();
    assert!(!held.is_empty());
    let joined = paused
        .joined_to_window(start, end)
        .ok_or(Error::InvalidDate)?;
    assert_eq!(joined.created_on(), start);
    assert_eq!(joined.past_archives(), held.as_slice());
    assert!(joined.is_archived_on(november(13)?));
    assert!(!joined.is_archived_on(november(9)?));
    Ok(())
}
