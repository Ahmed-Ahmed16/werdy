#![allow(clippy::unwrap_used)]
use werdy_calendar::{Date, Method, Place};
use werdy_core::{
    Amount, CategoryKey, Deed, DeedId, DeedRule, Fraction, Mark, MarkEntry, Schedule, SlotKey,
    Target as DeedTarget, Weekday, WerdyDay,
};
use werdy_reminders::{LocalMoment, schedule};
use werdy_store::{ClockTime, Location, OwnerData, PrayerDelay, PrayerMethod, SlotReminder};

fn day() -> WerdyDay {
    WerdyDay::new(2026, 10, 28).unwrap()
}
fn owner(slot: &str) -> OwnerData {
    let mut owner = OwnerData::default();
    owner.settings.location = Location::new(None, None, 30.04, 31.24);
    owner.settings.prayer_method = PrayerMethod::EgyptianGeneralAuthority;
    for id in [1, 2] {
        owner.deeds.push(Deed::new(
            DeedId(id),
            day().previous().unwrap(),
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("prayer"),
                slot: SlotKey::new(slot),
            },
        ));
    }
    owner
}
fn now(hour: u8, minute: u8) -> LocalMoment {
    LocalMoment::new(day(), hour, minute).unwrap()
}
fn prayer(owner: &mut OwnerData, slot: &str, delay: u8) {
    owner.settings.reminders.slots.insert(
        SlotKey::new(slot),
        SlotReminder::Prayer {
            offset_minutes: PrayerDelay::try_from(delay).unwrap(),
        },
    );
}
fn clock(owner: &mut OwnerData, slot: &str, hour: u8, minute: u8) {
    owner.settings.reminders.slots.insert(
        SlotKey::new(slot),
        SlotReminder::Clock(ClockTime::new(hour, minute).unwrap()),
    );
}

#[test]
fn cairo_asr_matches_calendar_plus_delay_and_ids_are_stable() {
    let mut owner = owner("asr");
    prayer(&mut owner, "asr", 20);
    let first = schedule(&owner, now(0, 0), 2, |_, _| 180).unwrap();
    let second = schedule(&owner, now(1, 0), 2, |_, _| 180).unwrap();
    let expected = werdy_calendar::asr(
        Date::new(2026, 10, 28).unwrap(),
        Place::new(30.04, 31.24, 180).unwrap(),
        Default::default(),
    )
    .unwrap()
    .minutes_since_midnight()
        + 20;
    assert_eq!(first.notifications.len(), 2);
    assert_eq!(first.notifications[0].minute, expected);
    assert_eq!(first.notifications[0].deeds, vec![DeedId(1), DeedId(2)]);
    assert_eq!(first, second);
    assert_ne!(first.notifications[0].id, first.notifications[1].id);
    assert!(first.notifications[0].date < first.notifications[1].date);
}

#[test]
fn done_suppresses_but_partial_and_missed_remain() {
    let mut owner = owner("asr");
    prayer(&mut owner, "asr", 0);
    for mark in [Mark::Done, Mark::partial_without_target(), Mark::Missed] {
        for id in [1, 2] {
            owner
                .marks
                .insert((DeedId(id), day()), MarkEntry::new(mark, day()));
        }
        let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
        assert_eq!(planned.notifications.is_empty(), mark == Mark::Done);
    }
}

#[test]
fn weekday_deed_not_due_gives_none_and_unknown_deeds_are_ignored() {
    let mut owner = owner("any_time");
    owner.deeds[0]
        .change_rule(
            day(),
            DeedRule {
                schedule: Schedule::Weekdays([Weekday::Friday].into()),
                target: None,
                category: CategoryKey::new("other"),
                slot: SlotKey::new("any_time"),
            },
        )
        .unwrap();
    for id in [1, 999] {
        owner
            .settings
            .reminders
            .deeds
            .insert(DeedId(id), ClockTime::new(12, 0).unwrap());
    }
    assert!(
        schedule(&owner, now(0, 0), 1, |_, _| 180)
            .unwrap()
            .notifications
            .is_empty()
    );
}

