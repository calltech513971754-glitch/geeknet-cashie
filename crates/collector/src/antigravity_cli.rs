//! Gemini · Antigravity: plan quota, conversation name and tokens from the Antigravity CLI's
//! documented status line (antigravity.google/docs/cli/statusline, checked 2026-12-17).
//!
//! The CLI pipes a JSON payload to the `statusLine.command` set in
//! `~/.gemini/antigravity-cli/settings.json`. We read only:
//! * `quota` — keyed by quota bucket id, each with `remaining_fraction` (0-1) or `remaining_amount`,
//!   `reset_time` (ISO 8601), `reset_in_seconds`, optional `disabled`;
//! * `conversation_id` / `session_id`, `conversation_title`, `model.id`, `version`, `email`;
//! * `context_window.total_input_tokens` / `total_output_tokens` (running totals of the conversation).
//!
//! Paths, workspace, git state and everything else are dropped. Google offers no read-only quota
//! API and does not allow third-party calls to Antigravity endpoints, so the status line (and the
//! `agy usage` command a person runs) is the only permitted source. It covers the CLI only; the
//! Antigravity IDE and the Gemini app/site report no quota anywhere we may read.

use chrono::{DateTime, Duration, Utc};
use geeknet_core::model::Observation;
use geeknet_core::plan::{StatusReport, WindowReport};
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub const SOURCE: &str = "antigravity_cli_statusline";
pub const PROVIDER: &str = "google";
pub const SESSION_PREFIX: &str = "antigravity:";

/// One status line payload, reduced to what this app keeps.
#[derive(Debug, Clone, PartialEq)]
pub struct AgReport {
    pub status: StatusReport,
    pub email: Option<String>,
    /// Running totals of the conversation (input, output). None when the CLI did not send them.
    pub totals: Option<(u64, u64)>,
}

fn s(v: Option<&Value>, max: usize) -> Option<String> {
    let t = v?.as_str()?.trim();
    (!t.is_empty()).then(|| t.chars().take(max).collect())
}

/// Window name for a quota bucket. The bucket ids are not documented, so the name only says
/// "weekly" / "5 hours" when the id itself says so; otherwise it stays a plain quota.
pub fn window_name(bucket: &str) -> String {
    let clean: String = bucket.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ')).take(60).collect();
    let l = clean.to_lowercase();
    let base = if l.contains("week") || l.contains("7d") || l.contains("7_day") || l.contains("seven") {
        "seven_day"
    } else if l.contains("5h") || l.contains("five") || l.contains("hour") || l.contains("5_hour") {
        "five_hour"
    } else {
        "quota"
    };
    format!("{base}:{clean}")
}

/// Parse the status line payload. `keep_name = false` drops the conversation title (user setting).
pub fn parse(v: &Value, keep_name: bool, now: DateTime<Utc>) -> Option<AgReport> {
    let conv = s(v.get("conversation_id"), 200).or_else(|| s(v.get("session_id"), 200));
    let mut windows = vec![];
    if let Some(Value::Object(q)) = v.get("quota") {
        for (bucket, e) in q {
            if bucket.is_empty() || bucket.len() > 80 || e.get("disabled").and_then(|d| d.as_bool()) == Some(true) {
                continue;
            }
            // a count without a total cannot become a percentage: skipped, never guessed
            let Some(frac) = e.get("remaining_fraction").and_then(|f| f.as_f64()).filter(|f| f.is_finite() && (0.0..=1.0).contains(f)) else { continue };
            let resets_at = e
                .get("reset_time")
                .and_then(|t| t.as_str())
                .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                .map(|d| d.with_timezone(&Utc).to_rfc3339())
                .or_else(|| e.get("reset_in_seconds").and_then(|n| n.as_f64()).filter(|n| n.is_finite() && *n >= 0.0).map(|n| (now + Duration::seconds(n as i64)).to_rfc3339()));
            windows.push(WindowReport {
                window: window_name(bucket),
                used_percentage: ((1.0 - frac) * 1000.0).round() / 10.0,
                resets_at,
                used_usd: None,
                limit_usd: None,
                observed_at: None,
            });
        }
    }
    windows.sort_by(|a, b| a.window.cmp(&b.window));
    // no conversation yet: the quota still belongs to the signed-in account
    let email = s(v.get("email"), 320).filter(|e| e.contains('@'));
    let session_id = match (&conv, &email) {
        (Some(c), _) => format!("{SESSION_PREFIX}{c}"),
        (None, Some(e)) => format!("{SESSION_PREFIX}quota:{}", account_id(e)),
        (None, None) if !windows.is_empty() => format!("{SESSION_PREFIX}quota:default"),
        _ => return None,
    };
    let cw = v.get("context_window");
    let tot = |k: &str| cw.and_then(|c| c.get(k)).and_then(|n| n.as_u64());
    let totals = match (tot("total_input_tokens"), tot("total_output_tokens")) {
        (Some(i), Some(o)) if conv.is_some() && i + o > 0 => Some((i, o)),
        _ => None,
    };
    Some(AgReport {
        status: StatusReport {
            session_id,
            session_name: if keep_name { s(v.get("conversation_title"), 200) } else { None },
            model: s(v.get("model").and_then(|m| m.get("id")), 100),
            client_version: s(v.get("version"), 40),
            windows,
            observed_at: None,
        },
        email,
        totals,
    })
}

