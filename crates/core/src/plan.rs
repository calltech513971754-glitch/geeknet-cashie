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
    /// When the tool reported this window (RFC 3339). None = the report's time.
    #[serde(default)]
    pub observed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusReport {
    pub session_id: String,
    pub session_name: Option<String>,
    pub model: Option<String>,
    pub client_version: Option<String>,
    pub windows: Vec<WindowReport>,
    /// When the tool produced this report (RFC 3339). None = now (live reports).
    #[serde(default)]
    pub observed_at: Option<String>,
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
                observed_at: None,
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
        observed_at: None,
    })
}

fn window_order(w: &str) -> u8 {
    if w.contains(':') {
        return 4; // separate quotas (per model) after the main windows
    }
    match w {
        "five_hour" => 0,
        "seven_day" => 1,
        "spend_limit" => 2,
        _ => 3,
    }
}

/// Session id prefix of quota reports that are not conversations (not counted as one).
pub const USAGE_SESSION_PREFIX: &str = "claude-usage:";

/// Session id prefix of the quota read from the Codex account (not a conversation either).
pub const CODEX_ACCOUNT_PREFIX: &str = "codex-account:";

/// Outcome of running Claude Code's `/usage` command (`claude -p /usage --output-format stream-json`).
#[derive(Debug, Clone, PartialEq)]
pub enum UsageRun {
    /// Plan windows, including one per model when the plan has such a limit.
    Report(Vec<WindowReport>),
    /// Claude Code has no login of its own on this computer.
    NotLoggedIn,
    /// The command reached a model (turns or cost > 0): it must not be repeated on a timer.
    Charged,
    /// Ran, but this Claude Code version / plan gives no usage report.
    NoReport,
}

fn minute(iso: &str) -> Option<String> {
    use chrono::Timelike;
    // Claude reports e.g. 09:09:59.6 on one call and 09:10:00.1 on the next: round to the NEAREST
    // minute so the same reset time does not look like a change.
    let d = DateTime::parse_from_rfc3339(iso).ok()?.with_timezone(&Utc) + Duration::seconds(30);
    Some(d.with_second(0)?.with_nanosecond(0)?.to_rfc3339())
}

/// Stable local id for the quota reports of one sign-in (no e-mail inside the id).
pub fn usage_session_id(email: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    match email.map(|e| e.trim().to_lowercase()).filter(|e| !e.is_empty()) {
        Some(e) => format!("{USAGE_SESSION_PREFIX}{}", &hex::encode(Sha256::digest(e.as_bytes()))[..16]),
        None => format!("{USAGE_SESSION_PREFIX}default"),
    }
}

/// Read the stream-json lines of a `/usage` run. Only `usage_report.rate_limits.limits` and the
/// result's turn/cost counters are used; the text version and everything else is dropped.
/// Shape seen on Claude Code 2.1.345 (Max plan, 2026-12-13); Anthropic marks it experimental
/// (code.claude.com/docs/en/agent-sdk/typescript#sdkusagereport). Classified by `kind`, never by label.
pub fn parse_usage_run(stdout: &str) -> UsageRun {
    let mut windows: Option<Vec<WindowReport>> = None;
    let mut charged = false;
    let mut not_logged_in = false;
    for line in stdout.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line.trim()) else { continue };
        match v.get("type").and_then(|t| t.as_str()) {
            Some("result") => {
                let turns = v.get("num_turns").and_then(|n| n.as_u64()).unwrap_or(0);
                let cost = v.get("total_cost_usd").and_then(|n| n.as_f64()).unwrap_or(0.0);
                if turns > 0 || cost > 0.0 {
                    charged = true;
                }
            }
            Some("assistant") => {
                if v.get("error").is_some_and(|e| !e.is_null()) && v.to_string().contains("/login") {
                    not_logged_in = true;
                }
                let Some(limits) = v.get("usage_report").and_then(|u| u.get("rate_limits")).and_then(|r| r.get("limits")).and_then(|l| l.as_array()) else { continue };
                let mut out = vec![];
                for l in limits {
                    let Some(pct) = l.get("percent").and_then(|p| p.as_f64()).filter(|p| p.is_finite() && *p >= 0.0) else { continue };
                    let window = match l.get("kind").and_then(|k| k.as_str()) {
                        Some("session") => "five_hour".to_string(),
                        Some("weekly_all") => "seven_day".to_string(),
                        Some("weekly_scoped") => {
                            let name: String = l
                                .get("scope")
                                .and_then(|s| s.get("model"))
                                .and_then(|m| m.get("display_name"))
                                .and_then(|n| n.as_str())
                                .unwrap_or("")
                                .chars()
                                .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_'))
                                .take(40)
                                .collect();
                            if name.trim().is_empty() {
                                continue;
                            }
                            format!("seven_day:{}", name.trim())
                        }
                        _ => continue,
                    };
                    out.push(WindowReport {
                        window,
                        used_percentage: pct,
                        resets_at: l.get("resets_at").and_then(|r| r.as_str()).and_then(minute),
                        used_usd: None,
                        limit_usd: None,
                        observed_at: None,
                    });
                }
                windows = Some(out);
            }
            _ => {}
        }
    }
    if charged {
        UsageRun::Charged
    } else if let Some(w) = windows.filter(|w| !w.is_empty()) {
        UsageRun::Report(w)
    } else if not_logged_in {
        UsageRun::NotLoggedIn
    } else {
        UsageRun::NoReport
    }
}

