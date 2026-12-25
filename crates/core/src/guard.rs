//! Loop-guard alerts with a countdown that lives in the background component (master prompt §9).
//!
//! The deadline is stored (UTC) in the database, so a minimised window, a restart or a sleep does
//! not lose it: after wake-up an expired pending alert is enforced. Every decision is a conditional
//! UPDATE on `state='pending'`, so "continue" and the timeout cannot both win (SQLite serialises
//! writers). One pending alert per run (unique index) prevents floods and duplicates.

use crate::store::{Result, Store, StoreError};
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GuardConfig {
    /// enforce | monitor
    pub mode: String,
    pub response_secs: i64,
    pub stop_timeout_secs: i64,
    pub sound: bool,
    /// "HH:MM" local; quiet hours mute the sound only, never the rule
    pub quiet_from: Option<String>,
    pub quiet_to: Option<String>,
    /// tokens per window that count as a burst
    pub burn_tokens: u64,
    /// default "continue" length offered to the user
    pub continue_minutes: i64,
}

impl Default for GuardConfig {
    fn default() -> Self {
        GuardConfig { mode: "enforce".into(), response_secs: 60, stop_timeout_secs: 10, sound: true, quiet_from: None, quiet_to: None, burn_tokens: 1_000_000, continue_minutes: 30 }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuardAlert {
    pub id: i64,
    pub run_id: String,
    pub subscription_id: Option<String>,
    pub reason: String,
    pub evidence: serde_json::Value,
    pub mode: String,
    pub created_at: String,
    pub deadline_at: String,
    pub state: String,
    pub decided_at: Option<String>,
    pub decided_by: Option<String>,
    pub continue_until: Option<String>,
    pub outcome: Option<String>,
    pub seconds_left: i64,
}

fn validate(c: &GuardConfig) -> Result<()> {
    if !["enforce", "monitor"].contains(&c.mode.as_str()) {
        return Err(StoreError::Invalid("mode must be enforce or monitor".into()));
    }
    if !(10..=3600).contains(&c.response_secs) || !(1..=600).contains(&c.stop_timeout_secs) || !(1..=1440).contains(&c.continue_minutes) {
        return Err(StoreError::Invalid("times out of range".into()));
    }
    for t in [&c.quiet_from, &c.quiet_to].into_iter().flatten() {
        if chrono::NaiveTime::parse_from_str(t, "%H:%M").is_err() {
            return Err(StoreError::Invalid("quiet hours must be HH:MM".into()));
        }
    }
    Ok(())
}

impl Store {
    /// Config for a scope: `sub:<id>`, `project:<folder>`, `tool:<name>` override the default.
    pub fn guard_config(&self, scopes: &[String]) -> Result<GuardConfig> {
        let all: serde_json::Value = self.get_setting("guard_config")?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| serde_json::json!({}));
        for s in scopes {
            if let Some(v) = all.get(s) {
                if let Ok(c) = serde_json::from_value::<GuardConfig>(v.clone()) {
                    return Ok(c);
                }
            }
        }
        Ok(all.get("default").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default())
    }

    pub fn set_guard_config(&self, scope: &str, c: Option<&GuardConfig>, actor: &str) -> Result<()> {
        let ok_scope = scope == "default" || ["sub:", "project:", "tool:"].iter().any(|p| scope.starts_with(p) && scope.len() > p.len() && scope.len() < 200);
        if !ok_scope {
            return Err(StoreError::Invalid("bad scope".into()));
        }
        let mut all: serde_json::Value = self.get_setting("guard_config")?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_else(|| serde_json::json!({}));
        match c {
            Some(c) => {
                validate(c)?;
                all[scope] = serde_json::to_value(c)?;
            }
            None => {
                if let Some(o) = all.as_object_mut() {
                    o.remove(scope);
                }
            }
        }
        self.set_setting("guard_config", &all.to_string())?;
        self.audit(actor, "guard_rule_change", scope, "ok", None)
    }

    /// Raise an alert unless one is already pending for the run, or the user allowed the run to
    /// continue until a time that has not passed yet. Returns the new alert id.
    pub fn guard_raise(&self, run_id: &str, sub: Option<&str>, reason: &str, evidence: &serde_json::Value, cfg: &GuardConfig) -> Result<Option<i64>> {
        let ts = Utc::now();
        let allowed: Option<String> = self
            .conn
            .query_row(
                "SELECT continue_until FROM guard_alerts WHERE run_id=?1 AND state='continued' AND continue_until > ?2 ORDER BY id DESC LIMIT 1",
                params![run_id, ts.to_rfc3339()],
                |r| r.get(0),
            )
            .optional()?;
        if allowed.is_some() {
            return Ok(None);
        }
        let deadline = ts + Duration::seconds(cfg.response_secs);
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO guard_alerts(run_id,subscription_id,reason,evidence,mode,created_at,deadline_at,state) VALUES(?1,?2,?3,?4,?5,?6,?7,'pending')",
            params![run_id, sub, reason, evidence.to_string(), cfg.mode, ts.to_rfc3339(), deadline.to_rfc3339()],
        )?;
        if n == 0 {
            return Ok(None);
        }
        let id = self.conn.last_insert_rowid();
        self.audit("guard", "alert_raised", run_id, &cfg.mode, Some(reason))?;
        Ok(Some(id))
    }

