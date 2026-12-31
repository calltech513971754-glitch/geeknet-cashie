//! Native messaging framing (4-byte little-endian length + UTF-8 JSON) and message handling.

use geeknet_core::model::Observation;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};

pub const MAX_FRAME: u32 = 1024 * 1024;

pub fn read_frame(r: &mut impl Read) -> std::io::Result<Option<Value>> {
    let mut len = [0u8; 4];
    match r.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let n = u32::from_le_bytes(len);
    if n > MAX_FRAME {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut buf = vec![0u8; n as usize];
    r.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map(Some).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

pub fn write_frame(w: &mut impl Write, v: &Value) -> std::io::Result<()> {
    let b = serde_json::to_vec(v)?;
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(&b)?;
    w.flush()
}

const ALLOWED_HOSTS: &[(&str, &str)] = &[("chatgpt.com", "openai"), ("claude.ai", "anthropic"), ("gemini.google.com", "google"), ("grok.com", "xai")];

/// Validate an extension message and turn it into an observation. Host/provider pairs are
/// re-checked here: the extension cannot claim an unapproved site.
pub fn to_observation(msg: &Value, machine: &str) -> Result<Option<Observation>, &'static str> {
    match msg.get("kind").and_then(|v| v.as_str()) {
        Some("browser_observation") => {}
        Some("browser_message") => return message_observation(msg, machine).map(Some),
        _ => return Err("unknown message"),
    }
    let host = msg.get("host").and_then(|v| v.as_str()).ok_or("missing host")?;
    let provider = ALLOWED_HOSTS.iter().find(|(h, _)| *h == host).map(|(_, p)| *p).ok_or("host not allowed")?;
    if msg.get("health").and_then(|v| v.as_str()) != Some("ok") {
        return Ok(None); // collection failure is shown in the extension, never ingested as data
    }
    let model = msg.get("model_displayed").and_then(|v| v.as_str()).map(|s| s.chars().take(80).collect::<String>());
    let page = msg.get("page").and_then(|v| v.as_str()).unwrap_or("");
    let mut h = Sha256::new();
    h.update(format!("{host}|{page}|{}", model.clone().unwrap_or_default()).as_bytes());
    Ok(Some(Observation {
        source: "chrome_ext".into(),
        source_event_id: hex::encode(h.finalize())[..32].to_string(),
        provider: Some(provider.into()),
        channel: Some("browser".into()),
        machine: Some(machine.into()),
        agent: Some(format!("{host} (Chrome)")),
        model_displayed: model,
        status: Some("observed".into()),
        destination_host: Some(host.into()),
        event_time: msg.get("at").and_then(|v| v.as_str()).map(Into::into),
        ..Default::default()
    }))
}

/// One message the user sent on an approved site = one request. Tokens are not visible on these
/// sites, so usage stays unknown (never 0, never estimated). The id is the extension's random
/// per-message UUID, so a replay of the same message is counted once.
fn message_observation(msg: &Value, machine: &str) -> Result<Observation, &'static str> {
    let host = msg.get("host").and_then(|v| v.as_str()).ok_or("missing host")?;
    let provider = ALLOWED_HOSTS.iter().find(|(h, _)| *h == host).map(|(_, p)| *p).ok_or("host not allowed")?;
    let id = msg.get("id").and_then(|v| v.as_str()).ok_or("missing id")?;
    if id.len() < 8 || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return Err("bad id");
    }
    let model = msg.get("model_displayed").and_then(|v| v.as_str()).map(|s| s.trim().chars().take(80).collect::<String>()).filter(|s| !s.is_empty());
    let session_id = conversation_id(msg).map(|c| format!("{host}:{c}"));
    let at = msg.get("at").and_then(|v| v.as_str()).filter(|t| chrono::DateTime::parse_from_rfc3339(t).is_ok()).map(String::from);
    Ok(Observation {
        source: "chrome_ext_message".into(),
        source_event_id: format!("msg:{id}"),
        provider: Some(provider.into()),
        channel: Some("browser".into()),
        machine: Some(machine.into()),
        session_id,
        agent: Some(format!("{host} ({})", browser_name(msg))),
        model_displayed: model,
        status: Some("ok".into()),
        destination_host: Some(host.into()),
        event_time: at,
        is_final: true,
        ..Default::default()
    })
}

