//! Map OTLP/HTTP JSON log records from Claude Code and OpenAI Codex CLI into observations.
//! Claude Code: https://code.claude.com/docs/en/monitoring-usage (checked 2026-12-11).
//! Codex CLI: `codex.sse_event` with `event.kind = response.completed` carries
//! `input_token_count` (includes cached), `cached_token_count`, `output_token_count`
//! (includes reasoning), `reasoning_token_count`; session = `conversation.id`
//! (developers.openai.com/codex/config-advanced, checked 2026-12-11). Fixture-tested only.
//! Gemini CLI: `gemini_cli.api_response` carries `input_token_count` (= promptTokenCount, includes
//! cached), `cached_content_token_count`, `output_token_count` (candidates), `thoughts_token_count`,
//! `tool_token_count`, `total_token_count`; session = `session.id` (geminicli.com/docs/cli/telemetry
//! and packages/core/src/telemetry/types.ts, checked 2026-12-13). Fixture-tested only.
//! `user.email` and `response_text` are never stored.

use geeknet_core::model::Observation;
use geeknet_core::usage::from_claude_code_event;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

/// Flatten OTLP `attributes: [{key, value: {stringValue|intValue|doubleValue|boolValue}}]`.
pub fn flatten_attrs(attrs: Option<&Value>) -> Map<String, Value> {
    let mut m = Map::new();
    if let Some(Value::Array(items)) = attrs {
        for it in items {
            let (Some(k), Some(v)) = (it.get("key").and_then(|k| k.as_str()), it.get("value")) else { continue };
            let val = if let Some(s) = v.get("stringValue") {
                s.clone()
            } else if let Some(i) = v.get("intValue") {
                // OTLP JSON encodes int64 as string
                match i {
                    Value::String(s) => s.parse::<i64>().map(Value::from).unwrap_or(Value::Null),
                    other => other.clone(),
                }
            } else if let Some(d) = v.get("doubleValue") {
                d.clone()
            } else if let Some(b) = v.get("boolValue") {
                b.clone()
            } else {
                Value::Null
            };
            m.insert(k.to_string(), val);
        }
    }
    m
}

fn event_name(rec: &Value, attrs: &Map<String, Value>) -> Option<String> {
    let n = attrs
        .get("event.name")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| rec.get("eventName").and_then(|v| v.as_str()).filter(|n| !n.is_empty()).map(str::to_string))
        .or_else(|| rec.get("body").and_then(|b| b.get("stringValue")).and_then(|s| s.as_str()).map(str::to_string))?;
    Some(n.strip_prefix("claude_code.").unwrap_or(&n).to_string())
}

fn s(attrs: &Map<String, Value>, k: &str) -> Option<String> {
    attrs.get(k).and_then(|v| match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    })
}

fn nanos_to_rfc3339(v: Option<&Value>) -> Option<String> {
    let n: i64 = match v? {
        Value::String(s) => s.parse().ok()?,
        Value::Number(n) => n.as_i64()?,
        _ => return None,
    };
    if n == 0 {
        return None;
    }
    chrono::DateTime::from_timestamp(n / 1_000_000_000, (n % 1_000_000_000) as u32).map(|d| d.to_rfc3339())
}

#[derive(Debug, Default, PartialEq)]
pub struct ParseStats {
    pub records: usize,
    pub mapped: usize,
    pub ignored: usize,
}