/// Parse the documented `agy usage --json` output (checked on a real CLI 1.6.1, 2026-12-19):
/// `command.data.groups[].buckets[]` with `id`, `remaining_fraction`, `reset_time`. The command uses no
/// model turns. The buckets become the same quota windows the status line gives, under the account's
/// quota session (no conversation, no tokens).
pub fn parse_usage(v: &Value, now: DateTime<Utc>) -> Option<AgReport> {
    let groups = v.pointer("/command/data/groups")?.as_array()?;
    let mut quota = Map::new();
    for g in groups {
        for b in g.get("buckets").and_then(|b| b.as_array()).into_iter().flatten() {
            let Some(id) = b.get("id").and_then(|i| i.as_str()) else { continue };
            quota.insert(id.to_string(), json!({"remaining_fraction": b.get("remaining_fraction"), "reset_time": b.get("reset_time")}));
        }
    }
    if quota.is_empty() {
        return None;
    }
    let mut r = parse(&json!({ "quota": quota }), false, now)?;
    r.status.client_version = Some("agy usage".into());
    Some(r)
}

/// Local id of an Antigravity sign-in (no e-mail inside the id).
pub fn account_id(email: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("antigravity-{}", &hex::encode(Sha256::digest(email.trim().to_lowercase().as_bytes()))[..16])
}

/// One request for the tokens added since the previous report of the same conversation.
/// `prev` = totals already counted. Returns None when nothing new was used.
pub fn delta_observation(r: &AgReport, prev: Option<(u64, u64)>, machine: &str, now: DateTime<Utc>) -> Option<Observation> {
    let (i, o) = r.totals?;
    let (pi, po) = prev.unwrap_or((0, 0));
    // a smaller total means the CLI restarted the count (e.g. /clear): count from zero again
    let (di, d_o) = if i < pi || o < po { (i, o) } else { (i - pi, o - po) };
    if di + d_o == 0 {
        return None;
    }
    let t = now.to_rfc3339();
    Some(Observation {
        source: SOURCE.into(),
        source_event_id: format!("{}:{i}:{o}", r.status.session_id),
        provider: Some(PROVIDER.into()),
        channel: Some("cli".into()),
        machine: Some(machine.to_string()),
        account_id: r.email.as_deref().map(account_id),
        session_id: Some(r.status.session_id.clone()),
        agent: Some("Antigravity CLI".into()),
        model_reported: r.status.model.clone(),
        ended_at: Some(t.clone()),
        event_time: Some(t),
        status: Some("ok".into()),
        usage: geeknet_core::usage::NormalizedUsage { input_total: Some(di), output_total: Some(d_o), ..Default::default() },
        raw_usage: Some(json!({"total_input_tokens": i, "total_output_tokens": o}).to_string()),
        is_final: true,
        ..Default::default()
    })
}

// ------------------------------------------------------------------ settings

pub fn default_settings_path() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".gemini").join("antigravity-cli").join("settings.json"))
}

pub fn statusline_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/hooks/antigravity/statusline")
}