#[test]
fn after_midnight_checks_previous_werdy_day_marks_and_slot_rule() {
    let mut owner = owner("night");
    clock(&mut owner, "night", 1, 0);
    let previous = day().previous().unwrap();
    owner
        .marks
        .insert((DeedId(1), previous), MarkEntry::new(Mark::Done, previous));
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert_eq!(planned.notifications[0].werdy_day, previous);
    assert_eq!(planned.notifications[0].deeds, vec![DeedId(2)]);
}

#[test]
fn no_location_skips_prayer_but_clock_and_deed_still_work() {
    let mut owner = owner("night");
    owner.settings.location = None;
    prayer(&mut owner, "asr", 0);
    clock(&mut owner, "night", 1, 0);
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(1), ClockTime::new(12, 0).unwrap());
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert!(planned.prayer_slots_skipped_no_location);
    assert_eq!(planned.notifications.len(), 2);
    assert_eq!(planned.notifications[0].minute, 60);
    assert_eq!(planned.notifications[1].minute, 720);
    assert_eq!(planned.notifications[0].werdy_day, day());
}

#[test]
fn ramadan_isha_uses_owner_hijri_calendar_and_umm_al_qura_interval() {
    let mut owner = owner("isha");
    owner.settings.prayer_method = PrayerMethod::UmmAlQura;
    prayer(&mut owner, "isha", 0);
    let date = WerdyDay::new(2027, 2, 15).unwrap();
    assert_eq!(
        date.hijri(owner.settings.calendar.offset_on(date))
            .unwrap()
            .month,
        9
    );
    let planned = schedule(&owner, LocalMoment::new(date, 0, 0).unwrap(), 1, |_, _| 120).unwrap();
    let place = Place::new(30.04, 31.24, 120).unwrap();
    let calendar_date = Date::new(2027, 2, 15).unwrap();
    let expected = werdy_calendar::isha_in_ramadan(calendar_date, place, Method::UmmAlQura)
        .unwrap()
        .minutes_since_midnight();
    assert_eq!(planned.notifications[0].minute, expected);
    assert_eq!(
        expected,
        werdy_calendar::maghrib(calendar_date, place)
            .unwrap()
            .minutes_since_midnight()
            + 120
    );
}

#[test]
fn past_times_excluded_current_minute_included_and_zero_days_empty() {
    let mut owner = owner("any_time");
    for (id, hour, minute) in [(1, 11, 59), (2, 12, 0)] {
        owner
            .settings
            .reminders
            .deeds
            .insert(DeedId(id), ClockTime::new(hour, minute).unwrap());
    }
    let planned = schedule(&owner, now(12, 0), 1, |_, _| 180).unwrap();
    assert_eq!(planned.notifications.len(), 1);
    assert_eq!(planned.notifications[0].deeds, vec![DeedId(2)]);
    assert!(
        schedule(&owner, now(12, 0), 0, |_, _| 180)
            .unwrap()
            .notifications
            .is_empty()
    );
}

#[test]
fn dst_uses_offset_at_prayer_instead_of_midnight() {
    let mut owner = owner("asr");
    prayer(&mut owner, "asr", 15);
    let planned = schedule(
        &owner,
        now(0, 0),
        1,
        |_, minute| if minute == 0 { 120 } else { 180 },
    )
    .unwrap();
    let expected = werdy_calendar::asr(
        Date::new(2026, 10, 28).unwrap(),
        Place::new(30.04, 31.24, 180).unwrap(),
        Default::default(),
    )
    .unwrap()
    .minutes_since_midnight()
        + 15;
    assert_eq!(planned.notifications[0].minute, expected);
}