/// Parse an OTLP logs export. Only usage-relevant events become observations.
/// Prompt/response content events are ignored (content capture is off by design).
pub fn observations_from_logs(body: &Value, default_machine: &str) -> (Vec<Observation>, ParseStats) {
    let mut out = vec![];
    let mut st = ParseStats::default();
    let empty = vec![];
    for rl in body.get("resourceLogs").and_then(|v| v.as_array()).unwrap_or(&empty) {
        let res = flatten_attrs(rl.get("resource").and_then(|r| r.get("attributes")));
        for sl in rl.get("scopeLogs").and_then(|v| v.as_array()).unwrap_or(&empty) {
            for rec in sl.get("logRecords").and_then(|v| v.as_array()).unwrap_or(&empty) {
                st.records += 1;
                let attrs = flatten_attrs(rec.get("attributes"));
                let name = event_name(rec, &attrs);
                let vendor = name.as_deref().and_then(|n| {
                    if n.starts_with("codex.") {
                        Some(codex_observation as Mapper)
                    } else if n.starts_with("gemini_cli.") {
                        Some(gemini_observation as Mapper)
                    } else if n.starts_with("grok_code.") {
                        Some(grok_observation as Mapper)
                    } else {
                        None
                    }
                });
                if let Some(map) = vendor {
                    match map(rec, &attrs, &res, default_machine) {
                        Some(o) => {
                            out.push(o);
                            st.mapped += 1;
                        }
                        None => st.ignored += 1,
                    }
                    continue;
                }
                let kind = match name.as_deref() {
                    Some("api_request") => "ok",
                    Some("api_error") => "error",
                    _ => {
                        st.ignored += 1;
                        continue;
                    }
                };
                let time = nanos_to_rfc3339(rec.get("timeUnixNano")).or_else(|| nanos_to_rfc3339(rec.get("observedTimeUnixNano")));
                let request_id = s(&attrs, "request_id");
                // Stable id for idempotent replay: provider request id, else a hash of the record.
                let event_id = match &request_id {
                    Some(r) => format!("{kind}:{r}:{}", s(&attrs, "attempt").unwrap_or_default()),
                    None => {
                        let mut h = Sha256::new();
                        h.update(rec.to_string().as_bytes());
                        format!("hash:{}", &hex::encode(h.finalize())[..32])
                    }
                };
                let mut raw = Map::new();
                for k in ["input_tokens", "output_tokens", "cache_read_tokens", "cache_creation_tokens", "cost_usd"] {
                    if let Some(v) = attrs.get(k) {
                        raw.insert(k.into(), v.clone());
                    }
                }
                let attrs_v = Value::Object(attrs.clone());
                out.push(Observation {
                    source: "claude_code_otel".into(),
                    source_event_id: event_id,
                    provider: Some("anthropic".into()),
                    provider_request_id: request_id,
                    correlation_id: s(&attrs, "client_request_id"),
                    channel: Some("cli".into()),
                    machine: s(&res, "host.name").or_else(|| Some(default_machine.to_string())),
                    os_user: None,
                    account_id: s(&attrs, "user.account_uuid"),
                    // set by the managed launcher via OTEL_RESOURCE_ATTRIBUTES
                    project: s(&res, "geeknet.project"),
                    session_id: s(&attrs, "session.id"),
                    agent: s(&attrs, "agent.name").or_else(|| Some("Claude Code".into())),
                    parent_agent: s(&res, "geeknet.run_id"),
                    pid: None,
                    model_requested: None,
                    model_reported: s(&attrs, "model"),
                    model_displayed: None,
                    started_at: None,
                    ended_at: time.clone(),
                    latency_ms: attrs.get("duration_ms").and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64))),
                    status: Some(kind.into()),
                    usage: if kind == "ok" { from_claude_code_event(&attrs_v) } else { Default::default() },
                    raw_usage: Some(Value::Object(raw).to_string()),
                    source_cost_usd: attrs.get("cost_usd").and_then(|v| match v {
                        Value::Number(n) => Some(n.to_string()),
                        Value::String(s) => Some(s.clone()),
                        _ => None,
                    }),
                    destination_host: None,
                    event_time: time,
                    is_final: true,
                    demo: false,
                });
                st.mapped += 1;
            }
        }
    }
    (out, st)
}

