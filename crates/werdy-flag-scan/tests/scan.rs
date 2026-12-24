use werdy_flag_scan::{FlagScan, FlagScanError};

#[test]
fn the_worker_flags_an_expired_phone_window_and_skips_a_missing_upload()
-> Result<(), Box<dyn std::error::Error>> {
    let mut scan = FlagScan::new()?;
    scan.apply_page(
        r#"{"changes":[
            {"pending":{"install":"phone","operation":1,"change":{"Deed":{
                "id":{"install":"phone","sequence":1},
                "row":{"created_on":0,"archived_from":null,"past_archives":[],"name":null,"starter_key":null}
            }}},"stamp":{"received_at":1,"sequence":1}},
            {"pending":{"install":"phone","operation":2,"change":{"Rule":{
                "id":{"install":"phone","sequence":1},"from_day":0,
                "rule":{"schedule":"every_day","target":null,"category":"other","slot":"any_time"}
            }}},"stamp":{"received_at":2,"sequence":2}}
        ],"cursor":2}"#,
    )?;
    assert_eq!(scan.cursor(), "2");
    let mut input = serde_json::json!({
        "now_ms": 172_800_000,
        "under_logged_percent": 50,
        "flag_run_days": 2,
        "plan": {"first_day": 0, "boundaries": [{"day": 0, "start_ms": 0, "end_ms": 86_400_000}]}
    });
    let flagged: serde_json::Value = serde_json::from_str(&scan.assess(&input.to_string())?)?;
    assert_eq!(
        flagged,
        serde_json::json!({"finished_day": 1, "run_start": 0, "qualified_day": 1})
    );
    input["now_ms"] = serde_json::json!(172_799_999);
    let not_yet: serde_json::Value = serde_json::from_str(&scan.assess(&input.to_string())?)?;
    assert_eq!(
        not_yet,
        serde_json::json!({"finished_day": 0, "run_start": null, "qualified_day": null})
    );
    input["plan"] = serde_json::Value::Null;
    let no_upload: serde_json::Value = serde_json::from_str(&scan.assess(&input.to_string())?)?;
    assert_eq!(
        no_upload,
        serde_json::json!({"finished_day": null, "run_start": null, "qualified_day": null})
    );
    Ok(())
}

const DAY: i64 = 86_400_000;

fn page(rows: &[(serde_json::Value, u64, i64)]) -> String {
    let changes: Vec<_> = rows
        .iter()
        .map(|(change, sequence, received_at)| {
            serde_json::json!({
                "pending": {"install": "phone", "operation": sequence, "change": change},
                "stamp": {"received_at": received_at, "sequence": sequence}
            })
        })
        .collect();
    let cursor = rows.last().map_or(0, |row| row.1);
    serde_json::json!({"changes": changes, "cursor": cursor}).to_string()
}

fn daily_deed() -> Vec<(serde_json::Value, u64, i64)> {
    let deed = serde_json::json!({"install": "phone", "sequence": 1});
    vec![
        (
            serde_json::json!({"Deed": {"id": deed, "row": {
                "created_on": 1, "archived_from": null, "past_archives": [], "name": null, "starter_key": null
            }}}),
            1,
            DAY,
        ),
        (
            serde_json::json!({"Rule": {"id": deed, "from_day": 1, "rule": {
                "schedule": "every_day", "target": null, "category": "other", "slot": "any_time"
            }}}),
            2,
            DAY,
        ),
    ]
}

fn note_on_day_two(received_at: i64) -> (serde_json::Value, u64, i64) {
    let deed = serde_json::json!({"install": "phone", "sequence": 1});
    let note = serde_json::json!({"DeedNote": {
        "id": "00000000000000010000000000000001",
        "note": {"day": 2, "text": "Away", "credit": "none", "deeds": [deed], "entered_on": 5}
    }});
    (note, 3, received_at)
}

