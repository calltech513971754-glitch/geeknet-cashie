//! Map OTLP/HTTP JSON log records from Claude Code and OpenAI Codex CLI into observations.
//! Claude Code: https://code.claude.com/docs/en/monitoring-usage (checked 2026-12-11).
//! Codex CLI: `codex.sse_event` with `event.kind = response.completed` carries
//! `input_token_count` (includes cached), `cached_token_count`, `output_token_count`
//! (includes reasoning), `reasoning_token_count`; session = `conversation.id`
//! (developers.openai.com/codex/config-advanced, checked 2026-12-11). Fixture-tested only.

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
                if name.as_deref().is_some_and(|n| n.starts_with("codex.")) {
                    match codex_observation(rec, &attrs, &res, default_machine) {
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
}
