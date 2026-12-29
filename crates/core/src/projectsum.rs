//! What a project cost in AI work, from every account and every tool together (owner's request 2026-12-29).
//!
//! Which requests belong to a project: the conversation's own project first, then the approved mapping of its folder
//! (the same rule as `timeline::daily_series`), then the owner's own changes for that project ([`ProjectRules`]):
//! conversations he added or took out by hand. A request is counted once, however many projects are asked for.
//! Real API money and the estimate for subscription work are never added to one number here (see `convsum::Sum`).

use crate::biz::local_date;
use crate::convsum::{Acc, Sum};
use crate::store::{Result, Store, StoreError};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// The owner's changes to the automatic choice, kept per project in `settings` (`project_rules:<id>`). Ids of `conversations`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectRules {
    #[serde(default)]
    pub include: Vec<String>,
    #[serde(default)]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectScope {
    pub project_ids: Vec<i64>,
    /// Local dates, inclusive. None = from the first request / up to now.
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default)]
    pub to: Option<String>,
}

/// One line of a break-down (a tool, an account, a model, ...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CostRow {
    pub key: String,
    /// What to show. None = not known (the screen says so in its own language).
    pub label: Option<String>,
    pub provider: Option<String>,
    pub sum: Sum,
    /// Real API money and the estimate in shekels, each day by its own rate. None = no cost, or a day without a rate.
    pub api_ils: Option<String>,
    pub estimate_ils: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectCosts {
    pub total: Option<CostRow>,
    /// Most requests first.
    pub by_tool: Vec<CostRow>,
}

/// One request that belongs to the scope.
struct Req {
    day: chrono::NaiveDate,
    provider: Option<String>,
    tool: Option<String>,
    tokens: Option<i64>,
    cost: Option<Decimal>,
    api: bool,
}

#[derive(Default)]
struct Line {
    acc: Acc,
    /// (shekels, some day had no rate)
    ils: [(Option<Decimal>, bool); 2],
}

impl Line {
    fn add(&mut self, r: &Req, rate: Option<Decimal>) {
        self.acc.add(r.tokens, r.cost, r.api);
        if let Some(c) = r.cost {
            let to = &mut self.ils[usize::from(!r.api)];
            match rate {
                Some(x) => to.0 = Some(to.0.unwrap_or_default() + c * x),
                None => to.1 = true,
            }
        }
    }
    fn row(self, key: String, label: Option<String>, provider: Option<String>) -> CostRow {
        let ils = |(v, missing): (Option<Decimal>, bool)| v.filter(|_| !missing).map(|d| crate::fx::round_money(d).to_string());
        CostRow { key, label, provider, sum: self.acc.done(), api_ils: ils(self.ils[0]), estimate_ils: ils(self.ils[1]) }
    }
}

pub fn rules_key(project_id: i64) -> String {
    format!("project_rules:{project_id}")
}

