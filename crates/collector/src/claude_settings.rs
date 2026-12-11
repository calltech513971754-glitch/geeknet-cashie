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
    // Already pointed at OUR loopback collector: a different bearer token there is a stale token of
    // ours (e.g. from an earlier install), not someone else's destination, so it is refreshed.
    let ours = env.get("OTEL_EXPORTER_OTLP_ENDPOINT").and_then(|x| x.as_str()) == Some(format!("http://127.0.0.1:{port}").as_str());
    for (k, v) in wanted_env(port, token) {
        match env.get(k).and_then(|x| x.as_str()) {
            Some(cur) if cur == v => {}
            Some(cur) if k == "OTEL_EXPORTER_OTLP_HEADERS" && cur.starts_with("Authorization=Bearer ") && (force || ours) => {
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
    if merge_session_hook(&mut root, port, token)? {
        changed.push("hooks.SessionStart".to_string());
    }
    Ok(Plan { new_settings: Value::Object(root), conflicts, changed_keys: changed })
}

pub fn hook_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/hooks/claude")
}

fn is_our_hook(h: &Value) -> bool {
    h.get("type").and_then(|t| t.as_str()) == Some("http")
        && h.get("url").and_then(|u| u.as_str()).is_some_and(|u| u.starts_with("http://127.0.0.1:") && u.ends_with("/hooks/claude"))
}

/// Add (or refresh) our `SessionStart` http hook so the app learns each session's project folder.
/// Other hooks are never removed or reordered. Returns true if anything changed.
fn merge_session_hook(root: &mut Map<String, Value>, port: u16, token: &str) -> Result<bool, String> {
    let want = serde_json::json!({
        "type": "http",
        "url": hook_url(port),
        "headers": { "Authorization": format!("Bearer {token}") },
        "timeout": 5
    });
    let hooks = root.entry("hooks").or_insert_with(|| Value::Object(Map::new()));
    let hooks = hooks.as_object_mut().ok_or("settings.json `hooks` is not an object")?;
    let groups = hooks.entry("SessionStart").or_insert_with(|| Value::Array(vec![]));
    let groups = groups.as_array_mut().ok_or("settings.json `hooks.SessionStart` is not a list")?;
    for g in groups.iter_mut() {
        if let Some(list) = g.get_mut("hooks").and_then(|l| l.as_array_mut()) {
            if let Some(h) = list.iter_mut().find(|h| is_our_hook(h)) {
                if *h == want {
                    return Ok(false);
                }
                *h = want;
                return Ok(true);
            }
        }
    }
    groups.push(serde_json::json!({ "hooks": [want] }));
    Ok(true)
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
    fn session_hook_is_added_once_and_keeps_other_hooks() {
        let ex = json!({"hooks": {"SessionStart": [{"matcher": "startup", "hooks": [{"type": "command", "command": "echo hi"}]}], "Stop": []}});
        let p = plan(&ex, 47821, "tok", false).unwrap();
        let ss = p.new_settings["hooks"]["SessionStart"].as_array().unwrap();
        assert_eq!(ss.len(), 2);
        assert_eq!(ss[0]["hooks"][0]["command"], "echo hi");
        assert_eq!(ss[1]["hooks"][0]["url"], "http://127.0.0.1:47821/hooks/claude");
        assert!(p.new_settings["hooks"]["Stop"].is_array());
        assert!(p.changed_keys.contains(&"hooks.SessionStart".to_string()));
        // idempotent
        let p2 = plan(&p.new_settings, 47821, "tok", false).unwrap();
        assert_eq!(p2.new_settings["hooks"]["SessionStart"].as_array().unwrap().len(), 2);
        assert!(!p2.changed_keys.contains(&"hooks.SessionStart".to_string()));
        // new token refreshes our hook in place
        let p3 = plan(&p.new_settings, 47821, "tok2", false).unwrap();
        let ss3 = p3.new_settings["hooks"]["SessionStart"].as_array().unwrap();
        assert_eq!(ss3.len(), 2);
        assert_eq!(ss3[1]["hooks"][0]["headers"]["Authorization"], "Bearer tok2");
        assert!(plan(&json!({"hooks": 3}), 1, "t", false).is_err());
    }

    #[test]
    fn stale_token_for_our_own_collector_is_refreshed() {
        let ex = json!({"env": {"OTEL_EXPORTER_OTLP_ENDPOINT": "http://127.0.0.1:47821", "OTEL_EXPORTER_OTLP_HEADERS": "Authorization=Bearer old"}});
        let p = plan(&ex, 47821, "new", false).unwrap();
        assert!(p.conflicts.is_empty());
        assert_eq!(p.new_settings["env"]["OTEL_EXPORTER_OTLP_HEADERS"], "Authorization=Bearer new");
        assert!(p.changed_keys.contains(&"OTEL_EXPORTER_OTLP_HEADERS".to_string()));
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
