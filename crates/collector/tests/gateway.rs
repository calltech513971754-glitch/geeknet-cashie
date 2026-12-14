//! Gateway end-to-end against a loopback mock provider (no network, no paid calls).
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use axum::routing::post;
use axum::Router;
use geeknet_collector::gateway::{gateway_router_for_tests, GatewayStats};
use geeknet_collector::{spawn_writer, Stats};
use geeknet_core::store::{Budget, Filter, Store};
use http_body_util::BodyExt;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tower::ServiceExt;

async fn mock_upstream(seen: Arc<Mutex<Vec<HeaderMap>>>) -> u16 {
    let app = Router::new()
        .route(
            "/v1/messages",
            post(move |h: HeaderMap, body: String| {
                let seen = seen.clone();
                async move {
                    seen.lock().unwrap().push(h);
                    if body.contains("\"stream\":true") {
                        let sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"type\":\"message\",\"id\":\"msg_s\",\"model\":\"claude-sonnet-4-5\",\"usage\":{\"input_tokens\":12,\"output_tokens\":1}}}\n\nevent: message_delta\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":30}}\n\n";
                        ([("content-type", "text/event-stream"), ("request-id", "req_stream")], sse.to_string())
                    } else {
                        ([("content-type", "application/json"), ("request-id", "req_json")], r#"{"type":"message","id":"msg_j","model":"claude-sonnet-4-5","usage":{"input_tokens":100,"output_tokens":20}}"#.to_string())
                    }
                }
            }),
        );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    port
}

async fn call(app: &Router, body: &str, origin: bool) -> (StatusCode, String) {
    let mut b = Request::post("/anthropic/v1/messages").header("content-type", "application/json").header("x-api-key", "sk-ant-test-not-real").header("x-geeknet-project", "demo-proj");
    if origin {
        b = b.header("origin", "https://evil.example");
    }
    let r = app.clone().oneshot(b.body(Body::from(body.to_string())).unwrap()).await.unwrap();
    let s = r.status();
    let bytes = r.into_body().collect().await.unwrap().to_bytes();
    (s, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn meters_json_and_sse_and_enforces_budget_and_kill_switch() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("g.sqlite");
    {
        let s = Store::open(&db).unwrap();
        s.seed_prices().unwrap();
    }
    let seen = Arc::new(Mutex::new(vec![]));
    let port = mock_upstream(seen.clone()).await;
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let gs = Arc::new(GatewayStats::default());
    let app = gateway_router_for_tests(db.clone(), tx, gs.clone(), port).unwrap();

    assert_eq!(call(&app, "{}", true).await.0, StatusCode::FORBIDDEN);

    let (s, body) = call(&app, r#"{"model":"claude-sonnet-4-5","max_tokens":64,"messages":[]}"#, false).await;
    assert_eq!(s, StatusCode::OK, "{body}");
    assert!(body.contains("msg_j"));
    let (s, body) = call(&app, r#"{"model":"claude-sonnet-4-5","max_tokens":64,"stream":true,"messages":[]}"#, false).await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("message_delta"), "stream is passed through unchanged");
    // client key reached upstream, our attribution header did not
    {
        let h = seen.lock().unwrap();
        assert_eq!(h[0].get("x-api-key").unwrap(), "sk-ant-test-not-real");
        assert!(h[0].get("x-geeknet-project").is_none());
    }
    for _ in 0..100 {
        if stats.accepted.load(Ordering::Relaxed) >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let store = Store::open(&db).unwrap();
    let mut rows = store.list_requests(&Filter::default()).unwrap();
    rows.sort_by_key(|r| r.usage.input_total);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].usage.input_total, rows[0].usage.output_total), (Some(12), Some(30)));
    assert_eq!((rows[1].usage.input_total, rows[1].usage.output_total), (Some(100), Some(20)));
    assert_eq!(rows[1].project.as_deref(), Some("demo-proj"));
    assert!(rows[1].cost_amount.is_some(), "priced from the seeded catalog");
    // nothing secret was stored
    let dump = std::fs::read(&db).unwrap();
    assert!(!String::from_utf8_lossy(&dump).contains("sk-ant-test-not-real"));

    // hard budget of ~0 blocks before sending
    store
        .add_budget(&Budget { id: 0, name: "tiny".into(), scope_kind: "provider".into(), scope_value: Some("anthropic".into()), period: "day".into(), limit_amount: "0.000001".into(), currency: "USD".into(), thresholds: vec![100], hard_block: true })
        .unwrap();
    let before = seen.lock().unwrap().len();
    let (s, body) = call(&app, r#"{"model":"claude-sonnet-4-5","max_tokens":64,"messages":[]}"#, false).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert!(body.contains("geeknet_budget_exceeded"));
    assert_eq!(seen.lock().unwrap().len(), before, "blocked request never left the machine");

    store.set_kill_switch(true, "test").unwrap();
    let (s, body) = call(&app, r#"{"model":"claude-sonnet-4-5","max_tokens":1}"#, false).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert!(body.contains("geeknet_kill_switch"));
    assert_eq!(gs.blocked.load(Ordering::Relaxed), 2);
}

#[tokio::test]
async fn subscription_off_blocks_only_its_own_key_before_sending() {
    use geeknet_core::subs::Subscription;
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("g.sqlite");
    let (sub_a, _sub_b) = {
        let s = Store::open(&db).unwrap();
        let a = s.add_account("anthropic", "api", "Key A").unwrap();
        let b = s.add_account("anthropic", "api", "Key B").unwrap();
        s.set_account_key_hash(&a.id, Some("sk-ant-test-not-real")).unwrap();
        s.set_account_key_hash(&b.id, Some("sk-ant-other-key")).unwrap();
        let sa = s.add_subscription(&Subscription { provider: "anthropic".into(), label: "A".into(), ..Default::default() }).unwrap();
        let sb = s.add_subscription(&Subscription { provider: "anthropic".into(), label: "B".into(), ..Default::default() }).unwrap();
        s.link_subscription(&sa.id, "api_account", &a.id).unwrap();
        s.link_subscription(&sb.id, "api_account", &b.id).unwrap();
        s.set_subscription_power(&sa.id, false, "user", None).unwrap();
        (sa.id, sb.id)
    };
    let seen = Arc::new(Mutex::new(vec![]));
    let port = mock_upstream(seen.clone()).await;
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = gateway_router_for_tests(db.clone(), tx, Arc::new(GatewayStats::default()), port).unwrap();
    let (s, body) = call(&app, r#"{"model":"claude-sonnet-4-5","max_tokens":8,"messages":[]}"#, false).await;
    assert_eq!(s, StatusCode::FORBIDDEN);
    assert!(body.contains("geeknet_subscription_off"));
    assert_eq!(seen.lock().unwrap().len(), 0, "nothing left the machine");
    // the other subscription keeps working
    let b = Request::post("/anthropic/v1/messages").header("content-type", "application/json").header("x-api-key", "sk-ant-other-key");
    let r = app.clone().oneshot(b.body(Body::from(r#"{"model":"claude-sonnet-4-5","max_tokens":8,"messages":[]}"#)).unwrap()).await.unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    // ON again: allowed (and nothing restarts by itself)
    Store::open(&db).unwrap().set_subscription_power(&sub_a, true, "user", None).unwrap();
    assert_eq!(call(&app, r#"{"model":"claude-sonnet-4-5","max_tokens":8,"messages":[]}"#, false).await.0, StatusCode::OK);
    let st = Store::open(&db).unwrap().power_state(&sub_a).unwrap();
    assert!(st.last_results.iter().any(|r| r.channel == "gateway" && r.outcome == "blocked_new"));
}