/// Length of a rolling window, when it is a known one (used to count our own tokens inside it).
/// First moment of `at`'s local calendar month (RFC 3339, UTC).
fn month_start_of(at: DateTime<Utc>) -> Option<String> {
    use chrono::Datelike;
    let l = at.with_timezone(&Local);
    Local.with_ymd_and_hms(l.year(), l.month(), 1, 0, 0, 0).earliest().map(|d| d.with_timezone(&Utc).to_rfc3339())
}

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
    /// What this app itself counted for the account in the last 7 days (input + output of requests
    /// with both known). Our own count, never a quota.
    #[serde(default)]
    pub tokens_7d: i64,
    #[serde(default)]
    pub requests_7d: i64,
    #[serde(default)]
    pub requests_without_tokens_7d: i64,
    /// Our own count since the 1st of this month (local time). None when the account is unknown.
    #[serde(default)]
    pub tokens_month: Option<i64>,
    #[serde(default)]
    pub requests_month: Option<i64>,
    /// Plan price and extensions the user entered for this subscription (none = not entered).
    #[serde(default)]
    pub extra: Option<PlanExtra>,
    /// Whose subscription this is, by what the user entered in Subscriptions (its name and e-mail):
    /// the subscription linked to this account (or to the provider's unnamed activity), else the only
    /// active subscription of that provider. None when no subscription says so.
    #[serde(default)]
    pub owner_name: Option<String>,
    #[serde(default)]
    pub owner_email: Option<String>,
    /// Is this the account the tool is signed in to on this computer now? None = the tool did not say.
    #[serde(default)]
    pub connected: Option<bool>,
    /// The plan as the tool reported it ("max", "plus"). None = not reported.
    #[serde(default)]
    pub plan: Option<String>,
    /// Resets saved in the account (Codex only: read from the account itself).
    #[serde(default)]
    pub resets: Option<crate::signin::SavedResets>,
    /// Tokens of the whole account this month by the maker, all computers together (Codex only).
    #[serde(default)]
    pub month_tokens_maker: Option<i64>,
    /// This month's requests counted here, by API prices: real API use and the subscription estimate apart.
    #[serde(default)]
    pub month: Option<crate::convsum::Sum>,
}

/// What the user told us about a subscription's money side: the monthly price and any extension /
/// upgrade bought on top (counted in the month it was bought). Entered by hand: no provider reports it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PlanExtra {
    /// Decimal string, e.g. "20" or "100".
    pub monthly_price: Option<String>,
    pub currency: Option<String>,
    #[serde(default)]
    pub extensions: Vec<PlanExtension>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PlanExtension {
    /// RFC 3339 date the extension was bought.
    pub at: String,
    /// Decimal string in the plan's currency.
    pub amount: String,
    pub note: Option<String>,
}

pub fn plan_extra_key(provider: &str, account_id: Option<&str>) -> String {
    format!("plan_extra:{provider}:{}", account_id.unwrap_or("unknown"))
}

/// Accounts with usage but no quota report are still listed (one card per Claude account) when
/// seen within this many days.
const SEEN_ACCOUNT_DAYS: i64 = 30;

