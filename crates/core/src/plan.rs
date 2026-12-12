//! Subscription plan windows ("how much is left and when does it reset") and conversation names.
//!
//! Source: the JSON that Claude Code passes on stdin to its status line command
//! (code.claude.com/docs/en/statusline, checked 2026-12-12):
//! * `rate_limits.five_hour` / `rate_limits.seven_day`: `used_percentage` (0-100) and `resets_at`
//!   (Unix epoch seconds). Present only for claude.ai Pro/Max/Ultra subscribers, only after the first
//!   API response of a session; each window may be absent; Claude Code drops a window once it reset.
//! * `rate_limits.spend_limit`: the same plus optional `used_usd`, `limit_usd`, `period` (gateway only).
//! * `session_name`: the custom (`/rename`) or AI-generated conversation title, when one exists.
//!
//! The status line JSON carries no account id. A session is tied to its account through the
//! `user.account_uuid` that Claude Code's OpenTelemetry events carry for the same `session.id`.
//! Nothing here is guessed: an unknown value stays `None` and is shown as unknown.

use crate::store::{now, Result, Store, StoreError};
use chrono::{DateTime, Duration, Local, TimeZone, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowReport {
    /// `five_hour`, `seven_day`, `spend_limit`, or any other window Claude Code adds later.
    pub window: String,
    pub used_percentage: f64,
    /// RFC 3339 (UTC). None when Claude Code did not send it.
    pub resets_at: Option<String>,
    pub used_usd: Option<String>,
    pub limit_usd: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusReport {
    pub session_id: String,
    pub session_name: Option<String>,
    pub model: Option<String>,
    pub client_version: Option<String>,
    pub windows: Vec<WindowReport>,
}

const MAX_NAME: usize = 200;

fn short_str(v: Option<&Value>, max: usize) -> Option<String> {
    let s = v?.as_str()?.trim();
    if s.is_empty() {
        return None;
    }
    Some(s.chars().take(max).collect())
}

fn epoch_to_rfc3339(v: Option<&Value>) -> Option<String> {
    let n = v?.as_f64()?;
    if !(n.is_finite() && n > 0.0) {
        return None;
    }
    Utc.timestamp_opt(n as i64, 0).single().map(|d| d.to_rfc3339())
}

fn money_str(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

/// Parse the status line stdin JSON. Only the fields listed in the module docs are read; paths,
/// working directories, git state and everything else are dropped here. `keep_name = false`
/// drops the conversation name too (user setting).
pub fn parse_statusline(v: &Value, keep_name: bool) -> Option<StatusReport> {
    let session_id = short_str(v.get("session_id"), MAX_NAME)?;
    let mut windows = vec![];
    if let Some(Value::Object(rl)) = v.get("rate_limits") {
        for (name, w) in rl {
            if name.len() > 40 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                continue;
            }
            let Some(pct) = w.get("used_percentage").and_then(|p| p.as_f64()).filter(|p| p.is_finite() && *p >= 0.0) else { continue };
            windows.push(WindowReport {
                window: name.clone(),
                used_percentage: pct,
                resets_at: epoch_to_rfc3339(w.get("resets_at")),
                used_usd: money_str(w.get("used_usd")),
                limit_usd: money_str(w.get("limit_usd")),
            });
        }
    }
    windows.sort_by_key(|w| window_order(&w.window));
    Some(StatusReport {
        session_id,
        session_name: if keep_name { short_str(v.get("session_name"), MAX_NAME) } else { None },
        model: short_str(v.get("model").and_then(|m| m.get("id")), 100),
        client_version: short_str(v.get("version"), 40),
        windows,
    })
}

fn window_order(w: &str) -> u8 {
    match w {
        "five_hour" => 0,
        "seven_day" => 1,
        "spend_limit" => 2,
        _ => 3,
    }
}

/// Length of a rolling window, when it is a known one (used to count our own tokens inside it).
pub fn window_length(w: &str) -> Option<Duration> {
    match w {
        "five_hour" => Some(Duration::hours(5)),
        "seven_day" => Some(Duration::days(7)),
        _ => None,
    }
}

/// Short ASCII text printed by our status line script inside Claude Code (local time).
pub fn status_line_text(r: &StatusReport) -> String {
    let mut parts = vec!["GeekNet".to_string()];
    for w in &r.windows {
        let label = match w.window.as_str() {
            "five_hour" => "5h",
            "seven_day" => "7d",
            "spend_limit" => "spend",
            other => other,
        };
        let mut p = format!("{label} {:.0}%", w.used_percentage);
        if let Some(t) = w.resets_at.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()) {
            let local = t.with_timezone(&Local);
            let fmt = if w.window == "five_hour" { "%H:%M" } else { "%a %H:%M" };
            p.push_str(&format!(" (reset {})", local.format(fmt)));
        }
        parts.push(p);
    }
    if r.windows.is_empty() {
        parts.push("plan: n/a".into());
    }
    parts.join(" | ")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlanWindow {
    pub window: String,
    /// None once the window has reset after the last report (the new value is not known yet).
    pub used_percentage: Option<f64>,
    pub remaining_percentage: Option<f64>,
    pub resets_at: Option<String>,
    /// True when `resets_at` has passed since the last report.
    pub reset_since_report: bool,
    pub used_usd: Option<String>,
    pub limit_usd: Option<String>,
    /// When Claude Code last reported this window.
    pub observed_at: String,
    /// Tokens this app counted for the same account inside the current window (input + output,
    /// requests with both known). None when the window start is not known.
    pub tokens_in_window: Option<i64>,
    pub requests_in_window: Option<i64>,
    pub requests_without_tokens: Option<i64>,
    /// Same counts split by model (most tokens first). Empty when the window start is not known.
    #[serde(default)]
    pub by_model: Vec<ModelUsage>,
}

/// Tokens this app counted for one model inside a plan window. Anthropic reports the plan
/// percentage per subscription only, not per model, so this is our own count, never a quota.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ModelUsage {
    /// None = the request's model is not known.
    pub model: Option<String>,
    pub tokens: i64,
    pub requests: i64,
    pub requests_without_tokens: i64,
    /// Share of the window's counted tokens (0-100); None when nothing was counted.
    pub share_percentage: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlanAccountUsage {
    pub provider: String,
    /// Claude account uuid from telemetry; None when no telemetry event tied the session to one yet.
    pub account_id: Option<String>,
    pub account_label: Option<String>,
    pub organization_id: Option<String>,
    pub sessions: i64,
    pub last_session_name: Option<String>,
    pub windows: Vec<PlanWindow>,
    /// Where the numbers come from (shown in the UI).
    pub source: String,
}

impl Store {
    /// Save one status line report. Returns true when something new was stored (UI refresh).
    pub fn record_status(&self, r: &StatusReport, provider: &str, source: &str) -> Result<bool> {
        if r.session_id.is_empty() || r.session_id.len() > MAX_NAME {
            return Err(StoreError::Invalid("session_id must be 1-200 chars".into()));
        }
        let t = now();
        let before: Option<(Option<String>, Option<String>)> = self
            .conn
            .query_row("SELECT session_name, model FROM session_meta WHERE session_id=?1", [&r.session_id], |x| Ok((x.get(0)?, x.get(1)?)))
            .optional()?;
        let mut changed = match &before {
            None => true,
            Some((n, m)) => (r.session_name.is_some() && r.session_name != *n) || (r.model.is_some() && r.model != *m),
        };
        self.conn.execute(
            "INSERT INTO session_meta(session_id,session_name,model,client_version,source,first_seen_at,last_seen_at) VALUES(?1,?2,?3,?4,?5,?6,?6)
             ON CONFLICT(session_id) DO UPDATE SET session_name=COALESCE(excluded.session_name, session_name),
               model=COALESCE(excluded.model, model), client_version=COALESCE(excluded.client_version, client_version), last_seen_at=excluded.last_seen_at",
            params![r.session_id, r.session_name, r.model, r.client_version, source, t],
        )?;
        for w in &r.windows {
            let last: Option<(f64, Option<String>, Option<String>, Option<String>)> = self
                .conn
                .query_row(
                    "SELECT used_percentage, resets_at, used_usd, limit_usd FROM plan_limit_snapshots WHERE session_id=?1 AND window=?2 ORDER BY id DESC LIMIT 1",
                    params![r.session_id, w.window],
                    |x| Ok((x.get(0)?, x.get(1)?, x.get(2)?, x.get(3)?)),
                )
                .optional()?;
            let same = last.as_ref().is_some_and(|(p, ra, uu, lu)| (*p - w.used_percentage).abs() < 1e-9 && *ra == w.resets_at && *uu == w.used_usd && *lu == w.limit_usd);
            if same {
                // keep "last reported" fresh without growing the table
                self.conn.execute(
                    "UPDATE plan_limit_snapshots SET observed_at=?3 WHERE id=(SELECT id FROM plan_limit_snapshots WHERE session_id=?1 AND window=?2 ORDER BY id DESC LIMIT 1)",
                    params![r.session_id, w.window, t],
                )?;
                continue;
            }
            self.conn.execute(
                "INSERT INTO plan_limit_snapshots(provider,session_id,window,used_percentage,resets_at,used_usd,limit_usd,observed_at,source) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![provider, r.session_id, w.window, w.used_percentage, w.resets_at, w.used_usd, w.limit_usd, t, source],
            )?;
            changed = true;
        }
        Ok(changed)
    }

    /// Remember the sign-in e-mail / organization of an account seen in telemetry.
    pub fn set_account_label(&self, account_id: &str, email: Option<&str>, organization_id: Option<&str>) -> Result<bool> {
        let id = account_id.trim();
        if id.is_empty() || id.len() > 200 || (email.is_none() && organization_id.is_none()) {
            return Ok(false);
        }
        let before: Option<(Option<String>, Option<String>)> =
            self.conn.query_row("SELECT email, organization_id FROM account_labels WHERE account_id=?1", [id], |x| Ok((x.get(0)?, x.get(1)?))).optional()?;
        self.conn.execute(
            "INSERT INTO account_labels(account_id,email,organization_id,last_seen_at) VALUES(?1,?2,?3,?4)
             ON CONFLICT(account_id) DO UPDATE SET email=COALESCE(excluded.email,email), organization_id=COALESCE(excluded.organization_id,organization_id), last_seen_at=excluded.last_seen_at",
            params![id, email, organization_id, now()],
        )?;
        Ok(before.map(|(e, o)| (email.is_some() && e.as_deref() != email) || (organization_id.is_some() && o.as_deref() != organization_id)).unwrap_or(true))
    }

    pub fn session_known(&self, session_id: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT 1 FROM session_meta WHERE session_id=?1", [session_id], |_| Ok(())).optional()?.is_some())
    }

    pub fn session_name(&self, session_id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT session_name FROM session_meta WHERE session_id=?1", [session_id], |r| r.get(0)).optional()?.flatten())
    }

    /// Per subscription (account): latest reported value of each plan window, when it resets,
    /// and how many tokens this app counted for that account inside the window.
    pub fn plan_usage(&self, at: DateTime<Utc>) -> Result<Vec<PlanAccountUsage>> {
        // latest snapshot per (session, window), with the session's account resolved through telemetry
        let mut st = self.conn.prepare(
            "SELECT s.provider, s.session_id, s.window, s.used_percentage, s.resets_at, s.used_usd, s.limit_usd, s.observed_at, s.source,
                    (SELECT account_id FROM requests q WHERE q.session_id = s.session_id AND q.account_id IS NOT NULL ORDER BY q.last_seen_at DESC LIMIT 1)
               FROM plan_limit_snapshots s
              WHERE s.id = (SELECT id FROM plan_limit_snapshots s2 WHERE s2.session_id = s.session_id AND s2.window = s.window ORDER BY s2.observed_at DESC, s2.id DESC LIMIT 1)",
        )?;
        type Row = (String, String, String, f64, Option<String>, Option<String>, Option<String>, String, String, Option<String>);
        let rows: Vec<Row> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?)))?
            .collect::<std::result::Result<_, _>>()?;

        use std::collections::BTreeMap;
        // (provider, account) -> window -> best row ; plus sessions per account
        let mut groups: BTreeMap<(String, Option<String>), BTreeMap<String, Row>> = BTreeMap::new();
        let mut sessions: BTreeMap<(String, Option<String>), Vec<String>> = BTreeMap::new();
        for row in rows {
            let key = (row.0.clone(), row.9.clone());
            let ss = sessions.entry(key.clone()).or_default();
            if !ss.contains(&row.1) {
                ss.push(row.1.clone());
            }
            let g = groups.entry(key).or_default();
            match g.get(&row.2) {
                Some(cur) if cur.7 >= row.7 => {}
                _ => {
                    g.insert(row.2.clone(), row);
                }
            }
        }

        let mut out = vec![];
        for ((provider, account), wins) in groups {
            let sess = sessions.remove(&(provider.clone(), account.clone())).unwrap_or_default();
            let mut windows: Vec<PlanWindow> = vec![];
            let mut sources: Vec<String> = vec![];
            for (wname, r) in wins {
                if !sources.contains(&r.8) {
                    sources.push(r.8.clone());
                }
                let resets = r.4.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|d| d.with_timezone(&Utc));
                let reset_since = resets.is_some_and(|d| d <= at);
                let used = if reset_since { None } else { Some(r.3) };
                let (tok, reqs, missing, by_model) = match (resets, window_length(&wname)) {
                    (Some(end), Some(len)) if !reset_since => {
                        let start = (end - len).to_rfc3339();
                        let (t, n, m) = self.tokens_since(account.as_deref(), &sess, &start)?;
                        let bm = self.tokens_by_model_since(account.as_deref(), &sess, &start, t)?;
                        (Some(t), Some(n), Some(m), bm)
                    }
                    _ => (None, None, None, vec![]),
                };
                windows.push(PlanWindow {
                    window: wname,
                    used_percentage: used,
                    remaining_percentage: used.map(|u| (100.0 - u).max(0.0)),
                    resets_at: r.4.clone(),
                    reset_since_report: reset_since,
                    used_usd: if reset_since { None } else { r.5.clone() },
                    limit_usd: r.6.clone(),
                    observed_at: r.7.clone(),
                    tokens_in_window: tok,
                    requests_in_window: reqs,
                    requests_without_tokens: missing,
                    by_model,
                });
            }
            windows.sort_by_key(|w| window_order(&w.window));
            let (label, org) = match &account {
                Some(a) => self
                    .conn
                    .query_row("SELECT email, organization_id FROM account_labels WHERE account_id=?1", [a], |x| Ok((x.get(0)?, x.get(1)?)))
                    .optional()?
                    .unwrap_or((None, None)),
                None => (None, None),
            };
            let last_name: Option<String> = {
                let mut q = String::from("SELECT session_name FROM session_meta WHERE session_name IS NOT NULL AND session_id IN (");
                q.push_str(&vec!["?"; sess.len().max(1)].join(","));
                q.push_str(") ORDER BY last_seen_at DESC LIMIT 1");
                let mut st = self.conn.prepare(&q)?;
                let args: Vec<&str> = if sess.is_empty() { vec![""] } else { sess.iter().map(String::as_str).collect() };
                st.query_row(rusqlite::params_from_iter(args), |r| r.get(0)).optional()?
            };
            out.push(PlanAccountUsage {
                provider,
                account_id: account,
                account_label: label,
                organization_id: org,
                sessions: sess.len() as i64,
                last_session_name: last_name,
                windows,
                source: sources.join(","),
            });
        }
        Ok(out)
    }

    /// (tokens, requests, requests without tokens) since `start` for an account, or — when the
    /// account is not known — for the given sessions.
    fn scope(account: Option<&str>, sessions: &[String], start: &str) -> (String, Vec<String>) {
        let (cond, mut args): (String, Vec<String>) = match account {
            Some(a) => ("account_id = ?2".into(), vec![a.to_string()]),
            None => {
                let ph: Vec<String> = (0..sessions.len().max(1)).map(|i| format!("?{}", i + 2)).collect();
                (format!("session_id IN ({})", ph.join(",")), if sessions.is_empty() { vec![String::new()] } else { sessions.to_vec() })
            }
        };
        args.insert(0, start.to_string());
        (cond, args)
    }

    fn tokens_since(&self, account: Option<&str>, sessions: &[String], start: &str) -> Result<(i64, i64, i64)> {
        let (cond, args) = Self::scope(account, sessions, start);
        let sql = format!(
            "SELECT COALESCE(SUM(CASE WHEN input_total IS NOT NULL AND output_total IS NOT NULL THEN input_total + output_total END), 0),
                    COUNT(*), SUM(CASE WHEN input_total IS NULL OR output_total IS NULL THEN 1 ELSE 0 END)
               FROM requests WHERE first_seen_at >= ?1 AND demo = 0 AND {cond}"
        );
        Ok(self.conn.query_row(&sql, rusqlite::params_from_iter(args.iter()), |r| Ok((r.get(0)?, r.get(1)?, r.get::<_, Option<i64>>(2)?.unwrap_or(0))))?)
    }

    fn tokens_by_model_since(&self, account: Option<&str>, sessions: &[String], start: &str, total: i64) -> Result<Vec<ModelUsage>> {
        let (cond, args) = Self::scope(account, sessions, start);
        let sql = format!(
            "SELECT COALESCE(model_reported, model_requested, model_displayed) AS m,
                    COALESCE(SUM(CASE WHEN input_total IS NOT NULL AND output_total IS NOT NULL THEN input_total + output_total END), 0) AS t,
                    COUNT(*), SUM(CASE WHEN input_total IS NULL OR output_total IS NULL THEN 1 ELSE 0 END)
               FROM requests WHERE first_seen_at >= ?1 AND demo = 0 AND {cond}
              GROUP BY m ORDER BY t DESC, m"
        );
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            let tokens: i64 = r.get(1)?;
            Ok(ModelUsage {
                model: r.get(0)?,
                tokens,
                requests: r.get(2)?,
                requests_without_tokens: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                share_percentage: if total > 0 { Some(tokens as f64 * 100.0 / total as f64) } else { None },
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(sid: &str, five: f64, reset5: i64) -> Value {
        json!({
            "session_id": sid,
            "session_name": "תיקון כפתור ייצוא",
            "transcript_path": "/home/u/.claude/projects/x.jsonl",
            "cwd": "/secret/path",
            "model": {"id": "claude-opus-5-5", "display_name": "Opus"},
            "version": "2.1.400",
            "rate_limits": {
                "five_hour": {"used_percentage": five, "resets_at": reset5},
                "seven_day": {"used_percentage": 41.2, "resets_at": reset5 + 86400}
            }
        })
    }

    #[test]
    fn parses_only_documented_fields() {
        let r = parse_statusline(&sample("s1", 23.5, 1_900_000_000), true).unwrap();
        assert_eq!(r.session_name.as_deref(), Some("תיקון כפתור ייצוא"));
        assert_eq!(r.model.as_deref(), Some("claude-opus-5-5"));
        assert_eq!(r.windows.len(), 2);
        assert_eq!(r.windows[0].window, "five_hour");
        assert_eq!(r.windows[0].resets_at.as_deref(), Some("2030-03-17T17:46:40+00:00"));
        let dbg = format!("{r:?}");
        assert!(!dbg.contains("secret") && !dbg.contains("transcript"));
        // name can be switched off
        assert!(parse_statusline(&sample("s1", 1.0, 1), false).unwrap().session_name.is_none());
        // no session id -> nothing
        assert!(parse_statusline(&json!({"rate_limits": {}}), true).is_none());
        // API-key users: no rate_limits at all -> no windows, still a valid report
        let r = parse_statusline(&json!({"session_id": "s2"}), true).unwrap();
        assert!(r.windows.is_empty());
        assert!(status_line_text(&r).contains("n/a"));
        // bad values are skipped, not turned into 0
        let r = parse_statusline(&json!({"session_id": "s3", "rate_limits": {"five_hour": {"used_percentage": "x"}, "bad key!": {"used_percentage": 3}}}), true).unwrap();
        assert!(r.windows.is_empty());
    }

    #[test]
    fn status_text_is_ascii() {
        let r = parse_statusline(&sample("s1", 23.5, 1_900_000_000), true).unwrap();
        let t = status_line_text(&r);
        assert!(t.is_ascii(), "{t}");
        assert!(t.contains("5h 24%") && t.contains("7d 41%") && t.contains("reset"), "{t}");
    }
}