/// A phone that uploaded its window for `day`, scanned just after `day - 1` ends.
fn input_on(day: i64) -> String {
    serde_json::json!({
        "now_ms": day * DAY + 1_000,
        "under_logged_percent": 50,
        "flag_run_days": 2,
        "plan": {"first_day": 1, "boundaries": [{"day": day, "start_ms": day * DAY, "end_ms": (day + 1) * DAY}]}
    })
    .to_string()
}

/// The scan after day 2 warns about days 1 and 2, then the worker misses
/// the student until day 5 has finished.
fn settled_after_day_two() -> Result<String, Box<dyn std::error::Error>> {
    let mut scan = FlagScan::new()?;
    scan.apply_page(&page(&daily_deed()))?;
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(3))?)?;
    assert_eq!(
        steps,
        serde_json::json!([{"finished_day": 2, "run_start": 1, "qualified_day": 2}])
    );
    Ok(
        serde_json::json!({"checkpoint": scan.checkpoint()?, "base_day": 2, "replay": null})
            .to_string(),
    )
}

#[test]
fn a_note_added_after_the_gap_keeps_the_run_that_was_already_flagged()
-> Result<(), Box<dyn std::error::Error>> {
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    assert_eq!(scan.cursor(), "2");
    scan.apply_page(&page(&[note_on_day_two(6 * DAY + 500)]))?;
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(6))?)?;
    // Before the note, days 3 to 5 extended the warned run. The note then
    // trims it to a run that had qualified on day 4.
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 5, "run_start": 1, "qualified_day": 2},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    Ok(())
}

#[test]
fn a_resume_ignores_progress_keys_a_later_build_added() -> Result<(), Box<dyn std::error::Error>> {
    // A later migration may return keys this build does not know. A worker
    // rolled back to this build must still resume instead of failing.
    let mut saved: serde_json::Value = serde_json::from_str(&settled_after_day_two()?)?;
    saved["added_later"] = serde_json::json!([1, 2, 3]);
    let mut scan = FlagScan::resume(&saved.to_string(), &input_on(6))?;
    assert_eq!(scan.cursor(), "2");
    scan.apply_page(&page(&[note_on_day_two(6 * DAY + 500)]))?;
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(6))?)?;
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 5, "run_start": 1, "qualified_day": 2},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    Ok(())
}

#[test]
fn a_note_added_during_the_gap_starts_a_new_run() -> Result<(), Box<dyn std::error::Error>> {
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    scan.apply_page(&page(&[note_on_day_two(3 * DAY + 40_000_000)]))?;
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(6))?)?;
    // The note cleared the flag on day 3, so days 3 and 4 qualified anew.
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 4, "run_start": 3, "qualified_day": 4},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    Ok(())
}

#[test]
fn a_resumed_scan_matches_a_full_replay() -> Result<(), Box<dyn std::error::Error>> {
    let mut rows = daily_deed();
    rows.push(note_on_day_two(6 * DAY + 500));
    let mut full = FlagScan::new()?;
    full.apply_page(&page(&rows))?;

    let mut first = FlagScan::new()?;
    first.apply_page(&page(&rows[..1]))?;
    let saved =
        serde_json::json!({"checkpoint": first.checkpoint()?, "base_day": null, "replay": null});
    let mut resumed = FlagScan::resume(&saved.to_string(), &input_on(6))?;
    assert_eq!(resumed.cursor(), "1");
    resumed.apply_page(&page(&rows[1..]))?;
    assert_eq!(resumed.finish(&input_on(6))?, full.finish(&input_on(6))?);
    assert_eq!(resumed.checkpoint()?, full.checkpoint()?);
    Ok(())
}