/// Conversation id from the site's address (letters, digits and dashes only).
fn conversation_id(msg: &Value) -> Option<String> {
    let c = msg.get("conversation_id").and_then(|v| v.as_str())?;
    (c.len() >= 8 && c.len() <= 64 && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-')).then(|| c.to_string())
}

/// Which browser the extension runs in (only known names; anything else is "דפדפן").
fn browser_name(msg: &Value) -> &'static str {
    match msg.get("browser").and_then(|v| v.as_str()) {
        Some("Chrome") => "Chrome",
        Some("Edge") => "Edge",
        Some("Brave") => "Brave",
        Some("Chromium") => "Chromium",
        _ => "דפדפן",
    }
}

/// The tab title of a conversation on an approved site = the conversation's name there.
/// Returns the body for `/ingest/conversation` (session id = `<host>:<conversation id>`).
pub fn conversation_meta(msg: &Value) -> Result<Value, &'static str> {
    let host = msg.get("host").and_then(|v| v.as_str()).ok_or("missing host")?;
    ALLOWED_HOSTS.iter().find(|(h, _)| *h == host).ok_or("host not allowed")?;
    let c = conversation_id(msg).ok_or("bad conversation id")?;
    let title = msg.get("title").and_then(|v| v.as_str()).map(|t| t.trim().chars().filter(|ch| !ch.is_control()).take(120).collect::<String>()).filter(|t| !t.is_empty());
    Ok(json!({"session_id": format!("{host}:{c}"), "title": title}))
}

/// grok.com "Usage & Billing" page: the weekly included usage it shows (plan, % used, reset day).
/// Returns the body for `/ingest/plan_usage`. Only grok.com; numbers and a known plan word only.
pub fn plan_usage(msg: &Value) -> Result<Value, &'static str> {
    if msg.get("host").and_then(|v| v.as_str()) != Some("grok.com") {
        return Err("host not allowed");
    }
    let pct = msg.get("used_percent").and_then(|v| v.as_f64()).filter(|p| p.is_finite() && (0.0..=100.0).contains(p)).ok_or("bad percent")?;
    let resets = match msg.get("resets_on").and_then(|v| v.as_str()) {
        Some(d) => Some(chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| "bad date")?.format("%Y-%m-%d").to_string()),
        None => None,
    };
    let plan = msg.get("plan").and_then(|v| v.as_str()).filter(|p| p.len() <= 20 && p.chars().all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '+')).map(str::to_string);
    Ok(json!({"used_percentage": pct, "resets_on": resets, "plan": plan}))
}

/// claude.ai "Settings > Usage": Duet's own meter and the plan's week (to find the account). Only claude.ai; numbers and times only.
pub fn claude_usage(msg: &Value) -> Result<Value, &'static str> {
    if msg.get("host").and_then(|v| v.as_str()) != Some("claude.ai") {
        return Err("host not allowed");
    }
    // the struct drops every field it does not know
    let p: geeknet_core::claudepage::ClaudePage = serde_json::from_value(msg.get("usage").cloned().unwrap_or_default()).map_err(|_| "bad usage")?;
    if !p.valid() {
        return Err("bad usage");
    }
    serde_json::to_value(p).map_err(|_| "encode")
}

fn post(port: u16, token: &str, body: &[u8]) -> std::io::Result<u16> {
    post_to(port, token, "/ingest/observation", body)
}

fn post_to(port: u16, token: &str, path: &str, body: &[u8]) -> std::io::Result<u16> {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    write!(s, "POST {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    s.write_all(body)?;
    let mut resp = String::new();
    let _ = s.read_to_string(&mut resp);
    Ok(resp.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0))
}