impl Store {
    /// Save one status line report. Returns true when something new was stored (UI refresh).
    pub fn record_status(&self, r: &StatusReport, provider: &str, source: &str) -> Result<bool> {
        if r.session_id.is_empty() || r.session_id.len() > MAX_NAME {
            return Err(StoreError::Invalid("session_id must be 1-200 chars".into()));
        }
        let t = now();
        // Reports read from a tool's files carry their own time; an old report must not look fresh.
        let at = |o: Option<&str>| -> Option<String> {
            o.and_then(|s| DateTime::parse_from_rfc3339(s).ok()).map(|d| d.with_timezone(&Utc).to_rfc3339()).filter(|s| s.as_str() <= t.as_str())
        };
        let report_seen = at(r.observed_at.as_deref()).unwrap_or_else(|| t.clone());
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
            let seen = at(w.observed_at.as_deref()).unwrap_or_else(|| report_seen.clone());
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
                    "UPDATE plan_limit_snapshots SET observed_at=MAX(observed_at, ?3) WHERE id=(SELECT id FROM plan_limit_snapshots WHERE session_id=?1 AND window=?2 ORDER BY id DESC LIMIT 1)",
                    params![r.session_id, w.window, seen],
                )?;
                continue;
            }
            self.conn.execute(
                "INSERT INTO plan_limit_snapshots(provider,session_id,window,used_percentage,resets_at,used_usd,limit_usd,observed_at,source) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                params![provider, r.session_id, w.window, w.used_percentage, w.resets_at, w.used_usd, w.limit_usd, seen, source],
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

    /// The e-mail known for an account id. None = not known.
    pub fn account_email(&self, id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT email FROM account_labels WHERE account_id=?1", [id], |r| r.get(0)).optional()?.flatten())
    }

    /// Tie a quota report that is not a conversation (Claude Code `/usage`) to an account by sign-in e-mail.
    pub fn set_session_email(&self, session_id: &str, email: &str) -> Result<()> {
        let e = email.trim();
        if session_id.is_empty() || e.is_empty() || e.len() > 320 {
            return Ok(());
        }
        self.conn.execute("INSERT INTO plan_session_account(session_id,email) VALUES(?1,?2) ON CONFLICT(session_id) DO UPDATE SET email=excluded.email", params![session_id, e])?;
        Ok(())
    }

    /// The Claude account Claude Code itself is signed in to on this computer: the e-mail of the
    /// newest `/usage` check, matched to an account id that telemetry reported for that e-mail.
    /// `None` when either is unknown (never guessed).
    pub fn claude_cli_login_account(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT l.account_id FROM plan_session_account p
                   JOIN account_labels l ON lower(l.email)=lower(p.email)
                   LEFT JOIN session_meta m ON m.session_id=p.session_id
                  WHERE p.session_id LIKE ?1
                  ORDER BY m.last_seen_at DESC, l.last_seen_at DESC LIMIT 1",
                [format!("{USAGE_SESSION_PREFIX}%")],
                |r| r.get(0),
            )
            .optional()?)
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
                    COALESCE(
                      -- the Codex account reading names its account itself: two accounts can share one e-mail
                      CASE WHEN s.session_id LIKE 'codex-account:%' THEN substr(s.session_id, 15) END,
                      (SELECT account_id FROM requests q WHERE q.session_id = s.session_id AND q.account_id IS NOT NULL ORDER BY q.last_seen_at DESC LIMIT 1),
                      (SELECT l.account_id FROM plan_session_account h JOIN account_labels l ON lower(l.email) = lower(h.email)
                        WHERE h.session_id = s.session_id ORDER BY l.last_seen_at DESC LIMIT 1)),
                    (SELECT h.email FROM plan_session_account h WHERE h.session_id = s.session_id)
               FROM plan_limit_snapshots s
              WHERE s.id = (SELECT id FROM plan_limit_snapshots s2 WHERE s2.session_id = s.session_id AND s2.window = s.window ORDER BY s2.observed_at DESC, s2.id DESC LIMIT 1)",
        )?;
        type Row = (String, String, String, f64, Option<String>, Option<String>, Option<String>, String, String, Option<String>, Option<String>);
        let rows: Vec<Row> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?)))?
            .collect::<std::result::Result<_, _>>()?;

        use std::collections::BTreeMap;
        // (provider, account, e-mail while the account id is not known) -> window -> best row ; plus sessions per account.
        // Two accounts without a known id must stay two: together, the newer quota hides the other account.
        type Key = (String, Option<String>, Option<String>);
        let mut groups: BTreeMap<Key, BTreeMap<String, Row>> = BTreeMap::new();
        let mut sessions: BTreeMap<Key, Vec<String>> = BTreeMap::new();
        for row in rows {
            let key = (row.0.clone(), row.9.clone(), row.10.as_ref().filter(|_| row.9.is_none()).map(|e| e.to_lowercase()));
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

        let week_start = (at - Duration::days(7)).to_rfc3339();
        let mut out = vec![];
        let mut listed: Vec<(String, String)> = vec![];
        for ((provider, account, by_email), wins) in groups {
            let sess = sessions.remove(&(provider.clone(), account.clone(), by_email.clone())).unwrap_or_default();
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
                None => (by_email, None),
            };
            let last_name: Option<String> = {
                let mut q = String::from("SELECT session_name FROM session_meta WHERE session_name IS NOT NULL AND session_id IN (");
                q.push_str(&vec!["?"; sess.len().max(1)].join(","));
                q.push_str(") ORDER BY last_seen_at DESC LIMIT 1");
                let mut st = self.conn.prepare(&q)?;
                let args: Vec<&str> = if sess.is_empty() { vec![""] } else { sess.iter().map(String::as_str).collect() };
                st.query_row(rusqlite::params_from_iter(args), |r| r.get(0)).optional()?
            };
            let (t7, n7, m7) = self.tokens_since(account.as_deref(), &sess, &week_start)?;
            if let Some(a) = &account {
                listed.push((provider.clone(), a.clone()));
            }
            out.push(PlanAccountUsage {
                provider,
                account_id: account,
                account_label: label,
                organization_id: org,
                sessions: sess.iter().filter(|s| !s.starts_with(USAGE_SESSION_PREFIX) && !s.starts_with(CODEX_ACCOUNT_PREFIX) && !s.starts_with(crate::claudepage::PAGE_SESSION_PREFIX)).count() as i64,
                last_session_name: last_name,
                windows,
                source: sources.join(","),
                tokens_7d: t7,
                requests_7d: n7,
                requests_without_tokens_7d: m7,
                tokens_month: None,
                requests_month: None,
                extra: None,
                owner_name: None,
                owner_email: None,
                connected: None,
                plan: None,
                resets: None,
                month_tokens_maker: None,
                month: None,
            });
        }

        // Claude accounts that sent requests (telemetry/transcripts carry the account) but never
        // reported a quota: show them as their own subscription with the percentage unknown.
        let seen_start = (at - Duration::days(SEEN_ACCOUNT_DAYS)).to_rfc3339();
        let mut st = self.conn.prepare(
            "SELECT q.account_id, l.email, l.organization_id, COUNT(DISTINCT q.session_id)
               FROM requests q LEFT JOIN account_labels l ON l.account_id = q.account_id
              WHERE q.provider = 'anthropic' AND q.demo = 0 AND q.account_id IS NOT NULL AND q.first_seen_at >= ?1
              GROUP BY q.account_id ORDER BY MAX(q.last_seen_at) DESC",
        )?;
        type Seen = (String, Option<String>, Option<String>, i64);
        let seen: Vec<Seen> = st.query_map([&seen_start], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?;
        for (acc, email, org, sessions) in seen {
            if listed.iter().any(|(p, a)| p == "anthropic" && *a == acc) {
                continue;
            }
            let (t7, n7, m7) = self.tokens_since(Some(&acc), &[], &week_start)?;
            let last_name: Option<String> = self
                .conn
                .query_row(
                    "SELECT m.session_name FROM session_meta m JOIN requests q ON q.session_id = m.session_id
                      WHERE q.account_id = ?1 AND m.session_name IS NOT NULL ORDER BY m.last_seen_at DESC LIMIT 1",
                    [&acc],
                    |r| r.get(0),
                )
                .optional()?;
            out.push(PlanAccountUsage {
                provider: "anthropic".into(),
                account_id: Some(acc),
                account_label: email,
                organization_id: org,
                sessions,
                last_session_name: last_name,
                windows: vec![],
                source: "requests".into(),
                tokens_7d: t7,
                requests_7d: n7,
                requests_without_tokens_7d: m7,
                tokens_month: None,
                requests_month: None,
                extra: None,
                owner_name: None,
                owner_email: None,
                connected: None,
                plan: None,
                resets: None,
                month_tokens_maker: None,
                month: None,
            });
        }
        // Grok has no sign-in id in its requests (Grok Build, grok.com): its one subscription card counts every
        // Grok request, and appears even before any quota was read (percentage unknown).
        if !out.iter().any(|a| a.provider == "xai") {
            let n: i64 = self.conn.query_row("SELECT COUNT(*) FROM requests WHERE provider='xai' AND demo=0 AND first_seen_at >= ?1", [&seen_start], |r| r.get(0))?;
            if n > 0 {
                out.push(PlanAccountUsage {
                    provider: "xai".into(), account_id: None, account_label: None, organization_id: None, sessions: 0, last_session_name: None,
                    windows: vec![], source: "requests".into(), tokens_7d: 0, requests_7d: 0, requests_without_tokens_7d: 0,
                    tokens_month: None, requests_month: None, extra: None, owner_name: None, owner_email: None,
                    connected: None, plan: None, resets: None, month_tokens_maker: None, month: None,
                });
            }
        }
        for a in out.iter_mut().filter(|a| a.provider == "xai" && a.account_id.is_none()) {
            let (t7, n7, m7) = self.provider_tokens_since("xai", &week_start)?;
            (a.tokens_7d, a.requests_7d, a.requests_without_tokens_7d) = (t7, n7, m7);
            a.sessions = self.conn.query_row("SELECT COUNT(DISTINCT session_id) FROM requests WHERE provider='xai' AND demo=0 AND first_seen_at >= ?1", [&seen_start], |r| r.get(0))?;
            a.last_session_name = self
                .conn
                .query_row(
                    "SELECT m.session_name FROM session_meta m JOIN requests q ON q.session_id = m.session_id
                      WHERE q.provider = 'xai' AND q.demo = 0 AND m.session_name IS NOT NULL ORDER BY m.last_seen_at DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()?;
            for w in a.windows.iter_mut() {
                let end = w.resets_at.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|d| d.with_timezone(&Utc));
                if let (Some(end), Some(len), false) = (end, window_length(&w.window), w.reset_since_report) {
                    let (t, n, m) = self.provider_tokens_since("xai", &(end - len).to_rfc3339())?;
                    (w.tokens_in_window, w.requests_in_window, w.requests_without_tokens) = (Some(t), Some(n), Some(m));
                }
            }
            if let Some(ms) = month_start_of(at) {
                let (t, n, _) = self.provider_tokens_since("xai", &ms)?;
                a.tokens_month = Some(t);
                a.requests_month = Some(n);
            }
        }
        let month_start = {
            use chrono::Datelike;
            let l = at.with_timezone(&Local);
            Local.with_ymd_and_hms(l.year(), l.month(), 1, 0, 0, 0).earliest().map(|d| d.with_timezone(&Utc).to_rfc3339())
        };
        for a in &mut out {
            if let (Some(acc), Some(ms)) = (a.account_id.as_deref(), month_start.as_deref()) {
                let (t, n, _) = self.tokens_since(Some(acc), &[], ms)?;
                a.tokens_month = Some(t);
                a.requests_month = Some(n);
            }
            a.extra = self.get_setting(&plan_extra_key(&a.provider, a.account_id.as_deref()))?.and_then(|v| serde_json::from_str(&v).ok());
            if let Some(sub) = self.owner_subscription(&a.provider, a.account_id.as_deref())? {
                a.owner_name = Some(sub.label).filter(|l| !l.trim().is_empty());
                a.owner_email = sub.account_email.filter(|e| !e.trim().is_empty());
            }
            if let Some(ms) = month_start.as_deref() {
                if a.account_id.is_some() || a.provider == "xai" {
                    a.month = Some(self.account_sum(&a.provider, a.account_id.as_deref(), ms)?);
                }
            }
        }
        self.mark_signed_in(&mut out, at)?;
        Ok(out)
    }

    /// Tie the cards to the accounts signed in on this computer, and add a card for a signed-in account that
    /// has none yet. The account id decides; the e-mail only where the tool gives no id.
    fn mark_signed_in(&self, out: &mut Vec<PlanAccountUsage>, at: DateTime<Utc>) -> Result<()> {
        for provider in ["anthropic", "openai", "google"] {
            let Some(list) = self.sign_ins(provider, at)? else { continue };
            // a tool that named an e-mail but no id: a card known only by its id may be the same account
            let unnamed = list.iter().any(|s| s.account_id.is_none());
            for a in out.iter_mut().filter(|a| a.provider == provider && a.account_id.is_some()) {
                // the Claude desktop app has a sign-in of its own that no file here names: recent use there is
                // "not known", never "not signed in"
                let recent = provider == "anthropic" && self.tokens_since(a.account_id.as_deref(), &[], &(at - Duration::days(7)).to_rfc3339())?.1 > 0;
                a.connected = if recent || (unnamed && a.account_label.is_none()) { None } else { Some(false) };
            }
            for s in &list {
                let email_is = |x: Option<&String>| matches!((x, &s.email), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b));
                let hit = out.iter().position(|a| {
                    a.provider == provider
                        && match (&a.account_id, &s.account_id) {
                            (Some(x), Some(y)) => x == y,
                            _ => email_is(a.account_label.as_ref()),
                        }
                });
                let i = match hit {
                    Some(i) => i,
                    None => {
                        out.push(PlanAccountUsage {
                            provider: provider.into(), account_id: s.account_id.clone(), account_label: s.email.clone(), organization_id: None, sessions: 0, last_session_name: None,
                            windows: vec![], source: "sign_in".into(), tokens_7d: 0, requests_7d: 0, requests_without_tokens_7d: 0,
                            tokens_month: None, requests_month: None, extra: None, owner_name: None, owner_email: None,
                            connected: None, plan: None, resets: None, month_tokens_maker: None, month: None,
                        });
                        out.len() - 1
                    }
                };
                let a = &mut out[i];
                a.connected = Some(true);
                a.plan = s.plan.clone();
                a.resets = s.resets.clone();
                a.month_tokens_maker = s.month_tokens;
                a.account_label = a.account_label.take().or_else(|| s.email.clone());
            }
        }
        // what is signed in here comes first, then what is not known; the order inside each group stays
        out.sort_by_key(|a| match a.connected {
            Some(true) => 0,
            None => 1,
            Some(false) => 2,
        });
        Ok(())
    }

    /// The subscription a plan card belongs to: through a link, else the provider's only active one.
    fn owner_subscription(&self, provider: &str, account_id: Option<&str>) -> Result<Option<crate::subs::Subscription>> {
        if let Some(id) = self.subscription_for(Some(provider), account_id)? {
            if let Some(s) = self.get_subscription(&id)?.filter(|s| !s.archived) {
                return Ok(Some(s));
            }
        }
        let mut subs = self.list_subscriptions(false)?.into_iter().filter(|s| s.provider == provider && !s.archived);
        Ok(match (subs.next(), subs.next()) {
            (Some(one), None) => Some(one),
            _ => None,
        })
    }

    /// Save (or clear, with None) the price / extensions the user entered for one subscription.
    pub fn set_plan_extra(&self, provider: &str, account_id: Option<&str>, extra: Option<&PlanExtra>) -> Result<()> {
        let key = plan_extra_key(provider, account_id);
        match extra {
            Some(e) => {
                let ok = |v: &str| rust_decimal::Decimal::from_str_exact(v.trim()).is_ok_and(|d| d >= rust_decimal::Decimal::ZERO);
                if e.monthly_price.as_deref().is_some_and(|p| !ok(p)) || e.extensions.iter().any(|x| !ok(&x.amount) || DateTime::parse_from_rfc3339(&x.at).is_err()) || e.extensions.len() > 200 {
                    return Err(StoreError::Invalid("price/extension must be a non-negative number with a valid date".into()));
                }
                self.set_setting(&key, &serde_json::to_string(e).map_err(|x| StoreError::Invalid(x.to_string()))?)
            }
            None => {
                self.conn.execute("DELETE FROM settings WHERE key=?1", [&key])?;
                Ok(())
            }
        }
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

    fn provider_tokens_since(&self, provider: &str, start: &str) -> Result<(i64, i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT COALESCE(SUM(CASE WHEN input_total IS NOT NULL AND output_total IS NOT NULL THEN input_total + output_total END), 0),
                    COUNT(*), COALESCE(SUM(CASE WHEN input_total IS NULL OR output_total IS NULL THEN 1 ELSE 0 END), 0)
               FROM requests WHERE first_seen_at >= ?1 AND demo = 0 AND provider = ?2",
            params![start, provider],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?)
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

    /// Real output shape of Claude Code 2.1.345 on a Max plan (values from the owner's PC, 2026-12-13).
    const USAGE_OK: &str = r#"{"type":"system","subtype":"init","claude_code_version":"2.1.345"}
{"type":"assistant","message":{"model":"<synthetic>","content":[{"type":"text","text":"LOCAL ACTIVITY TEXT"}]},"usage_report":{"session":{"total_cost_usd":0,"model_usage":{}},"rate_limits":{"limits":[{"kind":"session","group":"session","percent":5,"resets_at":"2026-12-13T09:09:59.617565+00:00","scope":null,"severity":"normal","is_active":true},{"kind":"weekly_all","group":"weekly","percent":2,"resets_at":"2026-12-19T09:59:59.617584+00:00","scope":null,"severity":"normal","is_active":false},{"kind":"weekly_scoped","group":"weekly","percent":2,"resets_at":"2026-12-19T09:59:59.617715+00:00","scope":{"model":{"display_name":"Fable"},"surface":null},"severity":"normal","is_active":false},{"kind":"something_new","percent":9}],"extra_usage":{"is_enabled":false}}}}
{"type":"result","subtype":"success","is_error":false,"total_cost_usd":0,"num_turns":0}"#;

    #[test]
    fn usage_command_gives_per_model_windows() {
        let UsageRun::Report(w) = parse_usage_run(USAGE_OK) else { panic!("expected a report") };
        let got: Vec<_> = w.iter().map(|x| (x.window.as_str(), x.used_percentage, x.resets_at.as_deref())).collect();
        assert_eq!(
            got,
            vec![
                ("five_hour", 5.0, Some("2026-12-13T09:10:00+00:00")),
                ("seven_day", 2.0, Some("2026-12-19T10:00:00+00:00")),
                ("seven_day:Fable", 2.0, Some("2026-12-19T10:00:00+00:00")),
            ]
        );
        // two real values of the same reset, seen on consecutive calls
        assert_eq!(minute("2026-12-13T09:09:59.617565+00:00"), minute("2026-12-13T09:10:00.116607+00:00"));
        // one id per sign-in, without the e-mail in it
        assert_eq!(usage_session_id(Some(" Owner@Example.com ")), usage_session_id(Some("owner@example.com")));
        assert_ne!(usage_session_id(Some("a@b.co")), usage_session_id(Some("c@d.co")));
        assert!(!usage_session_id(Some("a@b.co")).contains('@'));
        assert_eq!(usage_session_id(None), "claude-usage:default");
        // not logged in (real output of the same version): result says "success" but is_error
        let nl = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Not logged in · Please run /login"}]},"error":"authentication_failed","is_api_error_message":true}
{"type":"result","subtype":"success","is_error":true,"total_cost_usd":0,"num_turns":0}"#;
        assert_eq!(parse_usage_run(nl), UsageRun::NotLoggedIn);
        // the prompt was mangled and reached a model: never repeat on a timer, even if a report is present
        let paid = USAGE_OK.replace(r#""num_turns":0}"#, r#""num_turns":1}"#);
        assert_eq!(parse_usage_run(&paid), UsageRun::Charged);
        assert_eq!(parse_usage_run(r#"{"type":"result","total_cost_usd":0.058,"num_turns":1}"#), UsageRun::Charged);
        assert_eq!(parse_usage_run("garbage\n{\"type\":\"result\",\"num_turns\":0}"), UsageRun::NoReport);
    }

    #[test]
    fn usage_report_joins_the_account_by_email_and_is_not_a_conversation() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("t.sqlite")).unwrap();
        let now = Utc::now();
        let reset = (now + Duration::hours(2)).to_rfc3339();
        // a real conversation of account A (status line) ...
        let o = crate::model::Observation { source: "claude_code_otel".into(), source_event_id: "e1".into(), provider: Some("anthropic".into()), account_id: Some("acc-A".into()), session_id: Some("s1".into()), event_time: Some(now.to_rfc3339()), is_final: true, ..Default::default() };
        s.ingest(&o).unwrap();
        s.set_account_label("acc-A", Some("Owner@Example.com"), None).unwrap();
        s.record_status(&parse_statusline(&sample("s1", 23.5, now.timestamp() + 7200), true).unwrap(), "anthropic", "claude_code_statusline").unwrap();
        // ... and a /usage report for the same sign-in e-mail
        let sid = format!("{USAGE_SESSION_PREFIX}default");
        s.set_session_email(&sid, "owner@example.com").unwrap();
        let w = |name: &str, pct: f64| WindowReport { window: name.into(), used_percentage: pct, resets_at: Some(reset.clone()), used_usd: None, limit_usd: None, observed_at: None };
        let r = StatusReport { session_id: sid.clone(), session_name: None, model: None, client_version: None, windows: vec![w("five_hour", 30.0), w("seven_day:Fable", 12.0)], observed_at: None };
        assert!(s.record_status(&r, "anthropic", "claude_usage_command").unwrap());
        assert!(!s.record_status(&r, "anthropic", "claude_usage_command").unwrap(), "same values: no new row");
        let plans = s.plan_usage(now).unwrap();
        assert_eq!(plans.len(), 1, "one subscription, not two");
        let p = &plans[0];
        assert_eq!(p.account_id.as_deref(), Some("acc-A"));
        assert_eq!(p.sessions, 1);
        let got: Vec<_> = p.windows.iter().map(|x| (x.window.as_str(), x.used_percentage)).collect();
        assert_eq!(got, vec![("five_hour", Some(30.0)), ("seven_day", Some(41.2)), ("seven_day:Fable", Some(12.0))]);
    }

    #[test]
    fn two_signed_in_accounts_known_only_by_email_keep_their_own_quota() {
        let s = Store::open_in_memory().unwrap();
        let now = Utc::now();
        let reset = (now + Duration::hours(2)).to_rfc3339();
        let sign = |e: &str| crate::signin::SignIn { provider: "anthropic".into(), account_id: None, email: Some(e.into()), plan: None, seen_at: now, resets: None, month_tokens: None };
        for (e, pct) in [("a@example.com", 80.0), ("b@example.com", 5.0)] {
            let sid = usage_session_id(Some(e));
            s.set_session_email(&sid, e).unwrap();
            let w = WindowReport { window: "five_hour".into(), used_percentage: pct, resets_at: Some(reset.clone()), used_usd: None, limit_usd: None, observed_at: None };
            s.record_status(&StatusReport { session_id: sid, session_name: None, model: None, client_version: None, windows: vec![w], observed_at: None }, "anthropic", "claude_usage_command").unwrap();
        }
        s.set_sign_ins("anthropic", &[sign("a@example.com"), sign("B@example.com")]).unwrap();
        let got: Vec<_> = s.plan_usage(now).unwrap().into_iter().map(|p| (p.account_label.unwrap(), p.connected, p.windows[0].used_percentage)).collect();
        assert_eq!(got, [("a@example.com".into(), Some(true), Some(80.0)), ("b@example.com".into(), Some(true), Some(5.0))]);
    }

    #[test]
    fn second_claude_account_without_quota_report_is_its_own_card() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("t.sqlite")).unwrap();
        let now = Utc::now();
        let obs = |id: &str, acc: &str, sid: &str, inp: i64| crate::model::Observation {
            source: "claude_code_otel".into(), source_event_id: id.into(), provider: Some("anthropic".into()), account_id: Some(acc.into()),
            session_id: Some(sid.into()), event_time: Some(now.to_rfc3339()), usage: crate::usage::NormalizedUsage { input_total: Some(inp as u64), output_total: Some(10), ..Default::default() }, is_final: true, ..Default::default()
        };
        s.ingest(&obs("e1", "acc-A", "s1", 100)).unwrap();
        s.ingest(&obs("e2", "acc-B", "s2", 200)).unwrap();
        s.ingest(&obs("e3", "acc-B", "s3", 300)).unwrap();
        s.set_account_label("acc-A", Some("a@example.com"), None).unwrap();
        s.set_account_label("acc-B", Some("b@example.com"), None).unwrap();
        // only account A reports a quota (status line)
        s.record_status(&parse_statusline(&sample("s1", 10.0, now.timestamp() + 7200), true).unwrap(), "anthropic", "claude_code_statusline").unwrap();
        let plans = s.plan_usage(now).unwrap();
        assert_eq!(plans.len(), 2, "two Claude accounts, two cards");
        let a = plans.iter().find(|p| p.account_id.as_deref() == Some("acc-A")).unwrap();
        assert!(!a.windows.is_empty());
        assert_eq!((a.tokens_7d, a.requests_7d), (110, 1));
        let b = plans.iter().find(|p| p.account_id.as_deref() == Some("acc-B")).unwrap();
        assert_eq!(b.account_label.as_deref(), Some("b@example.com"));
        assert!(b.windows.is_empty(), "no quota report: percentage stays unknown, never 0");
        assert_eq!((b.tokens_7d, b.requests_7d, b.sessions), (520, 2, 2));
    }

    #[test]
    fn grok_card_counts_all_grok_requests_with_and_without_quota() {
        let d = tempfile::tempdir().unwrap();
        let mut s = Store::open(&d.path().join("t.sqlite")).unwrap();
        let now = Utc::now();
        let obs = |id: &str, sid: &str, inp: Option<u64>| crate::model::Observation {
            source: "grok_daemon_log".into(), source_event_id: id.into(), provider: Some("xai".into()),
            session_id: Some(sid.into()), event_time: Some(now.to_rfc3339()), usage: crate::usage::NormalizedUsage { input_total: inp, output_total: inp.map(|_| 5), ..Default::default() }, is_final: true, ..Default::default()
        };
        s.ingest(&obs("g1", "grok:a", Some(100))).unwrap();
        s.ingest(&obs("g2", "grok:b", None)).unwrap();
        let plans = s.plan_usage(now).unwrap();
        let g = plans.iter().find(|p| p.provider == "xai").expect("Grok card even without a quota");
        assert!(g.windows.is_empty(), "percentage unknown, never 0");
        assert_eq!((g.tokens_7d, g.requests_7d, g.requests_without_tokens_7d, g.sessions), (105, 2, 1, 2));
        // the weekly % read from grok.com's page: same card, with the counted Grok tokens in the window
        let r = StatusReport { session_id: "grok:plan".into(), session_name: None, model: None, client_version: None, observed_at: None,
            windows: vec![WindowReport { window: "seven_day".into(), used_percentage: 4.0, resets_at: Some((now + Duration::days(2)).to_rfc3339()), used_usd: None, limit_usd: None, observed_at: None }] };
        s.record_status(&r, "xai", "grok_dashboard_page").unwrap();
        let plans = s.plan_usage(now).unwrap();
        let g: Vec<_> = plans.iter().filter(|p| p.provider == "xai").collect();
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].windows[0].used_percentage, Some(4.0));
        assert_eq!((g[0].windows[0].tokens_in_window, g[0].tokens_7d, g[0].sessions), (Some(105), 105, 2));
        assert_eq!(g[0].owner_name, None, "no subscription entered: no owner shown");
        // the user's only Grok subscription names the card's owner
        let sub = |label: &str, email: Option<&str>| crate::subs::Subscription { provider: "xai".into(), label: label.into(), account_email: email.map(Into::into), ..Default::default() };
        s.add_subscription(&sub("joseph grok", Some("j@example.com"))).unwrap();
        let g = s.plan_usage(now).unwrap().into_iter().find(|p| p.provider == "xai").unwrap();
        assert_eq!((g.owner_name.as_deref(), g.owner_email.as_deref()), (Some("joseph grok"), Some("j@example.com")));
        // two Grok subscriptions: only the one linked to Grok's unnamed activity is the owner
        let two = s.add_subscription(&sub("other grok", None)).unwrap();
        assert_eq!(s.plan_usage(now).unwrap().into_iter().find(|p| p.provider == "xai").unwrap().owner_name, None);
        s.link_subscription(&two.id, "provider", "xai").unwrap();
        assert_eq!(s.plan_usage(now).unwrap().into_iter().find(|p| p.provider == "xai").unwrap().owner_name.as_deref(), Some("other grok"));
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

    #[test]
    fn plan_extra_round_trip_and_validation() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open(&d.path().join("x.sqlite")).unwrap();
        let e = PlanExtra { monthly_price: Some("20".into()), currency: Some("USD".into()), extensions: vec![PlanExtension { at: "2026-12-17T10:00:00Z".into(), amount: "80".into(), note: Some("Max".into()) }] };
        s.set_plan_extra("google", Some("acc"), Some(&e)).unwrap();
        assert_eq!(s.get_setting(&plan_extra_key("google", Some("acc"))).unwrap().and_then(|v| serde_json::from_str::<PlanExtra>(&v).ok()), Some(e.clone()));
        let bad = PlanExtra { monthly_price: Some("-1".into()), ..e.clone() };
        assert!(s.set_plan_extra("google", Some("acc"), Some(&bad)).is_err());
        let bad_date = PlanExtra { extensions: vec![PlanExtension { at: "yesterday".into(), amount: "1".into(), note: None }], ..e };
        assert!(s.set_plan_extra("google", Some("acc"), Some(&bad_date)).is_err());
        s.set_plan_extra("google", Some("acc"), None).unwrap();
        assert!(s.get_setting(&plan_extra_key("google", Some("acc"))).unwrap().is_none());
    }

    #[test]
    fn cli_login_account_only_from_a_matching_usage_check() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.claude_cli_login_account().unwrap(), None);
        let sid = usage_session_id(Some("info@example.com"));
        s.set_session_email(&sid, "Info@Example.com").unwrap();
        assert_eq!(s.claude_cli_login_account().unwrap(), None, "no account id seen for that e-mail yet");
        s.set_account_label("acct-other", Some("other@example.com"), None).unwrap();
        s.set_account_label("acct-info", Some("info@example.com"), None).unwrap();
        assert_eq!(s.claude_cli_login_account().unwrap().as_deref(), Some("acct-info"));
    }

    #[test]
    fn cards_follow_the_account_signed_in_here() {
        use crate::signin::{SavedReset, SavedResets, SignIn};
        let mut s = Store::open_in_memory().unwrap();
        for (i, acc) in ["acc-old", "acc-now"].iter().enumerate() {
            s.ingest(&crate::model::Observation {
                source: "t".into(), source_event_id: format!("e{i}"), provider: Some("openai".into()), session_id: Some(format!("s{i}")), account_id: Some((*acc).into()),
                event_time: Some(now()), usage: crate::usage::NormalizedUsage { input_total: Some(100), output_total: Some(1), ..Default::default() }, ..Default::default()
            }).unwrap();
            let r = StatusReport { session_id: format!("s{i}"), session_name: None, model: None, client_version: None, observed_at: None,
                windows: vec![WindowReport { window: "seven_day".into(), used_percentage: 50.0, resets_at: None, used_usd: None, limit_usd: None, observed_at: None }] };
            s.record_status(&r, "openai", "t").unwrap();
        }
        assert!(s.plan_usage(Utc::now()).unwrap().iter().all(|a| a.connected.is_none()), "never checked: nothing is claimed");
        let who = |acc: &str| SignIn { provider: "openai".into(), account_id: Some(acc.into()), email: Some("me@example.com".into()), plan: Some("plus".into()), seen_at: Utc::now(),
            resets: Some(SavedResets { available: 1, items: vec![SavedReset { id: "c1".into(), expires_at: None }] }), month_tokens: Some(9) };
        s.set_sign_ins("openai", &[who("acc-now")]).unwrap();
        let p = s.plan_usage(Utc::now()).unwrap();
        assert_eq!(p.iter().map(|a| (a.account_id.as_deref().unwrap(), a.connected)).collect::<Vec<_>>(), [("acc-now", Some(true)), ("acc-old", Some(false))]);
        assert_eq!((p[0].account_label.as_deref(), p[0].plan.as_deref(), p[0].resets.as_ref().map(|r| r.available), p[0].month_tokens_maker), (Some("me@example.com"), Some("plus"), Some(1), Some(9)));
        assert_eq!(p[0].month.as_ref().unwrap().tokens, Some(101));
        assert!(p[1].resets.is_none(), "a saved reset is never shown on another account");
        s.set_sign_ins("openai", &[who("acc-new")]).unwrap();
        let p = s.plan_usage(Utc::now()).unwrap();
        assert_eq!((p.len(), p[0].account_id.as_deref(), p[0].windows.len()), (3, Some("acc-new"), 0), "signed in, nothing counted yet: its own empty card");
    }

    #[test]
    fn a_claude_account_used_today_elsewhere_is_unknown_and_not_signed_out() {
        use crate::signin::SignIn;
        let mut s = Store::open_in_memory().unwrap();
        for (acc, hours) in [("cli", 1), ("desktop-app", 2), ("long-ago", 200)] {
            s.ingest(&crate::model::Observation {
                source: "t".into(), source_event_id: acc.into(), provider: Some("anthropic".into()), session_id: Some(format!("s-{acc}")), account_id: Some(acc.into()),
                event_time: Some((Utc::now() - Duration::hours(hours)).to_rfc3339()), usage: crate::usage::NormalizedUsage { input_total: Some(1), output_total: Some(1), ..Default::default() }, ..Default::default()
            }).unwrap();
            s.set_account_label(acc, Some(&format!("{acc}@example.com")), None).unwrap();
        }
        // Claude Code named an e-mail only, in other letters: it is the card with that label
        s.set_sign_ins("anthropic", &[SignIn { provider: "anthropic".into(), account_id: None, email: Some("CLI@example.com".into()), plan: Some("max".into()), seen_at: Utc::now(), resets: None, month_tokens: None }]).unwrap();
        let p = s.plan_usage(Utc::now()).unwrap();
        let of = |id: &str| p.iter().find(|a| a.account_id.as_deref() == Some(id)).unwrap();
        assert_eq!((p.len(), of("cli").connected, of("desktop-app").connected, of("long-ago").connected), (3, Some(true), None, Some(false)));
        assert_eq!((of("cli").plan.as_deref(), of("desktop-app").plan.as_deref()), (Some("max"), None));
        assert_eq!(p.last().unwrap().account_id.as_deref(), Some("long-ago"), "an account that is not here comes last");
        // three days without a check: nobody is called signed in or signed out
        assert!(s.plan_usage(Utc::now() + Duration::days(4)).unwrap().iter().all(|a| a.connected.is_none()));
    }
}