#[test]
fn a_paused_replay_keeps_its_days_when_the_plan_changes() -> Result<(), Box<dyn std::error::Error>>
{
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    let mut later = note_on_day_two(6 * DAY + 500);
    later.1 = 4;
    let language = (
        serde_json::json!({"Setting": {"Language": "ar"}}),
        3,
        6 * DAY + 400,
    );
    scan.apply_page(&page(&[language]))?;
    let progress: serde_json::Value = serde_json::from_str(&scan.progress()?)?;
    assert_eq!(progress["base_day"], 2);
    assert_eq!(progress["replay"]["through"], 5);
    let paused = serde_json::json!({
        "checkpoint": scan.checkpoint()?, "base_day": 2, "replay": progress["replay"]
    })
    .to_string();

    // The phone uploads a new window before the scan resumes. Each stored
    // day records what a scan at its end saw, so it still counts.
    let mut moved: serde_json::Value = serde_json::from_str(&input_on(6))?;
    moved["plan"]["boundaries"][0]["end_ms"] = (7 * DAY + 3_600_000).into();
    let moved = moved.to_string();
    for input in [input_on(6), moved] {
        let mut resumed = FlagScan::resume(&paused, &input)?;
        resumed.apply_page(&page(&[later.clone()]))?;
        let steps: serde_json::Value = serde_json::from_str(&resumed.finish(&input)?)?;
        assert_eq!(
            steps,
            serde_json::json!([
                {"finished_day": 5, "run_start": 1, "qualified_day": 2},
                {"finished_day": 5, "run_start": 3, "qualified_day": 4}
            ])
        );
    }
    Ok(())
}

#[test]
fn a_plan_that_moves_the_finished_day_back_keeps_replay_in_order()
-> Result<(), Box<dyn std::error::Error>> {
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    scan.apply_page(&page(&[note_on_day_two(6 * DAY + 500)]))?;
    let progress: serde_json::Value = serde_json::from_str(&scan.progress()?)?;
    let paused = serde_json::json!({
        "checkpoint": scan.checkpoint()?, "base_day": 2, "replay": progress["replay"]
    });

    // The phone switches from midnight to Fajr before day 5 ends again.
    let mut moved: serde_json::Value = serde_json::from_str(&input_on(6))?;
    moved["plan"]["boundaries"][0] = serde_json::json!({
        "day": 5, "start_ms": 5 * DAY + 3_600_000, "end_ms": 6 * DAY + 3_600_000
    });
    let moved = moved.to_string();
    let resumed = FlagScan::resume(&paused.to_string(), &moved)?;
    let steps: serde_json::Value = serde_json::from_str(&resumed.finish(&moved)?)?;
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 5, "run_start": 1, "qualified_day": 2},
            {"finished_day": 5, "run_start": null, "qualified_day": null}
        ])
    );
    Ok(())
}

#[test]
fn a_student_warned_before_checkpoints_replays_from_the_last_flagged_day()
-> Result<(), Box<dyn std::error::Error>> {
    let saved = serde_json::json!({"checkpoint": null, "base_day": 2, "replay": null});
    let mut scan = FlagScan::resume(&saved.to_string(), &input_on(6))?;
    assert_eq!(scan.cursor(), "0");
    let mut rows = daily_deed();
    rows.push(note_on_day_two(6 * DAY + 500));
    scan.apply_page(&page(&rows))?;
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(6))?)?;
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 5, "run_start": 1, "qualified_day": 2},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    Ok(())
}

#[test]
fn a_restored_scan_reads_upgraded_rules_without_another_page()
-> Result<(), Box<dyn std::error::Error>> {
    let mut rows = daily_deed();
    let readable_rule = rows[1].0.clone();
    rows[1].0["Rule"]["rule"]["schedule"] = "future_schedule".into();

    let mut old_build = FlagScan::new()?;
    old_build.apply_page(&page(&rows))?;
    let input = input_on(3);
    let old_steps: serde_json::Value = serde_json::from_str(&old_build.finish(&input)?)?;
    assert_eq!(old_steps[0]["run_start"], serde_json::Value::Null);

    // Model a newer build that can decode the rule kept in the saved view.
    let mut checkpoint: serde_json::Value = serde_json::from_str(&old_build.checkpoint()?)?;
    checkpoint["held"][0]["pending"]["change"] = readable_rule.clone();
    let saved =
        serde_json::json!({"checkpoint": checkpoint.to_string(), "base_day": 2, "replay": null});
    let resumed = FlagScan::resume(&saved.to_string(), &input)?;
    assert_eq!(resumed.cursor(), "2");

    rows[1].0 = readable_rule;
    let mut full = FlagScan::new()?;
    full.apply_page(&page(&rows))?;
    assert_eq!(resumed.finish(&input)?, full.finish(&input)?);
    Ok(())
}