#[test]
fn delayed_isha_from_yesterday_crosses_midnight_and_keeps_same_id() {
    let mut owner = owner("isha");
    prayer(&mut owner, "isha", 120);
    let previous = day().previous().unwrap();
    let (year, month, date) = previous.date_parts();
    let base = werdy_calendar::isha(
        Date::new(year as u16, month, date).unwrap(),
        Place::new(30.04, 31.24, 420).unwrap(),
        Method::EgyptianGeneralAuthority,
    )
    .unwrap()
    .minutes_since_midnight();
    assert!(base + 120 >= 1440);
    let previous_plan = schedule(
        &owner,
        LocalMoment::new(previous, 0, 0).unwrap(),
        2,
        |_, _| 420,
    )
    .unwrap();
    let today_plan = schedule(&owner, now(0, 0), 1, |_, _| 420).unwrap();
    let notification = &today_plan.notifications[0];
    assert_eq!(notification.date, day());
    assert_eq!(notification.minute, (base + 120) % 1440);
    assert_eq!(notification.werdy_day, previous);
    assert!(previous_plan.notifications.contains(notification));
}

#[test]
fn dated_slot_changes_and_deleted_deeds_are_respected() {
    let mut owner = owner("night");
    clock(&mut owner, "night", 1, 0);
    owner.deeds[0]
        .change_rule(
            day(),
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("other"),
                slot: SlotKey::new("morning"),
            },
        )
        .unwrap();
    owner.deleted_deeds.insert(DeedId(2));
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(2), ClockTime::new(12, 0).unwrap());
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert_eq!(planned.notifications.len(), 1);
    assert_eq!(planned.notifications[0].deeds, vec![DeedId(1)]);
}

#[test]
fn invalid_rules_offsets_and_date_horizons_return_errors() {
    let mut owner = owner("asr");
    prayer(&mut owner, "night", 0);
    assert!(schedule(&owner, now(0, 0), 1, |_, _| 180).is_err());
    owner.settings.reminders.slots.clear();
    prayer(&mut owner, "asr", 0);
    assert!(schedule(&owner, now(0, 0), 1, |_, _| 841).is_err());
    assert!(LocalMoment::new(day(), 24, 0).is_err());
    let end = LocalMoment::new(WerdyDay::new(9999, 12, 31).unwrap(), 12, 0).unwrap();
    assert!(schedule(&owner, end, 2, |_, _| 180).is_err());
}

#[test]
fn dated_hijri_offset_changes_isha_interval_at_ramadan_boundary() {
    use werdy_core::{CalendarSettings, HijriOffset};
    let mut owner = owner("isha");
    owner.settings.prayer_method = PrayerMethod::UmmAlQura;
    owner.settings.calendar = CalendarSettings::new(HijriOffset::new(0).unwrap());
    prayer(&mut owner, "isha", 0);
    let mut date = WerdyDay::new(2027, 2, 1).unwrap();
    while date.hijri(HijriOffset::new(0).unwrap()).unwrap().month != 9 {
        date = date.next().unwrap();
    }
    let moment = LocalMoment::new(date, 0, 0).unwrap();
    let ramadan = schedule(&owner, moment, 1, |_, _| 120).unwrap();
    owner
        .settings
        .calendar
        .change_offset(date, HijriOffset::new(-1).unwrap())
        .unwrap();
    let shaban = schedule(&owner, moment, 1, |_, _| 120).unwrap();
    assert_eq!(
        ramadan.notifications[0].minute,
        shaban.notifications[0].minute + 30
    );
}

