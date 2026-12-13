#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::*;
use crate::{Change, DeedKey};
use werdy_core::{Fraction, Mark, MarkEntry, WerdyDay};

fn backend() -> SupabaseBackend {
    SupabaseBackend::new(
        "https://example.invalid",
        "sb_publishable_test",
        "test_token",
    )
    .unwrap()
}

#[test]
fn boundary_upload_contains_labels_times_and_order_without_location() {
    let rows = [werdy_core::DayBoundary {
        day: WerdyDay::from_unix_days(20_567).unwrap(),
        start_ms: 1_776_992_400_000,
        end_ms: 1_777_078_680_000,
    }];
    let request = backend()
        .request(
            "werdy_day_boundaries_replace_ordered",
            &BoundaryReplacement {
                boundaries: &rows,
                upload_order: 3,
            },
        )
        .unwrap();
    assert_eq!(
        request.url().path(),
        "/rest/v1/rpc/werdy_day_boundaries_replace_ordered"
    );
    let body: serde_json::Value =
        serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"upload_order": 3, "boundaries": [{
            "day": 20_567, "start_ms": 1_776_992_400_000_i64, "end_ms": 1_777_078_680_000_i64
        }]})
    );
}

#[test]
fn pull_response_holds_unreadable_changes() {
    let body = br#"{"changes":[{"pending":{"install":"source","operation":1,
        "change":{"FutureKind":340282366920938463463374607431768211455}},
        "stamp":{"received_at":1000,"sequence":1}}],"cursor":1}"#;
    let batch = parse_response::<Batch>(body).unwrap();
    assert_eq!(batch.cursor, 1);
    assert_eq!(batch.changes.len(), 1);
    assert!(batch.changes[0].accepted().is_none());
    assert!(
        serde_json::to_string(&batch)
            .unwrap()
            .contains("340282366920938463463374607431768211455")
    );
    assert!(parse_response::<PushReceipt>(body).is_err());
}

#[test]
fn watch_response_keeps_unreadable_rows_in_page() {
    let body = br#"{"changes":[{"pending":{"install":"source","operation":1,
        "change":{"FutureKind":{}}},"stamp":{"received_at":1000,"sequence":1}}],
        "cursor":1,"has_more":true}"#;
    let page = parse_response::<crate::WatchPage>(body).unwrap();
    assert!(page.has_more);
    let mut view = crate::WatchView::new().unwrap();
    view.apply(page.batch()).unwrap();
    assert_eq!(view.cursor(), 1);
}

#[test]
fn sql_wire_fixture_matches_rust_request_layout() {
    let sql = include_str!("../../../../supabase/tests/sync.sql");
    let fixture = sql.split("$wire$").nth(1).unwrap();
    let batch: Vec<Pending> = serde_json::from_str(fixture).unwrap();
    let request = backend()
        .request("werdy_sync_push", &PushRequest { batch: &batch })
        .unwrap();
    let body: serde_json::Value =
        serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(
        body["batch"],
        serde_json::from_str::<serde_json::Value>(fixture).unwrap()
    );
}

#[test]
fn rpc_requests_use_correct_routes_arguments_and_refreshed_credentials() {
    let mut backend = backend();
    let pending = Pending {
        install: "phone".to_owned(),
        operation: 7,
        change: Change::ChosenSet {
            key: "prayers".to_owned(),
            chosen: true,
        },
    };
    let request = backend
        .request("werdy_sync_push", &PushRequest { batch: &[pending] })
        .unwrap();
    assert_eq!(
        request.url().as_str(),
        "https://example.invalid/rest/v1/rpc/werdy_sync_push"
    );
    assert_eq!(request.method(), reqwest::Method::POST);
    assert_eq!(request.headers()["apikey"], "sb_publishable_test");
    assert_eq!(request.headers()[AUTHORIZATION], "Bearer test_token");
    assert!(request.headers()[AUTHORIZATION].is_sensitive());
    assert!(request.headers()["apikey"].is_sensitive());
    let body: serde_json::Value =
        serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"batch":[{
            "install":"phone", "operation":7, "change":{"ChosenSet":{"key":"prayers","chosen":true}}
        }]})
    );
    backend.set_access_token("refreshed_token").unwrap();
    assert!(backend.set_access_token("bad\ntoken").is_err());
    let request = backend
        .request("werdy_sync_pull", &PullRequest { after_cursor: 42 })
        .unwrap();
    assert_eq!(request.url().path(), "/rest/v1/rpc/werdy_sync_pull");
    assert_eq!(request.headers()[AUTHORIZATION], "Bearer refreshed_token");
    assert_eq!(
        request.body().unwrap().as_bytes().unwrap(),
        br#"{"after_cursor":42}"#
    );
    let request = backend
        .request("werdy_sync_server_time", &TimeRequest {})
        .unwrap();
    assert_eq!(request.body().unwrap().as_bytes().unwrap(), b"{}");
}

