use geeknet_core::model::{Observation, RunState};
use geeknet_core::pricing::PriceEntry;
use geeknet_core::store::{Budget, CumulativeTracker, Filter, IngestOutcome, PreflightCtx, Store, StoreError};
use geeknet_core::usage::{from_anthropic, from_openai_chat};
use rust_decimal_macros::dec;
use serde_json::json;
use std::sync::{Arc, Barrier};

fn obs(source: &str, ev: &str, rid: Option<&str>) -> Observation {
    Observation {
        source: source.into(),
        source_event_id: ev.into(),
        provider: Some("openai".into()),
        provider_request_id: rid.map(Into::into),
        model_reported: Some("gpt-x".into()),
        usage: from_openai_chat(&json!({"prompt_tokens": 100, "completion_tokens": 10})),
        ..Default::default()
    }
}

fn price() -> PriceEntry {
    PriceEntry {
        provider: "openai".into(),
        model_pattern: "gpt-x".into(),
        effective_from: "2020-01-01".parse().unwrap(),
        currency: "USD".into(),
        input_per_mtok: Some(dec!(1)),
        cache_read_per_mtok: Some(dec!(0.1)),
        cache_write_per_mtok: None,
        output_per_mtok: Some(dec!(4)),
        source: "fixture".into(),
        manual: true,
        min_prompt_tokens: 0,
    }
}

#[test]
fn replay_is_idempotent_and_cross_source_merges_once() {
    let mut s = Store::open_in_memory().unwrap();
    s.upsert_price(&price()).unwrap();
    let a = s.ingest(&obs("gateway", "e1", Some("req_1"))).unwrap();
    assert!(matches!(a, IngestOutcome::New(_)));
    assert_eq!(s.ingest(&obs("gateway", "e1", Some("req_1"))).unwrap(), IngestOutcome::Duplicate);
    // same request seen by telemetry -> merged, not a second request
    assert!(matches!(s.ingest(&obs("telemetry", "t9", Some("req_1"))).unwrap(), IngestOutcome::Merged(_)));
    let rows = s.list_requests(&Filter::default()).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].observation_count, 2);
    let sum = s.summary("2000-01-01").unwrap();
    assert_eq!(sum.requests, 1);
    assert_eq!(sum.tokens_known, Some(110));
    // 100*1/1e6 + 10*4/1e6 = 0.00014
    assert_eq!(sum.cost_known.as_deref(), Some("0.0001"));
    assert_eq!(rows[0].cost_amount.as_deref(), Some("0.00014"));
}

#[test]
fn no_id_means_no_guess_merge_and_unknown_cost_is_not_zero() {
    let mut s = Store::open_in_memory().unwrap();
    s.ingest(&obs("ext", "1", None)).unwrap();
    s.ingest(&obs("ext", "2", None)).unwrap();
    let rows = s.list_requests(&Filter::default()).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|r| r.match_certainty == "unmatched"));
    // no price in catalog -> unknown, not zero
    assert!(rows.iter().all(|r| r.cost_amount.is_none() && r.cost_state == "unknown"));
    let sum = s.summary("2000-01-01").unwrap();
    assert_eq!(sum.cost_known, None);
    assert_eq!(sum.requests_without_cost, 2);
}

#[test]
fn streaming_cumulative_frames_count_once() {
    let mut s = Store::open_in_memory().unwrap();
    for (i, out) in [5u64, 20, 42].iter().enumerate() {
        let mut o = obs("gateway", &format!("frame{i}"), Some("req_stream"));
        o.usage = from_openai_chat(&json!({"prompt_tokens": 100, "completion_tokens": out}));
        s.ingest(&o).unwrap();
    }
    let sum = s.summary("2000-01-01").unwrap();
    assert_eq!(sum.requests, 1);
    assert_eq!(sum.tokens_known, Some(142));
}

#[test]
fn claude_code_source_cost_is_estimate_and_not_summed() {
    let mut s = Store::open_in_memory().unwrap();
    let mut o = Observation {
        source: "claude_code_otel".into(),
        source_event_id: "a".into(),
        provider: Some("anthropic".into()),
        provider_request_id: Some("req_cc".into()),
        model_reported: Some("claude-sonnet-x".into()),
        usage: from_anthropic(&json!({"input_tokens": 10, "cache_read_input_tokens": 90, "output_tokens": 5})),
        source_cost_usd: Some("0.0123".into()),
        ..Default::default()
    };
    s.ingest(&o).unwrap();
    o.source_event_id = "b".into();
    s.ingest(&o).unwrap();
    let r = &s.list_requests(&Filter::default()).unwrap()[0];
    assert_eq!(r.cost_amount.as_deref(), Some("0.0123"));
    assert_eq!(r.cost_state, "estimate");
    assert_eq!(r.usage.input_total, Some(100));
}