#[test]
fn an_unreadable_checkpoint_restarts_from_the_first_change()
-> Result<(), Box<dyn std::error::Error>> {
    let saved = serde_json::json!({"checkpoint": "{\"cursor\":9}", "base_day": 2, "replay": null});
    let mut scan = FlagScan::resume(&saved.to_string(), &input_on(6))?;
    assert_eq!(scan.cursor(), "0");
    scan.apply_page(&page(&daily_deed()))?;
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(6))?)?;
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 4, "run_start": 1, "qualified_day": 2},
            {"finished_day": 5, "run_start": 1, "qualified_day": 2}
        ])
    );
    assert!(FlagScan::resume("{", &input_on(6)).is_err());
    Ok(())
}

/// A scan paused on day 6 after judging days 3 to 5 under a two day threshold.
fn paused_on_day_six() -> Result<String, Box<dyn std::error::Error>> {
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    scan.apply_page(&page(&[language_on_day_six()]))?;
    let progress: serde_json::Value = serde_json::from_str(&scan.progress()?)?;
    Ok(serde_json::json!({
        "checkpoint": scan.checkpoint()?, "base_day": 2, "replay": progress["replay"]
    })
    .to_string())
}

fn language_on_day_six() -> (serde_json::Value, u64, i64) {
    (
        serde_json::json!({"Setting": {"Language": "ar"}}),
        3,
        6 * DAY + 400,
    )
}

#[test]
fn a_paused_replay_starts_over_when_the_flag_settings_change()
-> Result<(), Box<dyn std::error::Error>> {
    let paused = paused_on_day_six()?;
    let mut stricter: serde_json::Value = serde_json::from_str(&input_on(6))?;
    stricter["flag_run_days"] = 5.into();
    let stricter = stricter.to_string();

    let mut rows = daily_deed();
    rows.push(language_on_day_six());
    let mut legacy: serde_json::Value = serde_json::from_str(&paused)?;
    legacy["replay"]
        .as_object_mut()
        .ok_or("no replay")?
        .remove("settings");
    // A replay saved before settings were stored with it also starts over.
    for saved in [paused.clone(), legacy.to_string()] {
        let mut resumed = FlagScan::resume(&saved, &stricter)?;
        // Days 3 to 5 were judged with two days. They are read again from
        // the first change, as a scan at the end of each day would have.
        assert_eq!(resumed.cursor(), "0");
        assert!(resumed.checkpoint_changed());
        resumed.apply_page(&page(&rows))?;
        let steps: serde_json::Value = serde_json::from_str(&resumed.finish(&stricter)?)?;
        assert_eq!(
            steps,
            serde_json::json!([
                {"finished_day": 5, "run_start": 1, "qualified_day": 5},
                {"finished_day": 5, "run_start": 1, "qualified_day": 5}
            ])
        );
    }

    // The same settings keep the stored days and the checkpoint.
    let same = FlagScan::resume(&paused, &input_on(6))?;
    assert_eq!(same.cursor(), "3");
    assert!(!same.checkpoint_changed());
    Ok(())
}

#[test]
fn only_a_read_page_or_a_fresh_start_changes_the_checkpoint()
-> Result<(), Box<dyn std::error::Error>> {
    assert!(FlagScan::new()?.checkpoint_changed());
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    assert!(!scan.checkpoint_changed());
    scan.apply_page(&page(&[language_on_day_six()]))?;
    assert!(scan.checkpoint_changed());
    let unreadable =
        serde_json::json!({"checkpoint": "{\"cursor\":9}", "base_day": 2, "replay": null});
    assert!(FlagScan::resume(&unreadable.to_string(), &input_on(6))?.checkpoint_changed());
    Ok(())
}

