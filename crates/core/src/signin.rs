//! Which account each AI tool is signed in to on THIS computer, and what that account really has.
//!
//! Every entry is what the maker's own tool answered here (Claude Code `auth status`, Codex app-server
//! `account/read`, the Antigravity app, grok.com's usage page). Nothing is guessed: a missing e-mail or
//! plan stays `None`. Kept in `settings` (no migration), on this computer only; never sent anywhere.

use crate::store::{Result, Store, StoreError};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

/// A check older than this no longer says who is signed in now.
const FRESH_DAYS: i64 = 3;
/// A provider with activity this recent is in use here, even when its tool does not say by whom.
const USED_DAYS: i64 = 30;

/// One reset the maker saved in the account, waiting for the owner to use it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedReset {
    pub id: String,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedResets {
    pub available: i64,
    /// Details; may be shorter than `available` (the maker may cap the list).
    pub items: Vec<SavedReset>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignIn {
    pub provider: String,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    /// The plan word as the tool reported it, e.g. "max", "plus".
    #[serde(default)]
    pub plan: Option<String>,
    pub seen_at: DateTime<Utc>,
    /// None = this tool does not report saved resets.
    #[serde(default)]
    pub resets: Option<SavedResets>,
    /// Tokens of the whole account this month, by the maker (all computers). None = not reported.
    #[serde(default)]
    pub month_tokens: Option<i64>,
}

/// Does an offer fit an account that is signed in on this computer?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// a signed-in account has one of the offer's plans
    Yes,
    /// signed in here, but the offer or the tool does not say enough
    Unknown,
    /// every signed-in account has another plan
    No,
    /// this maker's tool is not used on this computer
    NotHere,
    /// a maker the app does not follow
    Other,
}

/// Plan word → the plain plan name used in the offers list. `None` = a word we do not know.
pub fn plan_tier(provider: &str, raw: &str) -> Option<&'static str> {
    let p: String = raw.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let has = |s: &str| p.contains(s);
    Some(match provider {
        "anthropic" if has("ultra") => "ultra",
        "anthropic" if has("max") => "max",
        "anthropic" if has("enterprise") => "enterprise",
        "anthropic" if has("team") => "team",
        "anthropic" if has("pro") => "pro",
        "openai" if has("enterprise") || p == "ent26" || p == "hcconsumption" => "enterprise",
        "openai" if has("business") || p == "team" => "business",
        "openai" if p.starts_with("edu") => "edu",
        "openai" if p == "plus" => "plus",
        "openai" if p == "go" => "go",
        "openai" if p == "pro" || p == "prolite" || p == "promax" => "pro",
        "google" if has("ultra") => "ultra",
        "google" if has("pro") => "pro",
        "google" if has("plus") => "plus",
        "xai" if has("heavy") => "heavy",
        "xai" if has("business") || has("team") => "team",
        "xai" if has("supergrok") => "supergrok",
        "xai" if has("premium") => "premium",
        _ if p == "free" => "free",
        _ => return None,
    })
}

fn key(provider: &str) -> String {
    format!("sign_in:{provider}")
}

impl Store {
    /// The answer of one successful check: exactly these accounts are signed in (none = signed out).
    pub fn set_sign_ins(&self, provider: &str, list: &[SignIn]) -> Result<()> {
        if list.iter().any(|s| s.provider != provider) {
            return Err(StoreError::Invalid("sign-in of another provider".into()));
        }
        self.set_setting(&key(provider), &serde_json::to_string(list)?)?;
        // an empty answer carries no time of its own
        self.set_setting(&format!("sign_in_at:{provider}"), &Utc::now().to_rfc3339())
    }

    /// A tool that names one signed-in account: it replaces the last one. A plan learned earlier for the same
    /// account stays when this answer carries none.
    pub fn note_sign_in(&self, mut s: SignIn) -> Result<()> {
        if s.plan.is_none() {
            let old: Vec<SignIn> = self.get_setting(&key(&s.provider))?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default();
            s.plan = old.into_iter().find(|o| o.email == s.email && o.account_id == s.account_id).and_then(|o| o.plan);
        }
        self.set_sign_ins(&s.provider.clone(), &[s])
    }

    /// `None` = never checked, or the last check is too old to say.
    pub fn sign_ins(&self, provider: &str, now: DateTime<Utc>) -> Result<Option<Vec<SignIn>>> {
        let Some(list) = self.get_setting(&key(provider))?.and_then(|s| serde_json::from_str::<Vec<SignIn>>(&s).ok()) else { return Ok(None) };
        if list.is_empty() {
            let checked = self.get_setting(&format!("sign_in_at:{provider}"))?.and_then(|s| s.parse::<DateTime<Utc>>().ok());
            return Ok(checked.filter(|c| now - *c < Duration::days(FRESH_DAYS)).map(|_| list));
        }
        let fresh: Vec<SignIn> = list.into_iter().filter(|s| now - s.seen_at < Duration::days(FRESH_DAYS)).collect();
        Ok((!fresh.is_empty()).then_some(fresh))
    }

