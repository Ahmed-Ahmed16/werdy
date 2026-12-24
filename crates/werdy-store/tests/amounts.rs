//! Stored records with amounts. A document with whole counts and targets is
//! written back byte for byte, and decimals survive a save and a load.

use werdy_store::{from_json, to_json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// One deed with a page target, and one count on it.
fn document(target: &str, mark: &str) -> String {
    format!(
        concat!(
            r#"{{"schema_version":16,"deed_keys":[],"first_run_complete":true,"#,
            r#""first_run":{{"location_choice":"undecided","step":"","pending_level":null,"#,
            r#""extra_level":null,"extra_ticks":[],"own_deed_ids":[],"setup_deed_ids":[]}},"#,
            r#""chosen_sets":[],"starter_keys":[],"#,
            r#""deeds":[{{"id":1,"first_rule":{{"from_day":20754,"rule":{{"schedule":"every_day","#,
            r#""target":{target},"category":"quran","slot":"any_time"}}}},"#,
            r#""later_rules":[],"archived_from":null,"past_archives":[]}}],"#,
            r#""last_deed_id":1,"deleted_deeds":[],"names":[],"#,
            r#""marks":[{{"deed_id":1,"day":20754,"entry":{{"mark":{mark},"entered_on":20754}},"changed_at":0}}],"#,
            r#""cleared_marks":[],"day_notes":[],"cleared_notes":[],"dismissed_milestones":[],"#,
            r#""last_welcome_day":null,"last_seen_version":null,"#,
            r#""settings":{{"language":"ar","theme":"system","palette":"gold","digits":"western","#,
            r#""calendar":{{"first_offset":1,"later_offsets":[]}},"location":null,"#,
            r#""prayer_method":"egyptian_general_authority","#,
            r#""reminders":{{"slots":{{}},"deeds":{{}},"streak":false}},"show_streak":true}}}}"#
        ),
        target = target,
        mark = mark
    )
}

#[test]
fn whole_counts_and_targets_are_written_back_byte_for_byte() -> TestResult {
    let stored = document(r#"{"amount":20,"unit":"pages"}"#, r#"{"count":7}"#);

    assert_eq!(to_json(&from_json(&stored)?)?, stored);
    Ok(())
}

#[test]
fn a_decimal_count_and_target_survive_a_save_and_a_load() -> TestResult {
    let stored = document(
        r#"{"hundredths":2050,"unit":"pages"}"#,
        r#"{"hundredths":550}"#,
    );

    assert_eq!(to_json(&from_json(&stored)?)?, stored);
    Ok(())
}