pub fn handle_message(msg: &Value, token: Option<&str>, machine: &str, port: u16) -> Value {
    if msg.get("kind").and_then(|v| v.as_str()) == Some("browser_conversation") {
        let body = match conversation_meta(msg) {
            Ok(b) => b,
            Err(e) => return json!({"ok": false, "error": e}),
        };
        let Some(token) = token else { return json!({"ok": false, "error": "app_token_unavailable"}) };
        return match post_to(port, token, "/ingest/conversation", body.to_string().as_bytes()) {
            Ok(200) => json!({"ok": true, "ingested": true}),
            Ok(c) => json!({"ok": false, "error": format!("collector_http_{c}")}),
            Err(_) => json!({"ok": false, "error": "app_not_running"}),
        };
    }
    if msg.get("kind").and_then(|v| v.as_str()) == Some("browser_plan_usage") {
        let body = match plan_usage(msg) {
            Ok(b) => b,
            Err(e) => return json!({"ok": false, "error": e}),
        };
        let Some(token) = token else { return json!({"ok": false, "error": "app_token_unavailable"}) };
        return match post_to(port, token, "/ingest/plan_usage", body.to_string().as_bytes()) {
            Ok(200) => json!({"ok": true, "ingested": true}),
            Ok(c) => json!({"ok": false, "error": format!("collector_http_{c}")}),
            Err(_) => json!({"ok": false, "error": "app_not_running"}),
        };
    }
    if msg.get("kind").and_then(|v| v.as_str()) == Some("browser_claude_usage") {
        let body = match claude_usage(msg) {
            Ok(b) => b,
            Err(e) => return json!({"ok": false, "error": e}),
        };
        let Some(token) = token else { return json!({"ok": false, "error": "app_token_unavailable"}) };
        return match post_to(port, token, "/ingest/claude_usage", body.to_string().as_bytes()) {
            Ok(200) => json!({"ok": true, "ingested": true}),
            Ok(c) => json!({"ok": false, "error": format!("collector_http_{c}")}),
            Err(_) => json!({"ok": false, "error": "app_not_running"}),
        };
    }
    let obs = match to_observation(msg, machine) {
        Ok(Some(o)) => o,
        Ok(None) => return json!({"ok": true, "ingested": false, "reason": "collection_failure_not_ingested"}),
        Err(e) => return json!({"ok": false, "error": e}),
    };
    let Some(token) = token else { return json!({"ok": false, "error": "app_token_unavailable"}) };
    let body = match serde_json::to_vec(&obs) {
        Ok(b) => b,
        Err(_) => return json!({"ok": false, "error": "encode"}),
    };
    match post(port, token, &body) {
        Ok(200) => json!({"ok": true, "ingested": true}),
        Ok(c) => json!({"ok": false, "error": format!("collector_http_{c}")}),
        Err(_) => json!({"ok": false, "error": "app_not_running"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_conversation_names_and_source() {
        let m = json!({"kind": "browser_message", "id": "0b6f1c1e-7f5e", "host": "chatgpt.com", "conversation_id": "6761a2b3-aaaa-bbbb", "browser": "Chrome"});
        let o = to_observation(&m, "pc").unwrap().unwrap();
        assert_eq!(o.session_id.as_deref(), Some("chatgpt.com:6761a2b3-aaaa-bbbb"));
        assert_eq!(o.agent.as_deref(), Some("chatgpt.com (Chrome)"));
        let m = json!({"kind": "browser_message", "id": "0b6f1c1e-7f5e", "host": "chatgpt.com", "conversation_id": "x;drop table", "browser": "<b>"});
        let o = to_observation(&m, "pc").unwrap().unwrap();
        assert!(o.session_id.is_none());
        assert_eq!(o.agent.as_deref(), Some("chatgpt.com (דפדפן)"));
        let c = conversation_meta(&json!({"host": "chatgpt.com", "conversation_id": "6761a2b3-aaaa-bbbb", "title": " הצעת מחיר ללקוח\n "})).unwrap();
        assert_eq!(c, json!({"session_id": "chatgpt.com:6761a2b3-aaaa-bbbb", "title": "הצעת מחיר ללקוח"}));
        assert_eq!(conversation_meta(&json!({"host": "evil.com", "conversation_id": "6761a2b3-aaaa"})).unwrap_err(), "host not allowed");
    }

    #[test]
    fn framing_roundtrip_and_limits() {
        let mut buf = vec![];
        write_frame(&mut buf, &json!({"a": "שלום"})).unwrap();
        let v = read_frame(&mut buf.as_slice()).unwrap().unwrap();
        assert_eq!(v["a"], "שלום");
        let big = (MAX_FRAME + 1).to_le_bytes();
        assert!(read_frame(&mut big.as_slice()).is_err());
        assert!(read_frame(&mut [].as_slice()).unwrap().is_none());
    }
    #[test]
    fn only_allowlisted_hosts_and_healthy_reads() {
        let m = json!({"kind": "browser_observation", "host": "evil.com", "health": "ok"});
        assert_eq!(to_observation(&m, "pc").unwrap_err(), "host not allowed");
        let m = json!({"kind": "browser_observation", "host": "grok.com", "health": "selector_missing"});
        assert!(to_observation(&m, "pc").unwrap().is_none());
        let m = json!({"kind": "browser_observation", "host": "chatgpt.com", "health": "ok", "model_displayed": "Auto", "page": "1:a"});
        let o = to_observation(&m, "pc").unwrap().unwrap();
        assert_eq!(o.provider.as_deref(), Some("openai"));
        assert_eq!(o.usage.total(), None, "no token guessing from the page");
    }
    #[test]
    fn sent_message_is_one_request_with_unknown_tokens() {
        let m = json!({"kind": "browser_message", "id": "0b6f1c1e-7f5e-4c1e-9d43-1a2b3c4d5e6f", "host": "grok.com", "model_displayed": " Grok 4 ", "at": "2026-12-13T06:30:00Z"});
        let o = to_observation(&m, "pc").unwrap().unwrap();
        assert_eq!(o.provider.as_deref(), Some("xai"));
        assert_eq!(o.source_event_id, "msg:0b6f1c1e-7f5e-4c1e-9d43-1a2b3c4d5e6f");
        assert_eq!(o.model_displayed.as_deref(), Some("Grok 4"));
        assert_eq!(o.usage.total(), None, "tokens unknown, not 0");
        assert_eq!(o.event_time.as_deref(), Some("2026-12-13T06:30:00Z"));
        let g = to_observation(&json!({"kind": "browser_message", "id": "abcdef12-3456", "host": "gemini.google.com"}), "pc").unwrap().unwrap();
        assert_eq!(g.provider.as_deref(), Some("google"));
        assert!(g.model_displayed.is_none());
        assert_eq!(to_observation(&json!({"kind": "browser_message", "id": "abcdef12", "host": "evil.com"}), "pc").unwrap_err(), "host not allowed");
        assert_eq!(to_observation(&json!({"kind": "browser_message", "id": "x;drop", "host": "grok.com"}), "pc").unwrap_err(), "bad id");
        assert_eq!(to_observation(&json!({"kind": "browser_message", "host": "grok.com"}), "pc").unwrap_err(), "missing id");
    }

    #[test]
    fn app_down_is_reported_not_hidden() {
        let m = json!({"kind": "browser_observation", "host": "claude.ai", "health": "ok", "model_displayed": "X"});
        assert_eq!(handle_message(&m, None, "pc", 1)["error"], "app_token_unavailable");
        assert_eq!(handle_message(&m, Some("t"), "pc", 1)["error"], "app_not_running");
    }

    #[test]
    fn grok_plan_usage_numbers_only() {
        let b = plan_usage(&json!({"host": "grok.com", "used_percent": 4, "resets_on": "2026-12-20", "plan": "Plus"})).unwrap();
        assert_eq!(b, json!({"used_percentage": 4.0, "resets_on": "2026-12-20", "plan": "Plus"}));
        assert!(plan_usage(&json!({"host": "chatgpt.com", "used_percent": 4})).is_err());
        assert!(plan_usage(&json!({"host": "grok.com", "used_percent": 140})).is_err());
        assert!(plan_usage(&json!({"host": "grok.com", "used_percent": 4, "resets_on": "soon"})).is_err());
        let b = plan_usage(&json!({"host": "grok.com", "used_percent": 4, "plan": "<script>"})).unwrap();
        assert_eq!(b["plan"], Value::Null);
    }

    #[test]
    fn claude_usage_numbers_and_times_only() {
        let m = |host: &str, used: f64, reset: &str| json!({"host": host, "usage": {"week_percentage": 36, "week_resets_at": "2027-01-02T10:00:00Z", "email": "x@example.com",
            "duet": {"used_usd": used, "limit_usd": 500, "resets_at": reset}, "duet_day": null}});
        let b = claude_usage(&m("claude.ai", 302.92, "2027-01-02T10:00:00Z")).unwrap();
        assert_eq!(b["duet"]["used_usd"], json!(302.92));
        assert!(b.get("email").is_none(), "unknown fields are dropped");
        assert!(claude_usage(&m("grok.com", 1.0, "2027-01-02T10:00:00Z")).is_err());
        assert!(claude_usage(&m("claude.ai", -1.0, "2027-01-02T10:00:00Z")).is_err());
        assert!(claude_usage(&m("claude.ai", 1.0, "soon")).is_err());
        assert!(claude_usage(&json!({"host": "claude.ai"})).is_err());
    }
}
