//! Merge Claude Code telemetry settings into the user's `~/.claude/settings.json` `env` block.
//! Never silently replaces an existing telemetry destination; always backs up before writing.
//! Claude Code ignores OTEL exporter variables in project-level `.claude/settings.json`,
//! so this targets the user settings file (per docs checked 2026-12-11).

use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub key: String,
    pub existing: String,
    pub wanted: String,
}

#[derive(Debug)]
pub struct Plan {
    pub new_settings: Value,
    pub conflicts: Vec<Conflict>,
    pub changed_keys: Vec<String>,
}

pub fn wanted_env(port: u16, token: &str) -> Vec<(&'static str, String)> {
    vec![
        ("CLAUDE_CODE_ENABLE_TELEMETRY", "1".into()),
        ("OTEL_LOGS_EXPORTER", "otlp".into()),
        ("OTEL_METRICS_EXPORTER", "otlp".into()),
        ("OTEL_EXPORTER_OTLP_PROTOCOL", "http/json".into()),
        ("OTEL_EXPORTER_OTLP_ENDPOINT", format!("http://127.0.0.1:{port}")),
        ("OTEL_EXPORTER_OTLP_HEADERS", format!("Authorization=Bearer {token}")),
    ]
}

/// Compute the merged settings. Keys that already hold a *different* value are reported as
/// conflicts and left untouched unless `force` is set.
pub fn plan(existing: &Value, port: u16, token: &str, force: bool) -> Result<Plan, String> {
    let mut root = match existing {
        Value::Object(m) => m.clone(),
        Value::Null => Map::new(),
        _ => return Err("settings.json is not a JSON object".into()),
    };
    let mut env = match root.get("env") {
        Some(Value::Object(m)) => m.clone(),
        None => Map::new(),
        Some(_) => return Err("settings.json `env` is not an object".into()),
    };
    let mut conflicts = vec![];
    let mut changed = vec![];
    for (k, v) in wanted_env(port, token) {
        match env.get(k).and_then(|x| x.as_str()) {
            Some(cur) if cur == v => {}
            Some(cur) if k == "OTEL_EXPORTER_OTLP_HEADERS" && cur.starts_with("Authorization=Bearer ") && force => {
                env.insert(k.into(), Value::String(v));
                changed.push(k.to_string());
            }
            Some(cur) if !force => conflicts.push(Conflict {
                key: k.into(),
                existing: if k == "OTEL_EXPORTER_OTLP_HEADERS" { "[hidden]".into() } else { cur.to_string() },
                wanted: if k == "OTEL_EXPORTER_OTLP_HEADERS" { "[hidden]".into() } else { v },
            }),
            _ => {
                env.insert(k.into(), Value::String(v));
                changed.push(k.to_string());
            }
        }
    }
    root.insert("env".into(), Value::Object(env));
    Ok(Plan { new_settings: Value::Object(root), conflicts, changed_keys: changed })
}

pub fn default_settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude").join("settings.json"))
}

/// Apply a plan: back up the current file (timestamped copy), then write atomically.
pub fn apply(path: &Path, plan: &Plan) -> std::io::Result<Option<PathBuf>> {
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
    use serde_json::json;

    #[test]
    fn merges_without_touching_other_settings() {
        let ex = json!({"model": "opus", "env": {"FOO": "bar"}});
        let p = plan(&ex, 47821, "tok", false).unwrap();
        assert!(p.conflicts.is_empty());
        assert_eq!(p.new_settings["model"], "opus");
        assert_eq!(p.new_settings["env"]["FOO"], "bar");
        assert_eq!(p.new_settings["env"]["OTEL_EXPORTER_OTLP_PROTOCOL"], "http/json");
    }

    #[test]
    fn existing_destination_is_a_conflict_not_overwritten() {
        let ex = json!({"env": {"OTEL_EXPORTER_OTLP_ENDPOINT": "https://corp-collector:4318", "OTEL_EXPORTER_OTLP_HEADERS": "x=secret"}});
        let p = plan(&ex, 47821, "tok", false).unwrap();
        assert_eq!(p.new_settings["env"]["OTEL_EXPORTER_OTLP_ENDPOINT"], "https://corp-collector:4318");
        assert_eq!(p.conflicts.len(), 2);
        assert!(!format!("{:?}", p.conflicts).contains("secret"));
    }

    #[test]
    fn apply_backs_up_and_writes() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("settings.json");
        std::fs::write(&f, "{\"a\":1}").unwrap();
        let p = plan(&serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap(), 1, "t", false).unwrap();
        let b = apply(&f, &p).unwrap().unwrap();
        assert_eq!(std::fs::read_to_string(b).unwrap(), "{\"a\":1}");
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        assert_eq!(now["a"], 1);
        assert_eq!(now["env"]["CLAUDE_CODE_ENABLE_TELEMETRY"], "1");
    }
}
