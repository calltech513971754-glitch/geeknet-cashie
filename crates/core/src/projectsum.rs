//! What a project cost in AI work, from every account and every tool together (owner's request 2026-12-29).
//!
//! Which requests belong to a project: the conversation's own project first, then the approved mapping of its folder
//! then the owner's own changes for that project ([`ProjectRules`]): conversations he added or took out by hand.
//! [`Belongs`] is that rule. The summary, the reports, the daily series and the list filters all ask it, so they agree.
//! A request is counted once, however many projects are asked for.
//! Real API money and the estimate for subscription work are never added to one number here (see `convsum::Sum`).

use crate::convsum::{Acc, Sum};
use crate::store::{Result, Store, StoreError};
use crate::subs::{resolve_title, AccountNames};
use rusqlite::OptionalExtension;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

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

/// Why a conversation is in the sum, or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choice {
    /// By its own project or its folder.
    Auto,
    /// Added by hand.
    Added,
    /// Taken out by hand: listed with its own numbers, which are in no total.
    Removed,
}

/// One conversation. `row.key` = its id; an empty key = requests that came without a conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationCost {
    #[serde(flatten)]
    pub row: CostRow,
    pub choice: Choice,
    pub tool: Option<String>,
    /// E-mail or subscription name; None = not known, or `accounts` > 1.
    pub account: Option<String>,
    /// How many accounts worked in it.
    pub accounts: usize,
    /// Its last local day in the period; None = nothing in the period (kept in the list because it was chosen by hand).
    pub last_day: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectCosts {
    pub total: Option<CostRow>,
    /// Most requests first.
    pub by_tool: Vec<CostRow>,
    /// By maker and account, most requests first. Label = e-mail or subscription name.
    #[serde(default)]
    pub by_account: Vec<CostRow>,
    #[serde(default)]
    pub by_model: Vec<CostRow>,
    /// Local months (`2026-12`), in order.
    #[serde(default)]
    pub by_month: Vec<CostRow>,
    /// By work item (`code · title`), most requests first. Label None = work without a task.
    #[serde(default)]
    pub by_task: Vec<CostRow>,
    /// The ones in the sum first, each group with most requests first.
    #[serde(default)]
    pub by_conversation: Vec<ConversationCost>,
}

/// What the owner wants to see in the project summary. Kept in `settings`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectView {
    pub parts: Vec<String>,
    pub columns: Vec<String>,
    pub sort: String,
}

const VIEW_KEY: &str = "project_view";
const PARTS: [&str; 6] = ["tool", "account", "model", "month", "task", "conversation"];
const COLUMNS: [&str; 7] = ["requests", "tokens", "api_usd", "estimate_usd", "value_usd", "api_ils", "estimate_ils"];
const SORTS: [&str; 4] = ["value", "tokens", "requests", "name"];
/// Conversations chosen by hand for one project, each way.
const MAX_RULES: usize = 2000;

impl Default for ProjectView {
    fn default() -> Self {
        let own = |v: &[&str]| v.iter().map(|x| x.to_string()).collect();
        Self { parts: own(&["tool", "account", "month", "conversation"]), columns: own(&["requests", "tokens", "api_usd", "estimate_usd"]), sort: "value".into() }
    }
}

/// A conversation as the counting needs it.
pub(crate) struct Conv {
    pub id: String,
    pub project: Option<i64>,
    pub tool: Option<String>,
    pub task: Option<i64>,
}

/// Which work belongs to the chosen projects.
pub(crate) struct Belongs {
    /// By maker and then session: a session id alone is not unique across makers.
    convs: HashMap<Option<String>, HashMap<String, Conv>>,
    folders: HashMap<String, i64>,
    /// (project, added by hand, taken out by hand)
    rules: Vec<(i64, HashSet<String>, HashSet<String>)>,
}

impl Belongs {
    pub fn conv(&self, provider: &Option<String>, session: Option<&str>) -> Option<&Conv> {
        self.convs.get(provider)?.get(session?)
    }

    /// None = it is not the work of these projects.
    pub fn choice(&self, conv: Option<&Conv>, folder: Option<&str>) -> Option<Choice> {
        let project = conv.and_then(|c| c.project).or_else(|| folder.and_then(|f| self.folders.get(f).copied()));
        let (mut added, mut removed) = (false, false);
        for (p, inc, exc) in &self.rules {
            match conv {
                Some(c) if exc.contains(&c.id) => removed = true,
                Some(c) if inc.contains(&c.id) => added = true,
                _ if project == Some(*p) => return Some(Choice::Auto),
                _ => {}
            }
        }
        added.then_some(Choice::Added).or(removed.then_some(Choice::Removed))
    }
}

/// The dollar rate of a day, looked up once for each day.
#[derive(Default)]
struct Rates(HashMap<chrono::NaiveDate, Option<Decimal>>);

