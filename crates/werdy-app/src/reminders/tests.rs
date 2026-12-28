use super::*;
use werdy_core::{CategoryKey, Deed, DeedId, DeedRule, Schedule, SlotKey};
use werdy_store::{Digits, SlotReminder};

use crate::platform::local_time::{day_start_with_lookup, epoch_millis, epoch_with_lookup};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn fixed_offsets_convert_local_dates_to_epoch_and_reject_invalid_inputs() -> TestResult {
    let epoch = WerdyDay::new(1970, 1, 1)?;
    for (minute, offset, expected) in [
        (0, 0, 0),
        (180, 180, 0),
        (0, 180, -10_800_000),
        (0, -60, 3_600_000),
        (1439, 0, 86_340_000),
    ] {
        assert_eq!(epoch_millis(epoch, minute, offset)?, expected);
    }
    assert_eq!(
        epoch_millis(WerdyDay::new(2024, 1, 1)?, 0, 0)?,
        1_704_067_200_000
    );
    assert!(epoch_millis(epoch, 1440, 0).is_err());
    assert!(epoch_millis(epoch, 0, 841).is_err());
    assert!(epoch_millis(epoch, 0, -721).is_err());
    Ok(())
}

#[test]
fn epoch_lookup_uses_offset_at_event_and_rejects_spring_gap() -> TestResult {
    let date = WerdyDay::new(2026, 3, 29)?;
    let change = epoch_millis(date, 120, 60)? / 1000;
    let offset = |seconds| if seconds < change { 60 } else { 120 };
    assert_eq!(
        epoch_with_lookup(date, 210, offset)?,
        Some(epoch_millis(date, 210, 120)?)
    );
    assert_eq!(epoch_with_lookup(date, 150, offset)?, None);
    let autumn = |seconds| if seconds < change { 120 } else { 60 };
    assert_eq!(
        epoch_with_lookup(date, 150, autumn)?,
        Some(epoch_millis(date, 150, 60)?)
    );
    Ok(())
}

fn owner() -> Result<OwnerData, Box<dyn std::error::Error>> {
    let mut owner = OwnerData::default();
    let day = WerdyDay::new(2026, 10, 28)?;
    for id in 1..=5 {
        owner.deeds.push(Deed::new(
            DeedId(id),
            day,
            DeedRule {
                schedule: Schedule::EveryDay,
                target: None,
                category: CategoryKey::new("other"),
                slot: SlotKey::new("morning"),
            },
        ));
        owner
            .names
            .insert(DeedId(id), DeedName::Text(format!("Read {id} pages")));
    }
    owner
        .names
        .insert(DeedId(1), DeedName::Key("slot-fajr".into()));
    owner.settings.reminders.slots.insert(
        SlotKey::new("morning"),
        SlotReminder::Clock(ClockTime::new(9, 0)?),
    );
    owner
        .settings
        .reminders
        .deeds
        .insert(DeedId(2), ClockTime::new(10, 0)?);
    Ok(owner)
}

#[test]
fn real_plan_becomes_localized_payload_with_stable_ids_and_short_pending_list() -> TestResult {
    let mut owner = owner()?;
    let now = werdy_reminders::LocalMoment::new(WerdyDay::new(2026, 10, 28)?, 8, 0)?;
    let plan = werdy_reminders::schedule(&owner, now, 2, |_, _| 120)?;
    let texts = Texts::load();
    for (language, title, body, more) in [
        ("ar", "الصباح", "بقي لك", "آخران"),
        ("en", "Morning", "Still to do", "more"),
    ] {
        owner.settings.language = language.into();
        owner.settings.digits = Digits::ArabicIndic;
        let payload = payload(&owner, &plan, &texts, |date, minute| {
            epoch_millis(date, minute, 120).map(Some)
        })?;
        assert_eq!(payload.notifications.len(), 4);
        assert_eq!(payload.notifications[0].id, plan.notifications[0].id);
        assert!(payload.notifications[0].title.contains(title));
        assert!(payload.notifications[0].body.contains(body));
        assert!(payload.notifications[0].body.contains(more));
        assert!(!payload.notifications[0].body.contains("Read 4 pages"));
        assert!(payload.notifications[1].title.contains("Read 2 pages"));
        assert!(payload.notifications[1].body.contains("Read 2 pages"));
        let json = serde_json::to_value(&payload)?;
        assert!(json["channel_name"].is_string());
        assert_eq!(json["notifications"][0]["id"], plan.notifications[0].id);
        assert_eq!(
            json["notifications"][0]["epoch_millis"],
            epoch_millis(plan.notifications[0].date, 540, 120)?
        );
        assert_eq!(
            json["notifications"][0]
                .as_object()
                .map(|entry| entry.len()),
            Some(4)
        );
    }
    Ok(())
}