/// Sign-in e-mail and organization per account uuid, from the standard attributes Claude Code puts
/// on its events ("when authenticated"; code.claude.com/docs/en/monitoring-usage, checked 2026-12-12).
/// Used only to tell several subscriptions apart on screen. De-duplicated per batch.
pub fn account_labels_from_logs(body: &Value) -> Vec<(String, Option<String>, Option<String>)> {
    let mut out: Vec<(String, Option<String>, Option<String>)> = vec![];
    let empty = vec![];
    for rl in body.get("resourceLogs").and_then(|v| v.as_array()).unwrap_or(&empty) {
        let res = flatten_attrs(rl.get("resource").and_then(|r| r.get("attributes")));
        for sl in rl.get("scopeLogs").and_then(|v| v.as_array()).unwrap_or(&empty) {
            for rec in sl.get("logRecords").and_then(|v| v.as_array()).unwrap_or(&empty) {
                let attrs = flatten_attrs(rec.get("attributes"));
                let get = |k: &str| s(&attrs, k).or_else(|| s(&res, k)).filter(|v| v.len() <= 200);
                let Some(id) = get("user.account_uuid") else { continue };
                let email = get("user.email").filter(|e| e.contains('@'));
                let org = get("organization.id");
                if email.is_none() && org.is_none() {
                    continue;
                }
                let item = (id, email, org);
                if !out.contains(&item) {
                    out.push(item);
                }
            }
        }
    }
    out
}

fn record_hash(rec: &Value) -> String {
    let mut h = Sha256::new();
    h.update(rec.to_string().as_bytes());
    format!("hash:{}", &hex::encode(h.finalize())[..32])
}