/// An upload on day 3 whose day 5 lasts 23 hours, as on a clock change.
fn input_with_short_day_five() -> String {
    const HOUR: i64 = 3_600_000;
    serde_json::json!({
        "now_ms": 3 * DAY + 1_000,
        "under_logged_percent": 50,
        "flag_run_days": 2,
        "plan": {"first_day": 1, "boundaries": [
            {"day": 3, "start_ms": 3 * DAY, "end_ms": 4 * DAY},
            {"day": 4, "start_ms": 4 * DAY, "end_ms": 5 * DAY},
            {"day": 5, "start_ms": 5 * DAY, "end_ms": 6 * DAY - HOUR}
        ]}
    })
    .to_string()
}

#[test]
fn a_scan_keeps_the_day_ends_a_later_replay_needs() -> Result<(), Box<dyn std::error::Error>> {
    const HOUR: i64 = 3_600_000;
    let empty = r#"{"checkpoint":null,"base_day":null,"replay":null}"#;
    let mut first = FlagScan::resume(empty, &input_with_short_day_five())?;
    first.apply_page(&page(&daily_deed()))?;
    let steps: serde_json::Value =
        serde_json::from_str(&first.finish(&input_with_short_day_five())?)?;
    assert_eq!(
        steps,
        serde_json::json!([{"finished_day": 2, "run_start": 1, "qualified_day": 2}])
    );
    let progress: serde_json::Value = serde_json::from_str(&first.progress()?)?;
    let input: serde_json::Value = serde_json::from_str(&input_with_short_day_five())?;
    assert_eq!(progress["boundaries"], input["plan"]["boundaries"]);

    // The next upload starts on day 6. A note arrives in the last half hour
    // of day 4, which a 24 hour estimate would place after day 4 ended.
    let later = serde_json::json!({
        "now_ms": 6 * DAY - HOUR + 1_000,
        "under_logged_percent": 50,
        "flag_run_days": 2,
        "plan": {"first_day": 1, "boundaries": [
            {"day": 6, "start_ms": 6 * DAY - HOUR, "end_ms": 7 * DAY - HOUR}
        ]}
    })
    .to_string();
    let note = note_on_day_two(5 * DAY - HOUR / 2);
    let replay =
        |boundaries: &serde_json::Value| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
            let saved = serde_json::json!({
                "checkpoint": first.checkpoint()?, "base_day": 2, "replay": null, "boundaries": boundaries
            });
            let mut scan = FlagScan::resume(&saved.to_string(), &later)?;
            scan.apply_page(&page(std::slice::from_ref(&note)))?;
            Ok(serde_json::from_str(&scan.finish(&later)?)?)
        };
    assert_eq!(
        replay(&progress["boundaries"])?,
        serde_json::json!([
            {"finished_day": 3, "run_start": 1, "qualified_day": 2},
            {"finished_day": 4, "run_start": 3, "qualified_day": 4},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    // Without them, the old run is judged through day 4 and hides the new one.
    assert_eq!(
        replay(&serde_json::Value::Null)?,
        serde_json::json!([
            {"finished_day": 4, "run_start": 1, "qualified_day": 2},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    Ok(())
}

#[test]
fn a_restart_after_a_settings_change_keeps_the_day_ends_it_judges_again()
-> Result<(), Box<dyn std::error::Error>> {
    const HOUR: i64 = 3_600_000;
    let empty = r#"{"checkpoint":null,"base_day":null,"replay":null}"#;
    let mut first = FlagScan::resume(empty, &input_with_short_day_five())?;
    first.apply_page(&page(&daily_deed()))?;
    first.finish(&input_with_short_day_five())?;
    let progress: serde_json::Value = serde_json::from_str(&first.progress()?)?;
    let settled = serde_json::json!({
        "checkpoint": first.checkpoint()?, "base_day": 2, "replay": null,
        "boundaries": progress["boundaries"]
    });

    // A note lands in the last half hour of day 4, then a later change
    // after day 4 ends. The scan pauses having judged through day 4.
    let mut on_day_five: serde_json::Value = serde_json::from_str(&input_with_short_day_five())?;
    on_day_five["now_ms"] = (5 * DAY + 1_000).into();
    let on_day_five = on_day_five.to_string();
    let note = note_on_day_two(5 * DAY - HOUR / 2);
    let mut language = language_on_day_six();
    (language.1, language.2) = (4, 5 * DAY + 500);
    let mut paused = FlagScan::resume(&settled.to_string(), &on_day_five)?;
    paused.apply_page(&page(&[note.clone(), language.clone()]))?;
    let progress: serde_json::Value = serde_json::from_str(&paused.progress()?)?;
    assert_eq!(progress["replay"]["through"], 4);
    let saved = serde_json::json!({
        "checkpoint": paused.checkpoint()?, "base_day": 2, "replay": progress["replay"],
        "boundaries": progress["boundaries"]
    });

    // The threshold changes and the next upload starts on day 6, so the
    // restart judges days 3 and 4 again from the kept day ends.
    let later = serde_json::json!({
        "now_ms": 6 * DAY - HOUR + 1_000,
        "under_logged_percent": 60,
        "flag_run_days": 2,
        "plan": {"first_day": 1, "boundaries": [
            {"day": 6, "start_ms": 6 * DAY - HOUR, "end_ms": 7 * DAY - HOUR}
        ]}
    })
    .to_string();
    let mut restarted = FlagScan::resume(&saved.to_string(), &later)?;
    assert_eq!(restarted.cursor(), "0");
    let mut rows = daily_deed();
    rows.extend([note, language]);
    restarted.apply_page(&page(&rows))?;
    let steps: serde_json::Value = serde_json::from_str(&restarted.finish(&later)?)?;
    assert_eq!(
        steps,
        serde_json::json!([
            {"finished_day": 3, "run_start": 1, "qualified_day": 2},
            {"finished_day": 4, "run_start": 3, "qualified_day": 4},
            {"finished_day": 5, "run_start": 3, "qualified_day": 4}
        ])
    );
    Ok(())
}

#[test]
fn stored_day_ends_stay_under_the_server_limit() -> Result<(), Box<dyn std::error::Error>> {
    let rows = |from: i64, count: i64| -> Vec<serde_json::Value> {
        (from..from + count)
            .map(|day| serde_json::json!({"day": day, "start_ms": day * DAY, "end_ms": (day + 1) * DAY}))
            .collect()
    };
    let saved = serde_json::json!({
        "checkpoint": null, "base_day": null, "replay": null, "boundaries": rows(1, 300)
    });
    let input = serde_json::json!({
        "now_ms": 400 * DAY, "under_logged_percent": 50, "flag_run_days": 2,
        "plan": {"first_day": 1, "boundaries": rows(400, 366)}
    });
    let scan = FlagScan::resume(&saved.to_string(), &input.to_string())?;
    let progress: serde_json::Value = serde_json::from_str(&scan.progress()?)?;
    let kept = progress["boundaries"].as_array().ok_or("no day ends")?;
    assert_eq!(kept.len(), 450);
    assert_eq!(kept.last(), rows(765, 1).first());
    Ok(())
}

#[test]
fn a_checkpoint_that_cannot_be_restored_is_reported_and_replays_from_the_start()
-> Result<(), Box<dyn std::error::Error>> {
    let saved = serde_json::json!({"checkpoint": "not a view", "base_day": null, "replay": null})
        .to_string();
    let scan = FlagScan::resume(&saved, &input_on(3))?;
    // The scan starts again from the first change, as before.
    assert_eq!(scan.cursor(), "0");
    assert!(scan.checkpoint_changed());
    assert!(matches!(
        scan.restore_failure(),
        Some(werdy_sync::SyncError::CorruptCheckpoint(
            werdy_sync::CheckpointError::Json(_)
        ))
    ));
    let text = scan
        .restore_error()
        .ok_or("the failed restore was not reported")?;
    assert!(text.starts_with("invalid sync data: "), "{text}");
    Ok(())
}

#[test]
fn a_restored_checkpoint_or_none_reports_no_restore_error() -> Result<(), Box<dyn std::error::Error>>
{
    let scan = FlagScan::resume(&settled_after_day_two()?, &input_on(6))?;
    assert_eq!(scan.cursor(), "2");
    assert!(!scan.checkpoint_changed());
    assert_eq!(scan.restore_error(), None);
    let empty = serde_json::json!({"checkpoint": null, "base_day": null, "replay": null});
    let scan = FlagScan::resume(&empty.to_string(), &input_on(6))?;
    assert_eq!(scan.restore_error(), None);
    assert!(FlagScan::new()?.restore_failure().is_none());
    Ok(())
}

/// The worker gets the same text it got when every error was a string.
#[test]
fn typed_errors_keep_the_text_the_worker_saw() -> Result<(), Box<dyn std::error::Error>> {
    let saved = settled_after_day_two()?;
    let bad_checkpoint = FlagScan::resume("{", &input_on(6)).err();
    assert_eq!(bad_checkpoint, Some(FlagScanError::InvalidCheckpoint));
    assert_eq!(
        FlagScanError::InvalidCheckpoint.to_string(),
        "invalid flag checkpoint"
    );
    let bad_input = FlagScan::resume(&saved, "{").err();
    assert_eq!(bad_input, Some(FlagScanError::InvalidInput));
    assert_eq!(
        FlagScanError::InvalidInput.to_string(),
        "invalid flag scan input"
    );
    let mut scan = FlagScan::new()?;
    assert_eq!(scan.apply_page("{"), Err(FlagScanError::InvalidPage));
    assert_eq!(
        FlagScanError::InvalidPage.to_string(),
        "invalid flag stream page"
    );
    let no_run = serde_json::json!({
        "now_ms": 0, "under_logged_percent": 50, "flag_run_days": 0, "plan": null
    });
    let core = scan.assess(&no_run.to_string()).err();
    assert_eq!(
        core,
        Some(FlagScanError::Core(werdy_core::Error::InvalidFlagRun))
    );
    assert_eq!(
        FlagScanError::Core(werdy_core::Error::InvalidFlagRun).to_string(),
        werdy_core::Error::InvalidFlagRun.to_string()
    );
    for (error, text) in [
        (FlagScanError::InvalidChangeTime, "invalid change time"),
        (
            FlagScanError::EncodeProgress,
            "could not encode the flag progress",
        ),
        (
            FlagScanError::EncodeAssessment,
            "could not encode the flag assessment",
        ),
        (
            FlagScanError::EncodeSteps,
            "could not encode the flag steps",
        ),
        (
            FlagScanError::Sync(werdy_sync::SyncError::Exhausted),
            "sync counter exhausted",
        ),
    ] {
        assert_eq!(error.to_string(), text);
    }
    Ok(())
}

#[test]
fn a_page_that_fails_after_judging_days_leaves_the_scan_as_it_was()
-> Result<(), Box<dyn std::error::Error>> {
    let saved = settled_after_day_two()?;
    let mut scan = FlagScan::resume(&saved, &input_on(6))?;
    let (cursor, checkpoint, progress, finish) = (
        scan.cursor(),
        scan.checkpoint()?,
        scan.progress()?,
        scan.finish(&input_on(6))?,
    );
    // The note is read and days 3 to 5 are judged before the last row
    // arrives. That row fails while projecting: its rule starts before the
    // deed was created.
    let deed = serde_json::json!({"install": "phone", "sequence": 1});
    let early_rule = serde_json::json!({"Rule": {"id": deed, "from_day": 0, "rule": {
        "schedule": "every_day", "target": null, "category": "other", "slot": "any_time"
    }}});
    let bad = page(&[
        note_on_day_two(3 * DAY + 40_000_000),
        (early_rule, 4, 6 * DAY + 500),
    ]);
    assert!(scan.apply_page(&bad).is_err());
    assert_eq!(scan.cursor(), cursor);
    assert_eq!(scan.checkpoint()?, checkpoint);
    assert_eq!(scan.progress()?, progress);
    assert_eq!(scan.finish(&input_on(6))?, finish);
    assert!(!scan.checkpoint_changed());

    // The same scan still reads a good page afterwards.
    scan.apply_page(&page(&[note_on_day_two(6 * DAY + 500)]))?;
    assert_eq!(scan.cursor(), "3");
    Ok(())
}

/// The days a scan after day 2 reads for one daily pages deed with this
/// target, marked with this value on days 1 and 2 when there is one.
fn scan_pages_deed(
    target: serde_json::Value,
    mark: Option<serde_json::Value>,
) -> Result<serde_json::Value, Box<dyn std::error::Error>> {
    let id = serde_json::json!({"install": "phone", "sequence": 1});
    let mut rows = daily_deed();
    rows[1].0["Rule"]["rule"]["target"] = target;
    if let Some(mark) = mark {
        for (day, sequence) in [(1, 3), (2, 4)] {
            let entry = serde_json::json!({"mark": mark, "entered_on": day});
            let row = serde_json::json!({"Mark": {"id": id, "day": day, "entry": entry}});
            rows.push((row, sequence, day * DAY));
        }
    }
    let mut scan = FlagScan::new()?;
    scan.apply_page(&page(&rows))?;
    Ok(serde_json::from_str(&scan.finish(&input_on(3))?)?)
}

#[test]
fn a_decimal_count_is_read_as_a_mark() -> Result<(), Box<dyn std::error::Error>> {
    let steps = scan_pages_deed(
        serde_json::json!({"amount": 20, "unit": "pages"}),
        Some(serde_json::json!({"hundredths": 50})),
    )?;

    assert_eq!(
        steps,
        serde_json::json!([{"finished_day": 2, "run_start": null, "qualified_day": null}])
    );
    Ok(())
}

#[test]
fn a_deed_with_a_decimal_target_is_read_and_flags_when_unmarked()
-> Result<(), Box<dyn std::error::Error>> {
    let steps = scan_pages_deed(
        serde_json::json!({"hundredths": 2050, "unit": "pages"}),
        None,
    )?;

    assert_eq!(
        steps,
        serde_json::json!([{"finished_day": 2, "run_start": 1, "qualified_day": 2}])
    );
    Ok(())
}

#[test]
fn quran_logs_and_the_plan_do_not_change_what_is_judged() -> Result<(), Box<dyn std::error::Error>>
{
    let mut rows = daily_deed();
    rows.push((
        serde_json::json!({"QuranLog": {"id": "0000000000000000000000000000000a", "log": {
            "kind": "memorised", "day": 1, "ranges": [[0, 10]],
            "filled": [{"install": "phone", "sequence": 1}], "entered_on": 1
        }}}),
        3,
        DAY,
    ));
    rows.push((
        serde_json::json!({"Setting": {"QuranPlan": {"direction": "from_naas", "new_paused": true}}}),
        4,
        DAY,
    ));
    let mut scan = FlagScan::new()?;

    scan.apply_page(&page(&rows))?;

    assert_eq!(scan.cursor(), "4");
    let steps: serde_json::Value = serde_json::from_str(&scan.finish(&input_on(3))?)?;
    assert_eq!(
        steps,
        serde_json::json!([{"finished_day": 2, "run_start": 1, "qualified_day": 2}])
    );
    Ok(())
}
