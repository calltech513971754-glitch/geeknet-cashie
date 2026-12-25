//! Demo mode data. Lives in its own database file (demo.sqlite), every row is flagged demo,
//! and the UI shows a "Demo data" banner on every screen. Nothing here is ever shown as connected.

use geeknet_core::model::Observation;
use geeknet_core::store::{Budget, Store};
use geeknet_core::usage::*;
use serde_json::json;

pub fn seed(store: &mut Store) -> Result<(), geeknet_core::store::StoreError> {
    seed_plans(store)?;
    if store.get_setting("demo_seeded")?.is_some() {
        return Ok(());
    }
    let now = chrono::Utc::now();
    let mk = |i: i64, provider: &str, model: Option<&str>, machine: &str, project: &str, channel: &str, usage, cost: Option<&str>| Observation {
        source: "demo".into(),
        source_event_id: format!("demo-{i}"),
        provider: Some(provider.into()),
        provider_request_id: Some(format!("demo_req_{i}")),
        channel: Some(channel.into()),
        machine: Some(machine.into()),
        project: Some(project.into()),
        agent: Some(if channel == "cli" { "Claude Code".into() } else { format!("{provider}-agent") }),
        session_id: Some(format!("demo-session-{}", i % 3)),
        account_id: Some(if i % 3 == 0 { "demo-account-a".into() } else { "demo-account-b".into() }),
        model_reported: model.map(Into::into),
        model_displayed: if model.is_none() { Some("Auto".into()) } else { None },
        status: Some("ok".into()),
        usage,
        source_cost_usd: cost.map(Into::into),
        event_time: Some((now - chrono::Duration::minutes(i * 7)).to_rfc3339()),
        is_final: true,
        demo: true,
        ..Default::default()
    };
    let rows = vec![
        mk(1, "anthropic", Some("claude-sonnet-demo"), "WIN11", "GeekNet One", "cli", from_anthropic(&json!({"input_tokens": 1200, "cache_read_input_tokens": 52000, "output_tokens": 2100})), Some("0.0612")),
        mk(2, "openai", Some("gpt-demo"), "Ubuntu (WSL)", "Studio", "api", from_openai_responses(&json!({"input_tokens": 8000, "input_tokens_details": {"cached_tokens": 2000}, "output_tokens": 900})), Some("0.0310")),
        mk(3, "google", None, "Chrome", "Research", "browser", Default::default(), None),
        mk(4, "xai", None, "Chrome", "Marketing", "browser", Default::default(), None),
        mk(5, "anthropic", Some("claude-haiku-demo"), "WIN11", "GeekNet One", "cli", from_anthropic(&json!({"input_tokens": 300, "output_tokens": 150})), Some("0.0011")),
        mk(6, "google", Some("gemini-demo"), "WIN11", "Studio", "api", from_gemini(&json!({"promptTokenCount": 4000, "candidatesTokenCount": 500, "thoughtsTokenCount": 800})), Some("0.0042")),
        mk(7, "xai", Some("grok-demo"), "WIN11", "Studio", "api", from_xai_chat(&json!({"prompt_tokens": 900, "completion_tokens": 120, "completion_tokens_details": {"reasoning_tokens": 400}})), Some("0.0030")),
    ];
    for o in rows {
        store.ingest(&o)?;
    }
    store.add_budget(&Budget { id: 0, name: "תקציב חודשי (הדגמה)".into(), scope_kind: "all".into(), scope_value: None, period: "month".into(), limit_amount: "200".into(), currency: "USD".into(), thresholds: vec![50, 80, 100], hard_block: false })?;
    store.add_alert(&geeknet_core::anomaly::AnomalyAlert {
        rule: "demo_repeat".into(),
        severity: "warning".into(),
        title_he: "צריכה חריגה לדוגמה".into(),
        evidence: "בדוק בקשות חוזרות (נתון הדגמה)".into(),
        window_secs: 300,
        threshold: ">= 4".into(),
        certainty: "estimated".into(),
        suggested_action_he: "זהו נתון הדגמה בלבד".into(),
    })?;
    store.set_setting("demo_seeded", "1")?;
    Ok(())
}

/// Demo subscription windows and conversation names (two subscriptions), clearly demo.
fn seed_plans(store: &mut Store) -> Result<(), geeknet_core::store::StoreError> {
    if store.get_setting("demo_plans_seeded")?.is_some() {
        return Ok(());
    }
    let now = chrono::Utc::now().timestamp();
    let reports = [
        ("demo-session-0", "הדגמה: תיקון כפתור ייצוא", 34.0, now + 2 * 3600, 52.0),
        ("demo-session-1", "הדגמה: עיצוב מסך הבית", 71.5, now + 3600 + 600, 18.0),
    ];
    for (sid, name, five, r5, week) in reports {
        let v = json!({"session_id": sid, "session_name": name, "rate_limits": {
            "five_hour": {"used_percentage": five, "resets_at": r5},
            "seven_day": {"used_percentage": week, "resets_at": now + 3 * 86400}}});
        if let Some(r) = geeknet_core::plan::parse_statusline(&v, true) {
            store.record_status(&r, "anthropic", "demo")?;
        }
    }
    store.set_account_label("demo-account-a", Some("demo-a@example.com"), None)?;
    store.set_account_label("demo-account-b", Some("demo-b@example.com"), None)?;
    store.set_setting("demo_plans_seeded", "1")?;
    Ok(())
}