fn n(attrs: &Map<String, Value>, k: &str) -> Option<u64> {
    match attrs.get(k)? {
        Value::Number(x) => x.as_u64().or_else(|| x.as_f64().filter(|f| *f >= 0.0).map(|f| f as u64)),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

type Mapper = fn(&Value, &Map<String, Value>, &Map<String, Value>, &str) -> Option<Observation>;

/// Gemini CLI: one `gemini_cli.api_response` per model call (errors carry no tokens and are ignored).
/// Gemini CLI writes 0 when the API returned no usage block; all-zero counts are stored as unknown.
fn gemini_observation(rec: &Value, attrs: &Map<String, Value>, res: &Map<String, Value>, default_machine: &str) -> Option<Observation> {
    let name = attrs.get("event.name").and_then(|v| v.as_str()).or_else(|| rec.get("body").and_then(|b| b.get("stringValue")).and_then(|s| s.as_str()))?;
    if name != "gemini_cli.api_response" {
        return None;
    }
    let mut meta = Map::new();
    for (from, to) in [
        ("input_token_count", "promptTokenCount"),
        ("cached_content_token_count", "cachedContentTokenCount"),
        ("output_token_count", "candidatesTokenCount"),
        ("thoughts_token_count", "thoughtsTokenCount"),
        ("tool_token_count", "toolUsePromptTokenCount"),
        ("total_token_count", "totalTokenCount"),
    ] {
        if let Some(v) = n(attrs, from) {
            meta.insert(to.into(), v.into());
        }
    }
    let all_zero = meta.values().all(|v| v.as_u64() == Some(0));
    let meta_v = Value::Object(meta);
    let status = match attrs.get("status_code") {
        Some(Value::Number(c)) if c.as_u64().is_some_and(|c| c >= 400) => "error",
        Some(Value::String(c)) if c.parse::<u64>().is_ok_and(|c| c >= 400) => "error",
        _ => "ok",
    };
    let time = nanos_to_rfc3339(rec.get("timeUnixNano")).or_else(|| nanos_to_rfc3339(rec.get("observedTimeUnixNano")));
    Some(Observation {
        source: "gemini_cli_otel".into(),
        source_event_id: record_hash(rec),
        provider: Some("google".into()),
        provider_request_id: None,
        // `prompt_id` names the user's turn, and one turn makes many model calls: using it as the
        // request's identity merged them all into one row. Replays are caught by `source_event_id`.
        correlation_id: None,
        channel: Some("cli".into()),
        machine: s(res, "host.name").or_else(|| Some(default_machine.to_string())),
        os_user: None,
        // `user.email` is deliberately not read.
        account_id: None,
        project: s(res, "geeknet.project"),
        session_id: s(attrs, "session.id"),
        agent: Some("Gemini CLI".into()),
        parent_agent: s(res, "geeknet.run_id"),
        pid: None,
        model_requested: None,
        model_reported: s(attrs, "model"),
        model_displayed: None,
        started_at: None,
        ended_at: time.clone(),
        latency_ms: n(attrs, "duration_ms"),
        status: Some(status.into()),
        usage: if all_zero { Default::default() } else { geeknet_core::usage::from_gemini(&meta_v) },
        raw_usage: Some(meta_v.to_string()),
        source_cost_usd: None,
        destination_host: None,
        event_time: time,
        is_final: true,
        demo: false,
    })
}

/// Grok Build (CLI and desktop app): one `grok_code.api_request` per model call, from its opt-in
/// external OpenTelemetry stream (xai-org/grok-build docs/user-guide/24-monitoring-usage.md,
/// schema v1, checked 2026-12-13). Token attributes follow the xAI API split (reasoning is its own
/// count; cache_read is part of input) — that reading is UNVERIFIED on a real run.
/// `user.email`, `user.id`, prompt and response attributes are never read.
fn grok_observation(rec: &Value, attrs: &Map<String, Value>, res: &Map<String, Value>, default_machine: &str) -> Option<Observation> {
    let name = attrs.get("event.name").and_then(|v| v.as_str()).or_else(|| rec.get("eventName").and_then(|v| v.as_str())).or_else(|| rec.get("body").and_then(|b| b.get("stringValue")).and_then(|s| s.as_str()))?;
    if name != "grok_code.api_request" {
        return None;
    }
    let mut u = Map::new();
    if let Some(i) = n(attrs, "input_tokens") {
        u.insert("prompt_tokens".into(), i.into());
    }
    if let Some(c) = n(attrs, "cache_read_tokens") {
        u.insert("prompt_tokens_details".into(), serde_json::json!({ "cached_tokens": c }));
    }
    if let Some(o) = n(attrs, "output_tokens") {
        u.insert("completion_tokens".into(), o.into());
    }
    if let Some(r) = n(attrs, "reasoning_tokens") {
        u.insert("completion_tokens_details".into(), serde_json::json!({ "reasoning_tokens": r }));
    }
    let usage_v = Value::Object(u);
    let time = nanos_to_rfc3339(rec.get("timeUnixNano")).or_else(|| nanos_to_rfc3339(rec.get("observedTimeUnixNano")));
    let desktop = s(res, "terminal.type").is_some_and(|t| t.to_lowercase().contains("desktop"));
    Some(Observation {
        source: "grok_build_otel".into(),
        source_event_id: record_hash(rec),
        provider: Some("xai".into()),
        provider_request_id: None,
        // `prompt.id` is the user's turn, not the request (see `gemini_observation`).
        correlation_id: None,
        channel: Some(if desktop { "desktop" } else { "cli" }.into()),
        machine: Some(default_machine.to_string()),
        os_user: None,
        account_id: None,
        project: None,
        session_id: s(attrs, "session.id"),
        agent: Some(if desktop { "Grok Build (app)" } else { "Grok Build" }.into()),
        parent_agent: None,
        pid: None,
        model_requested: None,
        model_reported: s(attrs, "model"),
        model_displayed: None,
        started_at: None,
        ended_at: time.clone(),
        latency_ms: n(attrs, "duration_ms"),
        status: Some("ok".into()),
        usage: geeknet_core::usage::from_xai_chat(&usage_v),
        raw_usage: Some(usage_v.to_string()),
        source_cost_usd: None,
        destination_host: None,
        event_time: time,
        is_final: true,
        demo: false,
    })
}

/// OpenAI Codex CLI: only completed responses carry token counts; everything else is ignored.
fn codex_observation(rec: &Value, attrs: &Map<String, Value>, res: &Map<String, Value>, default_machine: &str) -> Option<Observation> {
    let name = attrs.get("event.name").and_then(|v| v.as_str()).or_else(|| rec.get("body").and_then(|b| b.get("stringValue")).and_then(|s| s.as_str()))?;
    if name != "codex.sse_event" {
        return None;
    }
    let kind = s(attrs, "event.kind");
    if kind.as_deref().is_some_and(|k| k != "response.completed") {
        return None;
    }
    let input = n(attrs, "input_token_count");
    let output = n(attrs, "output_token_count");
    if input.is_none() && output.is_none() {
        return None;
    }
    // Same shape as the Responses API usage object, so the documented subset rules apply.
    let mut u = Map::new();
    if let Some(i) = input {
        u.insert("input_tokens".into(), i.into());
    }
    if let Some(c) = n(attrs, "cached_token_count") {
        u.insert("input_tokens_details".into(), serde_json::json!({ "cached_tokens": c }));
    }
    if let Some(o) = output {
        u.insert("output_tokens".into(), o.into());
    }
    if let Some(r) = n(attrs, "reasoning_token_count") {
        u.insert("output_tokens_details".into(), serde_json::json!({ "reasoning_tokens": r }));
    }
    let usage_v = Value::Object(u);
    let time = nanos_to_rfc3339(rec.get("timeUnixNano")).or_else(|| nanos_to_rfc3339(rec.get("observedTimeUnixNano")));
    Some(Observation {
        source: "codex_otel".into(),
        source_event_id: record_hash(rec),
        provider: Some("openai".into()),
        provider_request_id: s(attrs, "response.id").or_else(|| s(attrs, "response_id")),
        correlation_id: None,
        channel: Some("cli".into()),
        machine: s(res, "host.name").or_else(|| Some(default_machine.to_string())),
        os_user: None,
        account_id: s(attrs, "user.account_id"),
        project: s(res, "geeknet.project"),
        session_id: s(attrs, "conversation.id"),
        agent: Some("Codex CLI".into()),
        parent_agent: s(res, "geeknet.run_id"),
        pid: None,
        model_requested: None,
        model_reported: s(attrs, "model").or_else(|| s(attrs, "slug")),
        model_displayed: None,
        started_at: None,
        ended_at: time.clone(),
        latency_ms: n(attrs, "duration_ms"),
        status: Some("ok".into()),
        usage: geeknet_core::usage::from_openai_responses(&usage_v),
        raw_usage: Some(usage_v.to_string()),
        source_cost_usd: None,
        destination_host: None,
        event_time: time,
        is_final: true,
        demo: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    pub fn sample() -> Value {
        json!({"resourceLogs":[{"resource":{"attributes":[{"key":"host.name","value":{"stringValue":"WIN11"}}]},
          "scopeLogs":[{"logRecords":[
            {"timeUnixNano":"1765437000000000000","body":{"stringValue":"claude_code.api_request"},
             "attributes":[{"key":"event.name","value":{"stringValue":"api_request"}},
               {"key":"model","value":{"stringValue":"claude-sonnet-4-5"}},
               {"key":"input_tokens","value":{"intValue":"12"}},
               {"key":"output_tokens","value":{"intValue":"40"}},
               {"key":"cache_read_tokens","value":{"intValue":"1000"}},
               {"key":"cache_creation_tokens","value":{"intValue":"0"}},
               {"key":"cost_usd","value":{"doubleValue":0.0042}},
               {"key":"duration_ms","value":{"intValue":"900"}},
               {"key":"request_id","value":{"stringValue":"req_abc"}},
               {"key":"session.id","value":{"stringValue":"s1"}}]},
            {"timeUnixNano":"1765437000000000001","body":{"stringValue":"claude_code.user_prompt"},
             "attributes":[{"key":"prompt","value":{"stringValue":"SECRET PROMPT"}}]}
          ]}]}]})
    }

    #[test]
    fn maps_api_request_and_ignores_prompt_content() {
        let (obs, st) = observations_from_logs(&sample(), "fallback");
        assert_eq!(st, ParseStats { records: 2, mapped: 1, ignored: 1 });
        let o = &obs[0];
        assert_eq!(o.provider_request_id.as_deref(), Some("req_abc"));
        assert_eq!(o.machine.as_deref(), Some("WIN11"));
        assert_eq!(o.usage.input_total, Some(1012));
        assert_eq!(o.usage.output_total, Some(40));
        assert_eq!(o.source_cost_usd.as_deref(), Some("0.0042"));
        assert!(!serde_json::to_string(&obs).unwrap().contains("SECRET PROMPT"));
    }

    #[test]
    fn maps_gemini_cli_api_response_and_drops_personal_fields() {
        let body = json!({"resourceLogs":[{"resource":{"attributes":[{"key":"service.name","value":{"stringValue":"gemini-cli"}}]},
          "scopeLogs":[{"logRecords":[
            {"timeUnixNano":"1765437000000000000","attributes":[
               {"key":"event.name","value":{"stringValue":"gemini_cli.api_response"}},
               {"key":"session.id","value":{"stringValue":"gs1"}},
               {"key":"user.email","value":{"stringValue":"someone@example.com"}},
               {"key":"model","value":{"stringValue":"gemini-2.5-pro"}},
               {"key":"duration_ms","value":{"intValue":"1200"}},
               {"key":"input_token_count","value":{"intValue":"100"}},
               {"key":"cached_content_token_count","value":{"intValue":"60"}},
               {"key":"output_token_count","value":{"intValue":"10"}},
               {"key":"thoughts_token_count","value":{"intValue":"25"}},
               {"key":"tool_token_count","value":{"intValue":"0"}},
               {"key":"total_token_count","value":{"intValue":"135"}},
               {"key":"prompt_id","value":{"stringValue":"p1"}},
               {"key":"response_text","value":{"stringValue":"SECRET ANSWER"}},
               {"key":"status_code","value":{"intValue":"200"}}]},
            {"timeUnixNano":"1765437000000000001","attributes":[
               {"key":"event.name","value":{"stringValue":"gemini_cli.api_response"}},
               {"key":"model","value":{"stringValue":"gemini-2.5-pro"}},
               {"key":"input_token_count","value":{"intValue":"0"}},
               {"key":"output_token_count","value":{"intValue":"0"}},
               {"key":"total_token_count","value":{"intValue":"0"}}]},
            {"timeUnixNano":"1765437000000000002","attributes":[
               {"key":"event.name","value":{"stringValue":"gemini_cli.user_prompt"}},
               {"key":"prompt","value":{"stringValue":"SECRET"}}]}
          ]}]}]});
        let (obs, st) = observations_from_logs(&body, "PC");
        assert_eq!((st.records, st.mapped, st.ignored), (3, 2, 1));
        let o = &obs[0];
        assert_eq!(o.provider.as_deref(), Some("google"));
        assert_eq!(o.agent.as_deref(), Some("Gemini CLI"));
        assert_eq!(o.session_id.as_deref(), Some("gs1"));
        assert_eq!(o.model_reported.as_deref(), Some("gemini-2.5-pro"));
        assert_eq!(o.usage.input_total, Some(100));
        assert_eq!(o.usage.cache_read, Some(60));
        assert_eq!(o.usage.output_total, Some(35));
        assert_eq!(o.usage.reasoning, Some(25));
        assert!(o.account_id.is_none());
        let dump = serde_json::to_string(&obs).unwrap();
        assert!(!dump.contains("someone@example.com") && !dump.contains("SECRET"));
        // all-zero counts = API gave no usage: unknown, never 0
        assert!(obs[1].usage.is_empty());
    }

    #[test]
    fn maps_codex_completed_response_tokens() {
        let body = json!({"resourceLogs":[{"resource":{"attributes":[{"key":"host.name","value":{"stringValue":"CLIENT-PC"}}]},
          "scopeLogs":[{"logRecords":[
            {"timeUnixNano":"1765437000000000000","body":{"stringValue":"codex.sse_event"},
             "attributes":[{"key":"event.name","value":{"stringValue":"codex.sse_event"}},
               {"key":"event.kind","value":{"stringValue":"response.completed"}},
               {"key":"conversation.id","value":{"stringValue":"conv-1"}},
               {"key":"model","value":{"stringValue":"gpt-5-codex"}},
               {"key":"input_token_count","value":{"intValue":"1200"}},
               {"key":"cached_token_count","value":{"intValue":"1000"}},
               {"key":"output_token_count","value":{"intValue":"300"}},
               {"key":"reasoning_token_count","value":{"intValue":"200"}}]},
            {"timeUnixNano":"1765437000000000001","body":{"stringValue":"codex.sse_event"},
             "attributes":[{"key":"event.name","value":{"stringValue":"codex.sse_event"}},
               {"key":"event.kind","value":{"stringValue":"response.output_text.delta"}}]},
            {"timeUnixNano":"1765437000000000002","body":{"stringValue":"codex.user_prompt"},
             "attributes":[{"key":"event.name","value":{"stringValue":"codex.user_prompt"}},{"key":"prompt","value":{"stringValue":"SECRET"}}]}
          ]}]}]});
        let (obs, st) = observations_from_logs(&body, "fallback");
        assert_eq!(st, ParseStats { records: 3, mapped: 1, ignored: 2 });
        let o = &obs[0];
        assert_eq!(o.provider.as_deref(), Some("openai"));
        assert_eq!(o.agent.as_deref(), Some("Codex CLI"));
        assert_eq!(o.model_reported.as_deref(), Some("gpt-5-codex"));
        assert_eq!(o.session_id.as_deref(), Some("conv-1"));
        assert_eq!(o.machine.as_deref(), Some("CLIENT-PC"));
        assert_eq!(o.usage.input_total, Some(1200));
        assert_eq!(o.usage.cache_read, Some(1000));
        assert_eq!(o.usage.output_total, Some(300));
        assert_eq!(o.usage.reasoning, Some(200));
        assert!(!serde_json::to_string(&obs).unwrap().contains("SECRET"));
        // replaying the same export is idempotent (same event id)
        let (again, _) = observations_from_logs(&body, "fallback");
        assert_eq!(again[0].source_event_id, o.source_event_id);
    }

    /// One user turn of an agent makes many model calls that share a prompt id: each is a request.
    #[test]
    fn calls_of_one_turn_stay_separate_and_replays_do_not_add() {
        for (event, id_key, input, output) in
            [("gemini_cli.api_response", "prompt_id", "input_token_count", "output_token_count"), ("grok_code.api_request", "prompt.id", "input_tokens", "output_tokens")]
        {
            let records: Vec<Value> = (0..10u64)
                .map(|i| {
                    serde_json::json!({"timeUnixNano": (1_798_100_000_000_000_000u64 + i).to_string(), "attributes": [
                        {"key":"event.name","value":{"stringValue":event}},
                        {"key":"model","value":{"stringValue":"m"}},
                        {"key":id_key,"value":{"stringValue":"turn-1"}},
                        {"key":input,"value":{"intValue":"1000"}},
                        {"key":output,"value":{"intValue":"10"}}]})
                })
                .collect();
            let body = serde_json::json!({"resourceLogs":[{"scopeLogs":[{"logRecords":records}]}]});
            let mut s = geeknet_core::store::Store::open_in_memory().unwrap();
            for _ in 0..2 {
                for o in observations_from_logs(&body, "PC").0 {
                    s.ingest(&o).unwrap();
                }
            }
            let rows = s.list_requests(&Default::default()).unwrap();
            assert_eq!(rows.len(), 10, "{event}");
            assert_eq!(rows.iter().filter_map(|r| r.usage.total()).sum::<u64>(), 10_100, "{event}");
        }
    }
}