    /// The user's decision. Wins only while the alert is still pending and before its deadline.
    /// `continue_minutes` allows the run until then (not a permanent switch-off of the guard).
    pub fn guard_decide(&self, id: i64, decision: &str, continue_minutes: Option<i64>, actor: &str) -> Result<String> {
        let ts = Utc::now();
        let n = match decision {
            "continue" => {
                let mins = continue_minutes.unwrap_or(30).clamp(1, 1440);
                self.conn.execute(
                    "UPDATE guard_alerts SET state='continued', decided_at=?2, decided_by=?3, continue_until=?4 WHERE id=?1 AND state='pending' AND deadline_at > ?2",
                    params![id, ts.to_rfc3339(), actor, (ts + Duration::minutes(mins)).to_rfc3339()],
                )?
            }
            "stop_now" => self.conn.execute(
                "UPDATE guard_alerts SET state='stop_requested', decided_at=?2, decided_by=?3 WHERE id=?1 AND state='pending'",
                params![id, ts.to_rfc3339(), actor],
            )?,
            "dismiss" => self.conn.execute(
                "UPDATE guard_alerts SET state='dismissed', decided_at=?2, decided_by=?3 WHERE id=?1 AND state='monitor_only'",
                params![id, ts.to_rfc3339(), actor],
            )?,
            _ => return Err(StoreError::Invalid("unknown decision".into())),
        };
        if n == 0 {
            // the deadline already passed: the timeout wins even if the background loop has not run yet
            self.guard_expire(ts)?;
        }
        let state: String = self.conn.query_row("SELECT state FROM guard_alerts WHERE id=?1", [id], |r| r.get(0)).optional()?.ok_or_else(|| StoreError::Invalid("no such alert".into()))?;
        self.audit(actor, "alert_decision", &id.to_string(), if n == 1 { decision } else { "too_late" }, Some(&state))?;
        Ok(state)
    }

