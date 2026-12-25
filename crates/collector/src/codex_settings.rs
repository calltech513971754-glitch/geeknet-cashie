//! Point OpenAI Codex CLI telemetry at the local collector by adding an `[otel]` section to the
//! user's `~/.codex/config.toml` (or `$CODEX_HOME/config.toml`). Codex ignores `otel` in project
//! config files, so the user file is the target (developers.openai.com/codex/config-advanced,
//! checked 2026-12-11). Never silently replaces another exporter; always backs up before writing;
//! everything else in the file (comments, formatting, other tables) is preserved.

use std::path::{Path, PathBuf};
use toml_edit::{value, DocumentMut, InlineTable, Item, Table};

#[derive(Debug)]
pub struct CodexPlan {
    pub new_text: String,
    /// Another telemetry exporter is configured (endpoint shown, never headers).
    pub conflict: Option<String>,
    pub changed: bool,
}

pub fn logs_endpoint(port: u16) -> String {
    format!("http://127.0.0.1:{port}/v1/logs")
}

fn wanted_exporter(port: u16, token: &str) -> InlineTable {
    let mut headers = InlineTable::new();
    headers.insert("Authorization", format!("Bearer {token}").into());
    let mut http = InlineTable::new();
    http.insert("endpoint", logs_endpoint(port).into());
    http.insert("protocol", "json".into());
    http.insert("headers", toml_edit::Value::InlineTable(headers));
    let mut exp = InlineTable::new();
    exp.insert("otlp-http", toml_edit::Value::InlineTable(http));
    exp
}

/// The endpoint of an existing `otlp-http` exporter, if any.
fn existing_endpoint(otel: &Table) -> Option<String> {
    let exp = otel.get("exporter")?;
    let http = exp.get("otlp-http").or_else(|| exp.get("otlp-grpc"))?;
    http.get("endpoint").and_then(|e| e.as_str()).map(str::to_string)
}

fn is_ours(endpoint: &str) -> bool {
    endpoint.starts_with("http://127.0.0.1:") && endpoint.ends_with("/v1/logs")
}

/// True when this config exports Codex telemetry to our collector on this port with the current
/// token (a stale token gets 401 there, so that setup counts nothing).
pub fn points_here(config_text: &str, port: u16, token: &str) -> bool {
    let Ok(doc) = config_text.parse::<DocumentMut>() else { return false };
    let Some(http) = doc.get("otel").and_then(|o| o.get("exporter")).and_then(|e| e.get("otlp-http")) else { return false };
    http.get("endpoint").and_then(|e| e.as_str()) == Some(logs_endpoint(port).as_str())
        && http.get("headers").and_then(|h| h.get("Authorization")).and_then(|a| a.as_str()) == Some(format!("Bearer {token}").as_str())
}

pub fn plan(existing: &str, port: u16, token: &str, force: bool) -> Result<CodexPlan, String> {
    let mut doc: DocumentMut = existing.parse().map_err(|e| format!("config.toml פגום: {e}"))?;
    let otel = doc.entry("otel").or_insert_with(|| Item::Table(Table::new()));
    let otel = otel.as_table_mut().ok_or("config.toml: `otel` is not a table")?;
    let current_exporter = otel.get("exporter").map(|e| e.to_string());
    let disabled = otel.get("exporter").and_then(|e| e.as_str()).is_some_and(|s| s == "none");
    if let Some(ep) = existing_endpoint(otel) {
        if !is_ours(&ep) && !force {
            return Ok(CodexPlan { new_text: existing.to_string(), conflict: Some(ep), changed: false });
        }
    } else if current_exporter.is_some() && !disabled && !force {
        return Ok(CodexPlan { new_text: existing.to_string(), conflict: Some("exporter קיים אחר".into()), changed: false });
    }
    let want = wanted_exporter(port, token);
    let same = otel.get("exporter").and_then(|e| e.as_inline_table()).is_some_and(|t| t.to_string().trim() == want.to_string().trim());
    let mut changed = false;
    if !same {
        otel.insert("exporter", value(want));
        changed = true;
    }
    // Prompt content stays off: only counts and metadata are needed.
    if otel.get("log_user_prompt").and_then(|v| v.as_bool()) != Some(false) {
        otel.insert("log_user_prompt", value(false));
        changed = true;
    }
    Ok(CodexPlan { new_text: doc.to_string(), conflict: None, changed })
}

pub fn default_config_path() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("CODEX_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h).join("config.toml"));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".codex").join("config.toml"))
}

/// Back up (timestamped copy), then write atomically.
pub fn apply(path: &Path, plan: &CodexPlan) -> std::io::Result<Option<PathBuf>> {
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
    fn adds_otel_and_keeps_everything_else() {
        let src = "# my codex config\nmodel = \"gpt-5-codex\"\n\n[projects.\"C:/x\"]\ntrust_level = \"trusted\"\n";
        let p = plan(src, 47821, "tok", false).unwrap();
        assert!(p.changed && p.conflict.is_none());
        assert!(p.new_text.contains("# my codex config"));
        assert!(p.new_text.contains("trust_level = \"trusted\""));
        let doc: DocumentMut = p.new_text.parse().unwrap();
        let http = &doc["otel"]["exporter"]["otlp-http"];
        assert_eq!(http["endpoint"].as_str(), Some("http://127.0.0.1:47821/v1/logs"));
        assert_eq!(http["protocol"].as_str(), Some("json"));
        assert_eq!(http["headers"]["Authorization"].as_str(), Some("Bearer tok"));
        assert_eq!(doc["otel"]["log_user_prompt"].as_bool(), Some(false));
        assert!(points_here(&p.new_text, 47821, "tok"));
        assert!(!points_here(&p.new_text, 47821, "old-token") && !points_here(&p.new_text, 1, "tok") && !points_here(src, 47821, "tok"));
        // idempotent
        let again = plan(&p.new_text, 47821, "tok", false).unwrap();
        assert!(!again.changed);
    }

    #[test]
    fn never_silently_replaces_another_exporter() {
        let src = "[otel]\nexporter = { otlp-http = { endpoint = \"https://collector.example.com/v1/logs\", protocol = \"binary\" } }\n";
        let p = plan(src, 47821, "tok", false).unwrap();
        assert_eq!(p.conflict.as_deref(), Some("https://collector.example.com/v1/logs"));
        assert_eq!(p.new_text, src);
        let forced = plan(src, 47821, "tok", true).unwrap();
        assert!(forced.changed && forced.new_text.contains("127.0.0.1:47821"));
        // our own older port/token is refreshed without force
        let ours = plan(&forced.new_text, 50000, "new", false).unwrap();
        assert!(ours.conflict.is_none() && ours.new_text.contains("127.0.0.1:50000"));
        // exporter = "none" is not a conflict
        assert!(plan("[otel]\nexporter = \"none\"\n", 1, "t", false).unwrap().conflict.is_none());
    }

    #[test]
    fn apply_backs_up() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.toml");
        std::fs::write(&path, "model = \"x\"\n").unwrap();
        let p = plan("model = \"x\"\n", 1, "t", false).unwrap();
        let b = apply(&path, &p).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(b).unwrap(), "model = \"x\"\n");
        assert!(std::fs::read_to_string(&path).unwrap().contains("[otel]"));
    }
}