#[test]
fn push_rpc_requests_match_the_server_contract() {
    let backend = backend();
    let subscription = PushSubscription {
        endpoint: "https://push.example.invalid/device".into(),
        p256dh: "public".into(),
        auth: "secret".into(),
    };
    let reminders = [serde_json::json!({
        "id":"slot:fajr", "send_at_ms":1793145600000_i64,
        "title":"werdy", "body":"Fajr deeds are waiting", "topic":"abc"
    })];
    let request = backend
        .request(
            "werdy_push_replace",
            &PushReplace {
                subscription: &subscription,
                reminders: &reminders,
            },
        )
        .unwrap();
    assert_eq!(request.url().path(), "/rest/v1/rpc/werdy_push_replace");
    assert_eq!(request.headers()[AUTHORIZATION], "Bearer test_token");
    let body: serde_json::Value =
        serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"subscription":{
        "endpoint":"https://push.example.invalid/device", "p256dh":"public", "auth":"secret"
    },"reminders":reminders})
    );
    let request = backend
        .request(
            "werdy_push_forget",
            &PushForget {
                endpoint: &subscription.endpoint,
            },
        )
        .unwrap();
    assert_eq!(request.url().path(), "/rest/v1/rpc/werdy_push_forget");
    assert_eq!(
        request.body().unwrap().as_bytes().unwrap(),
        br#"{"endpoint":"https://push.example.invalid/device"}"#
    );
}

#[test]
fn full_width_fraction_serializes_without_value_conversion_or_rounding() {
    let day = WerdyDay::new(2026, 10, 28).unwrap();
    let pending = Pending {
        install: "phone".to_owned(),
        operation: u64::MAX,
        change: Change::Mark {
            id: DeedKey {
                install: "phone".to_owned(),
                sequence: 1,
            },
            day,
            entry: Some(MarkEntry::new(
                Mark::Partial(Fraction::from_ratio(u128::MAX - 1, u128::MAX).unwrap()),
                day,
            )),
        },
    };
    let request = backend()
        .request(
            "werdy_sync_push",
            &PushRequest {
                batch: std::slice::from_ref(&pending),
            },
        )
        .unwrap();
    #[derive(serde::Deserialize)]
    struct Sent {
        batch: Vec<Pending>,
    }
    let sent: Sent = serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(sent.batch, vec![pending.clone()]);
    let row = Accepted {
        pending,
        stamp: crate::Stamp {
            received_at: 1,
            sequence: 1,
        },
    };
    let body = serde_json::to_vec(&Batch::new(vec![row.clone()], 1)).unwrap();
    let pulled: Batch = parse_response(&body).unwrap();
    assert_eq!(pulled.changes[0].accepted(), Some(&row));
}

#[test]
fn canned_rpc_batch_preserves_receipts_tombstones_and_server_stamps() {
    let batch: Batch = parse_response(br#"{
        "cursor":2,"changes":[
          {"pending":{"install":"phone","operation":1,"change":{"Note":{"day":20754,"note":{"text":"ill","credit":"half","entered_on":20754}}}},
           "stamp":{"received_at":1793145600000,"sequence":1}},
          {"pending":{"install":"phone","operation":2,"change":{"Note":{"day":20754,"note":null}}},
           "stamp":{"received_at":1793145600000,"sequence":2}}
        ]}"#).unwrap();
    assert_eq!(batch.cursor, 2);
    assert_eq!(batch.changes[0].stamp().received_at, 1_793_145_600_000);
    assert_eq!(batch.changes[1].stamp().sequence, 2);
    assert!(matches!(
        batch.changes[1].accepted().unwrap().pending.change,
        Change::Note { note: None, .. }
    ));
    assert_eq!(
        parse_response::<u64>(b"1793145600000").unwrap(),
        1_793_145_600_000
    );
}

