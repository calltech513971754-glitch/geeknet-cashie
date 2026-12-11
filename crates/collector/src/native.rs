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
    if msg.get("kind").and_then(|v| v.as_str()) != Some("browser_observation") {
        return Err("unknown message");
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

fn post(port: u16, token: &str, body: &[u8]) -> std::io::Result<u16> {
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    write!(s, "POST /ingest/observation HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len())?;
    s.write_all(body)?;
    let mut resp = String::new();
    let _ = s.read_to_string(&mut resp);
    Ok(resp.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0))
}

pub fn handle_message(msg: &Value, token: Option<&str>, machine: &str, port: u16) -> Value {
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
    fn app_down_is_reported_not_hidden() {
        let m = json!({"kind": "browser_observation", "host": "claude.ai", "health": "ok", "model_displayed": "X"});
        assert_eq!(handle_message(&m, None, "pc", 1)["error"], "app_token_unavailable");
        assert_eq!(handle_message(&m, Some("t"), "pc", 1)["error"], "app_not_running");
    }
}