#[test]
fn reconciliation_compares_not_adds() {
    let mut s = Store::open_in_memory().unwrap();
    s.upsert_price(&price()).unwrap();
    s.ingest(&obs("g", "1", Some("r1"))).unwrap();
    s.import_billing("openai", None, "2000-01-01", "2999-01-01", dec!(1.5), "USD", "org_costs").unwrap();
    assert!(!s.import_billing("openai", None, "2000-01-01", "2999-01-01", dec!(1.5), "USD", "org_costs").unwrap());
    let r = s.reconcile("openai", "2000-01-01", "2999-01-01").unwrap();
    assert_eq!(r["billed"], "1.5");
    assert_eq!(r["estimated_from_requests"], "0.00014");
    // dashboard total is not inflated by billing records
    assert_eq!(s.summary("2000-01-01").unwrap().requests, 1);
}

#[test]
fn concurrent_reservations_cannot_overspend() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db.sqlite");
    let s = Store::open(&path).unwrap();
    let id = s
        .add_budget(&Budget { id: 0, name: "daily".into(), scope_kind: "all".into(), scope_value: None, period: "day".into(), limit_amount: "10".into(), currency: "USD".into(), thresholds: vec![50, 80, 100], hard_block: true })
        .unwrap();
    drop(s);
    let n = 16;
    let barrier = Arc::new(Barrier::new(n));
    let handles: Vec<_> = (0..n)
        .map(|i| {
            let p = path.clone();
            let b = barrier.clone();
            std::thread::spawn(move || {
                let mut s = Store::open(&p).unwrap();
                b.wait();
                s.reserve(id, &format!("r{i}"), dec!(1)).is_ok()
            })
        })
        .collect();
    let ok = handles.into_iter().map(|h| h.join().unwrap()).filter(|x| *x).count();
    assert_eq!(ok, 10, "exactly the budget's worth of reservations should pass");
    let s = Store::open(&path).unwrap();
    let st = &s.budget_status().unwrap()[0];
    assert_eq!(st.reserved, "10");
    assert_eq!(st.crossed_thresholds, vec![50, 80, 100]);
    assert!(s.audit_log(100).unwrap().iter().any(|a| a.action == "budget_block"));
}

#[test]
fn soft_budget_never_blocks_by_default_and_kill_switch_blocks() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s
        .add_budget(&Budget { id: 0, name: "m".into(), scope_kind: "provider".into(), scope_value: Some("openai".into()), period: "month".into(), limit_amount: "1".into(), currency: "USD".into(), thresholds: vec![50], hard_block: false })
        .unwrap();
    assert!(s.reserve(id, "a", dec!(5)).is_ok());
    s.set_kill_switch(true, "user").unwrap();
    assert!(matches!(s.reserve(id, "b", dec!(1)), Err(StoreError::KillSwitch)));
    assert!(matches!(s.create_run("x", "l", None, None, "cmd", None), Err(StoreError::KillSwitch)));
}

#[test]
fn run_state_machine_and_restart_recovery() {
    let s = Store::open_in_memory().unwrap();
    s.create_run("r1", "claude code", Some("anthropic"), Some("p"), "claude --key sk-ant-api03-AAAAAAAAAAAAAAAAA", Some(42)).unwrap();
    assert!(!s.list_runs().unwrap()[0].command.contains("sk-ant-api03"));
    s.transition_run("r1", RunState::StopRequested, "user").unwrap();
    s.transition_run("r1", RunState::CancelledLocally, "system").unwrap();
    assert!(s.transition_run("r1", RunState::Running, "system").is_err(), "a stopped run must not be restarted");
    s.create_run("r2", "x", None, None, "y", None).unwrap();
    assert_eq!(s.recover_after_restart().unwrap(), 1);
    assert_eq!(s.list_runs().unwrap().iter().find(|r| r.id == "r2").unwrap().state, "unknown");
}

#[test]
fn accounts_start_unverified() {
    let s = Store::open_in_memory().unwrap();
    let a = s.add_account("xai", "api", "Grok work").unwrap();
    assert_eq!(a.status, "unverified");
    assert!(s.add_account("nope", "api", "x").is_err());
    assert!(s.set_account_status(&a.id, "great", "").is_err());
    s.set_account_status(&a.id, "missing_permission", "401 from Bearer sk-proj-ABCDEFGHIJKLMNOPQRSTUV").unwrap();
    let a = s.get_account(&a.id).unwrap().unwrap();
    assert!(!a.last_check_detail.unwrap().contains("ABCDEFGHIJ"));
}