    fn provider_used(&self, provider: &str, now: DateTime<Utc>) -> Result<bool> {
        let since = (now - Duration::days(USED_DAYS)).to_rfc3339();
        Ok(self.conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM requests WHERE provider=?1 AND demo=0 AND first_seen_at>=?2)
                 OR EXISTS(SELECT 1 FROM plan_limit_snapshots WHERE provider=?1 AND observed_at>=?2)",
            [provider, since.as_str()],
            |r| r.get(0),
        )?)
    }

    /// Match an offer's plans against the accounts signed in here; with the e-mails that fit.
    pub fn offer_fit(&self, provider: Option<&str>, plans: &[String], now: DateTime<Utc>) -> Result<(Fit, Vec<String>)> {
        let Some(p) = provider else { return Ok((Fit::Other, vec![])) };
        let list = match self.sign_ins(p, now)? {
            Some(l) if !l.is_empty() => l,
            // Claude Code is signed out, but the Claude desktop app has a sign-in of its own that nothing reports
            Some(_) if p == "anthropic" && self.provider_used(p, now)? => return Ok((Fit::Unknown, vec![])),
            Some(_) => return Ok((Fit::NotHere, vec![])),
            None => return Ok((if self.provider_used(p, now)? { Fit::Unknown } else { Fit::NotHere }, vec![])),
        };
        let mut unknown = plans.is_empty();
        let mut fits: Vec<&SignIn> = vec![];
        for s in &list {
            match s.plan.as_deref().and_then(|w| plan_tier(p, w)) {
                _ if plans.is_empty() => {}
                Some(t) if plans.iter().any(|x| x == t) => fits.push(s),
                Some(_) => {}
                None => unknown = true,
            }
        }
        let emails = |v: &mut dyn Iterator<Item = &SignIn>| v.filter_map(|s| s.email.clone()).collect::<Vec<_>>();
        Ok(if !fits.is_empty() {
            (Fit::Yes, emails(&mut fits.into_iter()))
        } else if unknown {
            (Fit::Unknown, emails(&mut list.iter()))
        } else {
            (Fit::No, vec![])
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }
    pub fn who(provider: &str, email: &str, plan: Option<&str>, seen: &str) -> SignIn {
        SignIn { provider: provider.into(), account_id: None, email: Some(email.into()), plan: plan.map(Into::into), seen_at: at(seen), resets: None, month_tokens: None }
    }

    #[test]
    fn plan_words_of_each_maker() {
        for (p, raw, want) in [
            ("anthropic", "max", Some("max")), ("anthropic", "claude_max_20x", Some("max")), ("anthropic", "Ultra", Some("ultra")), ("anthropic", "pro", Some("pro")), ("anthropic", "zeta", None),
            ("openai", "prolite", Some("pro")), ("openai", "plus", Some("plus")), ("openai", "self_serve_business_prolite", Some("business")), ("openai", "team", Some("business")), ("openai", "enterprise_cbp_usage_based", Some("enterprise")), ("openai", "unknown", None),
            ("google", "Google AI Ultra", Some("ultra")), ("xai", "SuperGrok Heavy", Some("heavy")), ("xai", "Premium+", Some("premium")), ("google", "Free", Some("free")),
        ] {
            assert_eq!(plan_tier(p, raw), want, "{p} {raw}");
        }
    }

    #[test]
    fn signed_out_claude_code_says_nothing_about_the_desktop_app() {
        let mut s = Store::open_in_memory().unwrap();
        let now = Utc::now();
        s.set_sign_ins("anthropic", &[]).unwrap();
        assert_eq!(s.offer_fit(Some("anthropic"), &["max".into()], now).unwrap().0, Fit::NotHere);
        s.ingest(&crate::model::Observation { source: "t".into(), source_event_id: "1".into(), provider: Some("anthropic".into()), session_id: Some("s".into()), account_id: Some("a".into()), ..Default::default() }).unwrap();
        assert_eq!(s.offer_fit(Some("anthropic"), &["max".into()], now).unwrap().0, Fit::Unknown);
        assert_eq!(s.sign_ins("anthropic", now + Duration::days(4)).unwrap(), None, "an old empty answer proves nothing");
    }

    #[test]
    fn an_offer_fits_only_an_account_signed_in_here() {
        let s = Store::open_in_memory().unwrap();
        let now = at("2027-01-10T10:00:00Z");
        let plans = ["pro".to_string(), "max".to_string()];
        assert_eq!(s.offer_fit(Some("anthropic"), &plans, now).unwrap().0, Fit::NotHere, "never seen here");
        assert_eq!(s.offer_fit(None, &plans, now).unwrap().0, Fit::Other);
        s.set_sign_ins("anthropic", &[who("anthropic", "a@b.co", Some("team"), "2027-01-10T09:00:00Z")]).unwrap();
        assert_eq!(s.offer_fit(Some("anthropic"), &plans, now).unwrap().0, Fit::No);
        s.set_sign_ins("anthropic", &[who("anthropic", "a@b.co", Some("team"), "2027-01-10T09:00:00Z"), who("anthropic", "c@d.co", Some("max"), "2027-01-10T09:00:00Z")]).unwrap();
        assert_eq!(s.offer_fit(Some("anthropic"), &plans, now).unwrap(), (Fit::Yes, vec!["c@d.co".to_string()]));
        assert_eq!(s.offer_fit(Some("anthropic"), &[], now).unwrap().0, Fit::Unknown, "the offer names no plan");
        s.set_sign_ins("anthropic", &[who("anthropic", "a@b.co", None, "2027-01-10T09:00:00Z")]).unwrap();
        assert_eq!(s.offer_fit(Some("anthropic"), &plans, now).unwrap().0, Fit::Unknown, "the tool names no plan");
        assert_eq!(s.offer_fit(Some("anthropic"), &plans, at("2027-01-20T10:00:00Z")).unwrap().0, Fit::NotHere, "an old check says nothing");
        s.set_sign_ins("anthropic", &[]).unwrap();
        assert_eq!(s.offer_fit(Some("anthropic"), &plans, now).unwrap().0, Fit::NotHere, "signed out");
        assert!(s.set_sign_ins("openai", &[who("anthropic", "a@b.co", None, "2027-01-10T09:00:00Z")]).is_err());
    }
}