#[derive(Debug)]
pub struct AgPlan {
    pub new_settings: Value,
    /// The user has a status line command of their own (never replaced without force).
    pub conflict: Option<String>,
    pub changed: bool,
}

/// Add our `statusLine` (shown under the CLI's own line, `stack_with_default`), keep all else.
pub fn plan(existing: &Value, command: &str, force: bool) -> Result<AgPlan, String> {
    let mut root = match existing {
        Value::Object(m) => m.clone(),
        Value::Null => Map::new(),
        _ => return Err("settings.json של Antigravity CLI אינו אובייקט JSON".into()),
    };
    let want = json!({"type": "command", "command": command, "stack_with_default": true});
    if let Some(cur) = root.get("statusLine") {
        let cmd = cur.get("command").and_then(|c| c.as_str()).unwrap_or("");
        if !cmd.is_empty() && !cmd.contains(crate::claude_settings::STATUSLINE_SCRIPT_STEM) && !force {
            return Ok(AgPlan { new_settings: existing.clone(), conflict: Some(cmd.chars().take(120).collect()), changed: false });
        }
        if *cur == want {
            return Ok(AgPlan { new_settings: existing.clone(), conflict: None, changed: false });
        }
    }
    root.insert("statusLine".into(), want);
    Ok(AgPlan { new_settings: Value::Object(root), conflict: None, changed: true })
}

/// The settings file is ours to set up when it exists or the CLI's folder does.
pub fn present() -> bool {
    default_settings_path().and_then(|p| p.parent().map(Path::to_path_buf)).is_some_and(|d| d.is_dir())
}