/// The AI work of one task in a report.
#[derive(Default)]
pub(crate) struct TaskAi {
    /// Real API money and the estimate together. None = no request with a known price.
    pub usd: Option<Decimal>,
    pub models: BTreeSet<String>,
}

/// The AI work of a report, all of it from one reading of the same requests: the table by tool, the tasks and the time.
#[derive(Default)]
pub(crate) struct ReportAi {
    /// Total and by tool only: no accounts and no conversations.
    pub costs: ProjectCosts,
    pub usd: Option<Decimal>,
    /// None = no cost, or a day without a rate.
    pub ils: Option<Decimal>,
    /// None = no request with a known duration.
    pub cumulative_secs: Option<i64>,
    /// Without overlaps, also between projects.
    pub wall_secs: Option<i64>,
    pub tasks: HashMap<i64, TaskAi>,
}

/// One request that belongs to the scope, or would if its conversation had not been taken out by hand.
struct Req {
    day: chrono::NaiveDate,
    provider: Option<String>,
    tool: Option<String>,
    account: Option<String>,
    model: Option<String>,
    conv: Option<String>,
    task: Option<i64>,
    choice: Choice,
    tokens: Option<i64>,
    cost: Option<Decimal>,
    api: bool,
    /// Start and end in ms. None = the duration is not known.
    span: Option<(i64, i64)>,
}

/// (maker, name)
type Key = (Option<String>, Option<String>);

fn two((a, b): &Key) -> String {
    format!("{}|{}", a.as_deref().unwrap_or(""), b.as_deref().unwrap_or(""))
}

fn busiest(mut v: Vec<CostRow>) -> Vec<CostRow> {
    v.sort_by_key(|r| std::cmp::Reverse(r.sum.requests));
    v
}

fn tool_rows(tools: BTreeMap<Key, Line>) -> Vec<CostRow> {
    busiest(tools.into_iter().map(|(k, l)| l.row(two(&k), k.1, k.0)).collect())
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
    /// Dollars and shekels, real API money and the estimate together. No shekels when a day had no rate.
    fn worth(&self) -> (Option<Decimal>, Option<Decimal>) {
        let sum = |a: Option<Decimal>, b: Option<Decimal>| a.map_or(b, |a| Some(a + b.unwrap_or_default()));
        let [(a, a_missing), (b, b_missing)] = self.ils;
        (self.acc.worth(), sum(a, b).filter(|_| !a_missing && !b_missing))
    }
    fn used(&self) -> bool {
        self.acc.count() > 0
    }
    fn row(self, key: String, label: Option<String>, provider: Option<String>) -> CostRow {
        let ils = |(v, missing): (Option<Decimal>, bool)| v.filter(|_| !missing).map(|d| crate::fx::round_money(d).to_string());
        CostRow { key, label, provider, sum: self.acc.done(), api_ils: ils(self.ils[0]), estimate_ils: ils(self.ils[1]) }
    }
}

/// Start and end of a request in ms, by its end or else by its measured duration.
pub(crate) fn span_ms(start: &chrono::DateTime<chrono::FixedOffset>, ended: Option<&str>, latency_ms: Option<i64>) -> Option<(i64, i64)> {
    let s = start.timestamp_millis();
    let by_end = ended.and_then(|e| chrono::DateTime::parse_from_rfc3339(e).ok()).map(|e| e.timestamp_millis()).filter(|e| *e >= s);
    by_end.or_else(|| latency_ms.filter(|l| *l >= 0).map(|l| s + l)).map(|e| (s, e))
}

const RULES: &str = "project_rules:";

pub fn rules_key(project_id: i64) -> String {
    format!("{RULES}{project_id}")
}