#[test]
fn london_missing_summer_prayer_keeps_clock_reminder() {
    let date = WerdyDay::new(2026, 6, 21).unwrap();
    for slot in ["fajr", "isha"] {
        let mut owner = OwnerData::default();
        owner.settings.location = Location::new(None, None, 51.5074, -0.1278);
        owner.settings.prayer_method = PrayerMethod::MuslimWorldLeague;
        owner.deeds.push(Deed::new(
            DeedId(1),
            date,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("other"),
                slot: SlotKey::new("any_time"),
            },
        ));
        prayer(&mut owner, slot, 0);
        clock(&mut owner, "any_time", 12, 0);
        let plan = schedule(&owner, LocalMoment::new(date, 0, 0).unwrap(), 1, |_, _| 60).unwrap();
        assert_eq!(plan.notifications.len(), 1);
        assert_eq!(
            plan.notifications[0].target,
            werdy_reminders::Target::Slot(SlotKey::new("any_time"))
        );
        assert_eq!(plan.notifications[0].minute, 720);
        assert!(!plan.prayer_slots_skipped_no_location);
    }
}

#[test]
fn a_group_clock_reminder_lists_its_due_deeds_at_the_chosen_time() {
    let mut owner = owner("quran");
    owner.settings.location = None;
    clock(&mut owner, "quran", 20, 30);
    let plan = schedule(&owner, now(8, 0), 1, |_, _| 180).unwrap();
    assert_eq!(plan.notifications.len(), 1);
    assert_eq!(plan.notifications[0].minute, 20 * 60 + 30);
    assert_eq!(plan.notifications[0].deeds, vec![DeedId(1), DeedId(2)]);
    assert_eq!(
        plan.notifications[0].target,
        werdy_reminders::Target::Slot(SlotKey::new("quran"))
    );
}

#[test]
fn a_prayer_slot_still_rejects_a_clock_reminder() {
    let mut owner = owner("fajr");
    clock(&mut owner, "fajr", 5, 0);
    assert!(matches!(
        schedule(&owner, now(0, 0), 1, |_, _| 180),
        Err(werdy_reminders::Error::InvalidSlotRule(_))
    ));
}

#[test]
fn weekly_deed_is_reminded_until_marked_that_week() {
    // 28 October 2026 is a Wednesday; its week started on Saturday 24 October.
    let saturday = WerdyDay::new(2026, 10, 24).unwrap();
    let monday = WerdyDay::new(2026, 10, 26).unwrap();
    let mut owner = owner("any_time");
    owner.deeds = vec![Deed::new(
        DeedId(1),
        saturday,
        DeedRule {
            schedule: Schedule::OnceAWeek,
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
        },
    )];
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(1), ClockTime::new(12, 0).unwrap());
    let unmarked = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert_eq!(unmarked.notifications.len(), 1);

    owner.marks.insert(
        (DeedId(1), monday),
        MarkEntry::new(Mark::partial_without_target(), monday),
    );
    let marked = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert!(marked.notifications.is_empty());
}

#[test]
fn when_it_comes_up_deed_gets_no_reminder() {
    let mut owner = owner("any_time");
    owner.deeds = vec![Deed::new(
        DeedId(1),
        day(),
        DeedRule {
            schedule: Schedule::WhenItComesUp,
            target: None,
            category: CategoryKey::new("other"),
            slot: SlotKey::new("any_time"),
        },
    )];
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(1), ClockTime::new(12, 0).unwrap());
    clock(&mut owner, "any_time", 13, 0);
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert!(planned.notifications.is_empty());
}

#[test]
fn counted_deed_suppresses_reminder_only_when_count_reaches_target() {
    let mut owner = OwnerData::default();
    owner.settings.location = Location::new(None, None, 30.04, 31.24);
    owner.deeds.push(Deed::new(
        DeedId(1),
        day().previous().unwrap(),
        DeedRule {
            schedule: Schedule::EveryDay,
            target: Some(DeedTarget::new(10, "pages").unwrap()),
            category: CategoryKey::new("quran"),
            slot: SlotKey::new("morning"),
        },
    ));
    clock(&mut owner, "morning", 9, 0);
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(1), ClockTime::new(12, 0).unwrap());

    // Unmarked counted deed triggers both slot and deed reminders.
    let unmarked = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert_eq!(unmarked.notifications.len(), 2);

    // Counts below target still trigger reminders.
    for count in [0, 5, 9] {
        owner.marks.insert(
            (DeedId(1), day()),
            MarkEntry::new(Mark::Count(Amount::whole(count)), day()),
        );
        let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
        assert_eq!(
            planned.notifications.len(),
            2,
            "count {count} should remind"
        );
    }

    // Counts meeting or exceeding target suppress reminders.
    for count in [10, 15] {
        owner.marks.insert(
            (DeedId(1), day()),
            MarkEntry::new(Mark::Count(Amount::whole(count)), day()),
        );
        let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
        assert!(
            planned.notifications.is_empty(),
            "count {count} should suppress reminder"
        );
    }
}

