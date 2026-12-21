//! Subscriptions (billing frames), how activity is proven to belong to one, the per-subscription
//! ON/OFF policy, and conversations with a title whose provenance is kept.
//!
//! Rules (master prompt §3, §4, §7):
//! - An e-mail alone is not an identity; activity is attributed only through an explicit link
//!   (account id from the source, API connection, or an e-mail the user confirmed). No link → pending.
//! - Changing which account is signed in never rewrites history: attribution is computed from the
//!   account id stored on each request at ingest time, never from "the active account".
//! - The ON/OFF policy is stored separately from the state of runs; ON never restarts stopped work.

use crate::store::{now, Result, Store, StoreError};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Subscription {
    pub id: String,
    pub provider: String,
    pub label: String,
    pub account_email: Option<String>,
    pub workspace: Option<String>,
    pub plan_kind: Option<String>,
    pub plan_source: String,
    pub connection_kind: Option<String>,
    pub monthly_price: Option<String>,
    pub price_currency: Option<String>,
    pub archived: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionLink {
    pub subscription_id: String,
    pub match_kind: String,
    pub match_value: String,
}

/// Policy and the honest control state of a subscription.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerState {
    pub subscription_id: String,
    pub power: String,
    pub changed_at: Option<String>,
    pub changed_by: Option<String>,
    pub reason: Option<String>,
    /// active | blocked_new | stopping | stopped_local | stop_failed | partial | monitor_only | unknown
    pub control: String,
    /// Channels this app can really enforce for the subscription, and those it can only watch.
    pub enforced_channels: Vec<String>,
    pub monitor_only_channels: Vec<String>,
    pub running_managed: i64,
    pub last_results: Vec<PowerResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerResult {
    pub at: String,
    pub channel: String,
    pub target: String,
    pub outcome: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubscriptionUsage {
    pub subscription_id: String,
    pub requests: i64,
    pub tokens_known: Option<i64>,
    pub requests_without_tokens: i64,
    pub cost_known_usd: Option<String>,
    pub requests_without_cost: i64,
    pub models_seen: Vec<String>,
    pub last_activity_at: Option<String>,
}

pub fn key_hash(key: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("sha256:{}", hex::encode(Sha256::digest(key.trim().as_bytes())))
}

const LINK_KINDS: [&str; 4] = ["account_id", "email", "api_account", "config_dir"];
/// Link kind `provider` (value = provider): that provider's requests that carry no account at all (Grok Build,
/// browser sites). Stored as an `account_id` link with this prefix, which no tool ever reports as an account.
const UNNAMED_PREFIX: &str = "unnamed:";

/// `provider` links are stored as `account_id` = `unnamed:<provider>`.
fn stored_link(kind: &str, value: &str) -> Result<(String, String)> {
    if kind == "provider" {
        let p = value.trim();
        if crate::model::Provider::parse(p).is_none() {
            return Err(StoreError::Invalid(format!("unknown provider {p}")));
        }
        return Ok(("account_id".into(), format!("{UNNAMED_PREFIX}{p}")));
    }
    Ok((kind.to_string(), value.to_string()))
}

fn clean(s: Option<&str>, max: usize) -> Option<String> {
    s.map(|v| v.trim()).filter(|v| !v.is_empty()).map(|v| v.chars().take(max).collect())
}

fn row_sub(r: &rusqlite::Row) -> rusqlite::Result<Subscription> {
    Ok(Subscription {
        id: r.get(0)?,
        provider: r.get(1)?,
        label: r.get(2)?,
        account_email: r.get(3)?,
        workspace: r.get(4)?,
        plan_kind: r.get(5)?,
        plan_source: r.get(6)?,
        connection_kind: r.get(7)?,
        monthly_price: r.get(8)?,
        price_currency: r.get(9)?,
        archived: r.get::<_, i64>(10)? != 0,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

const SUB_COLS: &str = "id,provider,label,account_email,workspace,plan_kind,plan_source,connection_kind,monthly_price,price_currency,archived,created_at,updated_at";

impl Store {
    pub fn add_subscription(&self, s: &Subscription) -> Result<Subscription> {
        if crate::model::Provider::parse(&s.provider).is_none() {
            return Err(StoreError::Invalid(format!("unknown provider {}", s.provider)));
        }
        let label = clean(Some(&s.label), 80).ok_or_else(|| StoreError::Invalid("label required".into()))?;
        if let Some(p) = s.monthly_price.as_deref().filter(|p| !p.trim().is_empty()) {
            let d = rust_decimal::Decimal::from_str_exact(p.trim()).map_err(|_| StoreError::Invalid("bad price".into()))?;
            if d.is_sign_negative() {
                return Err(StoreError::Invalid("negative price".into()));
            }
        }
        let id = format!("sub-{}", uuid::Uuid::new_v4().simple());
        let ts = now();
        self.conn.execute(
            &format!("INSERT INTO subscriptions({SUB_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,0,?11,?11)"),
            params![
                id,
                s.provider,
                label,
                clean(s.account_email.as_deref(), 200),
                clean(s.workspace.as_deref(), 120),
                clean(s.plan_kind.as_deref(), 60),
                if s.plan_source == "source" { "source" } else { "user" },
                clean(s.connection_kind.as_deref(), 30),
                clean(s.monthly_price.as_deref(), 30),
                clean(s.price_currency.as_deref(), 3),
                ts
            ],
        )?;
        self.conn.execute(
            "INSERT INTO subscription_power(subscription_id,power,changed_at,changed_by,reason) VALUES(?1,'on',?2,'system','created')",
            params![id, ts],
        )?;
        self.audit("user", "subscription_add", &id, "ok", Some(&label))?;
        self.get_subscription(&id)?.ok_or_else(|| StoreError::Invalid("not stored".into()))
    }

    pub fn update_subscription(&self, s: &Subscription) -> Result<()> {
        let label = clean(Some(&s.label), 80).ok_or_else(|| StoreError::Invalid("label required".into()))?;
        let n = self.conn.execute(
            "UPDATE subscriptions SET label=?2, account_email=?3, workspace=?4, plan_kind=?5, connection_kind=?6, monthly_price=?7, price_currency=?8, archived=?9, updated_at=?10 WHERE id=?1",
            params![
                s.id,
                label,
                clean(s.account_email.as_deref(), 200),
                clean(s.workspace.as_deref(), 120),
                clean(s.plan_kind.as_deref(), 60),
                clean(s.connection_kind.as_deref(), 30),
                clean(s.monthly_price.as_deref(), 30),
                clean(s.price_currency.as_deref(), 3),
                s.archived as i64,
                now()
            ],
        )?;
        if n == 0 {
            return Err(StoreError::Invalid("no such subscription".into()));
        }
        self.audit("user", "subscription_update", &s.id, "ok", None)
    }

    pub fn get_subscription(&self, id: &str) -> Result<Option<Subscription>> {
        Ok(self.conn.query_row(&format!("SELECT {SUB_COLS} FROM subscriptions WHERE id=?1"), [id], row_sub).optional()?)
    }

    pub fn list_subscriptions(&self, include_archived: bool) -> Result<Vec<Subscription>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {SUB_COLS} FROM subscriptions WHERE (?1 OR archived=0) ORDER BY provider, label COLLATE NOCASE"
        ))?;
        let rows = st.query_map([include_archived], row_sub)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Link a proof of identity to a subscription. One value can prove only one subscription.
    pub fn link_subscription(&self, sub_id: &str, kind: &str, value: &str) -> Result<()> {
        let (kind, value) = stored_link(kind, value)?;
        let (kind, value) = (kind.as_str(), value.as_str());
        if !LINK_KINDS.contains(&kind) {
            return Err(StoreError::Invalid("bad link kind".into()));
        }
        let v = clean(Some(value), 300).ok_or_else(|| StoreError::Invalid("value required".into()))?;
        if self.get_subscription(sub_id)?.is_none() {
            return Err(StoreError::Invalid("no such subscription".into()));
        }
        let taken: Option<String> = self
            .conn
            .query_row("SELECT subscription_id FROM subscription_links WHERE match_kind=?1 AND match_value=?2", params![kind, v], |r| r.get(0))
            .optional()?;
        if let Some(t) = taken {
            if t != sub_id {
                return Err(StoreError::Invalid("this identity is already linked to another subscription".into()));
            }
            return Ok(());
        }
        self.conn.execute(
            "INSERT INTO subscription_links(subscription_id,match_kind,match_value,created_at) VALUES(?1,?2,?3,?4)",
            params![sub_id, kind, v, now()],
        )?;
        self.audit("user", "subscription_link", sub_id, "ok", Some(kind))
    }

    /// Delete a subscription from the list: it is archived (history stays) and its identities return to "pending".
    pub fn delete_subscription(&self, sub_id: &str) -> Result<()> {
        let n = self.conn.execute("UPDATE subscriptions SET archived=1, updated_at=?2 WHERE id=?1", params![sub_id, now()])?;
        if n == 0 {
            return Err(StoreError::Invalid("no such subscription".into()));
        }
        self.conn.execute("DELETE FROM subscription_links WHERE subscription_id=?1", [sub_id])?;
        self.audit("user", "subscription_delete", sub_id, "archived", None)
    }

    /// Owner of a request: its account (see `subscription_for_account`), or, for a request without any
    /// account, the subscription the user linked to that provider's unnamed activity.
    pub fn subscription_for(&self, provider: Option<&str>, account_id: Option<&str>) -> Result<Option<String>> {
        match (account_id, provider) {
            (Some(_), _) => self.subscription_for_account(account_id),
            (None, Some(p)) => self.subscription_for_account(Some(&format!("{UNNAMED_PREFIX}{p}"))),
            (None, None) => Ok(None),
        }
    }

    pub fn unlink_subscription(&self, kind: &str, value: &str) -> Result<()> {
        let (kind, value) = stored_link(kind, value)?;
        self.conn.execute("DELETE FROM subscription_links WHERE match_kind=?1 AND match_value=?2", params![kind, value])?;
        self.audit("user", "subscription_unlink", &kind, "ok", None)
    }

    pub fn subscription_links(&self) -> Result<Vec<SubscriptionLink>> {
        let mut st = self.conn.prepare("SELECT subscription_id,match_kind,match_value FROM subscription_links ORDER BY subscription_id")?;
        let rows = st.query_map([], |r| Ok(SubscriptionLink { subscription_id: r.get(0)?, match_kind: r.get(1)?, match_value: r.get(2)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Which subscription an account id (as stored on a request) belongs to — only through a link:
    /// the account id itself, the API connection id, or the e-mail the source reported for it.
    pub fn subscription_for_account(&self, account_id: Option<&str>) -> Result<Option<String>> {
        let Some(a) = account_id else { return Ok(None) };
        let direct: Option<String> = self
            .conn
            .query_row(
                "SELECT subscription_id FROM subscription_links WHERE match_kind IN ('account_id','api_account') AND match_value=?1",
                [a],
                |r| r.get(0),
            )
            .optional()?;
        if direct.is_some() {
            return Ok(direct);
        }
        Ok(self
            .conn
            .query_row(
                "SELECT l.subscription_id FROM account_labels al JOIN subscription_links l ON l.match_kind='email' AND lower(l.match_value)=lower(al.email) WHERE al.account_id=?1",
                [a],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Full SHA-256 of an API key stored in the OS keychain, so the local gateway can tell which
    /// connection a request uses without ever storing the key itself.
    pub fn set_account_key_hash(&self, account_id: &str, key: Option<&str>) -> Result<()> {
        let h = key.map(key_hash);
        self.conn.execute("UPDATE accounts SET key_hash=?2 WHERE id=?1", params![account_id, h])?;
        Ok(())
    }

    pub fn account_by_key(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT id FROM accounts WHERE key_hash=?1", [key_hash(key)], |r| r.get(0)).optional()?)
    }

    /// Accounts seen in activity that no subscription claims yet ("ממתין לשיוך").
    pub fn unattributed_accounts(&self) -> Result<Vec<serde_json::Value>> {
        let mut st = self.conn.prepare(
            "SELECT r.provider, r.account_id, (SELECT email FROM account_labels a WHERE a.account_id=r.account_id), COUNT(*), MAX(r.first_seen_at)
               FROM requests r WHERE r.demo=0 GROUP BY r.provider, r.account_id ORDER BY MAX(r.first_seen_at) DESC",
        )?;
        let rows: Vec<(Option<String>, Option<String>, Option<String>, i64, Option<String>)> =
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut out = vec![];
        for (p, a, e, n, last) in rows {
            if self.subscription_for(p.as_deref(), a.as_deref())?.is_none() {
                out.push(serde_json::json!({ "provider": p, "account_id": a, "email": e, "requests": n, "last_at": last }));
            }
        }
        Ok(out)
    }

    pub fn subscription_usage(&self, sub_id: &str, since: &str) -> Result<SubscriptionUsage> {
        let mut st = self.conn.prepare(
            "SELECT r.account_id, r.input_total, r.output_total, r.cost_amount, r.cost_currency, COALESCE(r.model_reported, r.model_requested), r.first_seen_at, r.provider
               FROM requests r WHERE r.first_seen_at >= ?1 AND r.demo=0",
        )?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(Option<String>, Option<i64>, Option<i64>, Option<String>, Option<String>, Option<String>, String, Option<String>)> =
            st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut u = SubscriptionUsage {
            subscription_id: sub_id.into(),
            requests: 0,
            tokens_known: None,
            requests_without_tokens: 0,
            cost_known_usd: None,
            requests_without_cost: 0,
            models_seen: vec![],
            last_activity_at: None,
        };
        let mut cache: std::collections::HashMap<Option<String>, Option<String>> = Default::default();
        let mut cost: Option<rust_decimal::Decimal> = None;
        for (acc, i, o, c, cur, model, at, prov) in rows {
            let key = acc.clone().or_else(|| prov.as_ref().map(|p| format!("provider:{p}")));
            let owner = match cache.get(&key) {
                Some(v) => v.clone(),
                None => {
                    let v = self.subscription_for(prov.as_deref(), acc.as_deref())?;
                    cache.insert(key, v.clone());
                    v
                }
            };
            if owner.as_deref() != Some(sub_id) {
                continue;
            }
            u.requests += 1;
            match (i, o) {
                (Some(i), Some(o)) => u.tokens_known = Some(u.tokens_known.unwrap_or(0) + i + o),
                _ => u.requests_without_tokens += 1,
            }
            match (c.and_then(|c| rust_decimal::Decimal::from_str_exact(&c).ok()), cur.as_deref()) {
                (Some(d), Some("USD")) => cost = Some(cost.unwrap_or_default() + d),
                _ => u.requests_without_cost += 1,
            }
            if let Some(m) = model {
                if !u.models_seen.contains(&m) {
                    u.models_seen.push(m);
                }
            }
            if u.last_activity_at.as_deref().is_none_or(|l| l < at.as_str()) {
                u.last_activity_at = Some(at);
            }
        }
        u.cost_known_usd = cost.map(|d| d.round_dp(4).to_string());
        Ok(u)
    }

    // ------------------------------------------------------------ power policy

    pub fn subscription_power(&self, sub_id: &str) -> Result<String> {
        Ok(self
            .conn
            .query_row("SELECT power FROM subscription_power WHERE subscription_id=?1", [sub_id], |r| r.get(0))
            .optional()?
            .unwrap_or_else(|| "on".into()))
    }

    /// Store the policy first (it survives restarts); the caller then enforces it on the channels it
    /// controls and records each result with `record_power_result`.
    pub fn set_subscription_power(&self, sub_id: &str, on: bool, actor: &str, reason: Option<&str>) -> Result<()> {
        if self.get_subscription(sub_id)?.is_none() {
            return Err(StoreError::Invalid("no such subscription".into()));
        }
        let p = if on { "on" } else { "off" };
        self.conn.execute(
            "INSERT INTO subscription_power(subscription_id,power,changed_at,changed_by,reason) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(subscription_id) DO UPDATE SET power=excluded.power, changed_at=excluded.changed_at, changed_by=excluded.changed_by, reason=excluded.reason",
            params![sub_id, p, now(), actor, reason],
        )?;
        self.audit(actor, if on { "subscription_on" } else { "subscription_off" }, sub_id, "policy_saved", reason)
    }

    pub fn record_power_result(&self, sub_id: &str, channel: &str, target: &str, outcome: &str, detail: Option<&str>) -> Result<()> {
        self.conn.execute(
            "INSERT INTO power_results(subscription_id,at,channel,target,outcome,detail) VALUES(?1,?2,?3,?4,?5,?6)",
            params![sub_id, now(), channel, target, outcome, detail.map(crate::redact::redact)],
        )?;
        self.audit("system", "power_enforce", &format!("{sub_id}:{channel}:{target}"), outcome, detail)
    }

    /// Is a new request with this account blocked by policy? Used by the gateway, launcher and hooks.
    pub fn blocked_by_power(&self, account_id: Option<&str>) -> Result<Option<String>> {
        match self.subscription_for_account(account_id)? {
            Some(sub) if self.subscription_power(&sub)? == "off" => Ok(Some(sub)),
            _ => Ok(None),
        }
    }

    pub fn power_state(&self, sub_id: &str) -> Result<PowerState> {
        let sub = self.get_subscription(sub_id)?.ok_or_else(|| StoreError::Invalid("no such subscription".into()))?;
        let (power, changed_at, changed_by, reason): (String, Option<String>, Option<String>, Option<String>) = self
            .conn
            .query_row("SELECT power,changed_at,changed_by,reason FROM subscription_power WHERE subscription_id=?1", [sub_id], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?
            .unwrap_or_else(|| ("on".into(), None, None, None));
        let running: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM managed_runs WHERE subscription_id=?1 AND state IN ('running','stop_requested')",
            [sub_id],
            |r| r.get(0),
        )?;
        let mut st = self.conn.prepare("SELECT at,channel,target,outcome,detail FROM power_results WHERE subscription_id=?1 ORDER BY id DESC LIMIT 8")?;
        let last: Vec<PowerResult> = st
            .query_map([sub_id], |r| Ok(PowerResult { at: r.get(0)?, channel: r.get(1)?, target: r.get(2)?, outcome: r.get(3)?, detail: r.get(4)? }))?
            .collect::<std::result::Result<_, _>>()?;
        let links = self.subscription_links()?.into_iter().filter(|l| l.subscription_id == sub_id).collect::<Vec<_>>();
        // Which channels this app really controls for the subscription.
        let mut enforced = vec!["managed_runs".to_string()];
        if links.iter().any(|l| l.match_kind == "api_account") {
            enforced.push("gateway".into());
        }
        if sub.provider == "anthropic" && links.iter().any(|l| l.match_kind == "account_id" || l.match_kind == "email") {
            enforced.push("claude_code_hooks".into());
        }
        let monitor_only: Vec<String> = match sub.provider.as_str() {
            "anthropic" => vec!["claude_web".into(), "claude_desktop".into(), "ide_extensions".into()],
            "openai" => vec!["chatgpt_web".into(), "codex_cli".into(), "ide_extensions".into()],
            "google" => vec!["gemini_web".into(), "gemini_cli".into()],
            _ => vec!["grok_web".into(), "grok_desktop".into()],
        };
        let failed = last.iter().take_while(|r| r.outcome != "policy_on").any(|r| r.outcome == "stop_failed");
        let control = if links.is_empty() {
            "unknown"
        } else if power == "on" {
            "active"
        } else if failed {
            "stop_failed"
        } else if running > 0 {
            "stopping"
        } else if enforced.len() > 1 {
            "blocked_new"
        } else {
            "partial"
        };
        Ok(PowerState {
            subscription_id: sub_id.into(),
            power,
            changed_at,
            changed_by,
            reason,
            control: control.into(),
            enforced_channels: enforced,
            monitor_only_channels: monitor_only,
            running_managed: running,
            last_results: last,
        })
    }

    pub fn set_run_subscription(&self, run_id: &str, sub_id: Option<&str>, process_started_at: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE managed_runs SET subscription_id=?2, process_started_at=?3 WHERE id=?1",
            params![run_id, sub_id, process_started_at],
        )?;
        Ok(())
    }

    pub fn runs_of_subscription(&self, sub_id: &str) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT id FROM managed_runs WHERE subscription_id=?1 AND state IN ('running','stop_requested')")?;
        let rows = st.query_map([sub_id], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_run_stop_info(&self, run_id: &str, reason: &str, resume_hint: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE managed_runs SET stop_reason=?2, resume_hint=?3 WHERE id=?1", params![run_id, reason, resume_hint])?;
        Ok(())
    }

    /// Claude Code hook gate: given the session id of a prompt about to be sent, is it blocked?
    /// Only sessions whose account was already proven (by telemetry) are judged; unknown → allowed,
    /// and the UI says control is partial for brand-new sessions.
    pub fn claude_session_gate(&self, session_id: &str) -> Result<Option<String>> {
        let acc: Option<String> = self
            .conn
            .query_row(
                "SELECT account_id FROM requests WHERE session_id=?1 AND provider='anthropic' AND account_id IS NOT NULL ORDER BY first_seen_at DESC LIMIT 1",
                [session_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(sub) = self.blocked_by_power(acc.as_deref())? {
            return Ok(Some(sub));
        }
        // Telemetry may not have arrived yet: if every Claude subscription is OFF, the session
        // cannot belong to an active one — block it as well (no guessing of which one it is).
        let subs: Vec<String> = self
            .list_subscriptions(false)?
            .into_iter()
            .filter(|s| s.provider == "anthropic")
            .map(|s| s.id)
            .collect();
        if acc.is_none() && !subs.is_empty() {
            let mut all_off = true;
            for s in &subs {
                if self.subscription_power(s)? != "off" {
                    all_off = false;
                }
            }
            if all_off {
                return Ok(Some(subs[0].clone()));
            }
        }
        Ok(None)
    }
}

// ---------------------------------------------------------------- conversations

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conversation {
    pub id: String,
    pub provider: Option<String>,
    pub source_session_id: String,
    pub tool: Option<String>,
    pub channel: Option<String>,
    pub title: String,
    /// manual | source | first_message | fallback
    pub title_source: String,
    pub manual_title: Option<String>,
    pub source_title: Option<String>,
    pub subscription_id: Option<String>,
    pub account_label: Option<String>,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub client_name: Option<String>,
    pub work_item_id: Option<i64>,
    pub folder: Option<String>,
    pub requests: i64,
    pub tokens_known: Option<i64>,
    pub open_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

fn provider_name(p: Option<&str>) -> &'static str {
    match p {
        Some("anthropic") => "Claude",
        Some("openai") => "OpenAI",
        Some("google") => "Gemini",
        Some("xai") => "Grok",
        _ => "AI",
    }
}

/// Title priority: manual → source → first message → fallback (provider · project · date · short id).
pub fn resolve_title(manual: Option<&str>, source: Option<&str>, first: Option<&str>, provider: Option<&str>, project: Option<&str>, created_at: &str, session: &str) -> (String, &'static str) {
    let ok = |s: Option<&str>| s.map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(120).collect::<String>());
    if let Some(m) = ok(manual) {
        return (m, "manual");
    }
    if let Some(s) = ok(source) {
        return (s, "source");
    }
    if let Some(f) = ok(first) {
        return (f, "first_message");
    }
    let date = created_at.get(..10).unwrap_or(created_at);
    let short: String = session.chars().filter(|c| c.is_ascii_alphanumeric()).take(6).collect();
    let mut parts = vec![provider_name(provider).to_string()];
    if let Some(p) = ok(project) {
        parts.push(p);
    }
    parts.push(date.to_string());
    parts.push(format!("#{short}"));
    (parts.join(" · "), "fallback")
}

/// Remove machine markup from text that may become a conversation name: whole tags (`<relay ...>`,
/// `</x>`) and a cut-off tag at the end (`<relay from="coordinator" session="sess...`). What a
/// person wrote between tags is kept. Tools wrap automated prompts in such envelopes, and Claude
/// Code's own summary title can be just the start of one.
pub fn strip_markup(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let after = &rest[i + 1..];
        let tagish = after.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '/' || c == '!' || c == '?');
        if !tagish {
            out.push_str(&rest[..=i]);
            rest = after;
            continue;
        }
        out.push_str(&rest[..i]);
        match after.find('>') {
            // a tag never spans lines here: an unclosed one swallows only the rest of its line
            Some(j) if !after[..j].contains('\n') => {
                out.push(' ');
                rest = &after[j + 1..];
            }
            _ => {
                rest = after.find('\n').map(|n| &after[n..]).unwrap_or("");
            }
        }
    }
    out.push_str(rest);
    out
}

/// A short, safe title from the first message of a conversation: first line with real text (markup
/// removed), secrets redacted, at most 60 characters. None when nothing usable remains.
pub fn title_from_first_message(text: &str) -> Option<String> {
    // A prompt that opens with a tag is an automated envelope (relay, wake, system reminder): the
    // sentences inside it are machine text too, so such a prompt gives no title at all.
    if text.trim_start().starts_with('<') {
        return None;
    }
    let clean = strip_markup(text);
    let line = clean.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).find(|l| l.chars().count() >= 3)?;
    let red = crate::redact::redact(&line);
    let t: String = red.chars().filter(|c| !c.is_control()).take(60).collect();
    let t = t.trim().to_string();
    (t.chars().count() >= 3).then_some(t)
}

/// Is this a URL we may open for the user? Only https on the provider's own sites.
pub fn safe_open_url(url: &str) -> bool {
    const HOSTS: [&str; 6] = ["claude.ai", "chatgpt.com", "gemini.google.com", "grok.com", "x.com", "aistudio.google.com"];
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.contains('@') || host.contains(':') {
        return false;
    }
    HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

/// Where a click jumps back into a conversation, or `None` when there is no official way.
/// Browser chats (`<host>:<id>` from the extension) open at their provider's address; Claude Code
/// in VS Code opens through the extension's documented `vscode://anthropic.claude-code/open?session=`;
/// Codex threads (Work mode, VS Code, CLI files) through the app's documented `codex://threads/<id>`;
/// ChatGPT app "Chat" mode rows (channel `desktop`) are chatgpt.com conversations, which
/// `codex://threads/` refuses ("thread not loaded", seen on the client's PC 2026-12-21), so they
/// open at `https://chatgpt.com/c/<id>`.
/// A terminal (CLI) session has no link: there is no official way to focus a running terminal.
pub fn conversation_link(provider: &str, session_id: &str, channel: Option<&str>) -> Option<String> {
    let ok_id = |id: &str| (8..=200).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if let Some((host, id)) = session_id.split_once(':') {
        let base = match host {
            "chatgpt.com" => "https://chatgpt.com/c/",
            "claude.ai" => "https://claude.ai/chat/",
            "grok.com" => "https://grok.com/c/",
            "gemini.google.com" => "https://gemini.google.com/app/",
            _ => return None,
        };
        return ok_id(id).then(|| format!("{base}{id}"));
    }
    if !ok_id(session_id) {
        return None;
    }
    match (provider, channel) {
        ("anthropic", Some("vscode")) => Some(format!("vscode://anthropic.claude-code/open?session={session_id}")),
        ("openai", Some("desktop")) => Some(format!("https://chatgpt.com/c/{session_id}")),
        ("openai", _) => Some(format!("codex://threads/{session_id}")),
        _ => None,
    }
}

/// Where to send the user when there is no link to the conversation itself: the provider's own
/// app or site, where they pick the conversation by hand. Claude Code sessions inside the Claude
/// desktop app get the app's documented `claude://code/new` (opens its Code view; nothing is sent).
/// Terminal / VS Code / API rows and other desktop apps (Grok Build) have no such place.
pub fn provider_home_link(provider: &str, channel: Option<&str>) -> Option<&'static str> {
    match (provider, channel) {
        ("anthropic", Some("desktop")) => Some("claude://code/new"),
        // ChatGPT app chats are chatgpt.com conversations, so the site is the right place for them
        ("openai", Some("desktop")) => Some("https://chatgpt.com/"),
        // Grok Build and other desktop apps keep their conversations locally: their site is not it
        (_, Some("cli" | "vscode" | "jetbrains" | "api" | "desktop")) => None,
        ("anthropic", _) => Some("https://claude.ai/recents"),
        ("openai", _) => Some("https://chatgpt.com/"),
        ("google", _) => Some("https://gemini.google.com/app"),
        ("xai", _) => Some("https://grok.com/"),
        _ => None,
    }
}

/// Why a conversation has no jump link, in plain Hebrew for the user.
pub fn no_link_reason(provider: &str, channel: Option<&str>) -> &'static str {
    match (provider, channel) {
                ("anthropic", _) => "שיחת Claude Code בטרמינל (CLI): אין דרך רשמית לקפוץ לחלון טרמינל",
        ("google", _) => "שיחת Gemini / Antigravity CLI: אין דרך רשמית לקפוץ אליה. רק שיחות Gemini בדפדפן נפתחות",
        ("xai", _) => "שיחת Grok Build: ל־xAI אין קישור רשמי לפתיחת שיחה או את האפליקציה. רק שיחות Grok בדפדפן נפתחות",
        _ => "אין קישור רשמי לשיחה הזו",
    }
}

/// Is this a link the app may hand to Windows to open? Provider https sites, or the two
/// documented app links built by [`conversation_link`].
pub fn safe_conversation_link(url: &str) -> bool {
    let tail_ok = |t: &str| (8..=200).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if let Some(t) = url.strip_prefix("vscode://anthropic.claude-code/open?session=") {
        return tail_ok(t);
    }
    if let Some(t) = url.strip_prefix("codex://threads/") {
        return tail_ok(t);
    }
    if url == "claude://code/new" {
        return true;
    }
    safe_open_url(url)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ConversationQuery {
    pub q: Option<String>,
    pub provider: Option<String>,
    pub subscription_id: Option<String>,
    pub project_id: Option<i64>,
    pub client_id: Option<i64>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

impl Store {
    /// Make sure every session seen in activity has a conversation row; refresh source titles.
    /// A manual title is never touched here. Idempotent: running it twice changes nothing.
    pub fn sync_conversations(&self) -> Result<usize> {
        let ts = now();
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO conversations(id,provider,source_session_id,tool,channel,created_at,updated_at)
             SELECT 'conv-' || lower(hex(randomblob(8))), provider, session_id, MIN(agent), MIN(channel), MIN(first_seen_at), MAX(last_seen_at)
               FROM requests WHERE session_id IS NOT NULL AND session_id <> '' GROUP BY provider, session_id",
            [],
        )?;
        self.conn.execute(
            "UPDATE conversations SET source_title = (SELECT session_name FROM session_meta m WHERE m.session_id = conversations.source_session_id)
              WHERE EXISTS (SELECT 1 FROM session_meta m WHERE m.session_id = conversations.source_session_id AND m.session_name IS NOT NULL AND m.session_name <> '')",
            [],
        )?;
        self.conn.execute(
            "UPDATE conversations SET updated_at = COALESCE((SELECT MAX(last_seen_at) FROM requests r WHERE r.session_id = conversations.source_session_id), updated_at)",
            [],
        )?;
        // repairs of rows written by earlier versions: one tool name, no machine envelope or
        // placeholder as a conversation name
        self.conn.execute("UPDATE conversations SET tool='Claude Code' WHERE tool='claude_code'", [])?;
        // (a name holding machine markup such as `<relay from=... session=...` is never a real name)
        // (0.1.20 kept the first sentence inside a relay envelope; those two openings are its text)
        self.conn.execute(
            "UPDATE conversations SET first_message_title=NULL WHERE first_message_title LIKE '%<%=%' OR first_message_title LIKE '<%'
                OR first_message_title LIKE 'The note below was written by the coordinator%' OR first_message_title LIKE 'The messages below are picked by the coordinator%'",
            [],
        )?;
        self.conn.execute("UPDATE session_meta SET session_name=NULL WHERE session_name LIKE 'Local session (%' OR session_name LIKE '%<%=%' OR session_name LIKE '<%'", [])?;
        self.conn.execute("UPDATE conversations SET source_title=NULL WHERE source_title LIKE 'Local session (%' OR source_title LIKE '%<%=%' OR source_title LIKE '<%'", [])?;
        let _ = ts;
        Ok(n)
    }

    /// Title and project folder read from Claude Code's own session file. The title updates the
    /// conversation's source name (a manual name still wins on display); the project is only set
    /// when no hook reported one. Returns true when something changed.
    pub fn set_transcript_meta(&self, session_id: &str, title: Option<&str>, project: Option<&str>) -> Result<bool> {
        let sid = session_id.trim();
        if sid.is_empty() || sid.len() > 200 {
            return Err(StoreError::Invalid("session_id must be 1-200 chars".into()));
        }
        let mut changed = false;
        if let Some(t) = title.map(str::trim).filter(|t| !t.is_empty()) {
            let ts = now();
            let before: Option<Option<String>> = self.conn.query_row("SELECT session_name FROM session_meta WHERE session_id=?1", [sid], |r| r.get(0)).optional()?;
            if before.flatten().as_deref() != Some(t) {
                self.conn.execute(
                    "INSERT INTO session_meta(session_id,session_name,source,first_seen_at,last_seen_at) VALUES(?1,?2,'claude_transcript',?3,?3)
                     ON CONFLICT(session_id) DO UPDATE SET session_name=excluded.session_name, last_seen_at=excluded.last_seen_at",
                    params![sid, t, ts],
                )?;
                changed = true;
            }
            changed |= self.conn.execute(
                "UPDATE conversations SET source_title=?2 WHERE source_session_id=?1 AND source_title IS NOT ?2",
                params![sid, t],
            )? > 0;
        }
        if let Some(p) = project.map(str::trim).filter(|p| !p.is_empty()) {
            if self.session_project(sid)?.is_none() {
                self.set_session_project(sid, p, "claude_transcript")?;
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Rename by hand. Changes no usage, cost or activity.
    pub fn rename_conversation(&self, id: &str, title: Option<&str>, actor: &str) -> Result<()> {
        let t = title.map(str::trim).filter(|t| !t.is_empty()).map(|t| t.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
        let n = self.conn.execute("UPDATE conversations SET manual_title=?2 WHERE id=?1", params![id, t])?;
        if n == 0 {
            return Err(StoreError::Invalid("no such conversation".into()));
        }
        self.audit(actor, "conversation_rename", id, "ok", None)
    }

    /// Rename the conversation of a session from the activity table. Creates the conversation row
    /// when none exists yet; the manual title wins over any name detected later.
    pub fn rename_session(&self, provider: Option<&str>, session_id: &str, title: Option<&str>, actor: &str) -> Result<()> {
        let sid = session_id.trim();
        if sid.is_empty() || sid.chars().count() > 200 {
            return Err(StoreError::Invalid("session_id must be 1-200 chars".into()));
        }
        let t = now();
        self.conn.execute(
            "INSERT OR IGNORE INTO conversations(id,provider,source_session_id,created_at,updated_at) VALUES('conv-' || lower(hex(randomblob(8))),?1,?2,?3,?3)",
            params![provider, sid, t],
        )?;
        let id: String = self.conn.query_row("SELECT id FROM conversations WHERE source_session_id=?1 AND provider IS ?2", params![sid, provider], |r| r.get(0))?;
        self.rename_conversation(&id, title, actor)
    }

    /// A conversation row for a session seen before any usage arrived (e.g. its first prompt hook).
    pub fn ensure_conversation(&self, provider: &str, session_id: &str, tool: &str) -> Result<()> {
        let t = now();
        self.conn.execute(
            "INSERT OR IGNORE INTO conversations(id,provider,source_session_id,tool,channel,created_at,updated_at) VALUES('conv-' || lower(hex(randomblob(8))),?1,?2,?3,'cli',?4,?4)",
            params![provider, session_id, tool, t],
        )?;
        Ok(())
    }

    /// A conversation row for a session found in its own session file, with that file's times.
    /// Never moves `updated_at` back; a row that already exists keeps its tool, and its channel unless
    /// that was only the hooks' guess 'cli'.
    /// Returns true when a row was added or its last activity moved.
    pub fn ensure_conversation_seen(&self, provider: &str, session_id: &str, tool: &str, channel: &str, started_at: &str, last_at: &str) -> Result<bool> {
        let sid = session_id.trim();
        if sid.is_empty() || sid.len() > 200 {
            return Err(StoreError::Invalid("session_id must be 1-200 chars".into()));
        }
        let added = self.conn.execute(
            "INSERT OR IGNORE INTO conversations(id,provider,source_session_id,tool,channel,created_at,updated_at) VALUES('conv-' || lower(hex(randomblob(8))),?1,?2,?3,?4,?5,?6)",
            params![provider, sid, tool, channel, started_at, last_at],
        )?;
        let moved = self.conn.execute(
            "UPDATE conversations SET updated_at=?3 WHERE provider=?1 AND source_session_id=?2 AND updated_at < ?3",
            params![provider, sid, last_at],
        )?;
        // A row made by a hook got the guess 'cli'; the session file says where it really ran.
        if channel != "cli" {
            self.conn.execute(
                "UPDATE conversations SET channel=?3 WHERE provider=?1 AND source_session_id=?2 AND channel='cli'",
                params![provider, sid, channel],
            )?;
        }
        Ok(added + moved > 0)
    }

    pub fn set_conversation_first_message(&self, provider: &str, session_id: &str, text: &str) -> Result<bool> {
        if self.get_setting("titles_from_content")?.as_deref() == Some("off") {
            return Ok(false);
        }
        let Some(t) = title_from_first_message(text) else { return Ok(false) };
        let n = self.conn.execute(
            "UPDATE conversations SET first_message_title=?3 WHERE provider=?1 AND source_session_id=?2 AND first_message_title IS NULL",
            params![provider, session_id, t],
        )?;
        Ok(n > 0)
    }

    pub fn assign_conversation(&self, id: &str, project_id: Option<i64>, work_item_id: Option<i64>, actor: &str) -> Result<()> {
        if let Some(w) = work_item_id {
            let wp: Option<i64> = self.conn.query_row("SELECT project_id FROM work_items WHERE id=?1", [w], |r| r.get(0)).optional()?;
            match (wp, project_id) {
                (None, _) => return Err(StoreError::Invalid("no such work item".into())),
                (Some(a), Some(b)) if a != b => return Err(StoreError::Invalid("work item belongs to another project".into())),
                _ => {}
            }
        }
        let n = self.conn.execute("UPDATE conversations SET project_id=?2, work_item_id=?3 WHERE id=?1", params![id, project_id, work_item_id])?;
        if n == 0 {
            return Err(StoreError::Invalid("no such conversation".into()));
        }
        self.audit(actor, "conversation_assign", id, "ok", Some(&format!("project={project_id:?} item={work_item_id:?}")))
    }

    /// The jump link for a conversation seen anywhere in the app (activity row, Conversations
    /// screen). The channel comes from the stored conversation when there is one; the page's hint
    /// is used only when none is stored. `Ok((link, true))` opens the conversation itself,
    /// `Ok((link, false))` only the provider's app or site ([`provider_home_link`]); `Err` carries
    /// the reason there is nothing to open.
    pub fn conversation_open_link(&self, provider: &str, session_id: Option<&str>, channel_hint: Option<&str>) -> Result<std::result::Result<(String, bool), &'static str>> {
        let stored: Option<Option<String>> = match session_id {
            Some(sid) => self.conn.query_row("SELECT channel FROM conversations WHERE source_session_id=?1 LIMIT 1", [sid], |r| r.get(0)).optional()?,
            None => None,
        };
        let channel = stored.flatten().or_else(|| channel_hint.map(str::to_string));
        let exact = session_id.and_then(|sid| conversation_link(provider, sid, channel.as_deref())).filter(|l| safe_conversation_link(l));
        Ok(match exact {
            Some(l) => Ok((l, true)),
            None => match provider_home_link(provider, channel.as_deref()) {
                Some(l) if safe_conversation_link(l) => Ok((l.to_string(), false)),
                _ => Err(no_link_reason(provider, channel.as_deref())),
            },
        })
    }

    pub fn list_conversations(&self, q: &ConversationQuery) -> Result<(Vec<Conversation>, i64)> {
        self.sync_conversations()?;
        let mut st = self.conn.prepare(
            "SELECT c.id,c.provider,c.source_session_id,c.tool,c.channel,c.manual_title,c.source_title,c.first_message_title,c.project_id,
                    p.name, cl.name, c.work_item_id, c.open_url, c.created_at, c.updated_at,
                    (SELECT COUNT(*) FROM requests r WHERE r.session_id=c.source_session_id),
                    (SELECT SUM(input_total+output_total) FROM requests r WHERE r.session_id=c.source_session_id AND input_total IS NOT NULL AND output_total IS NOT NULL),
                    (SELECT account_id FROM requests r WHERE r.session_id=c.source_session_id AND account_id IS NOT NULL LIMIT 1),
                    (SELECT project FROM requests r WHERE r.session_id=c.source_session_id AND project IS NOT NULL LIMIT 1),
                    p.client_id
               FROM conversations c LEFT JOIN biz_projects p ON p.id=c.project_id LEFT JOIN clients cl ON cl.id=p.client_id
              ORDER BY c.updated_at DESC",
        )?;
        #[allow(clippy::type_complexity)]
        let raw: Vec<(Conversation, Option<String>, Option<i64>)> = st
            .query_map([], |r| {
                let created: String = r.get(13)?;
                let session: String = r.get(2)?;
                let provider: Option<String> = r.get(1)?;
                let manual: Option<String> = r.get(5)?;
                let source: Option<String> = r.get(6)?;
                let first: Option<String> = r.get(7)?;
                let folder: Option<String> = r.get(18)?;
                let proj_name: Option<String> = r.get(9)?;
                let (title, src) = resolve_title(manual.as_deref(), source.as_deref(), first.as_deref(), provider.as_deref(), proj_name.as_deref().or(folder.as_deref()), &created, &session);
                Ok((
                    Conversation {
                        id: r.get(0)?,
                        provider,
                        source_session_id: session,
                        tool: r.get(3)?,
                        channel: r.get(4)?,
                        title,
                        title_source: src.into(),
                        manual_title: manual,
                        source_title: source,
                        subscription_id: None,
                        account_label: None,
                        project_id: r.get(8)?,
                        project_name: proj_name,
                        client_name: r.get(10)?,
                        work_item_id: r.get(11)?,
                        folder,
                        requests: r.get(15)?,
                        tokens_known: r.get(16)?,
                        open_url: r.get(12)?,
                        created_at: created,
                        updated_at: r.get(14)?,
                    },
                    r.get(17)?,
                    r.get(19)?,
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let needle = q.q.as_deref().map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty());
        let mut out = vec![];
        for (mut c, acc, client_id) in raw {
            c.subscription_id = self.subscription_for(c.provider.as_deref(), acc.as_deref())?;
            c.account_label = match acc.as_deref() {
                Some(a) => self.conn.query_row("SELECT email FROM account_labels WHERE account_id=?1", [a], |r| r.get(0)).optional()?.flatten(),
                None => None,
            };
            if q.provider.as_ref().is_some_and(|p| c.provider.as_ref() != Some(p)) {
                continue;
            }
            if q.subscription_id.is_some() && q.subscription_id != c.subscription_id {
                continue;
            }
            if q.project_id.is_some() && q.project_id != c.project_id {
                continue;
            }
            if q.client_id.is_some() && q.client_id != client_id {
                continue;
            }
            if let Some(n) = &needle {
                let hay = [
                    Some(c.title.as_str()),
                    Some(c.source_session_id.as_str()),
                    Some(c.id.as_str()),
                    c.account_label.as_deref(),
                    c.client_name.as_deref(),
                    c.project_name.as_deref(),
                    c.folder.as_deref(),
                ]
                .iter()
                .flatten()
                .any(|h| h.to_lowercase().contains(n));
                if !hay {
                    continue;
                }
            }
            out.push(c);
        }
        let total = out.len() as i64;
        let off = q.offset.unwrap_or(0) as usize;
        let lim = q.limit.unwrap_or(50).min(500) as usize;
        Ok((out.into_iter().skip(off).take(lim).collect(), total))
    }

    /// Display title for a session (used by alerts, the activity table and reports).
    pub fn conversation_title(&self, provider: Option<&str>, session_id: &str) -> Result<Option<(String, String)>> {
        let row: Option<(Option<String>, Option<String>, Option<String>, String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT c.manual_title, COALESCE(c.source_title,(SELECT session_name FROM session_meta m WHERE m.session_id=c.source_session_id)), c.first_message_title, c.created_at, p.name
                   FROM conversations c LEFT JOIN biz_projects p ON p.id=c.project_id WHERE c.source_session_id=?1 AND (?2 IS NULL OR c.provider IS ?2)",
                params![session_id, provider],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        Ok(row.map(|(m, s, f, created, proj)| {
            let (t, src) = resolve_title(m.as_deref(), s.as_deref(), f.as_deref(), provider, proj.as_deref(), &created, session_id);
            (t, src.to_string())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Observation;

    fn obs(id: &str, session: &str, account: &str, tokens: u64) -> Observation {
        Observation {
            source: "test".into(),
            source_event_id: id.into(),
            provider: Some("anthropic".into()),
            provider_request_id: Some(format!("req-{id}")),
            session_id: Some(session.into()),
            account_id: Some(account.into()),
            event_time: Some("2026-12-14T08:00:00Z".into()),
            usage: crate::usage::NormalizedUsage { input_total: Some(tokens), output_total: Some(10), ..Default::default() },
            model_reported: Some("claude-x".into()),
            ..Default::default()
        }
    }

    fn sub(s: &Store, label: &str) -> Subscription {
        s.add_subscription(&Subscription { provider: "anthropic".into(), label: label.into(), ..Default::default() }).unwrap()
    }

    #[test]
    fn a_session_seen_only_in_its_file_is_listed_and_never_moves_back() {
        let s = Store::open_in_memory().unwrap();
        assert!(s.ensure_conversation_seen("anthropic", "7676fdbc-f936", "Claude Code", "vscode", "2026-12-20T11:40:00+00:00", "2026-12-20T11:45:00+00:00").unwrap());
        assert!(!s.ensure_conversation_seen("anthropic", "7676fdbc-f936", "Claude Code", "cli", "2026-12-20T11:40:00+00:00", "2026-12-20T11:44:00+00:00").unwrap());
        assert!(s.ensure_conversation_seen("anthropic", "7676fdbc-f936", "Claude Code", "cli", "2026-12-20T11:40:00+00:00", "2026-12-20T11:50:00+00:00").unwrap());
        let (list, total) = s.list_conversations(&ConversationQuery { provider: Some("anthropic".into()), ..Default::default() }).unwrap();
        assert_eq!(total, 1);
        assert_eq!(list[0].channel.as_deref(), Some("vscode"));
        assert_eq!(list[0].updated_at, "2026-12-20T11:50:00+00:00");
        assert_eq!(list[0].requests, 0);
        // a hook-made row (guess 'cli') learns the real channel from the session file
        s.ensure_conversation("anthropic", "aa11bb22-cc33", "Claude Code").unwrap();
        s.ensure_conversation_seen("anthropic", "aa11bb22-cc33", "Claude Code", "vscode", "2026-12-20T11:40:00+00:00", "2026-12-20T11:45:00+00:00").unwrap();
        let ch: String = s.conn.query_row("SELECT channel FROM conversations WHERE source_session_id='aa11bb22-cc33'", [], |r| r.get(0)).unwrap();
        assert_eq!(ch, "vscode");
    }

    #[test]
    fn unnamed_activity_links_by_provider_and_delete_returns_it_to_pending() {
        let mut s = Store::open_in_memory().unwrap();
        let g = s.add_subscription(&Subscription { provider: "xai".into(), label: "Grok".into(), ..Default::default() }).unwrap();
        let mut o = obs("x1", "grok:a", "ignored", 50);
        o.provider = Some("xai".into());
        o.account_id = None;
        s.ingest(&o).unwrap();
        let pend = s.unattributed_accounts().unwrap();
        assert_eq!((pend.len(), pend[0]["account_id"].is_null()), (1, true));
        s.link_subscription(&g.id, "provider", "xai").unwrap();
        assert!(s.unattributed_accounts().unwrap().is_empty());
        assert_eq!(s.subscription_usage(&g.id, "2000-01-01").unwrap().requests, 1);
        assert_eq!(s.subscription_for(Some("xai"), None).unwrap(), Some(g.id.clone()));
        // a request with an account is never claimed by the provider link
        assert_eq!(s.subscription_for(Some("xai"), Some("acc-z")).unwrap(), None);
        s.delete_subscription(&g.id).unwrap();
        assert!(s.list_subscriptions(false).unwrap().is_empty());
        assert_eq!(s.unattributed_accounts().unwrap().len(), 1);
    }

    #[test]
    fn three_subscriptions_same_provider_are_separate_and_off_is_per_subscription() {
        let mut s = Store::open_in_memory().unwrap();
        let a = sub(&s, "Max A");
        let b = sub(&s, "Max B");
        let c = sub(&s, "Pro C");
        s.link_subscription(&a.id, "account_id", "acc-a").unwrap();
        s.link_subscription(&b.id, "account_id", "acc-b").unwrap();
        s.link_subscription(&c.id, "email", "c@example.com").unwrap();
        // one identity proves one subscription only
        assert!(s.link_subscription(&b.id, "account_id", "acc-a").is_err());
        s.ingest(&obs("1", "s1", "acc-a", 100)).unwrap();
        s.ingest(&obs("2", "s2", "acc-b", 200)).unwrap();
        s.ingest(&obs("3", "s3", "acc-unknown", 300)).unwrap();
        let ua = s.subscription_usage(&a.id, "2000-01-01").unwrap();
        let ub = s.subscription_usage(&b.id, "2000-01-01").unwrap();
        assert_eq!((ua.requests, ua.tokens_known), (1, Some(110)));
        assert_eq!((ub.requests, ub.tokens_known), (1, Some(210)));
        // unknown identity is not guessed: it is pending
        let pend = s.unattributed_accounts().unwrap();
        assert_eq!(pend.len(), 1);
        assert_eq!(pend[0]["account_id"], "acc-unknown");
        // OFF for A blocks A only
        s.set_subscription_power(&a.id, false, "user", None).unwrap();
        assert_eq!(s.blocked_by_power(Some("acc-a")).unwrap(), Some(a.id.clone()));
        assert_eq!(s.blocked_by_power(Some("acc-b")).unwrap(), None);
        assert_eq!(s.blocked_by_power(Some("acc-unknown")).unwrap(), None);
        assert_eq!(s.claude_session_gate("s1").unwrap(), Some(a.id.clone()));
        assert_eq!(s.claude_session_gate("s2").unwrap(), None);
        // e-mail link works only through the source's own label for that account
        s.conn.execute("INSERT INTO account_labels(account_id,email,last_seen_at) VALUES('acc-c','C@example.com','x')", []).unwrap();
        assert_eq!(s.subscription_for_account(Some("acc-c")).unwrap(), Some(c.id.clone()));
        // policy survives reopen semantics: stored, and ON does not restart runs
        assert_eq!(s.subscription_power(&a.id).unwrap(), "off");
        s.set_subscription_power(&a.id, true, "user", None).unwrap();
        assert_eq!(s.blocked_by_power(Some("acc-a")).unwrap(), None);
    }

    #[test]
    fn api_keys_identify_their_connection_by_hash_only() {
        let s = Store::open_in_memory().unwrap();
        let acc = s.add_account("openai", "api", "Work API").unwrap();
        s.set_account_key_hash(&acc.id, Some("sk-test-123")).unwrap();
        assert_eq!(s.account_by_key("sk-test-123").unwrap(), Some(acc.id.clone()));
        assert_eq!(s.account_by_key("sk-test-124").unwrap(), None);
        let stored: String = s.conn.query_row("SELECT key_hash FROM accounts", [], |r| r.get(0)).unwrap();
        assert!(!stored.contains("sk-test"));
        let sub = s.add_subscription(&Subscription { provider: "openai".into(), label: "API".into(), ..Default::default() }).unwrap();
        s.link_subscription(&sub.id, "api_account", &acc.id).unwrap();
        s.set_subscription_power(&sub.id, false, "user", None).unwrap();
        assert_eq!(s.blocked_by_power(Some(&acc.id)).unwrap(), Some(sub.id));
    }

    #[test]
    fn switching_accounts_does_not_rewrite_history() {
        let mut s = Store::open_in_memory().unwrap();
        let a = sub(&s, "A");
        let b = sub(&s, "B");
        s.link_subscription(&a.id, "account_id", "acc-a").unwrap();
        s.link_subscription(&b.id, "account_id", "acc-b").unwrap();
        s.ingest(&obs("1", "s1", "acc-a", 100)).unwrap();
        // user logs into B now; new activity carries acc-b
        s.ingest(&obs("2", "s2", "acc-b", 100)).unwrap();
        assert_eq!(s.subscription_usage(&a.id, "2000").unwrap().requests, 1);
        assert_eq!(s.subscription_usage(&b.id, "2000").unwrap().requests, 1);
    }

    #[test]
    fn all_claude_subscriptions_off_blocks_unknown_sessions() {
        let s = Store::open_in_memory().unwrap();
        let a = sub(&s, "A");
        assert_eq!(s.claude_session_gate("new").unwrap(), None);
        s.set_subscription_power(&a.id, false, "user", None).unwrap();
        assert!(s.claude_session_gate("new").unwrap().is_some());
        let _b = sub(&s, "B");
        assert_eq!(s.claude_session_gate("new").unwrap(), None, "unknown session could be B: not guessed");
    }

    #[test]
    fn titles_follow_priority_and_rename_keeps_usage() {
        let mut s = Store::open_in_memory().unwrap();
        s.ingest(&obs("1", "sess-aaaa1111", "acc", 100)).unwrap();
        s.ingest(&obs("2", "sess-bbbb2222", "acc", 100)).unwrap();
        s.ingest(&obs("3", "sess-cccc3333", "acc", 100)).unwrap();
        s.conn.execute("INSERT INTO session_meta(session_id,session_name,source,first_seen_at,last_seen_at) VALUES('sess-bbbb2222','Fix export','statusline','x','x')", []).unwrap();
        s.conn.execute("INSERT INTO session_meta(session_id,session_name,source,first_seen_at,last_seen_at) VALUES('sess-cccc3333','Fix export','statusline','x','x')", []).unwrap();
        let (list, total) = s.list_conversations(&ConversationQuery::default()).unwrap();
        assert_eq!(total, 3);
        let by = |sid: &str| list.iter().find(|c| c.source_session_id == sid).unwrap().clone();
        assert_eq!(by("sess-aaaa1111").title_source, "fallback");
        assert!(by("sess-aaaa1111").title.starts_with("Claude · "));
        assert!(!by("sess-aaaa1111").title.contains("ללא שם"));
        // two conversations with the same name stay separate
        assert_eq!(by("sess-bbbb2222").title, "Fix export");
        assert_ne!(by("sess-bbbb2222").id, by("sess-cccc3333").id);
        let before = s.summary("2000").unwrap();
        let id = by("sess-bbbb2222").id;
        s.rename_conversation(&id, Some("  Invoice screen  "), "user").unwrap();
        // sync does not overwrite a manual title
        s.sync_conversations().unwrap();
        let (list, _) = s.list_conversations(&ConversationQuery { q: Some("invoice".into()), ..Default::default() }).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0].title.as_str(), list[0].title_source.as_str()), ("Invoice screen", "manual"));
        let after = s.summary("2000").unwrap();
        assert_eq!((before.requests, before.tokens_known), (after.requests, after.tokens_known));
        // search by id
        let (l2, _) = s.list_conversations(&ConversationQuery { q: Some("cccc3333".into()), ..Default::default() }).unwrap();
        assert_eq!(l2.len(), 1);
        // content titles can be switched off
        s.set_setting("titles_from_content", "off").unwrap();
        assert!(!s.set_conversation_first_message("anthropic", "sess-aaaa1111", "hello world").unwrap());
        s.set_setting("titles_from_content", "on").unwrap();
        assert!(s.set_conversation_first_message("anthropic", "sess-aaaa1111", "\n  Build the login page please\nmore").unwrap());
        let (t, src) = s.conversation_title(Some("anthropic"), "sess-aaaa1111").unwrap().unwrap();
        assert_eq!((t.as_str(), src.as_str()), ("Build the login page please", "first_message"));
    }

    #[test]
    fn open_link_uses_stored_channel() {
        let s = Store::open_in_memory().unwrap();
        s.conn
            .execute("INSERT INTO conversations(id,provider,source_session_id,tool,channel,created_at,updated_at) VALUES('c1','anthropic','7676fdbc-f936-4a1b','x','vscode','t','t')", [])
            .unwrap();
        let open = |p: &str, sid: Option<&str>, ch: Option<&str>| s.conversation_open_link(p, sid, ch).unwrap();
        assert_eq!(open("anthropic", Some("7676fdbc-f936-4a1b"), Some("cli")), Ok(("vscode://anthropic.claude-code/open?session=7676fdbc-f936-4a1b".into(), true)));
        assert_eq!(open("openai", Some("aaaaaaaa-bbbb"), Some("desktop")), Ok(("https://chatgpt.com/c/aaaaaaaa-bbbb".into(), true)));
        assert_eq!(open("xai", Some("grok.com:abcdef123"), None), Ok(("https://grok.com/c/abcdef123".into(), true)));
        // no link to the conversation itself: the provider's app or site, marked as not exact
        assert_eq!(open("anthropic", Some("aaaaaaaa-bbbb"), Some("desktop")), Ok(("claude://code/new".into(), false)));
        assert_eq!(open("xai", None, Some("browser")), Ok(("https://grok.com/".into(), false)));
        assert_eq!(open("google", None, None), Ok(("https://gemini.google.com/app".into(), false)));
        assert_eq!(open("openai", None, Some("browser")), Ok(("https://chatgpt.com/".into(), false)));
        // a terminal has no window we may focus
        assert!(open("anthropic", Some("aaaaaaaa-bbbb"), Some("cli")).is_err());
        // Grok Build keeps its conversations in its own app: grok.com would be the wrong place
        assert!(open("xai", Some("aaaaaaaa-bbbb"), Some("desktop")).unwrap_err().contains("Grok Build"));
        assert!(open("google", Some("aaaaaaaa-bbbb"), Some("cli")).unwrap_err().contains("Gemini"));
        assert!(safe_conversation_link("claude://code/new"));
        assert!(!safe_conversation_link("claude://code/new?q=rm"));
    }

    #[test]
    fn open_urls_are_restricted() {
        assert_eq!(conversation_link("openai", "chatgpt.com:6761a2b3-aaaa", None).as_deref(), Some("https://chatgpt.com/c/6761a2b3-aaaa"));
        assert_eq!(conversation_link("anthropic", "claude.ai:0b6f1c1e-7f5e", None).as_deref(), Some("https://claude.ai/chat/0b6f1c1e-7f5e"));
        assert_eq!(conversation_link("anthropic", "7676fdbc-f936-4a1b", Some("vscode")).as_deref(), Some("vscode://anthropic.claude-code/open?session=7676fdbc-f936-4a1b"));
        assert_eq!(conversation_link("anthropic", "7676fdbc-f936-4a1b", Some("cli")), None);
        assert_eq!(conversation_link("openai", "019b2c3d-aaaa-bbbb", Some("cli")).as_deref(), Some("codex://threads/019b2c3d-aaaa-bbbb"));
        assert_eq!(conversation_link("openai", "6b27874d-1bb8-83eb", Some("desktop")).as_deref(), Some("https://chatgpt.com/c/6b27874d-1bb8-83eb"));
        assert_eq!(conversation_link("openai", "evil.com:6761a2b3-aaaa", None), None);
        assert_eq!(conversation_link("openai", "x&y=1;rm -rf", None), None);
        for l in ["https://chatgpt.com/c/6761a2b3-aaaa", "vscode://anthropic.claude-code/open?session=7676fdbc-f936", "codex://threads/019b2c3d-aaaa"] {
            assert!(safe_conversation_link(l), "{l}");
        }
        assert!(!safe_conversation_link("vscode://anthropic.claude-code/open?session=a&prompt=rm"));
        assert!(!safe_conversation_link("codex://new?prompt=x"));
        assert!(!safe_conversation_link("vscode://other.ext/open"));
        assert!(safe_open_url("https://claude.ai/chat/abc"));
        assert!(safe_open_url("https://grok.com/c/1"));
        assert!(!safe_open_url("http://claude.ai/chat"));
        assert!(!safe_open_url("https://claude.ai.evil.com/"));
        assert!(!safe_open_url("https://user@claude.ai/"));
        assert!(!safe_open_url("javascript:alert(1)"));
        assert!(!safe_open_url("file:///C:/x"));
    }

    #[test]
    fn first_message_titles_are_redacted_and_short() {
        let t = title_from_first_message("use key sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789 to deploy").unwrap();
        assert!(!t.contains("abcdefghijklmnop"), "{t}");
        assert!(t.chars().count() <= 60);
        assert_eq!(title_from_first_message("  \n "), None);
        assert_eq!(title_from_first_message("<relay from=\"coordinator\" session=\"x\">\n  The note below was written by the coordinator session\n</relay>"), None);
        assert_eq!(title_from_first_message("<system-reminder>"), None);
        // the real openings seen on the owner's PC (2026-12-14)
        assert_eq!(title_from_first_message("<relay from=\"coordinator\" session=\"session_01S\" current-time=\"x\">\nThe note below was written"), None);
        assert_eq!(title_from_first_message("<wake reason=\"mention\" current-time=\"2026-12-14T11:09:25Z\">\n  hello there"), None);
        assert_eq!(title_from_first_message("<relay from=\"coordinator\" session=\"session_01S8936Y3uKbLXez1"), None, "cut-off envelope");
        assert_eq!(title_from_first_message("please fix <b>the login</b> today").as_deref(), Some("please fix the login today"));
        assert_eq!(title_from_first_message("is 3 < 5 and 7 > 2?").as_deref(), Some("is 3 < 5 and 7 > 2?"), "plain comparison kept");
    }

    #[test]
    fn rename_from_activity_survives_detected_names_and_project_alias_keeps_folder() {
        let mut s = Store::open_in_memory().unwrap();
        s.ingest(&obs("r1", "sess-ren", "acc", 100)).unwrap();
        // no conversation row yet: renaming creates it
        s.rename_session(Some("anthropic"), "sess-ren", Some("  My chat "), "user").unwrap();
        s.sync_conversations().unwrap();
        assert!(s.set_transcript_meta("sess-ren", Some("Detected later"), Some("folder-x")).unwrap());
        s.sync_conversations().unwrap();
        let rows = s.list_requests(&crate::store::Filter::default()).unwrap();
        assert_eq!(rows[0].session_name.as_deref(), Some("My chat"), "manual name not overwritten");
        let (list, _) = s.list_conversations(&ConversationQuery::default()).unwrap();
        assert_eq!(list.len(), 1, "no duplicate conversation");
        s.set_project_alias("folder-x", Some("Invoices"), "user").unwrap();
        let rows = s.list_requests(&crate::store::Filter::default()).unwrap();
        assert_eq!(rows[0].project.as_deref(), Some("folder-x"), "detected folder kept for mappings");
        assert_eq!(rows[0].project_label.as_deref(), Some("Invoices"));
        s.set_project_alias("folder-x", Some("  "), "user").unwrap();
        assert_eq!(s.list_requests(&crate::store::Filter::default()).unwrap()[0].project_label, None);
        s.rename_session(Some("anthropic"), "sess-ren", None, "user").unwrap();
        assert_eq!(s.list_requests(&crate::store::Filter::default()).unwrap()[0].session_name.as_deref(), Some("Detected later"));
    }

    #[test]
    fn conversations_merge_by_hand_and_rows_without_session_can_be_named() {
        let mut s = Store::open_in_memory().unwrap();
        s.ingest(&obs("a1", "sess-a", "acc", 10)).unwrap();
        s.ingest(&obs("b1", "sess-b", "acc", 10)).unwrap();
        s.ingest(&obs("c1", "sess-c", "acc", 10)).unwrap();
        let key = |s: &Store, sid: &str| {
            let rows = s.list_requests(&crate::store::Filter::default()).unwrap();
            rows.into_iter().find(|r| r.session_id.as_deref() == Some(sid)).unwrap().group_key.unwrap()
        };
        assert_eq!(key(&s, "sess-b"), "sess-b");
        s.link_conversation(Some("anthropic"), "sess-b", Some("sess-a"), "user").unwrap();
        assert_eq!(key(&s, "sess-b"), "sess-a");
        // merging the group into a third one moves its members along (flat groups)
        s.link_conversation(Some("anthropic"), "sess-a", Some("sess-c"), "user").unwrap();
        assert_eq!(key(&s, "sess-a"), "sess-c");
        assert_eq!(key(&s, "sess-b"), "sess-c");
        assert!(s.link_conversation(Some("anthropic"), "sess-c", Some("sess-b"), "user").is_err(), "no loop");
        s.link_conversation(Some("anthropic"), "sess-b", None, "user").unwrap();
        assert_eq!(key(&s, "sess-b"), "sess-b");
        // a request without a session id (e.g. a web chat message) gets a name by its own key
        let mut o = obs("w1", "x", "acc", 10);
        o.session_id = None;
        s.ingest(&o).unwrap();
        let id = s.list_requests(&crate::store::Filter::default()).unwrap().into_iter().find(|r| r.session_id.is_none()).unwrap().id;
        let wkey = format!("req:{id}");
        s.rename_session(Some("anthropic"), &wkey, Some("ChatGPT plan"), "user").unwrap();
        let rows = s.list_requests(&crate::store::Filter::default()).unwrap();
        let w = rows.iter().find(|r| r.id == id).unwrap();
        assert_eq!(w.session_name.as_deref(), Some("ChatGPT plan"));
        assert_eq!(w.group_key.as_deref(), Some(wkey.as_str()));
    }

    #[test]
    fn transcript_title_names_the_conversation_and_project_fills_only_when_unknown() {
        let mut s = Store::open_in_memory().unwrap();
        s.ingest(&obs("t1", "sess-old", "acc", 100)).unwrap();
        s.sync_conversations().unwrap();
        assert!(s.set_transcript_meta("sess-old", Some("Fix the export"), Some("GeekNet_Cashier")).unwrap());
        assert!(!s.set_transcript_meta("sess-old", Some("Fix the export"), Some("GeekNet_Cashier")).unwrap(), "idempotent");
        let rows = s.list_requests(&crate::store::Filter::default()).unwrap();
        assert_eq!(rows[0].session_name.as_deref(), Some("Fix the export"));
        assert_eq!(rows[0].project.as_deref(), Some("GeekNet_Cashier"));
        // the hook's project is not overwritten
        s.set_session_project("sess-2", "FromHook", "claude_hook").unwrap();
        s.set_transcript_meta("sess-2", None, Some("Other")).unwrap();
        assert_eq!(s.session_project("sess-2").unwrap().as_deref(), Some("FromHook"));
        // a manual name still wins on display
        let (list, _) = s.list_conversations(&ConversationQuery::default()).unwrap();
        s.rename_conversation(&list[0].id, Some("Mine"), "user").unwrap();
        s.set_transcript_meta("sess-old", Some("Newer AI title"), None).unwrap();
        let (list, _) = s.list_conversations(&ConversationQuery::default()).unwrap();
        assert_eq!(list[0].title, "Mine");
    }
}