impl Store {
    pub fn project_rules(&self, project_id: i64) -> Result<ProjectRules> {
        Ok(self.get_setting(&rules_key(project_id))?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    /// The choices by hand of every project that has some.
    pub(crate) fn all_project_rules(&self) -> Result<Vec<(i64, ProjectRules)>> {
        let mut st = self.conn.prepare_cached("SELECT key, value FROM settings WHERE key>='project_rules:' AND key<'project_rules;'")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut out = vec![];
        for r in rows {
            let (key, value) = r?;
            if let (Some(p), Ok(rules)) = (key.strip_prefix(RULES).and_then(|p| p.parse().ok()), serde_json::from_str::<ProjectRules>(&value)) {
                if rules != ProjectRules::default() {
                    out.push((p, rules));
                }
            }
        }
        Ok(out)
    }

    /// Call it after conversations were assigned to `project` (None = to no project). An older choice by hand would
    /// quietly win over the new place, so it goes: "taken out" of the project it was assigned to now, and "added" to a
    /// project it was moved away from. `ids`: each conversation, and whether its project changed.
    pub(crate) fn forget_choices(&self, ids: &HashMap<&str, bool>, project: Option<i64>) -> Result<()> {
        for (p, old) in self.all_project_rules()? {
            let mut new = old.clone();
            new.include.retain(|x| ids.get(x.as_str()).is_none_or(|moved| !moved && project.is_some_and(|q| q != p)));
            let mut exclude = vec![];
            for x in new.exclude {
                // with no project of its own, its folder can still bring it back to `p`
                if !ids.contains_key(x.as_str()) || (project.is_none() && self.automatic_projects(&x)?.contains(&p)) {
                    exclude.push(x);
                }
            }
            new.exclude = exclude;
            if new != old {
                self.set_setting(&rules_key(p), &serde_json::to_string(&new)?)?;
            }
        }
        Ok(())
    }

    /// Keep the choices made by hand for one project. Empty lists = back to the automatic choice.
    pub fn save_project_rules(&self, project_id: i64, rules: &ProjectRules, actor: &str) -> Result<ProjectRules> {
        let bad = |m: String| Err(StoreError::Invalid(m));
        if !self.conn.query_row("SELECT EXISTS(SELECT 1 FROM biz_projects WHERE id=?1)", [project_id], |r| r.get::<_, bool>(0))? {
            return bad("no such project".into());
        }
        let unique = |l: &[String]| {
            let mut seen = HashSet::new();
            l.iter().filter(|x| seen.insert(x.as_str())).cloned().collect::<Vec<_>>()
        };
        let rules = ProjectRules { include: unique(&rules.include), exclude: unique(&rules.exclude) };
        if rules.include.len() > MAX_RULES || rules.exclude.len() > MAX_RULES {
            return bad(format!("up to {MAX_RULES} conversations by hand in one project"));
        }
        if rules.include.iter().any(|x| rules.exclude.contains(x)) {
            return bad("a conversation cannot be both added and taken out".into());
        }
        for id in rules.include.iter().chain(&rules.exclude) {
            if !self.conversation_exists(id)? {
                return bad("no such conversation".into());
            }
        }
        self.set_setting(&rules_key(project_id), &serde_json::to_string(&rules)?)?;
        self.audit(actor, "project_rules", &project_id.to_string(), "ok", Some(&format!("added={} removed={}", rules.include.len(), rules.exclude.len())))?;
        Ok(rules)
    }

    fn conversation_exists(&self, id: &str) -> Result<bool> {
        Ok(self.conn.query_row("SELECT EXISTS(SELECT 1 FROM conversations WHERE id=?1)", [id], |r| r.get(0))?)
    }

    /// Projects that this conversation belongs to without any choice by hand (its own project, else its mapped folders).
    fn automatic_projects(&self, id: &str) -> Result<HashSet<i64>> {
        let mut st = self.conn.prepare_cached(
            "SELECT c.project_id FROM conversations c WHERE c.id=?1 AND c.project_id IS NOT NULL
             UNION SELECT m.project_id FROM conversations c JOIN requests r ON r.session_id=c.source_session_id AND r.provider IS c.provider
                     JOIN project_mappings m ON m.match_kind='folder' AND m.match_value=r.project WHERE c.id=?1 AND c.project_id IS NULL",
        )?;
        let rows = st.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Put conversations in the sum of the chosen projects, or take them out, keeping as little as possible by hand:
    /// a choice that the automatic one already makes is not stored. With several projects a conversation that belongs to
    /// none of them has no clear place, so that is refused. All or nothing.
    pub fn choose_project_conversations(&self, project_ids: &[i64], ids: &[String], on: bool, actor: &str) -> Result<()> {
        if project_ids.is_empty() || project_ids.len() > 100 || ids.is_empty() || ids.len() > MAX_RULES {
            return Err(StoreError::Invalid(format!("choose 1-100 projects and 1-{MAX_RULES} conversations")));
        }
        let mut all: Vec<(i64, ProjectRules)> = vec![];
        for p in project_ids {
            let mut r = self.project_rules(*p)?;
            // a conversation that is gone must not stand in the way of a new choice
            for list in [&mut r.include, &mut r.exclude] {
                let mut kept = vec![];
                for id in list.drain(..) {
                    if self.conversation_exists(&id)? {
                        kept.push(id);
                    }
                }
                *list = kept;
            }
            all.push((*p, r));
        }
        for id in ids {
            let auto = self.automatic_projects(id)?;
            if on && project_ids.len() > 1 && !all.iter().any(|(p, r)| auto.contains(p) || r.include.contains(id)) {
                return Err(StoreError::Invalid("choose one project for a conversation from elsewhere".into()));
            }
            for (p, r) in &mut all {
                let had = r.include.contains(id);
                r.exclude.retain(|x| x != id);
                if on {
                    if auto.contains(p) {
                        r.include.retain(|x| x != id);
                    } else if !had && project_ids.len() == 1 {
                        r.include.push(id.clone());
                    }
                } else {
                    r.include.retain(|x| x != id);
                    if auto.contains(p) {
                        r.exclude.push(id.clone());
                    }
                }
            }
        }
        let tx = self.conn.unchecked_transaction()?;
        for (p, r) in &all {
            self.save_project_rules(*p, r, actor)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// What to show in the summary; a value this version does not know is left out.
    pub fn project_view(&self) -> Result<ProjectView> {
        let Some(mut v) = self.get_setting(VIEW_KEY)?.and_then(|s| serde_json::from_str::<ProjectView>(&s).ok()) else { return Ok(ProjectView::default()) };
        v.parts.retain(|x| PARTS.contains(&x.as_str()));
        v.columns.retain(|x| COLUMNS.contains(&x.as_str()));
        if !SORTS.contains(&v.sort.as_str()) {
            v.sort = ProjectView::default().sort;
        }
        Ok(v)
    }

    pub fn save_project_view(&self, v: &ProjectView) -> Result<()> {
        let ok = |list: &[String], known: &[&str]| list.len() <= known.len() && list.iter().all(|x| known.contains(&x.as_str()));
        if !ok(&v.parts, &PARTS) || !ok(&v.columns, &COLUMNS) || !SORTS.contains(&v.sort.as_str()) {
            return Err(StoreError::Invalid("unknown part or column".into()));
        }
        self.set_setting(VIEW_KEY, &serde_json::to_string(v)?)
    }

    pub(crate) fn belongs(&self, projects: &[i64]) -> Result<Belongs> {
        self.sync_conversations()?;
        let mut convs: HashMap<Option<String>, HashMap<String, Conv>> = HashMap::new();
        let mut st = self.conn.prepare("SELECT provider, source_session_id, id, project_id, tool, work_item_id FROM conversations")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            convs.entry(r.get(0)?).or_default().insert(r.get(1)?, Conv { id: r.get(2)?, project: r.get(3)?, tool: r.get(4)?, task: r.get(5)? });
        }
        let mut st = self.conn.prepare("SELECT match_value, project_id FROM project_mappings WHERE match_kind='folder'")?;
        let folders = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut rules = vec![];
        for p in projects.iter().collect::<BTreeSet<_>>() {
            let r = self.project_rules(*p)?;
            rules.push((*p, r.include.into_iter().collect(), r.exclude.into_iter().collect()));
        }
        Ok(Belongs { convs, folders, rules })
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
        let tz = self.report_tz()?;
        let belongs = self.belongs(&scope.project_ids)?;
        let lo = from.map(|d| (d - chrono::Days::new(1)).to_string()).unwrap_or_default();
        let hi = to.map(|d| (d + chrono::Days::new(2)).to_string()).unwrap_or_else(|| "9999".into());
        let mut st = self.conn.prepare(
            "SELECT COALESCE(started_at, first_seen_at), provider, session_id, project, agent, channel, cost_state,
                    CASE WHEN input_total IS NOT NULL AND output_total IS NOT NULL THEN input_total+output_total END, cost_amount, cost_currency,
                    account_id, COALESCE(model_reported, model_requested, model_displayed), ended_at, latency_ms
               FROM requests WHERE demo=0 AND status IS NOT 'observed' AND COALESCE(started_at, first_seen_at)>=?1 AND COALESCE(started_at, first_seen_at)<?2",
        )?;
        let mut rows = st.query([&lo, &hi])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            let provider: Option<String> = r.get(1)?;
            let conv = belongs.conv(&provider, r.get_ref(2)?.as_str_or_null().unwrap_or(None));
            let Some(choice) = belongs.choice(conv, r.get_ref(3)?.as_str_or_null().unwrap_or(None)) else { continue };
            let Some(start) = r.get_ref(0)?.as_str_or_null().ok().flatten().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()) else { continue };
            let day = start.with_timezone(&tz).date_naive();
            if from.is_some_and(|f| day < f) || to.is_some_and(|t| day > t) {
                continue;
            }
            let ended: Option<String> = r.get(12)?;
            let agent: Option<String> = r.get(4)?;
            let channel: Option<String> = r.get(5)?;
            let state: Option<String> = r.get(6)?;
            let amount: Option<String> = r.get(8)?;
            let currency: Option<String> = r.get(9)?;
            out.push(Req {
                day,
                provider,
                tool: conv.and_then(|c| c.tool.clone()).or(agent),
                account: r.get(10)?,
                model: r.get(11)?,
                conv: conv.map(|c| c.id.clone()),
                task: conv.and_then(|c| c.task),
                choice,
                tokens: r.get(7)?,
                cost: amount.filter(|_| currency.as_deref().unwrap_or("USD") == "USD").and_then(|a| Decimal::from_str_exact(&a).ok()),
                api: channel.as_deref() == Some("api") || state.as_deref() == Some("reported_billing"),
                span: span_ms(&start, ended.as_deref(), r.get(13)?),
            });
        }
        Ok(out)
    }

    fn rate_on(&self, rates: &mut Rates, day: chrono::NaiveDate) -> Result<Option<Decimal>> {
        if let Some(x) = rates.0.get(&day) {
            return Ok(*x);
        }
        let x = self.rate_for(&day.to_string())?.and_then(|x| Decimal::from_str_exact(&x.rate).ok());
        rates.0.insert(day, x);
        Ok(x)
    }

    /// The AI work of the projects in the period, as a report shows it.
    pub(crate) fn report_ai(&self, scope: &ProjectScope) -> Result<ReportAi> {
        let mut rates = Rates::default();
        let mut total = Line::default();
        let mut tools: BTreeMap<Key, Line> = BTreeMap::new();
        let mut out = ReportAi::default();
        let mut spans = vec![];
        for r in self.project_requests(scope)?.iter().filter(|r| r.choice != Choice::Removed) {
            let rate = self.rate_on(&mut rates, r.day)?;
            total.add(r, rate);
            tools.entry((r.provider.clone(), r.tool.clone())).or_default().add(r, rate);
            spans.extend(r.span);
            if let Some(id) = r.task {
                let t = out.tasks.entry(id).or_default();
                if let Some(c) = r.cost {
                    t.usd = Some(t.usd.unwrap_or_default() + c);
                }
                if let Some(m) = r.model.as_ref().filter(|m| !t.models.contains(*m)) {
                    t.models.insert(m.clone());
                }
            }
        }
        if !spans.is_empty() {
            out.cumulative_secs = Some(spans.iter().map(|(s, e)| e - s).sum::<i64>() / 1000);
            out.wall_secs = Some(crate::timeline::union_ms(&spans) / 1000);
        }
        (out.usd, out.ils) = total.worth();
        out.costs = ProjectCosts { total: total.used().then(|| total.row("total".into(), None, None)), by_tool: tool_rows(tools), ..Default::default() };
        Ok(out)
    }

    /// The AI work of the projects in the period: together, and by tool, account, model, month, task and conversation.
    pub fn project_costs(&self, scope: &ProjectScope) -> Result<ProjectCosts> {
        let reqs = self.project_requests(scope)?;
        let mut rates = Rates::default();
        let mut names = AccountNames::default();
        let mut total = Line::default();
        let mut tools: BTreeMap<Key, Line> = BTreeMap::new();
        let mut accounts: BTreeMap<Key, (Option<String>, Line)> = BTreeMap::new();
        let mut models: BTreeMap<Key, Line> = BTreeMap::new();
        let mut months: BTreeMap<String, Line> = BTreeMap::new();
        let mut tasks: BTreeMap<Option<i64>, Line> = BTreeMap::new();
        let mut convs: BTreeMap<Option<String>, ConvLine> = BTreeMap::new();
        for r in &reqs {
            let rate = self.rate_on(&mut rates, r.day)?;
            let (_, account) = self.account_name(&mut names, r.provider.as_deref(), r.account.as_deref())?;
            // one e-mail written in two ways is one account
            let account_key = (r.provider.clone(), account.as_deref().map(str::to_lowercase));
            let c = convs.entry(r.conv.clone()).or_default();
            c.line.add(r, rate);
            c.provider = r.provider.clone();
            c.tool = r.tool.clone();
            c.last = c.last.max(Some(r.day));
            c.accounts.entry(account_key.1.clone()).or_insert_with(|| account.clone());
            // partly by its folder, partly by hand: it is there without the choice too
            c.choice = match (c.choice, r.choice) {
                (Some(Choice::Auto), _) | (_, Choice::Auto) => Some(Choice::Auto),
                (Some(Choice::Added), _) | (_, Choice::Added) => Some(Choice::Added),
                _ => Some(Choice::Removed),
            };
            if r.choice == Choice::Removed {
                continue;
            }
            total.add(r, rate);
            tools.entry((r.provider.clone(), r.tool.clone())).or_default().add(r, rate);
            accounts.entry(account_key).or_insert_with(|| (account, Line::default())).1.add(r, rate);
            models.entry((r.provider.clone(), r.model.clone())).or_default().add(r, rate);
            months.entry(r.day.format("%Y-%m").to_string()).or_default().add(r, rate);
            tasks.entry(r.task).or_default().add(r, rate);
        }
        // conversations chosen by hand stay in the list also when they have nothing in the period
        for p in &scope.project_ids {
            let r = self.project_rules(*p)?;
            for (ids, choice) in [(r.include, Choice::Added), (r.exclude, Choice::Removed)] {
                for id in ids {
                    let c = convs.entry(Some(id)).or_default();
                    c.choice = c.choice.or(Some(choice));
                }
            }
        }
        let mut by_task = vec![];
        for (id, line) in tasks {
            let label = match id {
                Some(id) => self.conn.query_row("SELECT code || ' · ' || title FROM work_items WHERE id=?1", [id], |r| r.get(0)).optional()?,
                None => None,
            };
            by_task.push(line.row(id.map(|x| x.to_string()).unwrap_or_default(), label, None));
        }
        let mut by_conversation = vec![];
        for (id, c) in convs {
            let mut provider = c.provider;
            let mut tool = c.tool;
            let mut label = None;
            if let Some(id) = &id {
                type Names = (Option<String>, String, Option<String>, Option<String>, Option<String>, String, Option<String>, Option<String>);
                let found: Option<Names> = self
                    .conn
                    .prepare_cached(
                        "SELECT c.provider, c.source_session_id, c.manual_title, c.source_title, c.first_message_title, c.created_at, p.name, c.tool
                           FROM conversations c LEFT JOIN biz_projects p ON p.id=c.project_id WHERE c.id=?1",
                    )?
                    .query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))
                    .optional()?;
                let Some((p, session, manual, source, first, created, project, t)) = found else { continue };
                label = Some(resolve_title(manual.as_deref(), source.as_deref(), first.as_deref(), p.as_deref(), project.as_deref(), &created, &session).0);
                (provider, tool) = (p, t.or(tool));
            }
            let count = c.accounts.len();
            by_conversation.push(ConversationCost {
                row: c.line.row(id.unwrap_or_default(), label, provider),
                choice: c.choice.unwrap_or(Choice::Auto),
                tool,
                account: c.accounts.into_values().next().flatten().filter(|_| count == 1),
                accounts: count,
                last_day: c.last.map(|d| d.to_string()),
            });
        }
        by_conversation.sort_by_key(|c| (c.choice == Choice::Removed, std::cmp::Reverse(c.row.sum.requests)));
        Ok(ProjectCosts {
            total: total.used().then(|| total.row("total".into(), None, None)),
            by_tool: tool_rows(tools),
            by_account: busiest(accounts.into_iter().map(|(k, (label, l))| l.row(two(&k), label, k.0)).collect()),
            by_model: busiest(models.into_iter().map(|(k, l)| l.row(two(&k), k.1, k.0)).collect()),
            by_month: months.into_iter().map(|(m, l)| l.row(m.clone(), Some(m), None)).collect(),
            by_task: busiest(by_task),
            by_conversation,
        })
    }
}