/// A count without a target scores as full when it is above zero (#446), so
/// the deed is finished and gets no reminder. A zero count scores nothing,
/// so it still reminds.
#[test]
fn counted_mark_without_target_is_finished_like_the_score_says() {
    let mut owner = owner("morning");
    owner.deeds.truncate(1);
    clock(&mut owner, "morning", 9, 0);
    for count in [1, 3, 5] {
        owner.marks.insert(
            (DeedId(1), day()),
            MarkEntry::new(Mark::Count(Amount::whole(count)), day()),
        );
        let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
        assert!(
            planned.notifications.is_empty(),
            "count {count} without a target is finished"
        );
    }
    owner.marks.insert(
        (DeedId(1), day()),
        MarkEntry::new(Mark::Count(Amount::whole(0)), day()),
    );
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert_eq!(planned.notifications.len(), 1);
    assert_eq!(planned.notifications[0].deeds, vec![DeedId(1)]);
}

/// A Partial mark worth the whole deed scores as full (#446), so it gets no
/// reminder. A Partial worth less still reminds.
#[test]
fn a_full_partial_mark_is_finished_like_the_score_says() {
    let mut owner = owner("morning");
    owner.deeds.truncate(1);
    clock(&mut owner, "morning", 9, 0);
    owner.marks.insert(
        (DeedId(1), day()),
        MarkEntry::new(Mark::Partial(Fraction::ONE), day()),
    );
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert!(planned.notifications.is_empty());
    owner.marks.insert(
        (DeedId(1), day()),
        MarkEntry::new(Mark::Partial(Fraction::from_ratio(9, 10).unwrap()), day()),
    );
    let planned = schedule(&owner, now(0, 0), 1, |_, _| 180).unwrap();
    assert_eq!(planned.notifications.len(), 1);
}

/// An owner with an Isha reminder whose streak through yesterday is one day.
fn streak_owner(isha_delay: u8) -> OwnerData {
    let mut owner = owner("isha");
    prayer(&mut owner, "isha", isha_delay);
    let yesterday = day().previous().unwrap();
    for id in [1, 2] {
        owner.marks.insert(
            (DeedId(id), yesterday),
            MarkEntry::new(Mark::Done, yesterday),
        );
    }
    owner
}

fn streak_notices(owner: &OwnerData, days: u8) -> Vec<werdy_reminders::Notification> {
    schedule(owner, now(0, 0), days, |_, _| 180)
        .unwrap()
        .notifications
        .into_iter()
        .filter(|notice| notice.target == werdy_reminders::Target::Streak)
        .collect()
}

#[test]
fn a_streak_reminder_comes_an_hour_after_the_isha_reminder_below_80_percent() {
    let owner = streak_owner(20);
    let isha = werdy_calendar::isha(
        Date::new(2026, 10, 28).unwrap(),
        Place::new(30.04, 31.24, 180).unwrap(),
        Method::EgyptianGeneralAuthority,
    )
    .unwrap()
    .minutes_since_midnight();
    let notices = streak_notices(&owner, 1);
    assert_eq!(notices.len(), 1);
    let notice = &notices[0];
    assert_eq!(
        notice.minute,
        isha + 20 + werdy_reminders::STREAK_REMINDER_DELAY_MINUTES
    );
    assert_eq!(notice.werdy_day, day());
    assert_eq!(notice.id, "2026-10-28:streak");
    assert_eq!(notice.deeds, vec![DeedId(1), DeedId(2)]);
}

