//! "How much did these conversations cost me together": the owner picks conversations, the app adds them up,
//! and a chosen set can be kept under a name. Only the choice is stored (`settings`, no migration); the
//! numbers are always counted again from the requests, so they never go stale.
//!
//! Two sums that are never added together:
//! * `api_usd`: requests that went through an API key (the app's own gateway). Money is really charged per
//!   use there; the amount is tokens x the maker's price list, not an invoice.
//! * `estimate_usd`: everything else, i.e. a monthly subscription. Such a conversation has no price of its
//!   own; the number is what the same tokens would cost by the API price list.

use crate::store::{Result, Store, StoreError};
use crate::subs::resolve_title;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const KEY: &str = "conversation_sums";
const MAX_SETS: usize = 100;
const MAX_IDS: usize = 200;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSum {
    pub id: String,
    pub name: String,
    pub conversations: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sum {
    pub requests: i64,
    /// None = no request with a known count
    pub tokens: Option<i64>,
    pub requests_without_tokens: i64,
    pub api_usd: Option<String>,
    pub estimate_usd: Option<String>,
    pub requests_without_cost: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SumRow {
    pub id: String,
    pub title: String,
    pub provider: Option<String>,
    pub sum: Sum,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SumResult {
    pub rows: Vec<SumRow>,
    pub total: Sum,
}

#[derive(Default)]
pub(crate) struct Acc {
    s: Sum,
    api: Option<Decimal>,
    est: Option<Decimal>,
}

impl Acc {
    pub(crate) fn add(&mut self, tokens: Option<i64>, cost: Option<Decimal>, api: bool) {
        self.s.requests += 1;
        match tokens {
            Some(t) => self.s.tokens = Some(self.s.tokens.unwrap_or(0) + t),
            None => self.s.requests_without_tokens += 1,
        }
        match cost {
            Some(c) => {
                let to = if api { &mut self.api } else { &mut self.est };
                *to = Some(to.unwrap_or_default() + c);
            }
            None => self.s.requests_without_cost += 1,
        }
    }
    /// Real API money and the estimate together.
    pub(crate) fn worth(&self) -> Option<Decimal> {
        self.api.map_or(self.est, |a| Some(a + self.est.unwrap_or_default()))
    }
    pub(crate) fn count(&self) -> i64 {
        self.s.requests
    }
    pub(crate) fn done(mut self) -> Sum {
        self.s.api_usd = self.api.map(|d| d.round_dp(4).to_string());
        self.s.estimate_usd = self.est.map(|d| d.round_dp(4).to_string());
        self.s
    }
}

impl Store {
    /// Requests matching `cond` → sums. Costs in another currency count as "without cost" (never converted here).
    fn sum_where(&self, cond: &str, args: &[&dyn rusqlite::ToSql], into: &mut [&mut Acc]) -> Result<()> {
        let mut st = self.conn.prepare(&format!(
            "SELECT CASE WHEN input_total IS NOT NULL AND output_total IS NOT NULL THEN input_total+output_total END, cost_amount, cost_currency, channel, cost_state
               FROM requests WHERE status IS NOT 'observed' AND {cond}"
        ))?;
        let rows = st.query_map(args, |r| Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, Option<String>>(3)?, r.get::<_, Option<String>>(4)?)))?;
        for row in rows {
            let (tokens, amount, currency, channel, state) = row?;
            let cost = amount.filter(|_| currency.as_deref().unwrap_or("USD") == "USD").and_then(|a| Decimal::from_str_exact(&a).ok());
            let api = channel.as_deref() == Some("api") || state.as_deref() == Some("reported_billing");
            for a in into.iter_mut() {
                a.add(tokens, cost, api);
            }
        }
        Ok(())
    }

    pub fn conversation_sum(&self, ids: &[String]) -> Result<SumResult> {
        if ids.len() > MAX_IDS {
            return Err(StoreError::Invalid(format!("up to {MAX_IDS} conversations")));
        }
        let mut total = Acc::default();
        let mut rows = vec![];
        let mut seen = HashSet::new();
        for id in ids.iter().filter(|i| seen.insert(i.as_str())) {
            type Row = (Option<String>, String, Option<String>, Option<String>, Option<String>, String, Option<String>);
            let got: std::result::Result<Row, _> = self.conn.query_row(
                "SELECT c.provider, c.source_session_id, c.manual_title, c.source_title, c.first_message_title, c.created_at, p.name
                   FROM conversations c LEFT JOIN biz_projects p ON p.id=c.project_id WHERE c.id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            );
            let (provider, session, manual, source, first, created, project) = match got {
                Ok(r) => r,
                // deleted since it was saved: skipped, the others still add up
                Err(rusqlite::Error::QueryReturnedNoRows) => continue,
                Err(e) => return Err(e.into()),
            };
            let mut one = Acc::default();
            self.sum_where("session_id=?1 AND provider IS ?2", &[&session, &provider], &mut [&mut one, &mut total])?;
            let (title, _) = resolve_title(manual.as_deref(), source.as_deref(), first.as_deref(), provider.as_deref(), project.as_deref(), &created, &session);
            rows.push(SumRow { id: id.clone(), title, provider, sum: one.done() });
        }
        Ok(SumResult { rows, total: total.done() })
    }

    /// Requests of one account (or, for a provider without account ids, of the provider) since `start`.
    pub(crate) fn account_sum(&self, provider: &str, account: Option<&str>, start: &str) -> Result<Sum> {
        let mut a = Acc::default();
        match account {
            Some(acc) => self.sum_where("demo=0 AND first_seen_at>=?1 AND account_id=?2", &[&start, &acc], &mut [&mut a])?,
            None => self.sum_where("demo=0 AND first_seen_at>=?1 AND provider=?2 AND account_id IS NULL", &[&start, &provider], &mut [&mut a])?,
        }
        Ok(a.done())
    }

    pub fn saved_sums(&self) -> Result<Vec<SavedSum>> {
        Ok(self.get_setting(KEY)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    /// Keep a set under a name; `id` = change that one.
    pub fn save_sum(&self, id: Option<&str>, name: &str, conversations: &[String]) -> Result<SavedSum> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(|c| c.is_control()) {
            return Err(StoreError::Invalid("name must be 1-80 characters".into()));
        }
        let mut seen = HashSet::new();
        let conversations: Vec<String> = conversations.iter().filter(|c| seen.insert(c.as_str())).cloned().collect();
        if conversations.is_empty() || conversations.len() > MAX_IDS {
            return Err(StoreError::Invalid(format!("choose 1-{MAX_IDS} conversations")));
        }
        for c in &conversations {
            if !self.conn.query_row("SELECT EXISTS(SELECT 1 FROM conversations WHERE id=?1)", [c], |r| r.get::<_, bool>(0))? {
                return Err(StoreError::Invalid("no such conversation".into()));
            }
        }
        let mut all = self.saved_sums()?;
        let item = SavedSum { id: id.map(str::to_string).unwrap_or_else(|| uuid::Uuid::new_v4().to_string()), name: name.into(), conversations };
        match (id, all.iter().position(|s| s.id == item.id)) {
            (_, Some(i)) => all[i] = item.clone(),
            (Some(_), None) => return Err(StoreError::Invalid("no such saved sum".into())),
            (None, None) if all.len() >= MAX_SETS => return Err(StoreError::Invalid(format!("up to {MAX_SETS} saved sums"))),
            (None, None) => all.push(item.clone()),
        }
        self.set_setting(KEY, &serde_json::to_string(&all)?)?;
        Ok(item)
    }

    pub fn delete_sum(&self, id: &str) -> Result<()> {
        let mut all = self.saved_sums()?;
        all.retain(|s| s.id != id);
        self.set_setting(KEY, &serde_json::to_string(&all)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Observation;
    use crate::subs::ConversationQuery;
    use crate::usage::NormalizedUsage;

    fn put(s: &mut Store, id: &str, provider: &str, session: &str, channel: &str, tokens: Option<(u64, u64)>, model: &str) {
        s.ingest(&Observation {
            source: "test".into(),
            source_event_id: id.into(),
            provider: Some(provider.into()),
            provider_request_id: Some(format!("req-{id}")),
            channel: Some(channel.into()),
            session_id: Some(session.into()),
            event_time: Some("2026-12-14T08:00:00Z".into()),
            usage: NormalizedUsage { input_total: tokens.map(|t| t.0), output_total: tokens.map(|t| t.1), ..Default::default() },
            model_reported: Some(model.into()),
            ..Default::default()
        })
        .unwrap();
    }

    #[test]
    fn adds_chosen_conversations_and_keeps_api_money_apart_from_the_estimate() {
        let mut s = Store::open_in_memory().unwrap();
        s.seed_prices().unwrap();
        put(&mut s, "a", "anthropic", "one", "cli", Some((1_000_000, 0)), "claude-opus-5-6");
        put(&mut s, "b", "anthropic", "two", "api", Some((1_000_000, 0)), "claude-opus-5-6");
        put(&mut s, "c", "anthropic", "two", "cli", None, "claude-opus-5-6");
        put(&mut s, "d", "openai", "one", "cli", Some((7, 7)), "gpt-x"); // same session id at another provider
        put(&mut s, "e", "anthropic", "three", "cli", Some((5, 5)), "claude-opus-5-6");
        let (all, _) = s.list_conversations(&ConversationQuery { provider: Some("anthropic".into()), ..Default::default() }).unwrap();
        let id = |sess: &str| all.iter().find(|c| c.source_session_id == sess).unwrap().id.clone();
        let r = s.conversation_sum(&[id("one"), id("two"), id("one"), "gone".into()]).unwrap();
        assert_eq!(r.rows.len(), 2, "a repeated or deleted conversation is not counted");
        assert_eq!((r.total.requests, r.total.tokens, r.total.requests_without_tokens, r.total.requests_without_cost), (3, Some(2_000_000), 1, 1));
        assert!(r.total.api_usd.is_some() && r.total.api_usd == r.total.estimate_usd, "{:?}", r.total);
        assert_eq!((r.rows[0].sum.api_usd.clone(), r.rows[1].sum.estimate_usd.clone()), (None, None));
        let saved = s.save_sum(None, " אתר ", &[id("one"), id("two"), id("one")]).unwrap();
        assert_eq!((saved.name.as_str(), saved.conversations.len()), ("אתר", 2));
        s.save_sum(Some(&saved.id), "אתר חדש", &[id("three")]).unwrap();
        assert_eq!(s.saved_sums().unwrap().iter().map(|x| (x.name.clone(), x.conversations.len())).collect::<Vec<_>>(), [("אתר חדש".to_string(), 1)]);
        assert!(s.save_sum(None, "x", &["gone".into()]).is_err() && s.save_sum(None, " ", &[id("one")]).is_err() && s.save_sum(Some("nope"), "x", &[id("one")]).is_err());
        s.delete_sum(&saved.id).unwrap();
        assert!(s.saved_sums().unwrap().is_empty());
    }

    #[test]
    fn another_currency_is_not_added_and_the_number_of_conversations_is_limited() {
        let mut s = Store::open_in_memory().unwrap();
        put(&mut s, "a", "anthropic", "one", "cli", Some((10, 10)), "m");
        put(&mut s, "b", "anthropic", "one", "cli", Some((10, 10)), "m");
        put(&mut s, "c", "anthropic", "one", "cli", Some((10, 10)), "m");
        s.conn.execute("UPDATE requests SET cost_amount='5', cost_currency='ILS' WHERE provider_request_id='req-a'", []).unwrap();
        s.conn.execute("UPDATE requests SET cost_amount='0.1', cost_currency='USD' WHERE provider_request_id='req-b'", []).unwrap();
        s.conn.execute("UPDATE requests SET cost_amount='0.2', cost_currency='USD', cost_state='reported_billing' WHERE provider_request_id='req-c'", []).unwrap();
        let id = s.list_conversations(&ConversationQuery::default()).unwrap().0[0].id.clone();
        let t = s.conversation_sum(&[id]).unwrap().total;
        assert_eq!((t.api_usd.as_deref(), t.estimate_usd.as_deref(), t.requests_without_cost), (Some("0.2"), Some("0.1"), 1), "shekels are not dollars; a billed amount is real money");
        let many: Vec<String> = (0..=MAX_IDS).map(|i| i.to_string()).collect();
        assert!(s.conversation_sum(&many).is_err() && s.save_sum(None, "x", &many).is_err());
        assert!(s.conversation_sum(&many[1..]).unwrap().rows.is_empty(), "exactly the limit is allowed");
    }
}
