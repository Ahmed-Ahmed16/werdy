use werdy_flag_scan::FlagScan;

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
        serde_json::json!({"finished_day": 1, "run_start": 0, "run_may_continue": false})
    );
    input["now_ms"] = serde_json::json!(172_799_999);
    let not_yet: serde_json::Value = serde_json::from_str(&scan.assess(&input.to_string())?)?;
    assert_eq!(
        not_yet,
        serde_json::json!({"finished_day": 0, "run_start": null, "run_may_continue": false})
    );
    input["plan"] = serde_json::Value::Null;
    let no_upload: serde_json::Value = serde_json::from_str(&scan.assess(&input.to_string())?)?;
    assert_eq!(
        no_upload,
        serde_json::json!({"finished_day": null, "run_start": null, "run_may_continue": false})
    );
    Ok(())
}