#[test]
fn no_streak_reminder_once_today_reaches_80_percent() {
    let mut owner = streak_owner(0);
    owner
        .marks
        .insert((DeedId(1), day()), MarkEntry::new(Mark::Missed, day()));
    let below = streak_notices(&owner, 1);
    assert_eq!(below.len(), 1, "one of two filled is 50%");
    assert_eq!(
        below[0].deeds,
        vec![DeedId(2)],
        "only the unmarked deed is listed"
    );
    owner
        .marks
        .insert((DeedId(2), day()), MarkEntry::new(Mark::Done, day()));
    assert!(
        streak_notices(&owner, 1).is_empty(),
        "an honest Missed counts too"
    );
}

#[test]
fn no_streak_reminder_without_a_streak() {
    let mut owner = owner("isha");
    prayer(&mut owner, "isha", 0);
    assert!(streak_notices(&owner, 1).is_empty(), "no marks yet");
    let yesterday = day().previous().unwrap();
    owner.marks.insert(
        (DeedId(1), yesterday),
        MarkEntry::new(Mark::Done, yesterday),
    );
    assert!(
        streak_notices(&owner, 1).is_empty(),
        "yesterday at 50% did not count, and no streak was there to save"
    );
}

#[test]
fn no_streak_reminder_when_switched_off_or_without_the_isha_reminder() {
    let mut owner = streak_owner(0);
    owner.settings.reminders.streak = false;
    assert!(streak_notices(&owner, 1).is_empty(), "its own switch");

    let mut owner = streak_owner(0);
    owner.settings.show_streak = false;
    assert!(streak_notices(&owner, 1).is_empty(), "the streak switch");

    let mut owner = streak_owner(0);
    owner.settings.reminders.slots.clear();
    assert!(streak_notices(&owner, 1).is_empty(), "no Isha reminder");

    let mut owner = streak_owner(0);
    owner.settings.location = None;
    assert!(streak_notices(&owner, 1).is_empty(), "no prayer times");
}

#[test]
fn tomorrows_streak_reminder_follows_todays_marks() {
    let mut owner = streak_owner(0);
    let tomorrow = day().next().unwrap();
    // Today unmarked: tomorrow's reminder rests on the grace day, which keeps
    // yesterday's streak alive, so it is still planned.
    let notices = streak_notices(&owner, 2);
    assert_eq!(
        notices
            .iter()
            .map(|notice| notice.werdy_day)
            .collect::<Vec<_>>(),
        vec![day(), tomorrow]
    );
    assert_eq!(notices[1].id, "2026-10-29:streak");
    // Today counts: today's reminder drops and tomorrow's stays.
    for id in [1, 2] {
        owner
            .marks
            .insert((DeedId(id), day()), MarkEntry::new(Mark::Done, day()));
    }
    let notices = streak_notices(&owner, 2);
    assert_eq!(
        notices
            .iter()
            .map(|notice| notice.werdy_day)
            .collect::<Vec<_>>(),
        vec![tomorrow]
    );
}

#[test]
fn no_streak_reminder_on_a_day_with_nothing_due() {
    // Both deeds are due only on yesterday's weekday: yesterday counted, so
    // the streak is going, but today asks for nothing.
    let mut owner = streak_owner(20);
    let yesterday = day().previous().unwrap().weekday();
    for deed in &mut owner.deeds {
        *deed = Deed::new(
            deed.id,
            day().previous().unwrap(),
            DeedRule {
                schedule: Schedule::Weekdays([yesterday].into_iter().collect()),
                target: None,
                category: CategoryKey::new("prayer"),
                slot: SlotKey::new("isha"),
            },
        );
    }
    assert!(streak_notices(&owner, 1).is_empty());
}
