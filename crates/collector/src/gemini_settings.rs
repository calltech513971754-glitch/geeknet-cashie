//! Point Gemini CLI telemetry at the local collector via the `telemetry` block of the user's
//! `~/.gemini/settings.json` (geminicli.com/docs/cli/telemetry, checked 2026-12-13). With
//! `otlpProtocol = "http"` Gemini CLI appends `/v1/logs`, `/v1/traces`, `/v1/metrics` to the
//! endpoint and sends OTLP/JSON (packages/core/src/telemetry/sdk.ts, checked 2026-12-13).
//! Never silently replaces another destination; always backs up before writing; prompts stay off.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct GeminiPlan {
    pub new_settings: Value,
    /// Another telemetry destination is configured (endpoint / target shown, never headers).
    pub conflict: Option<String>,
    pub changed: bool,
}

pub fn endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

fn is_ours(ep: &str) -> bool {
    ep.trim_end_matches('/').starts_with("http://127.0.0.1:") && !ep.trim_end_matches('/')["http://127.0.0.1:".len()..].contains('/')
}

pub fn plan(existing: &Value, port: u16, token: &str, force: bool) -> Result<GeminiPlan, String> {
    let mut root = match existing {
        Value::Object(m) => m.clone(),
        Value::Null => Map::new(),
        _ => return Err("settings.json של Gemini אינו אובייקט JSON".into()),
    };
    let mut tel = match root.get("telemetry") {
        Some(Value::Object(m)) => m.clone(),
        None => Map::new(),
        Some(_) => return Err("settings.json של Gemini: `telemetry` אינו אובייקט".into()),
    };
    if !force {
        if let Some(ep) = tel.get("otlpEndpoint").and_then(|v| v.as_str()) {
            if !is_ours(ep) {
                return Ok(GeminiPlan { new_settings: existing.clone(), conflict: Some(ep.to_string()), changed: false });
            }
        }
        if tel.get("target").and_then(|v| v.as_str()) == Some("gcp") {
            return Ok(GeminiPlan { new_settings: existing.clone(), conflict: Some("target = gcp".into()), changed: false });
        }
        if tel.get("outfile").and_then(|v| v.as_str()).is_some_and(|s| !s.is_empty()) {
            return Ok(GeminiPlan { new_settings: existing.clone(), conflict: Some("outfile".into()), changed: false });
        }
    }
    let wanted = [
        ("enabled", json!(true)),
        ("target", json!("local")),
        ("otlpEndpoint", json!(endpoint(port))),
        ("otlpProtocol", json!("http")),
        ("logPrompts", json!(false)),
        ("otlpHeaders", json!({ "Authorization": format!("Bearer {token}") })),
    ];
    let mut changed = false;
    for (k, v) in wanted {
        if tel.get(k) != Some(&v) {
            tel.insert(k.into(), v);
            changed = true;
        }
    }
    if force && tel.remove("outfile").is_some() {
        changed = true;
    }
    root.insert("telemetry".into(), Value::Object(tel));
    Ok(GeminiPlan { new_settings: Value::Object(root), conflict: None, changed })
}

pub fn default_settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".gemini").join("settings.json"))
}

/// Read the current file. A missing file is an empty object; a file we cannot parse (e.g. it has
/// comments) is an error so it is never overwritten.
pub fn read(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(s) if s.trim().is_empty() => Ok(Value::Null),
        Ok(s) => serde_json::from_str(&s).map_err(|_| "settings.json של Gemini מכיל הערות או JSON לא תקין. לא שיניתי אותו".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(e.to_string()),
    }
}

/// Back up (timestamped copy), then write atomically.
pub fn apply(path: &Path, plan: &GeminiPlan) -> std::io::Result<Option<PathBuf>> {
    let backup = if path.exists() {
        let b = path.with_extension(format!("json.geeknet-backup-{}", chrono::Utc::now().format("%Y%m%dT%H%M%SZ")));
        std::fs::copy(path, &b)?;
        Some(b)
    } else {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        None
    };
    let tmp = path.with_extension("json.geeknet-tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(&plan.new_settings)?)?;
    std::fs::rename(&tmp, path)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_telemetry_and_keeps_other_settings() {
        let ex = json!({"theme": "Default", "telemetry": {"traces": false}});
        let p = plan(&ex, 47821, "tok", false).unwrap();
        assert!(p.changed && p.conflict.is_none());
        let t = &p.new_settings["telemetry"];
        assert_eq!(p.new_settings["theme"], "Default");
        assert_eq!(t["traces"], false);
        assert_eq!(t["enabled"], true);
        assert_eq!(t["otlpEndpoint"], "http://127.0.0.1:47821");
        assert_eq!(t["otlpProtocol"], "http");
        assert_eq!(t["logPrompts"], false);
        assert_eq!(t["otlpHeaders"]["Authorization"], "Bearer tok");
        assert!(!plan(&p.new_settings, 47821, "tok", false).unwrap().changed);
        // our own older port/token is refreshed without force
        let again = plan(&p.new_settings, 50000, "new", false).unwrap();
        assert!(again.conflict.is_none() && again.new_settings["telemetry"]["otlpEndpoint"] == "http://127.0.0.1:50000");
    }

    #[test]
    fn never_silently_replaces_another_destination() {
        let ex = json!({"telemetry": {"enabled": true, "otlpEndpoint": "https://otel.example.com:4318"}});
        let p = plan(&ex, 1, "t", false).unwrap();
        assert_eq!(p.conflict.as_deref(), Some("https://otel.example.com:4318"));
        assert_eq!(p.new_settings, ex);
        assert!(plan(&json!({"telemetry": {"target": "gcp"}}), 1, "t", false).unwrap().conflict.is_some());
        assert!(plan(&json!({"telemetry": {"outfile": "/tmp/x"}}), 1, "t", false).unwrap().conflict.is_some());
        let forced = plan(&ex, 1, "t", true).unwrap();
        assert!(forced.changed && forced.new_settings["telemetry"]["otlpEndpoint"] == "http://127.0.0.1:1");
    }

    #[test]
    fn refuses_files_it_cannot_parse_and_backs_up() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("settings.json");
        std::fs::write(&f, "{ // comment\n \"a\": 1 }").unwrap();
        assert!(read(&f).is_err());
        std::fs::write(&f, "{\"a\":1}").unwrap();
        let p = plan(&read(&f).unwrap(), 1, "t", false).unwrap();
        let b = apply(&f, &p).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(b).unwrap(), "{\"a\":1}");
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(now["a"], 1);
        assert_eq!(now["telemetry"]["enabled"], true);
        assert_eq!(read(&d.path().join("missing.json")).unwrap(), Value::Null);
    }
}
