//! Point Grok Build's opt-in external OpenTelemetry stream at the local collector through the
//! `[telemetry]` table of `~/.grok/config.toml` (or `$GROK_HOME/config.toml`), which both the CLI
//! and the desktop app read (xai-org/grok-build docs/user-guide/24-monitoring-usage.md and
//! 05-configuration.md, checked 2026-12-13). Grok Build has no config key for collector headers
//! (they are environment-only), so the endpoint carries a key derived from the collector token
//! that opens only the Grok ingest routes. With `http/protobuf` Grok Build appends `/v1/logs`.
//! Never silently replaces another destination; always backs up before writing; all content gates
//! (prompts, responses, tool details, tool content) are written as off.

use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, Item, Table};

#[derive(Debug)]
pub struct GrokPlan {
    pub new_text: String,
    /// Another telemetry destination is configured (shown without its path).
    pub conflict: Option<String>,
    pub changed: bool,
}

/// Key in the endpoint path: derived from the collector token, valid only on `/grok/<key>/v1/*`.
pub fn path_key(token: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"geeknet-grok-otel:");
    h.update(token.as_bytes());
    hex::encode(h.finalize())[..32].to_string()
}

pub fn endpoint(port: u16, token: &str) -> String {
    format!("http://127.0.0.1:{port}/grok/{}", path_key(token))
}

fn is_ours(ep: &str) -> bool {
    ep.strip_prefix("http://127.0.0.1:").and_then(|r| r.split_once('/')).is_some_and(|(port, rest)| port.parse::<u16>().is_ok() && rest.starts_with("grok/"))
}

/// Host part only: an endpoint may carry a secret in its path.
fn shown(ep: &str) -> String {
    let rest = ep.split_once("://").map_or(ep, |(_, r)| r);
    rest.split(['/', '?']).next().unwrap_or("").to_string()
}

pub fn plan(existing: &str, port: u16, token: &str, force: bool) -> Result<GrokPlan, String> {
    let mut doc: DocumentMut = existing.parse().map_err(|e| format!("config.toml של Grok פגום: {e}"))?;
    let tel = doc.entry("telemetry").or_insert_with(|| Item::Table(Table::new()));
    let tel = tel.as_table_mut().ok_or("config.toml של Grok: `telemetry` אינו טבלה")?;
    if !force {
        if let Some(ep) = tel.get("otel_endpoint").and_then(|v| v.as_str()) {
            if !is_ours(ep) {
                return Ok(GrokPlan { new_text: existing.to_string(), conflict: Some(shown(ep)), changed: false });
            }
        }
    }
    let ep = endpoint(port, token);
    let mut changed = false;
    for (k, want) in [("otel_endpoint", ep.as_str()), ("otel_protocol", "http/protobuf"), ("otel_logs_exporter", "otlp")] {
        if tel.get(k).and_then(|v| v.as_str()) != Some(want) {
            tel.insert(k, value(want));
            changed = true;
        }
    }
    for (k, want) in [("otel_enabled", true), ("otel_log_user_prompts", false), ("otel_log_assistant_responses", false), ("otel_log_tool_details", false), ("otel_log_tool_content", false)] {
        if tel.get(k).and_then(|v| v.as_bool()) != Some(want) {
            tel.insert(k, value(want));
            changed = true;
        }
    }
    Ok(GrokPlan { new_text: if changed { doc.to_string() } else { existing.to_string() }, conflict: None, changed })
}

/// True when this config already sends Grok Build telemetry to our collector with the current token.
pub fn points_here(config_text: &str, port: u16, token: &str) -> bool {
    plan(config_text, port, token, false).is_ok_and(|p| !p.changed && p.conflict.is_none())
}

pub fn default_config_path() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("GROK_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h).join("config.toml"));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".grok").join("config.toml"))
}

/// Grok Build was used on this PC (its home folder exists).
pub fn present() -> bool {
    default_config_path().and_then(|p| p.parent().map(Path::exists)).unwrap_or(false)
}

/// Back up (timestamped copy), then write atomically.
pub fn apply(path: &Path, plan: &GrokPlan) -> std::io::Result<Option<PathBuf>> {
    let backup = if path.exists() {
        let b = path.with_extension(format!("toml.geeknet-backup-{}", chrono::Utc::now().format("%Y%m%dT%H%M%SZ")));
        std::fs::copy(path, &b)?;
        Some(b)
    } else {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        None
    };
    let tmp = path.with_extension("toml.geeknet-tmp");
    std::fs::write(&tmp, plan.new_text.as_bytes())?;
    std::fs::rename(&tmp, path)?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_telemetry_keeps_the_rest_and_keeps_content_off() {
        let src = "# my grok config\n[models]\ndefault = \"grok-4.7\"\n\n[telemetry]\ntrace_upload = false\notel_log_user_prompts = true\n";
        let p = plan(src, 47821, "tok", false).unwrap();
        assert!(p.changed && p.conflict.is_none());
        assert!(p.new_text.contains("# my grok config") && p.new_text.contains("default = \"grok-4.7\""));
        let doc: DocumentMut = p.new_text.parse().unwrap();
        let t = &doc["telemetry"];
        assert_eq!(t["trace_upload"].as_bool(), Some(false));
        assert_eq!(t["otel_enabled"].as_bool(), Some(true));
        assert_eq!(t["otel_logs_exporter"].as_str(), Some("otlp"));
        assert_eq!(t["otel_protocol"].as_str(), Some("http/protobuf"));
        assert_eq!(t["otel_endpoint"].as_str(), Some(endpoint(47821, "tok").as_str()));
        for gate in ["otel_log_user_prompts", "otel_log_assistant_responses", "otel_log_tool_details", "otel_log_tool_content"] {
            assert_eq!(t[gate].as_bool(), Some(false), "{gate}");
        }
        // the collector token itself is never written, only the derived key
        assert!(!p.new_text.contains("tok\"") && !p.new_text.contains("/tok"));
        assert!(points_here(&p.new_text, 47821, "tok"));
        assert!(!points_here(&p.new_text, 47821, "other"));
        assert!(!points_here(src, 47821, "tok"));
        // our own older token is refreshed without force
        assert!(plan(&p.new_text, 47821, "new", false).unwrap().changed);
    }

    #[test]
    fn another_destination_is_a_conflict_and_its_path_is_not_shown() {
        let src = "[telemetry]\notel_enabled = true\notel_endpoint = \"https://collector.corp.example:4318/secret-path\"\n";
        let p = plan(src, 47821, "tok", false).unwrap();
        assert_eq!(p.conflict.as_deref(), Some("collector.corp.example:4318"));
        assert!(!p.changed && p.new_text == src);
        assert!(plan(src, 47821, "tok", true).unwrap().changed);
        assert!(plan("[telemetry\n", 47821, "tok", false).is_err());
        assert!(plan("telemetry = 1\n", 47821, "tok", false).is_err());
    }
}