impl Store {
    pub fn project_rules(&self, project_id: i64) -> Result<ProjectRules> {
        Ok(self.get_setting(&rules_key(project_id))?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    fn project_requests(&self, scope: &ProjectScope) -> Result<Vec<Req>> {
        let date = |s: &Option<String>| match s {
            None => Ok(None),
            Some(d) => chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map(Some).map_err(|_| StoreError::Invalid("bad date".into())),
        };
        let (from, to) = (date(&scope.from)?, date(&scope.to)?);
        if matches!((from, to), (Some(a), Some(b)) if b < a) {
            return Err(StoreError::Invalid("the period ends before it starts".into()));
        }
        if scope.project_ids.is_empty() || scope.project_ids.len() > 100 {
            return Err(StoreError::Invalid("choose 1-100 projects".into()));
        }
        self.sync_conversations()?;
        let tz = self.report_tz()?;
        let want: HashSet<i64> = scope.project_ids.iter().copied().collect();
        // (provider, session) -> (conversation id, project, tool); a session id alone is not unique across makers
        type Conv = (String, Option<i64>, Option<String>);
        let mut convs: HashMap<(Option<String>, String), Conv> = HashMap::new();
        let mut st = self.conn.prepare("SELECT provider, source_session_id, id, project_id, tool FROM conversations")?;
        for r in st.query_map([], |r| Ok(((r.get(0)?, r.get(1)?), (r.get(2)?, r.get(3)?, r.get(4)?))))? {
            let (k, v): ((Option<String>, String), Conv) = r?;
            convs.insert(k, v);
        }
        let mut folders: HashMap<String, i64> = HashMap::new();
        let mut st = self.conn.prepare("SELECT match_value, project_id FROM project_mappings WHERE match_kind='folder'")?;
        for r in st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))? {
            let (f, p): (String, i64) = r?;
            folders.insert(f, p);
        }
        let mut rules = vec![];
        for p in &want {
            let r = self.project_rules(*p)?;
            rules.push((*p, r.include.into_iter().collect::<HashSet<_>>(), r.exclude.into_iter().collect::<HashSet<_>>()));
        }
        let lo = from.map(|d| (d - chrono::Days::new(1)).to_string()).unwrap_or_default();
        let hi = to.map(|d| (d + chrono::Days::new(2)).to_string()).unwrap_or_else(|| "9999".into());
        let mut st = self.conn.prepare(
            "SELECT COALESCE(started_at, first_seen_at), provider, session_id, project, agent, channel, cost_state,
                    CASE WHEN input_total IS NOT NULL AND output_total IS NOT NULL THEN input_total+output_total END, cost_amount, cost_currency
               FROM requests WHERE demo=0 AND status IS NOT 'observed' AND COALESCE(started_at, first_seen_at)>=?1 AND COALESCE(started_at, first_seen_at)<?2",
        )?;
        let mut rows = st.query([&lo, &hi])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let start: String = r.get(0)?;
            let provider: Option<String> = r.get(1)?;
            let session: Option<String> = r.get(2)?;
            let folder: Option<String> = r.get(3)?;
            let conv = session.and_then(|s| convs.get(&(provider.clone(), s)));
            let project = conv.and_then(|c| c.1).or_else(|| folder.and_then(|f| folders.get(&f).copied()));
            let mine = rules.iter().any(|(p, inc, exc)| match conv {
                Some(c) if exc.contains(&c.0) => false,
                Some(c) if inc.contains(&c.0) => true,
                _ => project == Some(*p),
            });
            if !mine {
                continue;
            }
            let Some(day) = local_date(&start, tz).filter(|d| from.is_none_or(|f| *d >= f) && to.is_none_or(|t| *d <= t)) else { continue };
            let agent: Option<String> = r.get(4)?;
            let channel: Option<String> = r.get(5)?;
            let state: Option<String> = r.get(6)?;
            let amount: Option<String> = r.get(8)?;
            let currency: Option<String> = r.get(9)?;
            out.push(Req {
                day,
                provider,
                tool: conv.and_then(|c| c.2.clone()).or(agent),
                tokens: r.get(7)?,
                cost: amount.filter(|_| currency.as_deref().unwrap_or("USD") == "USD").and_then(|a| Decimal::from_str_exact(&a).ok()),
                api: channel.as_deref() == Some("api") || state.as_deref() == Some("reported_billing"),
            });
        }
        Ok(out)
    }

    /// The AI work of the projects in the period, together and by tool.
    pub fn project_costs(&self, scope: &ProjectScope) -> Result<ProjectCosts> {
        let reqs = self.project_requests(scope)?;
        let mut rates: HashMap<chrono::NaiveDate, Option<Decimal>> = HashMap::new();
        let mut total = Line::default();
        let mut tools: BTreeMap<(Option<String>, Option<String>), Line> = BTreeMap::new();
        for r in &reqs {
            let rate = match rates.get(&r.day) {
                Some(x) => *x,
                None => {
                    let x = self.rate_for(&r.day.to_string())?.and_then(|x| Decimal::from_str_exact(&x.rate).ok());
                    rates.insert(r.day, x);
                    x
                }
            };
            total.add(r, rate);
            tools.entry((r.provider.clone(), r.tool.clone())).or_default().add(r, rate);
        }
        let mut by_tool: Vec<CostRow> =
            tools.into_iter().map(|((p, t), l)| l.row(format!("{}|{}", p.as_deref().unwrap_or(""), t.as_deref().unwrap_or("")), t, p)).collect();
        by_tool.sort_by_key(|r| std::cmp::Reverse(r.sum.requests));
        Ok(ProjectCosts { total: (!reqs.is_empty()).then(|| total.row("total".into(), None, None)), by_tool })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Observation;

    #[test]
    fn one_project_from_two_accounts_and_two_makers() {
        let mut s = Store::open_in_memory().unwrap();
        let c = s.add_client("לקוח", "client", None, None).unwrap();
        let p = s.add_project(c, "אתר", "retainer").unwrap();
        s.map_project(p, "folder", "site", "owner").unwrap();
        for (i, provider, account, folder) in [("1", "anthropic", "acc-a", "site"), ("2", "anthropic", "acc-b", "site"), ("3", "openai", "acc-o", "site"), ("4", "openai", "acc-o", "other")] {
            s.ingest(&Observation {
                source: "t".into(), source_event_id: i.into(), provider: Some(provider.into()), session_id: Some(format!("s{i}")), account_id: Some(account.into()),
                project: Some(folder.into()), status: Some("ok".into()), ..Default::default()
            })
            .unwrap();
        }
        let scope = ProjectScope { project_ids: vec![p], ..Default::default() };
        let r = s.project_costs(&scope).unwrap();
        assert_eq!(r.total.as_ref().unwrap().sum.requests, 3);
        assert_eq!(r.by_tool.iter().map(|t| (t.provider.as_deref().unwrap(), t.sum.requests)).collect::<Vec<_>>(), [("anthropic", 2), ("openai", 1)]);
        // by hand: one conversation out, one from another folder in
        let id = |sid: &str| s.conn.query_row("SELECT id FROM conversations WHERE source_session_id=?1", [sid], |r| r.get::<_, String>(0)).unwrap();
        let rules = ProjectRules { include: vec![id("s4")], exclude: vec![id("s1")] };
        s.set_setting(&rules_key(p), &serde_json::to_string(&rules).unwrap()).unwrap();
        let r = s.project_costs(&scope).unwrap();
        assert_eq!(r.by_tool.iter().map(|t| (t.provider.as_deref().unwrap(), t.sum.requests)).collect::<Vec<_>>(), [("openai", 2), ("anthropic", 1)]);
        assert!(s.project_costs(&ProjectScope::default()).is_err());
    }
}