#[test]
fn backup_restore_and_downgrade_guard() {
    let dir = tempfile::tempdir().unwrap();
    let mut s = Store::open(&dir.path().join("a.sqlite")).unwrap();
    s.ingest(&obs("g", "1", Some("r1"))).unwrap();
    let bk = dir.path().join("backup.sqlite");
    s.backup_to(&bk).unwrap();
    assert!(s.backup_to(&bk).is_err(), "never overwrite a backup");
    let r = Store::open(&bk).unwrap();
    assert_eq!(r.list_requests(&Filter::default()).unwrap().len(), 1);
    assert!(r.integrity_ok().unwrap());
    // simulate a DB from a newer app version
    drop(r);
    let c = rusqlite::Connection::open(&bk).unwrap();
    c.pragma_update(None, "user_version", 999).unwrap();
    drop(c);
    assert!(Store::open(&bk).is_err());
}

#[test]
fn cumulative_counter_reset_and_replay() {
    let mut t = CumulativeTracker::default();
    assert_eq!(t.delta("s", 10), 10);
    assert_eq!(t.delta("s", 25), 15);
    assert_eq!(t.delta("s", 25), 0); // replay
    assert_eq!(t.delta("s", 4), 4); // reset after restart
}

#[test]
fn ten_thousand_records_query_fast() {
    let mut s = Store::open_in_memory().unwrap();
    let t0 = std::time::Instant::now();
    for i in 0..10_000 {
        s.ingest(&obs("load", &i.to_string(), Some(&format!("r{i}")))).unwrap();
    }
    let ingest = t0.elapsed();
    let t1 = std::time::Instant::now();
    let page = s.list_requests(&Filter { limit: Some(100), offset: Some(5000), ..Default::default() }).unwrap();
    let sum = s.summary("2000-01-01").unwrap();
    let q = t1.elapsed();
    assert_eq!(page.len(), 100);
    assert_eq!(sum.requests, 10_000);
    eprintln!("PERF ingest_10k={:?} page+summary={:?}", ingest, q);
    assert!(q.as_millis() < 2000);
}

#[test]
fn session_project_backfills_past_and_future_requests() {
    let mut s = Store::open_in_memory().unwrap();
    let mut a = obs("claude_code", "e1", Some("r1"));
    a.session_id = Some("sess-1".into());
    s.ingest(&a).unwrap();
    // the hook arrives after the first request
    assert_eq!(s.set_session_project("sess-1", "my-app", "claude_hook").unwrap(), 1);
    let mut b = obs("claude_code", "e2", Some("r2"));
    b.session_id = Some("sess-1".into());
    s.ingest(&b).unwrap();
    // an explicit project wins over the session's
    let mut c = obs("claude_code", "e3", Some("r3"));
    c.session_id = Some("sess-1".into());
    c.project = Some("explicit".into());
    s.ingest(&c).unwrap();
    let rows = s.list_requests(&Filter::default()).unwrap();
    let mut projects: Vec<_> = rows.iter().map(|r| r.project.clone().unwrap()).collect();
    projects.sort();
    assert_eq!(projects, vec!["explicit", "my-app", "my-app"]);
    assert!(s.set_session_project("", "x", "t").is_err());
    assert_eq!(s.session_project("sess-1").unwrap().as_deref(), Some("my-app"));
}

#[test]
fn gateway_preflight_is_all_or_nothing_across_budgets() {
    let mut s = Store::open_in_memory().unwrap();
    let b = |name: &str, kind: &str, val: Option<&str>, limit: &str, hard: bool| Budget {
        id: 0,
        name: name.into(),
        scope_kind: kind.into(),
        scope_value: val.map(Into::into),
        period: "day".into(),
        limit_amount: limit.into(),
        currency: "USD".into(),
        thresholds: vec![100],
        hard_block: hard,
    };
    let all = s.add_budget(&b("all", "all", None, "10", true)).unwrap();
    s.add_budget(&b("openai", "provider", Some("openai"), "1", true)).unwrap();
    s.add_budget(&b("soft", "provider", Some("openai"), "0.01", false)).unwrap();
    let anth = PreflightCtx { provider: "anthropic".into(), ..Default::default() };
    let oai = PreflightCtx { provider: "openai".into(), ..Default::default() };
    // anthropic: only "all" applies; soft budgets never block
    assert_eq!(s.preflight(&anth, "r1", Some(dec!(2))).unwrap().len(), 1);
    // openai: 0.6 fits both hard budgets -> two reservations
    assert_eq!(s.preflight(&oai, "r2", Some(dec!(0.6))).unwrap().len(), 2);
    // openai: 0.6 more breaks the 1 USD provider budget -> nothing reserved, not even on "all"
    let before = s.budget_status().unwrap().into_iter().find(|x| x.budget.id == all).unwrap().reserved;
    assert!(matches!(s.preflight(&oai, "r3", Some(dec!(0.6))), Err(StoreError::BudgetExceeded(_))));
    let after = s.budget_status().unwrap().into_iter().find(|x| x.budget.id == all).unwrap().reserved;
    assert_eq!(before, after);
    // unknown price with a hard budget in scope -> refused, not guessed
    assert!(matches!(s.preflight(&anth, "r4", None), Err(StoreError::BudgetExceeded(_))));
    s.set_kill_switch(true, "test").unwrap();
    assert!(matches!(s.preflight(&anth, "r5", Some(dec!(0))), Err(StoreError::KillSwitch)));
}

