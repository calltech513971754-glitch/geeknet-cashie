//! Claude Duet's own meter, as claude.ai's "Settings > Usage" page shows it to the signed-in owner:
//! a weekly credit in dollars, with a 24-hour cap on some accounts (support.claude.com 18709048, read 2026-12-31).
//! The browser extension reads the visible numbers while that page is open. Claude Code does not report them.
//!
//! The page does not name the account next to the numbers, so the reading is tied to one only when the week it shows
//! (reset time and percentage) is the week of exactly one Claude account known here. Otherwise nothing is stored.

use crate::plan::{StatusReport, WindowReport};
use crate::store::{Result, Store};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

pub const SOURCE: &str = "claude_usage_page";
/// Session id prefix of these readings (not a conversation, and not Claude Code's own sign-in either).
pub const PAGE_SESSION_PREFIX: &str = "claude-page:";
pub const WEEK: &str = "seven_day:Duet";
pub const DAY: &str = "one_day:Duet";
const MAX_USD: f64 = 1_000_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Meter {
    pub used_usd: f64,
    pub limit_usd: f64,
    /// RFC 3339. None = the page's wording was not understood.
    pub resets_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClaudePage {
    /// "This week" of the plan itself: only used to find the account.
    pub week_percentage: f64,
    pub week_resets_at: String,
    pub duet: Meter,
    pub duet_day: Option<Meter>,
}

fn time(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s).ok().map(|d| d.with_timezone(&Utc))
}

impl Meter {
    fn valid(&self) -> bool {
        self.used_usd.is_finite() && self.limit_usd.is_finite() && self.used_usd >= 0.0 && self.limit_usd > 0.0 && self.used_usd <= MAX_USD && self.limit_usd <= MAX_USD
            && self.resets_at.as_deref().is_none_or(|t| time(t).is_some())
    }

    fn window(&self, name: &str) -> WindowReport {
        WindowReport {
            window: name.into(),
            used_percentage: (self.used_usd / self.limit_usd * 100.0).min(100.0),
            resets_at: self.resets_at.as_deref().and_then(time).map(|d| d.to_rfc3339()),
            used_usd: Some(format!("{:.2}", self.used_usd)),
            limit_usd: Some(format!("{:.2}", self.limit_usd)),
            observed_at: None,
        }
    }
}

impl ClaudePage {
    pub fn valid(&self) -> bool {
        self.week_percentage.is_finite() && (0.0..=100.0).contains(&self.week_percentage) && time(&self.week_resets_at).is_some() && self.duet.valid() && self.duet_day.as_ref().is_none_or(Meter::valid)
    }
}