/// One conversation while it is being added up.
#[derive(Default)]
struct ConvLine {
    line: Line,
    choice: Option<Choice>,
    provider: Option<String>,
    tool: Option<String>,
    accounts: BTreeMap<Option<String>, Option<String>>,
    last: Option<chrono::NaiveDate>,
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

    #[derive(Clone, Copy)]
    struct Put<'a> {
        session: &'a str,
        provider: &'a str,
        account: Option<&'a str>,
        folder: Option<&'a str>,
        at: &'a str,
        cost: Option<&'a str>,
        channel: &'a str,
    }

    fn put(s: &mut Store, p: Put) {
        let n = s.observation_count().unwrap() + 1;
        s.ingest(&Observation {
            source: "t".into(),
            source_event_id: n.to_string(),
            provider: Some(p.provider.into()),
            provider_request_id: Some(format!("r{n}")),
            session_id: Some(p.session.into()).filter(|x: &String| !x.is_empty()),
            account_id: p.account.map(Into::into),
            project: p.folder.map(Into::into),
            channel: Some(p.channel.into()),
            agent: Some(if p.provider == "openai" { "Codex" } else { "Claude Code" }.into()),
            event_time: Some(p.at.into()),
            model_reported: Some(format!("{}-model", p.provider)),
            usage: crate::usage::NormalizedUsage { input_total: Some(100), output_total: Some(10), ..Default::default() },
            status: Some("ok".into()),
            ..Default::default()
        })
        .unwrap();
        s.conn.execute("UPDATE requests SET cost_amount=?2, cost_currency='USD' WHERE provider_request_id=?1", rusqlite::params![format!("r{n}"), p.cost]).unwrap();
    }

    /// Two projects; "site" is mapped to the first. Conversations: one (site), two (site, other account and maker), far (another folder).
    fn world() -> (Store, i64, i64) {
        let mut s = Store::open_in_memory().unwrap();
        let c = s.add_client("Client", "client", None, None).unwrap();
        let (site, shop) = (s.add_project(c, "Site", "adhoc").unwrap(), s.add_project(c, "Shop", "adhoc").unwrap());
        s.map_project(site, "folder", "site", "owner").unwrap();
        let base = Put { session: "one", provider: "anthropic", account: Some("a1"), folder: Some("site"), at: "2026-11-30T21:30:00Z", cost: Some("1.5"), channel: "cli" };
        put(&mut s, Put { ..base }); // 30 November 23:30 in Israel
        put(&mut s, Put { at: "2026-11-30T22:30:00Z", ..base }); // 1 December 00:30 in Israel
        put(&mut s, Put { session: "two", provider: "openai", account: Some("o1"), at: "2026-12-05T10:00:00Z", cost: Some("2"), channel: "api", ..base });
        put(&mut s, Put { session: "", provider: "openai", account: None, at: "2026-12-06T10:00:00Z", cost: None, ..base });
        put(&mut s, Put { session: "far", folder: Some("elsewhere"), account: Some("a2"), at: "2026-12-07T10:00:00Z", cost: Some("4"), ..base });
        s.conn.execute("INSERT INTO account_labels(account_id,email,last_seen_at) VALUES('a1','work@example.com','x')", []).unwrap();
        let sub = s.add_subscription(&crate::subs::Subscription { provider: "openai".into(), label: "Team plan".into(), ..Default::default() }).unwrap();
        s.link_subscription(&sub.id, "account_id", "o1").unwrap();
        (s, site, shop)
    }
    fn conv(s: &Store, session: &str) -> String {
        s.sync_conversations().unwrap();
        s.conn.query_row("SELECT id FROM conversations WHERE source_session_id=?1", [session], |r| r.get(0)).unwrap()
    }
    fn names(rows: &[CostRow]) -> Vec<(Option<&str>, i64)> {
        rows.iter().map(|r| (r.label.as_deref(), r.sum.requests)).collect()
    }

    #[test]
    fn every_break_down_adds_up_to_the_same_total_with_api_money_apart() {
        let (s, site, _) = world();
        let r = s.project_costs(&ProjectScope { project_ids: vec![site], ..Default::default() }).unwrap();
        let t = r.total.as_ref().unwrap();
        assert_eq!((t.sum.requests, t.sum.api_usd.as_deref(), t.sum.estimate_usd.as_deref(), t.sum.requests_without_cost), (4, Some("2"), Some("3.0"), 1));
        assert_eq!(names(&r.by_account), [(Some("work@example.com"), 2), (None, 1), (Some("Team plan"), 1)]);
        assert_eq!(names(&r.by_model), [(Some("anthropic-model"), 2), (Some("openai-model"), 2)]);
        assert_eq!(names(&r.by_month), [(Some("2026-11"), 1), (Some("2026-12"), 3)], "months of the report time zone");
        assert_eq!(names(&r.by_task), [(None, 4)]);
        let convs: Vec<CostRow> = r.by_conversation.iter().map(|c| c.row.clone()).collect();
        for part in [&r.by_tool, &r.by_account, &r.by_model, &r.by_month, &r.by_task, &convs] {
            assert_eq!(part.iter().map(|x| x.sum.requests).sum::<i64>(), 4);
            let est: Decimal = part.iter().filter_map(|x| x.sum.estimate_usd.as_deref()).map(|x| Decimal::from_str_exact(x).unwrap()).sum();
            assert_eq!(est, Decimal::from(3));
        }
        let none = r.by_conversation.iter().find(|c| c.row.key.is_empty()).unwrap();
        assert_eq!((none.row.label.as_deref(), none.choice), (None, Choice::Auto), "requests without a conversation are in the list, so it adds up");
        let one = r.by_conversation.iter().find(|c| c.row.key == conv(&s, "one")).unwrap();
        assert_eq!((one.tool.as_deref(), one.account.as_deref(), one.last_day.as_deref()), (Some("Claude Code"), Some("work@example.com"), Some("2026-12-01")));
        // by task, once a conversation is on one
        let w = s.add_work_item(&crate::biz::WorkItem { project_id: site, kind: "development".into(), title: "Form".into(), weight: "1".into(), ..Default::default() }, "owner").unwrap();
        s.assign_conversation(&conv(&s, "one"), Some(site), Some(w), "owner").unwrap();
        let december = s.project_costs(&ProjectScope { project_ids: vec![site], from: Some("2026-12-01".into()), to: Some("2026-12-31".into()) }).unwrap();
        assert_eq!(december.by_task.iter().map(|x| (x.label.is_some(), x.sum.requests)).collect::<Vec<_>>(), [(false, 2), (true, 1)]);
        assert!(december.by_task[1].label.as_deref().unwrap().ends_with(" · Form"));
        // the saved form can be read back, also without the lists that came later
        let again: ProjectCosts = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(again, r);
        assert!(serde_json::from_str::<ProjectCosts>(r#"{"total":null,"by_tool":[]}"#).unwrap().by_conversation.is_empty());
    }

    #[test]
    fn choices_by_hand_are_kept_small_and_can_be_undone() {
        let (s, site, shop) = world();
        let look = |ids: &[i64]| {
            let r = s.project_costs(&ProjectScope { project_ids: ids.to_vec(), ..Default::default() }).unwrap();
            let mut c: Vec<(String, Choice, i64)> = r.by_conversation.iter().filter(|c| !c.row.key.is_empty()).map(|c| (c.row.key.clone(), c.choice, c.row.sum.requests)).collect();
            c.sort_by_key(|x| x.0 != conv(&s, "one"));
            (r.total.map_or(0, |t| t.sum.requests), c)
        };
        let (one, two, far) = (conv(&s, "one"), conv(&s, "two"), conv(&s, "far"));
        s.choose_project_conversations(&[site], std::slice::from_ref(&one), false, "owner").unwrap();
        s.choose_project_conversations(&[site], std::slice::from_ref(&far), true, "owner").unwrap();
        assert_eq!(s.project_rules(site).unwrap(), ProjectRules { include: vec![far.clone()], exclude: vec![one.clone()] });
        let (total, list) = look(&[site]);
        assert_eq!((total, list[0].clone(), list.len()), (3, (one.clone(), Choice::Removed, 2), 3), "taken out: listed with its numbers, not added");
        assert!(list.contains(&(far.clone(), Choice::Added, 1)));
        // back in by the automatic choice, so nothing has to be kept
        s.choose_project_conversations(&[site], &[one.clone(), two.clone()], true, "owner").unwrap();
        s.choose_project_conversations(&[site], std::slice::from_ref(&far), false, "owner").unwrap();
        assert_eq!(s.project_rules(site).unwrap(), ProjectRules::default());
        // several projects: taking out works, adding from elsewhere needs one project
        assert!(s.choose_project_conversations(&[site, shop], std::slice::from_ref(&far), true, "owner").is_err());
        s.choose_project_conversations(&[site, shop], std::slice::from_ref(&two), false, "owner").unwrap();
        assert_eq!((look(&[site, shop]).0, s.project_rules(shop).unwrap()), (3, ProjectRules::default()));
        s.choose_project_conversations(&[site, shop], std::slice::from_ref(&two), true, "owner").unwrap();
        assert_eq!(look(&[site, shop]).0, 4);
        // a period without it: the conversation chosen by hand is still there to be put back
        s.choose_project_conversations(&[site], std::slice::from_ref(&one), false, "owner").unwrap();
        let empty = s.project_costs(&ProjectScope { project_ids: vec![site], from: Some("2025-01-01".into()), to: Some("2025-01-31".into()) }).unwrap();
        assert_eq!((empty.total.is_none(), empty.by_conversation.len(), empty.by_conversation[0].choice, empty.by_conversation[0].last_day.as_deref()), (true, 1, Choice::Removed, None));
        // checks before anything is kept
        let rules = |i: &[&str], e: &[&str]| ProjectRules { include: i.iter().map(|x| x.to_string()).collect(), exclude: e.iter().map(|x| x.to_string()).collect() };
        assert!(s.save_project_rules(site, &rules(&["gone"], &[]), "owner").is_err());
        assert!(s.save_project_rules(site, &rules(&[&one], &[&one]), "owner").is_err());
        assert!(s.save_project_rules(99, &rules(&[], &[]), "owner").is_err());
        assert!(s.choose_project_conversations(&[site], &["gone".into()], true, "owner").is_err() && s.choose_project_conversations(&[], std::slice::from_ref(&one), true, "owner").is_err());
        assert_eq!(s.save_project_rules(site, &rules(&[&far, &far], &[]), "owner").unwrap().include.len(), 1);
        s.save_project_rules(site, &ProjectRules::default(), "owner").unwrap();
        assert_eq!(look(&[site]).0, 4);
    }

    #[test]
    fn what_to_show_is_remembered_and_checked() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.project_view().unwrap(), ProjectView::default());
        let v = ProjectView { parts: vec!["model".into()], columns: vec![], sort: "name".into() };
        s.save_project_view(&v).unwrap();
        assert_eq!(s.project_view().unwrap(), v);
        assert!(s.save_project_view(&ProjectView { parts: vec!["x".into()], ..v.clone() }).is_err() && s.save_project_view(&ProjectView { sort: "x".into(), ..v }).is_err());
        s.set_setting(VIEW_KEY, r#"{"parts":["model","later"],"columns":["tokens"],"sort":"later"}"#).unwrap();
        assert_eq!(s.project_view().unwrap(), ProjectView { parts: vec!["model".into()], columns: vec!["tokens".into()], sort: "value".into() });
    }
}