#[test]
fn malformed_responses_and_http_failures_never_echo_response_secrets() {
    for body in [
        br#"{"cursor":"secret_token","changes":[]}"#.as_slice(),
        br#"{"cursor":1,"changes":[{"pending":{}}]}"#,
        br#"{"cursor":0,"changes":[],"extra":"secret_token"}"#,
        b"not JSON secret_token",
        br#"[{"cursor":0,"changes":[]}]"#,
    ] {
        let error = parse_response::<Batch>(body).unwrap_err();
        assert!(!error.to_string().contains("secret_token"));
    }
    for status in [
        StatusCode::UNAUTHORIZED,
        StatusCode::FORBIDDEN,
        StatusCode::BAD_REQUEST,
        StatusCode::FOUND,
        StatusCode::INTERNAL_SERVER_ERROR,
    ] {
        let error = check_status(status).unwrap_err();
        assert!(error.to_string().contains(status.as_str()));
    }
}

#[test]
fn unsafe_urls_and_invalid_credentials_are_rejected_without_echo() {
    for url in [
        "http://example.invalid",
        "https://secret_token@example.invalid",
        "https://example.invalid/?token=secret_token",
        "https://example.invalid/rest",
        "https://example.invalid/#secret_token",
        "not a URL",
    ] {
        let error = SupabaseBackend::new(url, "sb_publishable_test", "secret_token")
            .err()
            .unwrap();
        assert!(!error.to_string().contains("secret_token"));
    }
    for (key, token) in [
        ("service_role_secret_token", "token"),
        ("sb_publishable_test", ""),
        ("sb_publishable_test", "secret_token\n"),
    ] {
        let error = SupabaseBackend::new("https://example.invalid", key, token)
            .err()
            .unwrap();
        assert!(!error.to_string().contains("secret_token"));
    }
    assert!(SupabaseBackend::new("http://127.0.0.1:54321", "sb_publishable_test", "token").is_ok());
}