#[test]
fn empty_plan_still_sends_replacement_list_and_long_unicode_names_are_shortened() -> TestResult {
    let owner = owner()?;
    let texts = Texts::load();
    let empty = payload(&owner, &Plan::default(), &texts, |_, _| {
        Err("no time expected".into())
    })?;
    assert_eq!(
        serde_json::to_value(empty)?["notifications"],
        serde_json::json!([])
    );
    assert_eq!(short("قرآن", 3), "قرآ…");
    assert_eq!(short("قرآن", 4), "قرآن");
    Ok(())
}

#[test]
fn android_replies_report_errors_and_clock_inputs_validate_before_saving() -> TestResult {
    ok_reply(r#"{"ok":true}"#)?;
    for enabled in [false, true] {
        for allowed in [false, true] {
            let status = serde_json::json!({ "enabled": enabled, "allowed": allowed });
            assert_eq!(
                device_status_reply(&status.to_string())?,
                (enabled, allowed)
            );
        }
    }
    assert!(device_status_reply(r#"{"allowed":true}"#).is_err());
    for bad in ["not json", "{}", r#"{"error":"blocked"}"#] {
        assert!(ok_reply(bad).is_err());
        assert!(device_status_reply(bad).is_err());
    }
    assert!(ok_reply(r#"{"ok":false}"#).is_err());
    assert_eq!(
        time_value(parse_time("23:59").ok_or("invalid time")?),
        "23:59"
    );
    for bad in ["24:00", "12:60", "", "12:30:00", "text"] {
        assert!(parse_time(bad).is_none());
    }
    Ok(())
}

#[test]
fn device_capabilities_reply_parses_dnd_exact_alarms_and_legacy_payloads() -> TestResult {
    let full = device_capabilities_reply(
        r#"{"enabled":true,"allowed":true,"bypassDnd":true,"exactAlarms":false,"hasChannels":true}"#,
    )?;
    assert_eq!(
        full,
        DeviceCapabilities {
            enabled: true,
            allowed: true,
            bypass_dnd: Some(true),
            exact_alarms: Some(false),
        }
    );

    let pre_channels = device_capabilities_reply(
        r#"{"enabled":true,"allowed":true,"bypassDnd":false,"exactAlarms":true,"hasChannels":false}"#,
    )?;
    assert_eq!(pre_channels.bypass_dnd, None);
    assert_eq!(pre_channels.exact_alarms, Some(true));

    let legacy = device_capabilities_reply(r#"{"enabled":false,"allowed":true}"#)?;
    assert_eq!(
        legacy,
        DeviceCapabilities {
            enabled: false,
            allowed: true,
            bypass_dnd: None,
            exact_alarms: None,
        }
    );

    assert!(device_capabilities_reply(r#"{"error":"denied"}"#).is_err());
    Ok(())
}

#[test]
fn midnight_gap_skips_only_missing_clock_notification() -> TestResult {
    let owner = owner()?;
    let date = WerdyDay::new(2026, 4, 24)?;
    let transition = epoch_millis(date, 0, 120)? / 1000;
    let offset = |seconds| if seconds < transition { 120 } else { 180 };
    let plan = Plan {
        notifications: [30, 90]
            .into_iter()
            .map(|minute| Notification {
                id: format!("gap-{minute}"),
                date,
                minute,
                werdy_day: date,
                target: Target::Deed(DeedId(1)),
                deeds: vec![DeedId(1)],
            })
            .collect(),
        ..Plan::default()
    };
    let payload = payload(&owner, &plan, &Texts::load(), |date, minute| {
        epoch_with_lookup(date, minute, offset)
    })?;
    assert_eq!(payload.notifications.len(), 1);
    assert_eq!(payload.notifications[0].id, "gap-90");
    assert_eq!(
        payload.notifications[0].epoch_millis,
        epoch_millis(date, 90, 180)?
    );
    Ok(())
}

#[test]
fn day_anchor_survives_midnight_forward_and_backward_changes() -> TestResult {
    let date = WerdyDay::new(2026, 4, 24)?;
    for (before, after) in [(120, 180), (180, 120), (-180, -120), (-120, -180)] {
        let transition = epoch_millis(date, 0, before)? / 1000;
        let offset = |seconds| if seconds < transition { before } else { after };
        let expected_offset = before.min(after);
        assert_eq!(
            day_start_with_lookup(date, offset)?,
            epoch_millis(date, 0, expected_offset)?
        );
        if after > before {
            assert_eq!(epoch_with_lookup(date, 0, offset)?, None);
        } else {
            assert_eq!(
                epoch_with_lookup(date, 0, offset)?,
                Some(epoch_millis(date, 0, after)?)
            );
        }
        assert_eq!(
            day_start_with_lookup(date.previous()?, offset)?,
            epoch_millis(date.previous()?, 0, before)?
        );
        assert_eq!(
            day_start_with_lookup(date.next()?, offset)?,
            epoch_millis(date.next()?, 0, after)?
        );
    }
    // A change later in the day must not move a midnight that exists.
    let transition = epoch_millis(date, 120, 180)? / 1000;
    let offset = |seconds| if seconds < transition { 180 } else { 120 };
    assert_eq!(
        day_start_with_lookup(date, offset)?,
        epoch_millis(date, 0, 180)?
    );
    assert!(day_start_with_lookup(date, |_| 841).is_err());
    Ok(())
}

#[test]
fn all_clock_gap_notifications_still_produce_empty_replacement_and_other_errors_propagate()
-> TestResult {
    let owner = owner()?;
    let date = WerdyDay::new(2026, 4, 24)?;
    let transition = epoch_millis(date, 0, 120)? / 1000;
    let offset = |seconds| if seconds < transition { 120 } else { 180 };
    let plan = Plan {
        notifications: vec![Notification {
            id: "gap-only".into(),
            date,
            minute: 30,
            werdy_day: date,
            target: Target::Deed(DeedId(1)),
            deeds: vec![DeedId(1)],
        }],
        ..Plan::default()
    };
    let texts = Texts::load();
    let empty = payload(&owner, &plan, &texts, |date, minute| {
        epoch_with_lookup(date, minute, offset)
    })?;
    assert_eq!(
        serde_json::to_value(empty)?["notifications"],
        serde_json::json!([])
    );
    let failed = payload(&owner, &plan, &texts, |_, _| {
        Err("invalid UTC offset".into())
    });
    assert_eq!(failed.err().as_deref(), Some("invalid UTC offset"));
    Ok(())
}

#[test]
fn web_batch_keeps_only_prayers_and_uses_private_text_in_both_languages() -> TestResult {
    let mut owner = owner()?;
    let date = WerdyDay::new(2026, 4, 24)?;
    let notices = [
        "fajr", "morning", "dhuhr", "asr", "maghrib", "isha", "night", "deed",
    ];
    let plan = Plan {
        notifications: notices
            .iter()
            .enumerate()
            .map(|(index, slot)| Notification {
                id: format!("2026-04-24:slot:{slot}"),
                date,
                minute: 300 + index as u16 * 60,
                werdy_day: date,
                target: if *slot == "deed" {
                    Target::Deed(DeedId(2))
                } else {
                    Target::Slot(SlotKey::new(slot))
                },
                deeds: vec![DeedId(2)],
            })
            .collect(),
        ..Plan::default()
    };
    for (language, name, question, last_text) in [
        (
            "en",
            "werdy",
            "Did you pray Dhuhr? Mark it now.",
            "Did you pray Isha? Mark it now. Open werdy to keep getting reminders.",
        ),
        (
            "ar",
            "وِردي",
            "هل صليت الظهر؟ سجّلها الآن.",
            "هل صليت العشاء؟ سجّلها الآن. افتح وِردي لتستمر التذكيرات.",
        ),
    ] {
        owner.settings.language = language.into();
        let texts = Texts::load();
        let batch = web_batch(&owner, &plan, &texts, |date, minute| {
            if minute == 300 {
                Ok(None)
            } else {
                epoch_millis(date, minute, 120).map(Some)
            }
        })?;
        assert_eq!(batch.len(), 4);
        assert!(batch.iter().all(|row| !row.body.contains("Read 2 pages")));
        assert!(batch.iter().all(|row| row.title == name));
        assert_eq!(
            batch[0].title,
            texts.get(Language::from_code(language), "reminders-push-title", &[])
        );
        assert!(batch.iter().all(|row| row.body.chars().count() < 240));
        assert_eq!(
            batch[0].body.replace(['\u{2068}', '\u{2069}'], ""),
            question
        );
        assert_eq!(
            batch[3].body.replace(['\u{2068}', '\u{2069}'], ""),
            last_text
        );
        assert_eq!(batch[0].send_at_ms, epoch_millis(date, 420, 120)?);
        assert_eq!(batch[0].topic, "dhuhr-GZsJuH5-mhA");
        assert!(batch.iter().all(|row| {
            row.topic.len() <= 32
                && row
                    .topic
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        }));
        assert_eq!(
            batch[0].topic,
            web_batch(&owner, &plan, &Texts::load(), |date, minute| epoch_millis(
                date, minute, 120
            )
            .map(Some))?[1]
                .topic
        );
        assert_eq!(
            serde_json::to_value(&batch)?[0]
                .as_object()
                .map(|row| row.len()),
            Some(5)
        );
    }
    assert!(
        web_batch(&owner, &Plan::default(), &Texts::load(), |_, _| Err(
            "unused".into()
        ))?
        .is_empty()
    );
    Ok(())
}

#[test]
fn push_topics_name_each_prayer_and_preserve_the_notice_hash() {
    for prayer in ["fajr", "dhuhr", "asr", "maghrib", "isha"] {
        let topic = push_topic(prayer, "2026-04-24:slot:dhuhr");
        assert_eq!(topic, format!("{prayer}-GZsJuH5-mhA"));
    }
}

#[test]
fn a_group_clock_reminder_is_titled_with_the_group_name() -> TestResult {
    let mut owner = OwnerData::default();
    let day = WerdyDay::new(2026, 10, 28)?;
    owner.deeds.push(Deed::new(
        DeedId(1),
        day,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("quran"),
            slot: SlotKey::new("quran"),
        },
    ));
    owner.settings.reminders.slots.insert(
        SlotKey::new("quran"),
        SlotReminder::Clock(ClockTime::new(20, 0)?),
    );
    let now = werdy_reminders::LocalMoment::new(day, 8, 0)?;
    let plan = werdy_reminders::schedule(&owner, now, 1, |_, _| 120)?;
    let texts = Texts::load();
    for (language, title) in [("ar", "القرآن"), ("en", "Quran")] {
        owner.settings.language = language.into();
        let payload = payload(&owner, &plan, &texts, |date, minute| {
            epoch_millis(date, minute, 120).map(Some)
        })?;
        assert_eq!(payload.notifications.len(), 1);
        assert!(payload.notifications[0].title.contains(title), "{language}");
    }
    Ok(())
}

/// A sheet with one starter deed in the Dhuhr slot, due every day.
fn dhuhr_owner(starter_key: &str) -> Result<OwnerData, Box<dyn std::error::Error>> {
    let mut owner = OwnerData::default();
    owner.deeds.push(Deed::new(
        DeedId(1),
        WerdyDay::new(2026, 12, 1)?,
        DeedRule {
            schedule: Schedule::EveryDay,
            target: None,
            category: CategoryKey::new("prayer"),
            slot: SlotKey::new("dhuhr"),
        },
    ));
    owner
        .setup
        .starter_keys
        .insert(DeedId(1), starter_key.into());
    owner.last_deed_id = 1;
    Ok(owner)
}

fn dhuhr_and_asr_plan(day: WerdyDay) -> Plan {
    Plan {
        notifications: ["dhuhr", "asr"]
            .iter()
            .enumerate()
            .map(|(index, slot)| Notification {
                id: format!("{day:?}:slot:{slot}"),
                date: day,
                minute: 720 + index as u16 * 180,
                werdy_day: day,
                target: Target::Slot(SlotKey::new(slot)),
                deeds: vec![DeedId(1)],
            })
            .collect(),
        ..Plan::default()
    }
}

#[test]
fn the_friday_dhuhr_reminder_says_jumuah_when_the_sheet_shows_jumuah() -> TestResult {
    let friday = WerdyDay::new(2026, 12, 11)?;
    let thursday = WerdyDay::new(2026, 12, 10)?;
    let texts = Texts::load();
    let at = |date, minute| epoch_millis(date, minute, 120).map(Some);
    let clean = |text: &str| text.replace(['\u{2068}', '\u{2069}'], "");
    for (key, day, english, arabic) in [
        ("jumuah_prayer", friday, "Jumuah", "الجمعة"),
        // A Friday whose Dhuhr slot still holds the plain Dhuhr deed.
        ("dhuhr_congregation", friday, "Dhuhr", "الظهر"),
        ("jumuah_prayer", thursday, "Dhuhr", "الظهر"),
    ] {
        let mut owner = dhuhr_owner(key)?;
        let plan = dhuhr_and_asr_plan(day);
        for (language, name, question) in [
            (
                "en",
                english,
                format!("Did you pray {english}? Mark it now."),
            ),
            ("ar", arabic, format!("هل صليت {arabic}؟ سجّلها الآن.")),
        ] {
            owner.settings.language = language.into();
            let batch = web_batch(&owner, &plan, &texts, at)?;
            assert_eq!(clean(&batch[0].body), question, "{key} {day:?} {language}");
            // The tap still opens the Dhuhr section, which carries the name.
            assert!(batch[0].topic.starts_with("dhuhr-"));
            // As the day's last push, it keeps the same name.
            let only_dhuhr = Plan {
                notifications: plan.notifications[..1].to_vec(),
                ..Plan::default()
            };
            let last = web_batch(&owner, &only_dhuhr, &texts, at)?;
            let keep = texts.get(
                Language::from_code(language),
                "reminders-push-last",
                &[("prayer", FluentValue::from(name))],
            );
            assert_eq!(
                clean(&last[0].body),
                clean(&keep),
                "{key} {day:?} {language}"
            );
            assert!(clean(&last[0].body).starts_with(&question));
            let alarms = payload(&owner, &plan, &texts, at)?;
            assert!(
                clean(&alarms.notifications[0].title).contains(name),
                "{key} {day:?} {language}"
            );
        }
    }
    Ok(())
}

/// A plan with the Isha reminder and the after Isha streak reminder (#431).
fn isha_and_streak_plan(day: WerdyDay) -> Plan {
    let notice = |id: &str, minute, target| Notification {
        id: format!("{day:?}:{id}"),
        date: day,
        minute,
        werdy_day: day,
        target,
        deeds: vec![DeedId(1)],
    };
    Plan {
        notifications: vec![
            notice("slot:isha", 1200, Target::Slot(SlotKey::new("isha"))),
            notice("streak", 1260, Target::Streak),
        ],
        ..Plan::default()
    }
}

#[test]
fn the_streak_reminder_reaches_the_web_and_android_in_both_languages() -> TestResult {
    let day = WerdyDay::new(2026, 12, 12)?;
    let texts = Texts::load();
    let at = |date, minute| epoch_millis(date, minute, 120).map(Some);
    let clean = |text: &str| text.replace(['\u{2068}', '\u{2069}'], "");
    let mut owner = dhuhr_owner("dhuhr_congregation")?;
    let plan = isha_and_streak_plan(day);
    for (language, title, body) in [
        (
            "en",
            "Keep your streak",
            "Your streak is waiting. Some of today's deeds are still open.",
        ),
        (
            "ar",
            "حافظ على الستريك",
            "الستريك ينتظرك. بقي من أعمال اليوم ما لم تسجّله.",
        ),
    ] {
        owner.settings.language = language.into();
        let batch = web_batch(&owner, &plan, &texts, at)?;
        assert_eq!(batch.len(), 2, "{language}");
        let streak = &batch[1];
        assert_eq!(streak.id, format!("{day:?}:streak"));
        assert_eq!(clean(&streak.title), title);
        // The day's last push asks to open werdy, and holds no count (0042).
        assert!(clean(&streak.body).starts_with(body), "{language}");
        assert_ne!(clean(&streak.body), body, "{language}");
        assert!(!streak.body.chars().any(|c| c.is_ascii_digit()));
        assert!(streak.topic.starts_with("streak-"));
        // Before it, the Isha push keeps its plain text.
        let lang = Language::from_code(language);
        let isha = slot_name(&owner, day, &SlotKey::new("isha"), &texts, lang);
        let plain = texts.get(
            lang,
            "reminders-push-body",
            &[("prayer", FluentValue::from(isha))],
        );
        assert_eq!(clean(&batch[0].body), clean(&plain), "{language}");

        let alarms = payload(&owner, &plan, &texts, at)?;
        let alarm = &alarms.notifications[1];
        assert_eq!(
            alarm.picture, None,
            "the streak reminder has no prayer picture"
        );
        assert_eq!(alarm.id, format!("{day:?}:streak"));
        assert_eq!(clean(&alarm.title), title);
        assert_eq!(clean(&alarm.body), body);
    }
    Ok(())
}

fn reminder(id: &str, send_at_ms: i64) -> PushReminder {
    PushReminder {
        id: id.to_owned(),
        send_at_ms,
        title: "Fajr".to_owned(),
        body: "Time to pray".to_owned(),
        topic: "fajr".to_owned(),
    }
}

#[test]
fn an_unchanged_batch_for_the_same_subscription_is_not_sent_again() {
    let batch = [reminder("a", 1_000), reminder("b", 2_000)];
    let key = SentBatch::key(1, "https://push.example/1", &batch);
    let mut sent = SentBatch::default();
    assert!(!sent.is_sent(key));
    sent.sent(key);
    assert!(sent.is_sent(SentBatch::key(1, "https://push.example/1", &batch)));
    for other in [
        SentBatch::key(2, "https://push.example/1", &batch),
        SentBatch::key(1, "https://push.example/2", &batch),
        SentBatch::key(1, "https://push.example/1", &batch[..1]),
        SentBatch::key(1, "https://push.example/1", &[reminder("a", 1_001)]),
    ] {
        assert!(!sent.is_sent(other));
    }
    sent.forget();
    assert!(!sent.is_sent(key));
    assert!(!sent.is_sent(None));
}

#[test]
fn a_prayer_reminder_on_android_names_its_sky_picture_in_the_owner_palette() -> TestResult {
    let day = WerdyDay::new(2026, 12, 12)?;
    let texts = Texts::load();
    let at = |date, minute| epoch_millis(date, minute, 120).map(Some);
    let mut owner = dhuhr_owner("dhuhr_congregation")?;
    for code in ["gold", "sky"] {
        let palette = werdy_store::Palette::from_code(code).ok_or("unknown palette")?;
        owner.settings.palette = palette;
        let alarms = payload(&owner, &isha_and_streak_plan(day), &texts, at)?;
        assert_eq!(
            alarms.notifications[0].picture,
            Some(Picture {
                palette: palette.code(),
                prayer: "isha".into()
            })
        );
        let json = serde_json::to_value(&alarms)?;
        assert_eq!(
            json["notifications"][0]["picture"]["palette"],
            palette.code()
        );
        assert_eq!(json["notifications"][0]["picture"]["prayer"], "isha");
        assert!(json["notifications"][1].get("picture").is_none());
    }
    Ok(())
}