#[test]
fn billing_upsert_replaces_same_period_and_overview_compares() {
    let mut s = Store::open_in_memory().unwrap();
    let (a, b) = ("2026-12-10T00:00:00+00:00", "2026-12-11T00:00:00+00:00");
    s.upsert_billing("openai", Some("acc1"), a, b, dec!(1.5), "USD", "openai_costs_api").unwrap();
    s.upsert_billing("openai", Some("acc1"), a, b, dec!(2.25), "USD", "openai_costs_api").unwrap();
    let o = s.billing_overview("2026-12-01").unwrap();
    assert_eq!(o.len(), 1);
    assert_eq!(o[0]["billed"], "2.25");
    assert_eq!(o[0]["estimated_from_requests"], "0");
}

#[test]
fn plan_windows_per_subscription_with_names_and_reset() {
    use chrono::{Duration, Utc};
    use geeknet_core::plan::parse_statusline;
    let mut s = Store::open_in_memory().unwrap();
    let now = Utc::now();
    let reset5 = (now + Duration::hours(2)).timestamp();
    let reset7 = (now + Duration::days(3)).timestamp();
    // two subscriptions, one session each, tokens from telemetry
    for (sid, acct, ev) in [("sA", "acct-1", "a1"), ("sB", "acct-2", "b1")] {
        s.ingest(&Observation {
            source: "claude_code_otel".into(),
            source_event_id: ev.into(),
            provider: Some("anthropic".into()),
            provider_request_id: Some(format!("req_{ev}")),
            account_id: Some(acct.into()),
            session_id: Some(sid.into()),
            model_reported: Some("claude-opus-x".into()),
            usage: from_anthropic(&json!({"input_tokens": 1000, "output_tokens": 200})),
            ..Default::default()
        })
        .unwrap();
    }
    assert!(s.set_account_label("acct-1", Some("a@example.com"), Some("org-1")).unwrap());
    assert!(!s.set_account_label("acct-1", Some("a@example.com"), None).unwrap());
    let rep = |sid: &str, name: &str, p5: f64| {
        parse_statusline(
            &json!({"session_id": sid, "session_name": name, "rate_limits": {
                "five_hour": {"used_percentage": p5, "resets_at": reset5},
                "seven_day": {"used_percentage": 10.0, "resets_at": reset7}}}),
            true,
        )
        .unwrap()
    };
    assert!(s.record_status(&rep("sA", "שיחה א", 20.0), "anthropic", "claude_code_statusline").unwrap());
    // identical report: nothing new
    assert!(!s.record_status(&rep("sA", "שיחה א", 20.0), "anthropic", "claude_code_statusline").unwrap());
    assert!(s.record_status(&rep("sA", "שיחה א", 35.0), "anthropic", "claude_code_statusline").unwrap());
    assert!(s.record_status(&rep("sB", "שיחה ב", 70.0), "anthropic", "claude_code_statusline").unwrap());
    // a session not yet tied to an account
    assert!(s.record_status(&rep("sC", "שיחה ג", 5.0), "anthropic", "claude_code_statusline").unwrap());

    let u = s.plan_usage(now).unwrap();
    assert_eq!(u.len(), 3);
    let a = u.iter().find(|x| x.account_id.as_deref() == Some("acct-1")).unwrap();
    assert_eq!(a.account_label.as_deref(), Some("a@example.com"));
    assert_eq!(a.last_session_name.as_deref(), Some("שיחה א"));
    assert_eq!(a.windows[0].window, "five_hour");
    assert_eq!(a.windows[0].used_percentage, Some(35.0));
    assert_eq!(a.windows[0].remaining_percentage, Some(65.0));
    assert_eq!(a.windows[0].tokens_in_window, Some(1200));
    assert_eq!(a.windows[0].by_model.len(), 1);
    assert_eq!(a.windows[0].by_model[0].model.as_deref(), Some("claude-opus-x"));
    assert_eq!(a.windows[0].by_model[0].tokens, 1200);
    assert_eq!(a.windows[0].by_model[0].share_percentage, Some(100.0));
    assert_eq!(a.windows[1].window, "seven_day");
    let b = u.iter().find(|x| x.account_id.as_deref() == Some("acct-2")).unwrap();
    assert_eq!(b.windows[0].used_percentage, Some(70.0));
    assert!(b.account_label.is_none()); // unknown, not invented
    let c = u.iter().find(|x| x.account_id.is_none()).unwrap();
    assert_eq!(c.windows[0].tokens_in_window, Some(0));
    assert!(c.windows[0].by_model.is_empty());

    // after the reset time the old percentage is no longer shown as current
    let later = s.plan_usage(now + Duration::hours(3)).unwrap();
    let a = later.iter().find(|x| x.account_id.as_deref() == Some("acct-1")).unwrap();
    assert!(a.windows[0].reset_since_report);
    assert_eq!(a.windows[0].used_percentage, None);
    assert_eq!(a.windows[1].used_percentage, Some(10.0));

    // the live list carries the conversation name and account label
    let rows = s.list_requests(&Filter::default()).unwrap();
    let ra = rows.iter().find(|r| r.session_id.as_deref() == Some("sA")).unwrap();
    assert_eq!(ra.session_name.as_deref(), Some("שיחה א"));
    assert_eq!(ra.account_label.as_deref(), Some("a@example.com"));
    // name kept when a later report has none (setting switched off)
    let mut r = rep("sA", "x", 35.0);
    r.session_name = None;
    s.record_status(&r, "anthropic", "claude_code_statusline").unwrap();
    assert_eq!(s.session_name("sA").unwrap().as_deref(), Some("שיחה א"));
}

