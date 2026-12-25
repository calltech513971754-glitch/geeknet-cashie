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

    // the writer thread can be slow on a busy CI runner (Windows): wait up to 10 s
    for _ in 0..500 {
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

#[tokio::test]
async fn claude_session_start_hook_sets_project_from_repo_folder() {
    let d = tempfile::tempdir().unwrap();
    let repo = d.path().join("my-repo");
    std::fs::create_dir_all(repo.join(".git")).unwrap();
    std::fs::create_dir_all(repo.join("src").join("deep")).unwrap();
    let db = d.path().join("c.sqlite");
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = router("tok".into(), tx, stats.clone(), "M".into());

    let with_session = sample().replace(r#"{"key":"request_id""#, r#"{"key":"session.id","value":{"stringValue":"s-42"}},{"key":"request_id""#);
    assert_eq!(post(&app, "/v1/logs", Some("tok"), None, with_session).await, StatusCode::OK);
    let hook = serde_json::json!({
        "session_id": "s-42", "hook_event_name": "SessionStart", "source": "startup",
        "cwd": repo.join("src").join("deep").to_string_lossy(), "transcript_path": "/x/y.jsonl"
    })
    .to_string();
    assert_eq!(post(&app, "/hooks/claude", None, None, hook.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&app, "/hooks/claude", Some("tok"), Some("https://evil.example"), hook.clone()).await, StatusCode::FORBIDDEN);
    assert_eq!(post(&app, "/hooks/claude", Some("tok"), None, "{}".into()).await, StatusCode::BAD_REQUEST);
    assert_eq!(post(&app, "/hooks/claude", Some("tok"), None, hook).await, StatusCode::OK);
    for _ in 0..50 {
        if stats.sessions_mapped.load(Ordering::Relaxed) >= 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let s = Store::open(&db).unwrap();
    let rows = s.list_requests(&Filter::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].project.as_deref(), Some("my-repo"));
    // the session start hook starts the conversation's hour-bank timer right away (the old sample
    // telemetry before it is a replay and starts nothing)
    let timers = s.list_conv_timers(10).unwrap();
    assert_eq!(timers.len(), 1);
    assert_eq!((timers[0].session_id.as_str(), timers[0].state.as_str(), timers[0].folder.as_deref()), ("s-42", "running", Some("my-repo")));
}

#[test]
fn project_name_is_folder_name_only() {
    assert_eq!(geeknet_collector::project_from_cwd("relative/path"), None);
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("plain-folder");
    std::fs::create_dir_all(&p).unwrap();
    assert_eq!(geeknet_collector::project_from_cwd(&p.to_string_lossy()).as_deref(), Some("plain-folder"));
}

async fn post_text(app: &axum::Router, path: &str, auth: &str, body: String) -> (StatusCode, String) {
    let b = Request::post(path).header("content-type", "application/json").header("authorization", format!("Bearer {auth}"));
    let r = app.clone().oneshot(b.body(Body::from(body)).unwrap()).await.unwrap();
    let s = r.status();
    let bytes = r.into_body().collect().await.unwrap().to_bytes();
    (s, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn statusline_reports_plan_windows_names_and_account_labels() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = router("tok".into(), tx, stats.clone(), "M".into());

    // telemetry ties session s-9 to account acct-9 and carries the sign-in e-mail
    let tele = sample().replace(
        r#"{"key":"request_id""#,
        r#"{"key":"session.id","value":{"stringValue":"s-9"}},{"key":"user.account_uuid","value":{"stringValue":"acct-9"}},{"key":"user.email","value":{"stringValue":"me@example.com"}},{"key":"request_id""#,
    )
    .replace("1765437000000000000", &(chrono::Utc::now().timestamp() * 1_000_000_000).to_string());
    assert_eq!(post(&app, "/v1/logs", Some("tok"), None, tele).await, StatusCode::OK);
    for _ in 0..100 {
        if stats.accepted.load(Ordering::Relaxed) >= 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let reset = chrono::Utc::now().timestamp() + 3600;
    let sl = serde_json::json!({
        "session_id": "s-9", "session_name": "בדיקת מכסה", "cwd": "/private/dir",
        "rate_limits": {"five_hour": {"used_percentage": 12.0, "resets_at": reset}}
    })
    .to_string();
    assert_eq!(post(&app, "/hooks/claude/statusline", None, None, sl.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(post(&app, "/hooks/claude/statusline", Some("tok"), Some("https://evil.example"), sl.clone()).await, StatusCode::FORBIDDEN);
    assert_eq!(post(&app, "/hooks/claude/statusline", Some("tok"), None, "{}".into()).await, StatusCode::BAD_REQUEST);
    let (code, text) = post_text(&app, "/hooks/claude/statusline", "tok", sl).await;
    assert_eq!(code, StatusCode::OK);
    assert!(text.starts_with("GeekNet | 5h 12%"), "{text}");

    let mut usage = vec![];
    for _ in 0..100 {
        let s = Store::open(&db).unwrap();
        usage = s.plan_usage(chrono::Utc::now()).unwrap();
        if usage.first().is_some_and(|u| u.account_label.is_some() && u.windows.first().is_some_and(|w| w.tokens_in_window.is_some())) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0].account_id.as_deref(), Some("acct-9"));
    assert_eq!(usage[0].account_label.as_deref(), Some("me@example.com"));
    assert_eq!(usage[0].windows[0].used_percentage, Some(12.0));
    assert_eq!(usage[0].windows[0].tokens_in_window, Some(7));
    let s = Store::open(&db).unwrap();
    assert_eq!(s.session_name("s-9").unwrap().as_deref(), Some("בדיקת מכסה"));

    // user switched conversation names off: a new session's name is not stored
    s.set_setting(geeknet_collector::SETTING_SESSION_NAMES, "0").unwrap();
    let sl2 = serde_json::json!({"session_id": "s-10", "session_name": "סודי"}).to_string();
    assert_eq!(post_text(&app, "/hooks/claude/statusline", "tok", sl2).await.0, StatusCode::OK);
    for _ in 0..100 {
        if s.session_known("s-10").unwrap() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(s.session_name("s-10").unwrap(), None);
}

/// Runs the real relay script against a real collector on loopback: `sh` + curl always (Unix),
/// and the PowerShell script too when `GEEKNET_PWSH` points at a pwsh/powershell binary.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn statusline_relay_scripts_end_to_end() {
    use geeknet_collector::claude_settings::{statusline_script, statusline_script_path, write_statusline_script};
    use std::io::Write;
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    let mut h = geeknet_collector::start(db.clone(), "tok-e2e".into(), 0, "m".into(), None).await.unwrap();
    let port = h.addr.port();
    let mut shells: Vec<(bool, String)> = vec![(false, "sh".into())];
    if let Ok(p) = std::env::var("GEEKNET_PWSH") {
        shells.push((true, p));
    }
    for (i, (win, shell)) in shells.into_iter().enumerate() {
        let script = statusline_script_path(&d.path().join("settings.json"), win);
        write_statusline_script(&script, &statusline_script(port, "tok-e2e", win)).unwrap();
        let sid = format!("e2e-{i}");
        let input = serde_json::json!({"session_id": sid, "session_name": "שיחה בעברית", "rate_limits": {"five_hour": {"used_percentage": 42, "resets_at": chrono::Utc::now().timestamp() + 600}}}).to_string();
        let out = tokio::task::spawn_blocking(move || {
            let mut cmd = if win { let mut c = std::process::Command::new(shell); c.args(["-NoProfile", "-File"]); c } else { std::process::Command::new(shell) };
            let mut child = cmd.arg(&script).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
            child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
            child.wait_with_output().unwrap()
        })
        .await
        .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(text.contains("GeekNet | 5h 42%"), "shell {i}: {text}");
        let mut name = None;
        for _ in 0..100 {
            name = Store::open(&db).unwrap().session_name(&sid).unwrap();
            if name.is_some() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert_eq!(name.as_deref(), Some("שיחה בעברית"), "UTF-8 must survive the relay");
    }
    h.shutdown();
    // collector gone: the script still prints something and exits quickly
    let script = statusline_script_path(&d.path().join("settings.json"), false);
    let out = std::process::Command::new("sh").arg(&script).stdin(std::process::Stdio::null()).output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains("app not running"));
}

/// Browser extension → native host → real loopback collector: one sent Grok message is stored as one
/// xAI request with unknown tokens; the same message id sent again is not counted twice.
#[tokio::test(flavor = "multi_thread")]
async fn browser_message_reaches_collector_once_with_unknown_tokens() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    let mut h = geeknet_collector::start(db.clone(), "tok-ext".into(), 0, "m".into(), None).await.unwrap();
    let port = h.addr.port();
    let msg = serde_json::json!({"kind": "browser_message", "id": "11111111-2222-3333", "host": "grok.com", "model_displayed": "Grok 4"});
    for _ in 0..2 {
        let m = msg.clone();
        let r = tokio::task::spawn_blocking(move || geeknet_collector::native::handle_message(&m, Some("tok-ext"), "PC", port)).await.unwrap();
        assert_eq!(r["ok"], true, "{r}");
    }
    // open the database only after the writer thread has created it (no race with its migration)
    for _ in 0..200 {
        if h.stats.accepted.load(Ordering::Relaxed) >= 1 && h.stats.duplicates.load(Ordering::Relaxed) >= 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let rows = Store::open(&db).unwrap().list_requests(&Filter::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].provider.as_deref(), Some("xai"));
    assert_eq!(rows[0].model_displayed.as_deref(), Some("Grok 4"));
    assert_eq!(rows[0].usage.input_total, None);
    let s = Store::open(&db).unwrap().summary("2000-01-01").unwrap();
    let x = s.by_provider.iter().find(|p| p.provider == "xai").unwrap();
    assert_eq!((x.requests, x.tokens_known, x.requests_without_tokens), (1, None, 1));
    h.shutdown();
}

/// Grok Build sends OTLP protobuf to `/grok/<key>/v1/logs` (it cannot send collector headers).
#[tokio::test]
async fn grok_build_protobuf_logs_need_the_derived_key_and_count_tokens() {
    use geeknet_collector::otlp_proto::tests::{kv_int, kv_str, request};
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("t.sqlite");
    let stats = std::sync::Arc::new(geeknet_collector::Stats::default());
    let tx = geeknet_collector::spawn_writer(db.clone(), stats.clone(), None);
    let app = geeknet_collector::router("tok".into(), tx, stats.clone(), "pc".into());
    let body = request(
        &[kv_str("service.name", "grok-cli")],
        1_797_163_200_000_000_000,
        &[
            kv_str("event.name", "grok_code.api_request"),
            kv_str("model", "grok-4.7"),
            kv_str("session.id", "s-1"),
            kv_str("user.email", "secret@example.com"),
            kv_int("input_tokens", 1000),
            kv_int("cache_read_tokens", 800),
            kv_int("output_tokens", 50),
            kv_int("reasoning_tokens", 20),
            kv_int("duration_ms", 900),
        ],
        None,
    );
    let send = |path: String, origin: bool, body: Vec<u8>| {
        let app = app.clone();
        async move {
            let mut req = axum::http::Request::post(path).header("content-type", "application/x-protobuf");
            if origin {
                req = req.header("origin", "https://evil.example");
            }
            app.oneshot(req.body(axum::body::Body::from(body)).unwrap()).await.unwrap().status()
        }
    };
    let key = geeknet_collector::grok_settings::path_key("tok");
    assert_eq!(send("/grok/wrong/v1/logs".into(), false, body.clone()).await, StatusCode::UNAUTHORIZED);
    assert_eq!(send("/grok/tok/v1/logs".into(), false, body.clone()).await, StatusCode::UNAUTHORIZED, "the collector token itself is not the key");
    assert_eq!(send(format!("/grok/{key}/v1/logs"), true, body.clone()).await, StatusCode::FORBIDDEN);
    assert_eq!(send(format!("/grok/{key}/v1/logs"), false, vec![0xff; 20]).await, StatusCode::BAD_REQUEST);
    assert_eq!(send(format!("/grok/{key}/v1/logs"), false, body.clone()).await, StatusCode::OK);
    assert_eq!(send(format!("/grok/{key}/v1/logs"), false, body.clone()).await, StatusCode::OK, "replay");
    assert_eq!(send(format!("/grok/{key}/v1/metrics"), false, vec![]).await, StatusCode::OK);
    // the key opens nothing else
    assert_eq!(post(&app, "/v1/logs", Some(&key), None, sample()).await, StatusCode::UNAUTHORIZED);
    for _ in 0..100 {
        if stats.accepted.load(std::sync::atomic::Ordering::Relaxed) >= 1 && stats.duplicates.load(std::sync::atomic::Ordering::Relaxed) >= 1 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let s = geeknet_core::store::Store::open(&db).unwrap();
    let rows = s.list_requests(&Filter::default()).unwrap();
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!(r.provider.as_deref(), Some("xai"));
    assert_eq!(r.model_reported.as_deref(), Some("grok-4.7"));
    assert_eq!(r.usage.input_total, Some(1000));
    assert_eq!(r.usage.cache_read, Some(800));
    assert_eq!(r.usage.output_total, Some(70));
    assert!(!format!("{r:?}").contains("secret@example.com"));
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_gate_hook_blocks_prompts_of_an_off_subscription_only() {
    use geeknet_core::model::Observation;
    use geeknet_core::subs::Subscription;
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    {
        let mut s = Store::open(&db).unwrap();
        let a = s.add_subscription(&Subscription { provider: "anthropic".into(), label: "A".into(), ..Default::default() }).unwrap();
        let b = s.add_subscription(&Subscription { provider: "anthropic".into(), label: "B".into(), ..Default::default() }).unwrap();
        s.link_subscription(&a.id, "account_id", "acc-a").unwrap();
        s.link_subscription(&b.id, "account_id", "acc-b").unwrap();
        for (i, (sess, acc)) in [("sess-a", "acc-a"), ("sess-b", "acc-b")].iter().enumerate() {
            s.ingest(&Observation { source: "t".into(), source_event_id: i.to_string(), provider: Some("anthropic".into()), session_id: Some(sess.to_string()), account_id: Some(acc.to_string()), ..Default::default() }).unwrap();
        }
        s.set_subscription_power(&a.id, false, "user", None).unwrap();
    }
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = router("tok".into(), tx, stats, "BOX".into());
    let ask = |sid: &str, ev: &str| format!(r#"{{"session_id":"{sid}","hook_event_name":"{ev}","prompt":"ignored"}}"#);
    assert_eq!(post(&app, "/hooks/claude/gate", None, None, ask("sess-a", "UserPromptSubmit")).await, StatusCode::UNAUTHORIZED);
    let (s, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("sess-a", "UserPromptSubmit")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(body.contains("\"decision\":\"block\""), "{body}");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("sess-a", "PreToolUse")).await;
    assert!(body.contains("\"permissionDecision\":\"deny\""), "{body}");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("sess-b", "UserPromptSubmit")).await;
    assert_eq!(body, "{}");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("sess-unknown", "UserPromptSubmit")).await;
    assert_eq!(body, "{}", "unknown session is not guessed while another Claude subscription is ON");
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_gate_hook_stops_pauses_and_closes_one_conversation() {
    use geeknet_core::session_ctl::SessionCtl;
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = router("tok".into(), tx, stats, "BOX".into());
    let ask = |sid: &str, ev: &str| format!(r#"{{"session_id":"{sid}","hook_event_name":"{ev}"}}"#);
    // the app writes the control through its own connection to the same file
    let s = Store::open(&db).unwrap();
    s.set_session_ctl("s-pause", Some(SessionCtl::Pause), "user").unwrap();
    s.set_session_ctl("s-stop", Some(SessionCtl::Stop), "user").unwrap();
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("s-pause", "UserPromptSubmit")).await;
    assert!(body.contains("\"decision\":\"block\"") && body.contains("paused"), "{body}");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("s-pause", "PreToolUse")).await;
    assert!(body.contains("\"continue\":false") && body.contains("\"permissionDecision\":\"deny\""), "{body}");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("s-stop", "UserPromptSubmit")).await;
    assert_eq!(body, "{}", "stop now never blocks a new prompt");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("s-stop", "PreToolUse")).await;
    assert!(body.contains("\"continue\":false"), "{body}");
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("s-stop", "PreToolUse")).await;
    assert_eq!(body, "{}", "stop now ends one turn only");
    s.set_session_ctl("s-pause", None, "user").unwrap();
    let (_, body) = post_text(&app, "/hooks/claude/gate", "tok", ask("s-pause", "PreToolUse")).await;
    assert_eq!(body, "{}", "resumed");
}

#[tokio::test]
async fn first_prompt_names_an_unnamed_conversation_redacted_and_only_once() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("c.sqlite");
    Store::open(&db).unwrap();
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db.clone(), stats.clone(), None);
    let app = router("tok".into(), tx, stats, "BOX".into());
    let body = |p: &str| format!(r#"{{"session_id":"sess-new","hook_event_name":"UserPromptSubmit","prompt":"{p}"}}"#);
    let (s, out) = post_text(&app, "/hooks/claude/gate", "tok", body("Fix the export button key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAA please")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(out, "{}");
    post_text(&app, "/hooks/claude/gate", "tok", body("second prompt must not rename")).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let st = Store::open(&db).unwrap();
    let t = st.conversation_title(Some("anthropic"), "sess-new").unwrap().unwrap();
    assert_eq!(t.1, "first_message");
    assert!(t.0.starts_with("Fix the export button"), "{}", t.0);
    assert!(!t.0.contains("sk-ant-api03-AAAA"), "secret leaked into title: {}", t.0);
}

#[test]
fn antigravity_report_becomes_a_subscription_card_with_tokens() {
    use geeknet_collector::{antigravity_cli, record_antigravity};
    let d = tempfile::tempdir().unwrap();
    let mut s = Store::open(&d.path().join("c.sqlite")).unwrap();
    let reset = (chrono::Utc::now() + chrono::Duration::days(2)).to_rfc3339();
    let mk = |i: u64, o: u64| {
        serde_json::json!({"conversation_id": "conv-9", "conversation_title": "Refactor", "email": "me@example.com", "model": {"id": "gemini-3-pro"},
            "context_window": {"total_input_tokens": i, "total_output_tokens": o},
            "quota": {"pro-weekly": {"remaining_fraction": 0.75, "reset_time": reset}}})
    };
    for (i, o) in [(1000, 100), (1000, 100), (1500, 160)] {
        let r = antigravity_cli::parse(&mk(i, o), true, chrono::Utc::now()).unwrap();
        record_antigravity(&mut s, &r, "pc").unwrap();
    }
    let plans = s.plan_usage(chrono::Utc::now()).unwrap();
    let g = plans.iter().find(|p| p.provider == "google").expect("google card");
    assert_eq!(g.account_label.as_deref(), Some("me@example.com"));
    assert_eq!(g.last_session_name.as_deref(), Some("Refactor"));
    assert_eq!(g.windows.len(), 1);
    assert_eq!(g.windows[0].window, "seven_day:pro-weekly");
    assert_eq!(g.windows[0].used_percentage, Some(25.0));
    assert_eq!(g.tokens_7d, 1660, "1100 then +560, the repeated report adds nothing");
    assert_eq!(g.requests_7d, 2);
}