#[test]
fn account_delete_posts_empty_body_and_accepts_only_ok() {
    let request = backend().request(DELETE_ACCOUNT, &TimeRequest {}).unwrap();
    assert_eq!(
        request.url().as_str(),
        "https://example.invalid/rest/v1/rpc/werdy_account_delete"
    );
    let body: serde_json::Value =
        serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(body, serde_json::json!({}));
    assert!(deleted(parse_response(br#"{"ok":true}"#).unwrap()).is_ok());
    assert!(deleted(parse_response(br#"{"ok":false}"#).unwrap()).is_err());
    let error = parse_response::<Deleted>(br#"{"ok":true,"token":"JWT"}"#)
        .err()
        .unwrap()
        .to_string();
    assert!(!error.contains("JWT"));
}
#[test]
fn only_send_limit_errors_get_a_specific_error() {
    let limit =
        br#"{"code":"P0001","message":"watch request limit reached","details":null,"hint":null}"#;
    assert_eq!(
        check_rpc_status("werdy_request_send", StatusCode::BAD_REQUEST, limit),
        Err(SyncError::WatchRequestLimit)
    );
    // A request by personal code counts against the same limit.
    assert_eq!(
        check_rpc_status("werdy_code_request", StatusCode::BAD_REQUEST, limit),
        Err(SyncError::WatchRequestLimit)
    );
    for (function, status, body) in [
        (
            "werdy_request_send",
            StatusCode::UNAUTHORIZED,
            limit.as_slice(),
        ),
        (
            "werdy_share_watchers",
            StatusCode::BAD_REQUEST,
            limit.as_slice(),
        ),
        (
            "werdy_request_send",
            StatusCode::BAD_REQUEST,
            br#"{"code":"22023","message":"watch request limit reached"}"#.as_slice(),
        ),
        (
            "werdy_request_send",
            StatusCode::BAD_REQUEST,
            br#"{"code":"P0001","message":"other failure"}"#.as_slice(),
        ),
        (
            "werdy_request_send",
            StatusCode::BAD_REQUEST,
            b"not JSON".as_slice(),
        ),
    ] {
        assert_eq!(
            check_rpc_status(function, status, body),
            Err(SyncError::Http(status.as_u16()))
        );
    }
    assert!(check_rpc_status("werdy_request_send", StatusCode::OK, limit).is_ok());
}

#[test]
fn only_the_exact_push_collision_requests_a_new_install() {
    let collision = br#"{"code":"22023","message":"operation id reused for different change"}"#;
    assert_eq!(
        check_rpc_status("werdy_sync_push", StatusCode::BAD_REQUEST, collision),
        Err(SyncError::OperationReused)
    );
    for (function, status, body) in [
        (
            "werdy_sync_pull",
            StatusCode::BAD_REQUEST,
            collision.as_slice(),
        ),
        ("werdy_sync_push", StatusCode::FORBIDDEN, collision),
        (
            "werdy_sync_push",
            StatusCode::BAD_REQUEST,
            br#"{"code":"22023","message":"invalid batch"}"#,
        ),
        (
            "werdy_sync_push",
            StatusCode::BAD_REQUEST,
            br#"{"code":"P0001","message":"operation id reused for different change"}"#,
        ),
    ] {
        assert_eq!(
            check_rpc_status(function, status, body),
            Err(SyncError::Http(status.as_u16()))
        );
    }
}
#[test]
fn a_locked_deed_gets_its_own_error() {
    let locked = br#"{"code":"42501","message":"deed is locked by a cohort watcher","details":null,"hint":null}"#;
    assert_eq!(
        check_rpc_status("werdy_sync_push", StatusCode::FORBIDDEN, locked),
        Err(SyncError::Locked)
    );
    let other =
        br#"{"code":"42501","message":"cohort installs are reserved","details":null,"hint":null}"#;
    assert_eq!(
        check_rpc_status("werdy_sync_push", StatusCode::FORBIDDEN, other),
        Err(SyncError::Http(403))
    );
    assert_eq!(
        check_rpc_status("werdy_watcher_push", StatusCode::FORBIDDEN, locked),
        Err(SyncError::Http(403))
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[tokio::test(flavor = "current_thread")]
async fn head_check_reads_only_the_signed_in_owners_sequence() {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let owner = "00000000-0000-4000-8000-000000000023";
    let server = std::thread::spawn(move || {
        for body in ["[]", r#"[{"last_sequence":23}]"#] {
            let (mut socket, _) = listener.accept().unwrap();
            let mut headers = BufReader::new(&socket).lines().map(Result::unwrap);
            let line = headers.next().unwrap();
            assert_eq!(
                line,
                format!(
                    "GET /rest/v1/werdy_sync_heads?select=last_sequence&owner=eq.{owner} HTTP/1.1"
                )
            );
            let headers: Vec<_> = headers.take_while(|line| !line.is_empty()).collect();
            assert!(
                headers
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case("authorization: Bearer test_token"))
            );
            assert!(
                headers
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case("apikey: sb_publishable_test"))
            );
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    let client = SupabaseBackend::new(&base, "sb_publishable_test", "test_token").unwrap();
    assert_eq!(client.remote_head(owner).await.unwrap(), 0);
    assert_eq!(client.remote_head(owner).await.unwrap(), 23);
    server.join().unwrap();
}

#[test]
fn support_refusals_are_specific_to_function_status_code_and_message() {
    let member = br#"{"code":"22023","message":"student already belongs to a cohort"}"#;
    let denied = br#"{"code":"42501","message":"cohort access denied"}"#;
    for (function, status, body, message) in [
        (
            "werdy_request_answer",
            StatusCode::BAD_REQUEST,
            member.as_slice(),
            "student already belongs to a cohort",
        ),
        (
            "werdy_request_answer",
            StatusCode::FORBIDDEN,
            denied.as_slice(),
            "cohort access denied",
        ),
        (
            "werdy_code_request",
            StatusCode::FORBIDDEN,
            denied.as_slice(),
            "cohort access denied",
        ),
    ] {
        assert_eq!(
            check_rpc_status(function, status, body)
                .unwrap_err()
                .to_string(),
            message
        );
        assert!(matches!(
            check_rpc_status("werdy_sync_push", status, body),
            Err(SyncError::Http(_))
        ));
    }
    for body in [
        br#"{"code":"22023","message":"invalid answer"}"#.as_slice(),
        br#"{"code":"P0001","message":"student already belongs to a cohort"}"#,
    ] {
        assert!(matches!(
            check_rpc_status("werdy_request_answer", StatusCode::BAD_REQUEST, body),
            Err(SyncError::Http(400))
        ));
    }
}

/// Runs a future that never waits, as the fake page reader here.
fn now<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(output) => output,
        std::task::Poll::Pending => panic!("the fake page reader waited"),
    }
}

fn page_rows(sequences: std::ops::RangeInclusive<u64>) -> Vec<crate::BatchRow> {
    sequences
        .map(|sequence| {
            serde_json::from_value(serde_json::json!({
                "pending": {"install": "pages", "operation": sequence,
                    "change": {"Setting": {"Language": "ar"}}},
                "stamp": {"received_at": 1000, "sequence": sequence}
            }))
            .unwrap()
        })
        .collect()
}

fn page(sequences: std::ops::RangeInclusive<u64>, cursor: u64, has_more: bool) -> PullPage {
    PullPage {
        changes: page_rows(sequences),
        cursor,
        has_more,
    }
}

#[test]
fn pull_pages_join_into_one_batch_through_the_last_cursor() {
    let mut asked = Vec::new();
    let pages = [
        page(1..=3, 3, true),
        page(4..=6, 6, true),
        page(7..=7, 7, false),
    ];
    let mut pages = pages.into_iter();
    let batch = now(join_pages(0, 3, |after| {
        asked.push(after);
        let next = pages.next().unwrap();
        async move { Ok(next) }
    }))
    .unwrap();
    assert_eq!(asked, vec![0, 3, 6]);
    assert_eq!(batch.cursor, 7);
    let sequences: Vec<u64> = batch
        .changes
        .iter()
        .map(|row| row.stamp().sequence)
        .collect();
    assert_eq!(sequences, (1..=7).collect::<Vec<_>>());
}

#[test]
fn an_empty_stream_is_one_empty_page() {
    let batch = now(join_pages(5, 3, |_| async {
        Ok(PullPage {
            changes: Vec::new(),
            cursor: 5,
            has_more: false,
        })
    }))
    .unwrap();
    assert!(batch.changes.is_empty());
    assert_eq!(batch.cursor, 5);
}

#[test]
fn a_page_that_breaks_the_rules_is_refused_not_looped() {
    let bad = [
        // More rows than asked for.
        page(1..=4, 4, false),
        // The cursor moves back.
        PullPage {
            changes: Vec::new(),
            cursor: 1,
            has_more: false,
        },
        // More follow, but the page is empty or the cursor did not move.
        PullPage {
            changes: Vec::new(),
            cursor: 3,
            has_more: true,
        },
        page(1..=2, 2, true),
    ];
    for (at, bad) in bad.into_iter().enumerate() {
        let mut once = Some(bad);
        let result = now(join_pages(2, 3, |_| {
            let next = once.take().expect("asked twice for a refused page");
            async move { Ok(next) }
        }));
        assert_eq!(
            result.err(),
            Some(SyncError::Invalid(ReplyError::SyncPage.into())),
            "case {at}"
        );
    }
}

#[test]
fn a_failed_page_read_returns_its_error_so_pull_can_fall_back() {
    let result = now(join_pages(0, 3, |_| async { Err(SyncError::Http(404)) }));
    assert_eq!(result.err(), Some(SyncError::Http(404)));
}

#[test]
fn the_paged_pull_asks_for_a_cursor_and_a_limit() {
    let request = backend()
        .request(
            "werdy_sync_pull_page",
            &PullPageRequest {
                after_cursor: 5,
                page_limit: PULL_PAGE,
            },
        )
        .unwrap();
    assert_eq!(
        request.url().as_str(),
        "https://example.invalid/rest/v1/rpc/werdy_sync_pull_page"
    );
    let body: serde_json::Value =
        serde_json::from_slice(request.body().unwrap().as_bytes().unwrap()).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"after_cursor": 5, "page_limit": 1000})
    );
    assert!(
        parse_response::<PullPage>(br#"{"changes":[],"cursor":0,"has_more":false,"x":1}"#).is_err()
    );
}

#[test]
fn only_a_missing_paged_call_falls_back_to_the_full_pull() {
    assert!(needs_full_pull(&Err(SyncError::Http(404))));
    for other in [
        Err(SyncError::Http(401)),
        Err(SyncError::Http(500)),
        Err(SyncError::Invalid(ReplyError::SyncPage.into())),
        Ok(Batch {
            changes: Vec::new(),
            cursor: 0,
        }),
    ] {
        assert!(!needs_full_pull(&other), "{other:?}");
    }
}
