use axum::body::Body;
use axum::http::{Request, StatusCode};
use geeknet_collector::{router, spawn_writer, Stats};
use geeknet_core::store::{Filter, Store};
use http_body_util::BodyExt;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tower::ServiceExt;

fn sample() -> String {
    r#"{"resourceLogs":[{"resource":{"attributes":[]},"scopeLogs":[{"logRecords":[
      {"timeUnixNano":"1765437000000000000","attributes":[{"key":"event.name","value":{"stringValue":"api_request"}},
       {"key":"model","value":{"stringValue":"claude-haiku-x"}},{"key":"input_tokens","value":{"intValue":"3"}},
       {"key":"output_tokens","value":{"intValue":"4"}},{"key":"request_id","value":{"stringValue":"req_1"}},
       {"key":"cost_usd","value":{"doubleValue":0.001}}]}]}]}]}"#
        .to_string()
}

async fn post(app: &axum::Router, path: &str, auth: Option<&str>, origin: Option<&str>, body: String) -> StatusCode {
    let mut b = Request::post(path).header("content-type", "application/json");
    if let Some(a) = auth {
        b = b.header("authorization", format!("Bearer {a}"));
    }
    if let Some(o) = origin {
        b = b.header("origin", o);
    }
    let r = app.clone().oneshot(b.body(Body::from(body)).unwrap()).await.unwrap();
    let s = r.status();
    let _ = r.into_body().collect().await;
    s
}

#[tokio::test]
async fn auth_origin_replay_and_ingest() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = router("secret-token".into(), tx, stats.clone(), "TESTBOX".into());

    assert_eq!(post(&app, "/v1/logs", None, None, sample()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&app, "/v1/logs", Some("wrong"), None, sample()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&app, "/v1/logs", Some("secret-token"), Some("https://evil.example"), sample()).await, StatusCode::FORBIDDEN);
    assert_eq!(post(&app, "/ingest/observation", None, None, "{}".into()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&app, "/v1/logs", Some("secret-token"), None, sample()).await, StatusCode::OK);
    // replay of the same export
    assert_eq!(post(&app, "/v1/logs", Some("secret-token"), None, sample()).await, StatusCode::OK);
    assert_eq!(post(&app, "/v1/logs", Some("secret-token"), None, "not json".into()).await, StatusCode::BAD_REQUEST);

    for _ in 0..50 {
        if stats.accepted.load(Ordering::Relaxed) + stats.duplicates.load(Ordering::Relaxed) >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(stats.accepted.load(Ordering::Relaxed), 1);
    assert_eq!(stats.duplicates.load(Ordering::Relaxed), 1);
    assert!(stats.rejected_auth.load(Ordering::Relaxed) >= 4);
    let s = Store::open(&db).unwrap();
    let rows = s.list_requests(&Filter::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].machine.as_deref(), Some("TESTBOX"));
    assert_eq!(rows[0].cost_amount.as_deref(), Some("0.001"));
}

#[tokio::test]
async fn binds_loopback_only() {
    let d = tempfile::tempdir().unwrap();
    let mut h = geeknet_collector::start(d.path().join("x.sqlite"), "t".into(), 0, "m".into(), None).await.unwrap();
    assert!(h.addr.ip().is_loopback());
    h.shutdown();
}