impl Store {
    /// Store a reading under the one Claude account whose week it is. `None` = no account, or more than one, fits.
    /// `Some(true)` = something new was stored.
    pub fn record_claude_page(&self, p: &ClaudePage, at: DateTime<Utc>) -> Result<Option<bool>> {
        let Some(reset) = time(&p.week_resets_at).filter(|_| p.valid()) else { return Ok(None) };
        let same_week = |w: &&crate::plan::PlanWindow| w.window == "seven_day" && w.resets_at.as_deref().and_then(time).is_some_and(|r| (r - reset).abs() <= Duration::minutes(5));
        let plans = self.plan_usage(at)?;
        // Another account with the same reset time makes it unclear, whatever its percentage: that one may be an old reading.
        // A card without an e-mail is a conversation whose account is not known yet, usually one of these same accounts.
        let mut mine = plans.iter().filter(|a| a.provider == "anthropic").filter_map(|a| Some((a.account_label.as_deref()?, a.windows.iter().find(same_week)?)));
        let (Some((email, week)), None) = (mine.next(), mine.next()) else { return Ok(None) };
        if week.used_percentage.is_none_or(|u| (u - p.week_percentage).abs() > 10.0) {
            return Ok(None);
        }
        let id = crate::plan::usage_session_id(Some(email)).replacen(crate::plan::USAGE_SESSION_PREFIX, PAGE_SESSION_PREFIX, 1);
        // A reading without an end would never go away. The credit's week is the plan's week (18709048); a day cap without a time is left out.
        let mut duet = p.duet.clone();
        duet.resets_at.get_or_insert_with(|| p.week_resets_at.clone());
        let day = p.duet_day.as_ref().filter(|d| d.resets_at.as_deref().and_then(time).is_some_and(|t| t - at <= Duration::hours(25)));
        let mut windows = vec![duet.window(WEEK)];
        windows.extend(day.map(|d| d.window(DAY)));
        self.set_session_email(&id, email)?;
        self.record_status(&StatusReport { session_id: id, session_name: None, model: None, client_version: None, windows, observed_at: None }, "anthropic", SOURCE).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{usage_session_id, USAGE_SESSION_PREFIX};

    fn account(s: &Store, email: &str, pct: f64, reset: DateTime<Utc>) {
        let id = usage_session_id(Some(email));
        s.set_session_email(&id, email).unwrap();
        let w = WindowReport { window: "seven_day".into(), used_percentage: pct, resets_at: Some(reset.to_rfc3339()), used_usd: None, limit_usd: None, observed_at: None };
        s.record_status(&StatusReport { session_id: id, session_name: None, model: None, client_version: None, windows: vec![w], observed_at: None }, "anthropic", "claude_usage_command").unwrap();
    }

    fn page(pct: f64, reset: DateTime<Utc>) -> ClaudePage {
        ClaudePage {
            week_percentage: pct,
            week_resets_at: reset.to_rfc3339(),
            duet: Meter { used_usd: 302.92, limit_usd: 500.0, resets_at: Some(reset.to_rfc3339()) },
            duet_day: Some(Meter { used_usd: 4.55, limit_usd: 75.0, resets_at: Some((reset - Duration::hours(30)).to_rfc3339()) }),
        }
    }

    #[test]
    fn the_reading_goes_to_the_account_whose_week_it_is() {
        let s = Store::open_in_memory().unwrap();
        let now = Utc::now();
        let (r1, r2) = (now + Duration::days(2), now + Duration::days(4));
        account(&s, "one@example.com", 36.0, r1);
        account(&s, "two@example.com", 36.0, r2);
        s.set_account_label("acc-one", Some("one@example.com"), None).unwrap();
        let login = s.claude_cli_login_account().unwrap();
        assert_eq!(s.record_claude_page(&page(37.0, r1 + Duration::seconds(40)), now).unwrap(), Some(true));
        assert_eq!(s.record_claude_page(&page(37.0, r1 + Duration::seconds(40)), now).unwrap(), Some(false), "same numbers: no new row");
        let plans = s.plan_usage(now).unwrap();
        assert_eq!(plans.len(), 2, "no card of its own");
        let one = plans.iter().find(|a| a.account_label.as_deref() == Some("one@example.com")).unwrap();
        let duet = one.windows.iter().find(|w| w.window == WEEK).unwrap();
        assert!((duet.used_percentage.unwrap() - 60.584).abs() < 0.001);
        assert_eq!((duet.used_usd.as_deref(), duet.limit_usd.as_deref()), (Some("302.92"), Some("500.00")));
        assert!(one.windows.iter().any(|w| w.window == DAY));
        assert_eq!(one.windows.iter().find(|w| w.window == "seven_day").unwrap().used_percentage, Some(36.0), "the plan's own week is untouched");
        assert_eq!(one.sessions, 0, "not a conversation");
        let two = plans.iter().find(|a| a.account_label.as_deref() == Some("two@example.com")).unwrap();
        assert_eq!(two.windows.len(), 1);
        assert_eq!(s.claude_cli_login_account().unwrap(), login, "says nothing about Claude Code's sign-in");
        assert!(!PAGE_SESSION_PREFIX.starts_with(USAGE_SESSION_PREFIX));
    }

    #[test]
    fn an_unknown_or_unclear_account_is_not_guessed() {
        let s = Store::open_in_memory().unwrap();
        let now = Utc::now();
        let r = now + Duration::days(2);
        assert_eq!(s.record_claude_page(&page(36.0, r), now).unwrap(), None, "no account known");
        account(&s, "one@example.com", 36.0, r);
        assert_eq!(s.record_claude_page(&page(36.0, r + Duration::hours(3)), now).unwrap(), None, "another week");
        assert_eq!(s.record_claude_page(&page(80.0, r), now).unwrap(), None, "another percentage");
        account(&s, "two@example.com", 38.0, r);
        assert_eq!(s.record_claude_page(&page(36.0, r), now).unwrap(), None, "two accounts fit");
        account(&s, "two@example.com", 70.0, r);
        assert_eq!(s.record_claude_page(&page(36.0, r), now).unwrap(), None, "the same reset time is enough to be unclear");
        let mut bad = page(36.0, r);
        bad.duet.limit_usd = 0.0;
        assert!(!bad.valid());
    }

    #[test]
    fn a_reading_always_ends_and_an_unnamed_conversation_does_not_block_it() {
        let s = Store::open_in_memory().unwrap();
        let now = Utc::now();
        let r = now + Duration::days(2);
        account(&s, "one@example.com", 36.0, r);
        let w = WindowReport { window: "seven_day".into(), used_percentage: 36.0, resets_at: Some(r.to_rfc3339()), used_usd: None, limit_usd: None, observed_at: None };
        s.record_status(&StatusReport { session_id: "chat".into(), session_name: None, model: None, client_version: None, windows: vec![w], observed_at: None }, "anthropic", "claude_statusline").unwrap();
        let mut p = page(36.0, r);
        p.duet.resets_at = None;
        p.duet_day.as_mut().unwrap().resets_at = Some((now + Duration::days(6)).to_rfc3339());
        assert_eq!(s.record_claude_page(&p, now).unwrap(), Some(true));
        let duet = |at| s.plan_usage(at).unwrap().into_iter().flat_map(|a| a.windows).filter(|w| w.window.ends_with(":Duet")).collect::<Vec<_>>();
        assert_eq!(duet(now).len(), 1, "a 24-hour cap that ends in six days is a page left open");
        assert!(duet(now + Duration::days(3))[0].reset_since_report);
    }
}