pub fn read(path: &Path) -> Result<Value, String> {
    match std::fs::read_to_string(path) {
        Ok(t) if t.trim().is_empty() => Ok(Value::Null),
        Ok(t) => serde_json::from_str(&t).map_err(|_| "settings.json של Antigravity CLI מכיל הערות או JSON לא תקין. לא שיניתי אותו".to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(e.to_string()),
    }
}

/// Back up (timestamped copy), then write atomically.
pub fn apply(path: &Path, plan: &AgPlan) -> std::io::Result<Option<PathBuf>> {
    let backup = if path.exists() {
        let b = path.with_extension(format!("json.geeknet-backup-{}", Utc::now().format("%Y%m%dT%H%M%SZ")));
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

    fn payload() -> Value {
        json!({
            "cwd": "C:/secret/project", "session_id": "c-1", "conversation_id": "c-1", "conversation_title": "Fix login",
            "transcript_path": "C:/Users/x/.gemini/t.jsonl", "model": {"id": "gemini-3-pro", "display_name": "Gemini 3 Pro"},
            "version": "1.6.0", "email": "Someone@Example.com",
            "context_window": {"total_input_tokens": 1200, "total_output_tokens": 300, "context_window_size": 1000000},
            "quota": {
                "gemini-pro-weekly": {"remaining_fraction": 0.993, "reset_time": "2026-12-18T22:54:00Z", "reset_in_seconds": 100},
                "gemini-pro-5h": {"remaining_fraction": 1.0, "reset_in_seconds": 3600},
                "claude": {"remaining_amount": 12, "reset_time": "2026-12-19T00:00:00Z"},
                "gpt": {"remaining_fraction": 0.5, "disabled": true}
            }
        })
    }

    #[test]
    fn reads_quota_name_tokens_and_nothing_private() {
        let now = DateTime::parse_from_rfc3339("2026-12-17T20:00:00Z").unwrap().with_timezone(&Utc);
        let r = parse(&payload(), true, now).unwrap();
        assert_eq!(r.status.session_id, "antigravity:c-1");
        assert_eq!(r.status.session_name.as_deref(), Some("Fix login"));
        assert_eq!(r.status.model.as_deref(), Some("gemini-3-pro"));
        assert_eq!(r.totals, Some((1200, 300)));
        let w: Vec<_> = r.status.windows.iter().map(|w| (w.window.as_str(), w.used_percentage, w.resets_at.clone())).collect();
        assert_eq!(w, vec![
            ("five_hour:gemini-pro-5h", 0.0, Some("2026-12-17T21:00:00+00:00".to_string())),
            ("seven_day:gemini-pro-weekly", 0.7, Some("2026-12-18T22:54:00+00:00".to_string())),
        ]);
        let dbg = format!("{r:?}");
        assert!(!dbg.contains("secret") && !dbg.contains("t.jsonl"));
        assert!(parse(&payload(), false, now).unwrap().status.session_name.is_none());
    }

    #[test]
    fn quota_without_conversation_belongs_to_the_account() {
        let r = parse(&json!({"conversation_id": "", "email": "a@b.co", "quota": {"x": {"remaining_fraction": 0.4}}}), true, Utc::now()).unwrap();
        assert_eq!(r.status.session_id, format!("antigravity:quota:{}", account_id("A@b.co")));
        assert_eq!(r.status.windows[0].window, "quota:x");
        assert!((r.status.windows[0].used_percentage - 60.0).abs() < 1e-9);
        assert!(r.totals.is_none());
        assert!(parse(&json!({"cwd": "/x"}), true, Utc::now()).is_none());
    }

    #[test]
    fn tokens_are_counted_once_per_increase() {
        let now = Utc::now();
        let r = parse(&payload(), true, now).unwrap();
        let o = delta_observation(&r, None, "pc", now).unwrap();
        assert_eq!((o.usage.input_total, o.usage.output_total), (Some(1200), Some(300)));
        assert_eq!(o.account_id, Some(account_id("someone@example.com")));
        let o2 = delta_observation(&r, Some((1000, 250)), "pc", now).unwrap();
        assert_eq!((o2.usage.input_total, o2.usage.output_total), (Some(200), Some(50)));
        assert!(delta_observation(&r, Some((1200, 300)), "pc", now).is_none());
        // count restarted
        let o3 = delta_observation(&r, Some((5000, 900)), "pc", now).unwrap();
        assert_eq!(o3.usage.input_total, Some(1200));
    }

    #[test]
    fn statusline_added_once_and_never_steals_users_own() {
        let p = plan(&json!({"theme": "dark"}), "powershell -File \"C:/u/geeknet-statusline.ps1\"", false).unwrap();
        assert!(p.changed && p.conflict.is_none());
        assert_eq!(p.new_settings["theme"], "dark");
        assert_eq!(p.new_settings["statusLine"]["stack_with_default"], true);
        assert!(!plan(&p.new_settings, "powershell -File \"C:/u/geeknet-statusline.ps1\"", false).unwrap().changed);
        let mine = json!({"statusLine": {"command": "~/my.sh"}});
        let c = plan(&mine, "x geeknet-statusline", false).unwrap();
        assert_eq!(c.conflict.as_deref(), Some("~/my.sh"));
        assert_eq!(c.new_settings, mine);
        assert!(plan(&mine, "x geeknet-statusline", true).unwrap().changed);
    }
    #[test]
    fn agy_usage_json_becomes_quota_windows() {
        let v: Value = serde_json::from_str(r#"{"conversation_id":"","status":"SUCCESS","command":{"name":"usage","data":{"groups":[
            {"name":"Gemini Models","buckets":[
                {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.9996845126152039,"reset_time":"2026-12-26T15:39:06Z"},
                {"id":"gemini-5h","window":"5h","remaining_fraction":0.75,"reset_time":"2026-12-19T20:39:06Z"}]},
            {"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","remaining_fraction":1},{"id":"3p-5h","remaining_fraction":1}]}]}}}"#).unwrap();
        let r = parse_usage(&v, Utc::now()).unwrap();
        assert_eq!(r.status.session_id, "antigravity:quota:default");
        assert!(r.totals.is_none() && r.status.session_name.is_none());
        let w: Vec<(&str, f64)> = r.status.windows.iter().map(|w| (w.window.as_str(), w.used_percentage)).collect();
        assert_eq!(w, vec![("five_hour:3p-5h", 0.0), ("five_hour:gemini-5h", 25.0), ("seven_day:3p-weekly", 0.0), ("seven_day:gemini-weekly", 0.0)]);
        assert!(r.status.windows[1].resets_at.as_deref().unwrap().starts_with("2026-12-19T20:39:06"));
        assert!(parse_usage(&serde_json::json!({"status":"ERROR"}), Utc::now()).is_none());
    }

}