    /// Called by the background loop: pending alerts past their deadline. Enforce-mode alerts move to
    /// stop_requested (the caller then stops the run); monitor-mode ones become monitor_only.
    pub fn guard_expire(&self, at: DateTime<Utc>) -> Result<Vec<(i64, String)>> {
        let ts = at.to_rfc3339();
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        let mut st = tx.prepare("SELECT id, run_id, mode FROM guard_alerts WHERE state='pending' AND deadline_at <= ?1")?;
        let rows: Vec<(i64, String, String)> = st.query_map([&ts], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
        drop(st);
        let mut out = vec![];
        for (id, run, mode) in rows {
            let next = if mode == "enforce" { "stop_requested" } else { "monitor_only" };
            let n = tx.execute("UPDATE guard_alerts SET state=?2, decided_at=?3, decided_by='timeout' WHERE id=?1 AND state='pending'", params![id, next, ts])?;
            if n == 1 && mode == "enforce" {
                out.push((id, run));
            }
        }
        tx.commit()?;
        for (id, run) in &out {
            self.audit("guard", "alert_timeout_stop", run, "stop_requested", Some(&id.to_string()))?;
        }
        Ok(out)
    }

    /// Alerts the user chose to stop now that the background loop still has to act on.
    pub fn guard_stop_queue(&self) -> Result<Vec<(i64, String)>> {
        let mut st = self.conn.prepare("SELECT id, run_id FROM guard_alerts WHERE state='stop_requested' AND outcome IS NULL")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn guard_stop_result(&self, id: i64, stopped: bool, detail: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE guard_alerts SET state=?2, outcome=?3 WHERE id=?1 AND state='stop_requested'",
            params![id, if stopped { "stopped" } else { "stop_failed" }, crate::redact::redact(detail)],
        )?;
        self.audit("guard", "alert_stop_result", &id.to_string(), if stopped { "stopped" } else { "stop_failed" }, Some(detail))
    }

    pub fn guard_alerts(&self, active_only: bool, limit: u32) -> Result<Vec<GuardAlert>> {
        let mut st = self.conn.prepare(
            "SELECT id,run_id,subscription_id,reason,evidence,mode,created_at,deadline_at,state,decided_at,decided_by,continue_until,outcome FROM guard_alerts
              WHERE (?1 = 0 OR state IN ('pending','stop_requested','monitor_only')) ORDER BY id DESC LIMIT ?2",
        )?;
        let now_t = Utc::now();
        let rows = st.query_map(params![active_only as i64, limit], |r| {
            let deadline: String = r.get(7)?;
            let left = DateTime::parse_from_rfc3339(&deadline).map(|d| (d.with_timezone(&Utc) - now_t).num_seconds().max(0)).unwrap_or(0);
            Ok(GuardAlert {
                id: r.get(0)?,
                run_id: r.get(1)?,
                subscription_id: r.get(2)?,
                reason: r.get(3)?,
                evidence: serde_json::from_str(&r.get::<_, String>(4)?).unwrap_or(serde_json::Value::Null),
                mode: r.get(5)?,
                created_at: r.get(6)?,
                deadline_at: deadline,
                state: r.get(8)?,
                decided_at: r.get(9)?,
                decided_by: r.get(10)?,
                continue_until: r.get(11)?,
                outcome: r.get(12)?,
                seconds_left: left,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

impl Store {
    /// Everything an alert must show about a run, without secrets: subscription, conversation name,
    /// client/project/task, tool, model, duration, tokens, cost and where the numbers come from.
    pub fn run_alert_context(&self, run_id: &str, window_secs: i64) -> Result<serde_json::Value> {
        let run = self.list_runs()?.into_iter().find(|r| r.id == run_id);
        let since = (Utc::now() - Duration::seconds(window_secs)).to_rfc3339();
        let mut st = self.conn.prepare(
            "SELECT r.session_id, COALESCE(r.model_reported, r.model_requested), r.input_total, r.output_total, r.cost_amount, r.cost_currency, r.account_id,
                    (SELECT GROUP_CONCAT(DISTINCT o.source) FROM observations o WHERE o.request_id=r.id), r.first_seen_at
               FROM requests r WHERE r.parent_agent=?1 AND r.first_seen_at>=?2 ORDER BY r.first_seen_at",
        )?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(Option<String>, Option<String>, Option<i64>, Option<i64>, Option<String>, Option<String>, Option<String>, Option<String>, String)> =
            st.query_map(params![run_id, since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut tokens: Option<i64> = None;
        let mut missing_tokens = 0;
        let mut cost: Option<rust_decimal::Decimal> = None;
        let mut missing_cost = 0;
        let mut models: Vec<String> = vec![];
        let mut sources: Vec<String> = vec![];
        let mut session: Option<String> = None;
        let mut account: Option<String> = None;
        for (sid, m, i, o, c, cur, acc, src, _) in &rows {
            match (i, o) {
                (Some(i), Some(o)) => tokens = Some(tokens.unwrap_or(0) + i + o),
                _ => missing_tokens += 1,
            }
            match (c.as_deref().and_then(|c| rust_decimal::Decimal::from_str_exact(c).ok()), cur.as_deref()) {
                (Some(c), Some("USD")) => cost = Some(cost.unwrap_or_default() + c),
                _ => missing_cost += 1,
            }
            if let Some(m) = m {
                if !models.contains(m) {
                    models.push(m.clone());
                }
            }
            for x in src.as_deref().unwrap_or("").split(',').filter(|x| !x.is_empty()) {
                if !sources.iter().any(|y| y == x) {
                    sources.push(x.to_string());
                }
            }
            if sid.is_some() {
                session = sid.clone();
            }
            if acc.is_some() {
                account = acc.clone();
            }
        }
        let sub_id = match self.conn.query_row("SELECT subscription_id FROM managed_runs WHERE id=?1", [run_id], |r| r.get::<_, Option<String>>(0)).optional()?.flatten() {
            Some(s) => Some(s),
            None => self.subscription_for_account(account.as_deref())?,
        };
        let sub = match &sub_id {
            Some(id) => self.get_subscription(id)?,
            None => None,
        };
        let (title, project_id, item_id) = match &session {
            Some(sid) => {
                let t = self.conversation_title(run.as_ref().and_then(|r| r.provider.as_deref()), sid)?.map(|(t, _)| t);
                let (p, w): (Option<i64>, Option<i64>) =
                    self.conn.query_row("SELECT project_id, work_item_id FROM conversations WHERE source_session_id=?1", [sid], |r| Ok((r.get(0)?, r.get(1)?))).optional()?.unwrap_or((None, None));
                (t, p, w)
            }
            None => (None, None, None),
        };
        let project_id = project_id.or(self.project_of_session(None, run.as_ref().and_then(|r| r.project.as_deref()))?);
        let proj = match project_id {
            Some(p) => self.get_project(p)?,
            None => None,
        };
        let item = match item_id {
            Some(w) => self.get_work_item(w)?,
            None => None,
        };
        let started = run.as_ref().map(|r| r.created_at.clone());
        let duration = started.as_deref().and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| (Utc::now() - d.with_timezone(&Utc)).num_seconds());
        Ok(serde_json::json!({
            "run_id": run_id,
            "label": run.as_ref().map(|r| r.label.clone()),
            "tool": run.as_ref().map(|r| crate::redact::redact(r.command.split_whitespace().next().unwrap_or(""))),
            "provider": run.as_ref().and_then(|r| r.provider.clone()),
            "subscription_id": sub_id,
            "subscription_label": sub.as_ref().map(|s| s.label.clone()),
            "account_email": sub.as_ref().and_then(|s| s.account_email.clone()),
            "conversation": title,
            "session_id": session,
            "client": proj.as_ref().map(|p| p.client_name.clone()),
            "project": proj.as_ref().map(|p| p.name.clone()).or_else(|| run.as_ref().and_then(|r| r.project.clone())),
            "work_item": item.as_ref().map(|w| format!("{} {}", w.code, w.title)),
            "models": models,
            "duration_secs": duration,
            "window_secs": window_secs,
            "requests_in_window": rows.len(),
            "tokens_in_window": tokens,
            "requests_without_tokens": missing_tokens,
            "cost_usd_in_window": cost.map(|c| c.round_dp(4).to_string()),
            "requests_without_cost": missing_cost,
            "sources": sources,
            "accuracy": if missing_tokens == 0 && !rows.is_empty() { "reported" } else { "partial" },
        }))
    }
}

/// Is `local` (HH:MM) inside quiet hours [from, to) (wrapping midnight)?
pub fn in_quiet_hours(cfg: &GuardConfig, local: chrono::NaiveTime) -> bool {
    let (Some(f), Some(t)) = (cfg.quiet_from.as_deref(), cfg.quiet_to.as_deref()) else { return false };
    let (Ok(f), Ok(t)) = (chrono::NaiveTime::parse_from_str(f, "%H:%M"), chrono::NaiveTime::parse_from_str(t, "%H:%M")) else { return false };
    if f <= t {
        local >= f && local < t
    } else {
        local >= f || local < t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev() -> serde_json::Value {
        serde_json::json!({ "signals": ["same error x5"] })
    }

    #[test]
    fn no_answer_in_60_seconds_stops_and_duplicates_are_suppressed() {
        let s = Store::open_in_memory().unwrap();
        let cfg = GuardConfig::default();
        let id = s.guard_raise("run-1", Some("sub-a"), "loop suspected", &ev(), &cfg).unwrap().unwrap();
        assert_eq!(s.guard_raise("run-1", Some("sub-a"), "again", &ev(), &cfg).unwrap(), None, "one pending per run");
        let other = s.guard_raise("run-2", Some("sub-b"), "x", &ev(), &cfg).unwrap();
        assert!(other.is_some());
        assert!(s.guard_expire(Utc::now() + Duration::seconds(59)).unwrap().is_empty());
        let fired = s.guard_expire(Utc::now() + Duration::seconds(61)).unwrap();
        assert_eq!(fired.len(), 2);
        assert!(fired.contains(&(id, "run-1".into())));
        // too late to continue after the timeout won
        assert_eq!(s.guard_decide(id, "continue", Some(10), "owner").unwrap(), "stop_requested");
        assert_eq!(s.guard_stop_queue().unwrap().len(), 2);
        s.guard_stop_result(id, true, "process tree ended").unwrap();
        assert_eq!(s.guard_stop_queue().unwrap().len(), 1);
        assert_eq!(s.guard_alerts(false, 10).unwrap().iter().find(|a| a.id == id).unwrap().state, "stopped");
    }

    #[test]
    fn continue_before_deadline_wins_and_suppresses_until_its_end() {
        let s = Store::open_in_memory().unwrap();
        let cfg = GuardConfig::default();
        let id = s.guard_raise("run-1", None, "x", &ev(), &cfg).unwrap().unwrap();
        assert_eq!(s.guard_decide(id, "continue", Some(15), "owner").unwrap(), "continued");
        // the timeout can no longer stop it
        assert!(s.guard_expire(Utc::now() + Duration::seconds(120)).unwrap().is_empty());
        // and the same run is not re-alerted during the allowed window
        assert_eq!(s.guard_raise("run-1", None, "x", &ev(), &cfg).unwrap(), None);
        // stop now on a fresh alert
        let id2 = s.guard_raise("run-9", None, "x", &ev(), &cfg).unwrap().unwrap();
        assert_eq!(s.guard_decide(id2, "stop_now", None, "owner").unwrap(), "stop_requested");
        assert!(s.guard_decide(id2, "bogus", None, "owner").is_err());
    }

    #[test]
    fn monitor_mode_never_stops_and_quiet_hours_only_mute() {
        let s = Store::open_in_memory().unwrap();
        let cfg = GuardConfig { mode: "monitor".into(), quiet_from: Some("22:00".into()), quiet_to: Some("07:00".into()), ..Default::default() };
        s.set_guard_config("project:site", Some(&cfg), "owner").unwrap();
        let got = s.guard_config(&["sub:x".into(), "project:site".into()]).unwrap();
        assert_eq!(got.mode, "monitor");
        assert_eq!(s.guard_config(&["project:other".into()]).unwrap().mode, "enforce");
        let id = s.guard_raise("r", None, "x", &ev(), &got).unwrap().unwrap();
        assert!(s.guard_expire(Utc::now() + Duration::seconds(3600)).unwrap().is_empty());
        assert_eq!(s.guard_alerts(true, 10).unwrap()[0].state, "monitor_only");
        assert_eq!(s.guard_decide(id, "dismiss", None, "owner").unwrap(), "dismissed");
        assert!(in_quiet_hours(&cfg, chrono::NaiveTime::from_hms_opt(23, 0, 0).unwrap()));
        assert!(in_quiet_hours(&cfg, chrono::NaiveTime::from_hms_opt(6, 59, 0).unwrap()));
        assert!(!in_quiet_hours(&cfg, chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap()));
        assert!(s.set_guard_config("default", Some(&GuardConfig { response_secs: 1, ..Default::default() }), "owner").is_err());
        assert!(s.set_guard_config("evil", Some(&GuardConfig::default()), "owner").is_err());
    }

    #[test]
    fn race_between_continue_and_timeout_has_one_winner() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("g.sqlite");
        let s = Store::open(&path).unwrap();
        let cfg = GuardConfig { response_secs: 10, ..Default::default() };
        let id = s.guard_raise("run", None, "x", &ev(), &cfg).unwrap().unwrap();
        // force the deadline to "now" so both sides race on the boundary
        s.conn.execute("UPDATE guard_alerts SET deadline_at=?1 WHERE id=?2", params![(Utc::now() + Duration::milliseconds(200)).to_rfc3339(), id]).unwrap();
        let p2 = path.clone();
        let h = std::thread::spawn(move || {
            let s2 = Store::open(&p2).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            s2.guard_expire(Utc::now()).unwrap().len()
        });
        std::thread::sleep(std::time::Duration::from_millis(200));
        let st = s.guard_decide(id, "continue", Some(5), "owner").unwrap();
        let fired = h.join().unwrap();
        let final_state: String = s.conn.query_row("SELECT state FROM guard_alerts WHERE id=?1", [id], |r| r.get(0)).unwrap();
        assert_eq!(st, final_state, "the answer the user sees is the real final state");
        assert!(matches!((st.as_str(), fired), ("continued", 0) | ("stop_requested", 0 | 1)), "{st} {fired}");
        assert_eq!(s.guard_stop_queue().unwrap().len(), usize::from(st == "stop_requested"));
    }
}