#[test]
fn plan_window_splits_tokens_by_model_per_subscription() {
    use chrono::{Duration, Utc};
    use geeknet_core::plan::parse_statusline;
    let mut s = Store::open_in_memory().unwrap();
    let now = Utc::now();
    let mk = |ev: &str, acct: &str, sid: &str, model: Option<&str>, i: u64, o: Option<u64>| Observation {
        source: "claude_code_otel".into(),
        source_event_id: ev.into(),
        provider: Some("anthropic".into()),
        provider_request_id: Some(format!("req_{ev}")),
        account_id: Some(acct.into()),
        session_id: Some(sid.into()),
        model_reported: model.map(Into::into),
        usage: match o {
            Some(o) => from_anthropic(&json!({"input_tokens": i, "output_tokens": o})),
            None => Default::default(),
        },
        ..Default::default()
    };
    s.ingest(&mk("1", "acct-1", "s1", Some("opus"), 700, Some(100))).unwrap();
    s.ingest(&mk("2", "acct-1", "s1", Some("haiku"), 150, Some(50))).unwrap();
    s.ingest(&mk("3", "acct-1", "s2", Some("opus"), 0, None)).unwrap(); // tokens unknown
    s.ingest(&mk("4", "acct-2", "s3", Some("sonnet"), 10, Some(10))).unwrap();
    let r5 = (now + Duration::hours(1)).timestamp();
    for sid in ["s1", "s3"] {
        let r = parse_statusline(&json!({"session_id": sid, "rate_limits": {"five_hour": {"used_percentage": 10, "resets_at": r5}}}), true).unwrap();
        s.record_status(&r, "anthropic", "claude_code_statusline").unwrap();
    }
    let u = s.plan_usage(now).unwrap();
    let a = u.iter().find(|x| x.account_id.as_deref() == Some("acct-1")).unwrap();
    let bm = &a.windows[0].by_model;
    assert_eq!(bm.len(), 2);
    assert_eq!((bm[0].model.as_deref(), bm[0].tokens, bm[0].requests, bm[0].requests_without_tokens), (Some("opus"), 800, 2, 1));
    assert_eq!((bm[1].model.as_deref(), bm[1].tokens), (Some("haiku"), 200));
    assert_eq!(bm[0].share_percentage, Some(80.0));
    // the other subscription only sees its own model
    let b = u.iter().find(|x| x.account_id.as_deref() == Some("acct-2")).unwrap();
    assert_eq!(b.windows[0].by_model.len(), 1);
    assert_eq!(b.windows[0].by_model[0].model.as_deref(), Some("sonnet"));
}
