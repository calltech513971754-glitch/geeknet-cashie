//! Reports of a customer's project (master prompt §17): one snapshot, two documents.
//!
//! * Row kind `full`: the internal report, with everything, also what the AI work was worth by tool.
//! * Row kind `summary`: the customer's version. It is drawn from a small structure that has no place for a tool, a model
//!   or an internal cost (`reporthtml::CustomerDoc`), and its stored snapshot is emptied of them too.
//!
//! The kinds keep their names in the table, so no migration is needed. `Snapshot::format` tells the two apart from
//! reports that were issued before (format 1, a short and a long version of the same report): those keep their html.
//!
//! The snapshot is computed once from the database and stored with the report (branding, logos and where they stand,
//! rates, decisions and exchange rates as they were), so the totals of both documents always agree, and later changes to a
//! rate, a logo or an exchange rate never change a report that was already issued. A correction is a
//! new version of the same report number. This is not a tax invoice.

use crate::biz::local_date;
use crate::brand::Branding;
use crate::hourscheck::HoursCheck;
use crate::logoplace::{LogoCuts, LogoInfo, LogoPair, LogoPlacement};
use crate::projectsum::{ProjectCosts, ProjectScope};
pub use crate::reporthtml::{esc, render_html, with_fonts};
use crate::reporthtml::{customer_check, CustomerCheck};
use crate::store::{now, Result, Store, StoreError};
use crate::timeline::{DAYS_ERROR, MAX_DAYS};
use rusqlite::{params, OptionalExtension};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Reports issued from now on: `full` is the internal one, `summary` the customer's.
pub const FORMAT: i64 = 2;
const OPTIONS_KEY: &str = "report_customer_options";
const BAD_DATE: &str = "אחד מתאריכי התקופה לא תקין.";

/// What the customer's version shows. Remembered for the next report.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CustomerOptions {
    pub hours_per_task: bool,
    pub dates: bool,
    /// The text "what was done" of each task.
    pub outcome: bool,
    pub amounts: bool,
    pub bank_balance: bool,
    /// The business's own terms and footer line.
    pub terms: bool,
}

impl Default for CustomerOptions {
    fn default() -> Self {
        CustomerOptions { hours_per_task: true, dates: false, outcome: false, amounts: true, bank_balance: false, terms: true }
    }
}

/// A total typed by hand for one customer report. It replaces the computed one and is not remembered.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ManualTotal {
    pub amount: String,
    /// ILS | USD | EUR
    pub currency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ReportRequest {
    pub client_id: i64,
    pub project_id: Option<i64>,
    pub period_start: String,
    pub period_end: String,
    /// none | summary | detailed
    pub ai_exposure: String,
    pub show_internal_cost: bool,
    pub include_client_logo: bool,
    /// For the internal report only.
    pub note: Option<String>,
    #[serde(default)]
    pub customer: CustomerOptions,
    #[serde(default)]
    pub manual_total: Option<ManualTotal>,
    /// Places of the logos in this report only. None = as remembered.
    #[serde(default)]
    pub logos: Option<LogoPair>,
    /// The logos with only the part that is seen, when one was cut. Used once and not kept with the request.
    #[serde(default, skip_serializing)]
    pub logo_cuts: LogoCuts,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct Totals {
    pub worked_minutes: i64,
    pub deducted_minutes: i64,
    pub overage_minutes: i64,
    pub overage_billed_minutes: i64,
    pub overage_waived_minutes: i64,
    pub overage_undecided_minutes: i64,
    pub pending_minutes: i64,
    /// Approved work measured without billing: never deducted, never overage.
    #[serde(default)]
    pub non_billable_minutes: i64,
    /// Approved billable work on a day no hour bank covered.
    #[serde(default)]
    pub uncovered_minutes: i64,
    /// Decided overage (billed or waived) whose bank has no rate: not in the amounts.
    #[serde(default)]
    pub unpriced_minutes: i64,
    /// Rates in more than one currency: amounts are shown per line and never added up.
    #[serde(default)]
    pub mixed_currency: bool,
    pub amount_before_waiver: Option<String>,
    pub waived_amount: Option<String>,
    pub final_amount: Option<String>,
    pub currency: Option<String>,
    pub ai_cost_usd: Option<String>,
    pub ai_cost_ils: Option<String>,
    pub ai_cumulative_secs: Option<i64>,
    pub ai_wall_secs: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ItemLine {
    pub code: String,
    pub title: String,
    pub kind: String,
    pub request: Option<String>,
    pub outcome: Option<String>,
    pub status: String,
    pub received_at: Option<String>,
    pub actual_start: Option<String>,
    pub completed_at: Option<String>,
    pub delivered_at: Option<String>,
    pub client_approved_at: Option<String>,
    pub owner: Option<String>,
    pub worked_minutes: i64,
    pub deducted_minutes: i64,
    pub overage_minutes: i64,
    pub billed_minutes: i64,
    pub waived_minutes: i64,
    pub pending_minutes: i64,
    #[serde(default)]
    pub undecided_minutes: i64,
    #[serde(default)]
    pub non_billable_minutes: i64,
    #[serde(default)]
    pub uncovered_minutes: i64,
    /// Time reported on a project without a task (one line per project).
    #[serde(default)]
    pub no_task: bool,
    /// Project name on a line without a task, when the report covers several projects.
    #[serde(default)]
    pub project: Option<String>,
    /// Currency of the amounts on this line.
    #[serde(default)]
    pub currency: Option<String>,
    pub decision: Option<String>,
    pub decision_reason: Option<String>,
    pub decision_by: Option<String>,
    pub amount: Option<String>,
    pub waived_amount: Option<String>,
    pub ai_cost_usd: Option<String>,
    pub ai_models: Vec<String>,
    pub blockers: Option<String>,
    pub next_action: Option<String>,
    pub artifact_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BankSummary {
    pub name: String,
    pub period_start: String,
    pub period_end: Option<String>,
    pub opening_minutes: i64,
    pub added_minutes: i64,
    pub used_minutes: i64,
    pub adjusted_minutes: i64,
    pub closing_minutes: i64,
    pub hourly_rate: Option<String>,
    pub rate_currency: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Snapshot {
    /// 0 = issued before there were an internal and a customer version.
    #[serde(default)]
    pub format: i64,
    pub number: String,
    pub version: i64,
    pub generated_at: String,
    pub request: ReportRequest,
    pub branding: Branding,
    pub logo_data_url: String,
    pub client_name: String,
    pub client_contact: Option<String>,
    pub client_logo: Option<String>,
    pub project_names: Vec<String>,
    pub progress: Option<serde_json::Value>,
    pub items: Vec<ItemLine>,
    pub bank: Option<BankSummary>,
    /// Every bank that belongs to the report (the first one is `bank`).
    #[serde(default)]
    pub banks: Vec<BankSummary>,
    pub totals: Totals,
    pub fx_policy: String,
    pub fx_rate: Option<crate::fx::FxRate>,
    pub blockers: Vec<String>,
    pub next_steps: Vec<String>,
    pub tz: String,
    /// Approved time entries whose hours are in the lines. None = issued before the list was kept.
    #[serde(default)]
    pub entry_ids: Option<Vec<i64>>,
    /// AI work by tool, no accounts. None = not counted (also in the customer's row).
    #[serde(default)]
    pub ai: Option<ProjectCosts>,
    /// Where the logos stand in this report.
    #[serde(default)]
    pub logo_places: LogoPair,
    /// The pictures hold only what is seen, so a corrected version can use them again.
    #[serde(default)]
    pub logos_plain: bool,
}

/// Which slow or strict parts a snapshot needs.
struct Parts {
    ai: bool,
    logos: bool,
}

/// What the screen gets for a preview, all of it from one snapshot.
#[derive(Debug, Clone, Serialize)]
pub struct ReportPreview {
    pub html: String,
    pub customer: CustomerCheck,
    /// None = the check did not work, which the screen says.
    pub hours: Option<HoursCheck>,
}

impl Snapshot {
    /// The same report without anything that is not the customer's business: what the customer's row stores.
    /// The request stays, because the hours check and a corrected version read it, but without the note.
    fn for_customer(&self) -> Snapshot {
        let mut s = self.clone();
        s.ai = None;
        s.request.note = None;
        s.request.show_internal_cost = false;
        s.request.ai_exposure = "none".into();
        s.fx_rate = None;
        s.fx_policy.clear();
        s.blockers.clear();
        s.next_steps.clear();
        s.progress = None;
        s.client_contact = None;
        s.totals = Totals { ai_cost_usd: None, ai_cost_ils: None, ai_cumulative_secs: None, ai_wall_secs: None, ..s.totals };
        for i in &mut s.items {
            *i = ItemLine {
                request: None,
                owner: None,
                decision: None,
                decision_reason: None,
                decision_by: None,
                ai_cost_usd: None,
                ai_models: vec![],
                blockers: None,
                next_action: None,
                artifact_ref: None,
                ..std::mem::take(i)
            };
        }
        s
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportRow {
    pub id: i64,
    pub number: String,
    pub version: i64,
    pub kind: String,
    pub client_id: i64,
    pub project_id: Option<i64>,
    pub period_start: String,
    pub period_end: String,
    pub created_at: String,
    pub created_by: String,
    pub pdf_path: Option<String>,
    pub note: Option<String>,
    /// `FORMAT` = `full` is the internal report and `summary` the customer's. Less = the old short and long report.
    pub format: i64,
}

impl ReportRow {
    /// Made for the customer. Everything else, old reports too, may show costs or tools.
    pub fn for_customer(&self) -> bool {
        self.format >= FORMAT && self.kind == "summary"
    }
}

/// `format` is the first key of a snapshot, so it is read without parsing the whole text (it holds the logos).
const ROW: &str = "id,number,version,kind,client_id,project_id,period_start,period_end,created_at,created_by,pdf_path,note,
    CASE WHEN substr(snapshot,1,10)='{\"format\":' THEN CAST(substr(snapshot,11,4) AS INTEGER) ELSE 0 END";

fn report_row(r: &rusqlite::Row) -> rusqlite::Result<ReportRow> {
    Ok(ReportRow {
        id: r.get(0)?,
        number: r.get(1)?,
        version: r.get(2)?,
        kind: r.get(3)?,
        client_id: r.get(4)?,
        project_id: r.get(5)?,
        period_start: r.get(6)?,
        period_end: r.get(7)?,
        created_at: r.get(8)?,
        created_by: r.get(9)?,
        pdf_path: r.get(10)?,
        note: r.get(11)?,
        format: r.get(12)?,
    })
}

/// One approved or draft time entry inside the period.
struct Entry {
    id: i64,
    project_id: i64,
    work_item_id: Option<i64>,
    approved: bool,
    minutes: i64,
    billable: bool,
    deducted: i64,
    overage: i64,
    /// Banks that were charged (deduction, overage).
    banks: [Option<i64>; 2],
}

/// Hours of a group of entries. Every approved minute is in exactly one of
/// deducted / overage / non_billable / uncovered.
#[derive(Default)]
struct Hours {
    worked: i64,
    pending: i64,
    deducted: i64,
    overage: i64,
    non_billable: i64,
    uncovered: i64,
}

fn sum_hours<'a>(entries: impl Iterator<Item = &'a Entry>) -> Hours {
    let mut h = Hours::default();
    for e in entries {
        if !e.approved {
            h.pending += e.minutes;
            continue;
        }
        h.worked += e.minutes;
        h.deducted += e.deducted;
        h.overage += e.overage;
        let rest = e.minutes - e.deducted - e.overage;
        if e.billable {
            h.uncovered += rest;
        } else {
            h.non_billable += rest;
        }
    }
    h
}

fn mins_amount(mins: i64, rate: Decimal) -> Decimal {
    crate::fx::round_money(Decimal::from(mins) * rate / Decimal::from(60))
}

impl Totals {
    fn add(&mut self, h: &Hours) {
        self.worked_minutes += h.worked;
        self.pending_minutes += h.pending;
        self.deducted_minutes += h.deducted;
        self.overage_minutes += h.overage;
        self.non_billable_minutes += h.non_billable;
        self.uncovered_minutes += h.uncovered;
    }
}

impl ItemLine {
    fn hours(h: &Hours, decided: i64) -> Self {
        ItemLine {
            worked_minutes: h.worked,
            pending_minutes: h.pending,
            deducted_minutes: h.deducted,
            overage_minutes: h.overage,
            undecided_minutes: h.overage - decided,
            non_billable_minutes: h.non_billable,
            uncovered_minutes: h.uncovered,
            ..Default::default()
        }
    }
}

impl Store {
    fn next_report_number(&self) -> Result<String> {
        let year = chrono::Utc::now().format("%Y").to_string();
        let prefix = format!("GN-{year}-");
        let last: Option<String> = self
            .conn
            .query_row("SELECT number FROM reports WHERE number LIKE ?1 ORDER BY number DESC LIMIT 1", [format!("{prefix}%")], |r| r.get(0))
            .optional()?;
        let n = last.and_then(|l| l[prefix.len()..].parse::<u32>().ok()).unwrap_or(0) + 1;
        Ok(format!("{prefix}{n:04}"))
    }

    /// Build the data of a report (no side effects).
    pub fn build_snapshot(&self, req: &ReportRequest) -> Result<Snapshot> {
        self.snapshot_parts(req, Parts { ai: true, logos: true })
    }

    /// Only the tasks and the hours. Reading every request is the slow part of the others.
    pub(crate) fn snapshot_of_hours(&self, req: &ReportRequest) -> Result<Snapshot> {
        self.snapshot_parts(req, Parts { ai: false, logos: false })
    }

    /// The document as it would be issued now, with what to look at before that. Only the exact ask gives the
    /// customer's version, and that one has no AI work to count.
    pub fn preview_report(&self, req: &ReportRequest, kind: &str) -> Result<ReportPreview> {
        let kind = if kind == "summary" { "summary" } else { "full" };
        let mut snap = self.snapshot_parts(req, Parts { ai: kind == "full", logos: true })?;
        snap.number = "טיוטה".into();
        Ok(ReportPreview { html: with_fonts(&render_html(&snap, kind)), customer: customer_check(&snap), hours: self.compare_hours(&snap).ok() })
    }

    fn snapshot_parts(&self, req: &ReportRequest, parts: Parts) -> Result<Snapshot> {
        let client = self.get_client(req.client_id)?.ok_or_else(|| StoreError::Invalid("no such client".into()))?;
        let start = chrono::NaiveDate::parse_from_str(&req.period_start, "%Y-%m-%d").map_err(|_| StoreError::Invalid(BAD_DATE.into()))?;
        let end = chrono::NaiveDate::parse_from_str(&req.period_end, "%Y-%m-%d").map_err(|_| StoreError::Invalid(BAD_DATE.into()))?;
        if end < start {
            return Err(StoreError::Invalid("סוף התקופה מוקדם מההתחלה שלה.".into()));
        }
        if (end - start).num_days() > MAX_DAYS {
            return Err(StoreError::Invalid(DAYS_ERROR.into()));
        }
        if let Some(t) = &req.manual_total {
            let ok = Decimal::from_str_exact(&t.amount).is_ok_and(|a| !a.is_sign_negative() && a <= Decimal::from(1_000_000_000) && a.normalize().scale() <= 2);
            if !ok || !["ILS", "USD", "EUR"].contains(&t.currency.as_str()) {
                return Err(StoreError::Invalid("הסכום ללקוח צריך להיות מספר חיובי עם עד שתי ספרות אחרי הנקודה".into()));
            }
        }
        let tz = self.report_tz()?;
        let projects: Vec<crate::biz::BizProject> = match req.project_id {
            Some(p) => {
                let pr = self.get_project(p)?.ok_or_else(|| StoreError::Invalid("no such project".into()))?;
                if pr.client_id != req.client_id {
                    return Err(StoreError::Invalid("project belongs to another client".into()));
                }
                vec![pr]
            }
            None => self.list_projects(Some(req.client_id), true)?,
        };
        let pids: Vec<i64> = projects.iter().map(|p| p.id).collect();
        let contract = req
            .project_id
            .and_then(|p| self.contract_for(p, &req.period_end).ok().flatten())
            .or_else(|| {
                self.list_contracts(Some(req.client_id))
                    .ok()?
                    .into_iter()
                    .find(|c| !c.archived && c.project_id.is_none() && c.period_start <= req.period_end && c.period_end.as_ref().is_none_or(|e| e.as_str() >= req.period_start.as_str()))
                    .map(|c| c.id)
            });
        let entries = self.report_entries(&pids, start, end)?;
        // banks of the report: the current one, each project's own, and any that these hours were charged to
        let mut bank_ids: Vec<i64> = contract.into_iter().collect();
        for p in &pids {
            bank_ids.extend(self.contract_for(*p, &req.period_end)?);
        }
        bank_ids.extend(entries.iter().flat_map(|e| e.banks).flatten());
        let contracts = self.list_contracts(Some(req.client_id))?;
        let mut banks_used: Vec<&crate::biz::Contract> = vec![];
        for id in bank_ids {
            if let Some(c) = contracts.iter().find(|c| c.id == id).filter(|_| !banks_used.iter().any(|b| b.id == id)) {
                banks_used.push(c);
            }
        }
        // overage is valued at the rate of the bank it went beyond
        let rate_of = |bank: Option<i64>| -> Option<(Decimal, Option<String>)> {
            let c = banks_used.iter().find(|c| Some(c.id) == bank)?;
            Some((Decimal::from_str_exact(c.hourly_rate.as_deref()?).ok()?, c.rate_currency.clone()))
        };
        let has_rate = banks_used.iter().any(|c| rate_of(Some(c.id)).is_some());

        let in_period = |d: Option<&str>| -> bool {
            d.and_then(|d| if d.len() == 10 { chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok() } else { local_date(d, tz) })
                .is_some_and(|d| d >= start && d <= end)
        };
        // `project_costs` takes 1-100 projects. More than that: not counted, which the report says.
        let mut ai = match pids.len() {
            1..=100 if parts.ai => Some(self.report_ai(&ProjectScope { project_ids: pids.clone(), from: Some(req.period_start.clone()), to: Some(req.period_end.clone()) })?),
            0 => Some(Default::default()),
            _ => None,
        };
        let mut items = vec![];
        let mut entry_ids: Vec<i64> = vec![];
        let mut totals = Totals::default();
        let mut amount_before = Decimal::ZERO;
        let mut waived_amt = Decimal::ZERO;
        let mut currencies: Vec<Option<String>> = vec![];
        for w in self.list_work_items(None, Some(req.client_id))?.into_iter().filter(|w| pids.contains(&w.project_id)) {
            let received = w.received_at.as_deref().and_then(|d| local_date(d, tz).or_else(|| chrono::NaiveDate::parse_from_str(d.get(..10)?, "%Y-%m-%d").ok()));
            let mine: Vec<&Entry> = entries.iter().filter(|e| e.work_item_id == Some(w.id)).collect();
            let hrs = sum_hours(mine.iter().copied());
            if received.is_some_and(|r| r > end) && mine.is_empty() {
                continue; // requested after the period
            }
            let closed_before = matches!(w.status.as_str(), "cancelled" | "closed" | "client_approved") && !in_period(Some(&w.updated_at)) && local_date(&w.updated_at, tz).is_some_and(|d| d < start);
            if closed_before && hrs.worked == 0 && hrs.pending == 0 {
                continue;
            }
            // the decision is one for the whole item: only the part that falls on this period's work counts here
            let shares = if hrs.overage > 0 { self.billing_shares(w.id)? } else { Default::default() };
            let (mut billed, mut waived, mut in_decision) = (0, 0, false);
            let mut by_bank: Vec<(Option<i64>, i64, i64)> = vec![];
            for e in mine.iter().filter(|e| e.approved && e.overage > 0) {
                let Some(sh) = shares.get(&e.id) else { continue };
                billed += sh.billed_minutes;
                waived += sh.waived_minutes;
                in_decision |= sh.in_decision;
                match by_bank.iter_mut().find(|b| b.0 == e.banks[1]) {
                    Some(b) => {
                        b.1 += sh.billed_minutes;
                        b.2 += sh.waived_minutes;
                    }
                    None => by_bank.push((e.banks[1], sh.billed_minutes, sh.waived_minutes)),
                }
            }
            let dec = self.billing_decisions(w.id, false)?.into_iter().next().filter(|d| if d.billed_minutes + d.waived_minutes > 0 { billed + waived > 0 } else { in_decision });
            let mut line_amount = Decimal::ZERO;
            let mut line_waived = Decimal::ZERO;
            let mut line_currencies: Vec<Option<String>> = vec![];
            for (bank, b, wv) in by_bank.into_iter().filter(|x| x.1 + x.2 > 0) {
                let Some((rate, currency)) = rate_of(bank) else {
                    totals.unpriced_minutes += b + wv;
                    continue;
                };
                line_amount += mins_amount(b, rate);
                line_waived += mins_amount(wv, rate);
                if !line_currencies.contains(&currency) {
                    line_currencies.push(currency);
                }
            }
            amount_before += line_amount + line_waived;
            waived_amt += line_waived;
            let line_priced = line_currencies.len() == 1;
            for c in &line_currencies {
                if !currencies.contains(c) {
                    currencies.push(c.clone());
                }
            }
            let work = ai.as_mut().and_then(|a| a.tasks.remove(&w.id)).unwrap_or_default();
            totals.add(&hrs);
            entry_ids.extend(mine.iter().filter(|e| e.approved).map(|e| e.id));
            totals.overage_billed_minutes += billed;
            totals.overage_waived_minutes += waived;
            items.push(ItemLine {
                code: w.code,
                title: w.title,
                kind: w.kind,
                request: w.request_text,
                outcome: w.outcome,
                status: w.status,
                received_at: w.received_at,
                actual_start: w.actual_start,
                completed_at: w.completed_at,
                delivered_at: w.delivered_at,
                client_approved_at: w.client_approved_at,
                owner: w.owner,
                billed_minutes: billed,
                waived_minutes: waived,
                currency: if line_priced { line_currencies.remove(0) } else { None },
                decision: dec.as_ref().map(|d| d.decision.clone()),
                decision_reason: dec.as_ref().and_then(|d| d.reason.clone()),
                decision_by: dec.as_ref().map(|d| d.approver.clone()),
                amount: line_priced.then(|| line_amount.to_string()),
                waived_amount: line_priced.then(|| line_waived.to_string()),
                ai_cost_usd: work.usd.filter(|_| req.ai_exposure != "none" && req.show_internal_cost).map(|d| d.round_dp(6).normalize().to_string()),
                ai_models: if req.ai_exposure == "detailed" { work.models.into_iter().collect() } else { vec![] },
                blockers: w.blockers,
                next_action: w.next_action,
                artifact_ref: w.artifact_ref,
                ..ItemLine::hours(&hrs, billed + waived)
            });
        }
        // time without a task: one line per project, its overage has no decision yet
        for p in &projects {
            let mine: Vec<&Entry> = entries.iter().filter(|e| e.project_id == p.id && e.work_item_id.is_none()).collect();
            if mine.is_empty() {
                continue;
            }
            entry_ids.extend(mine.iter().filter(|e| e.approved).map(|e| e.id));
            let hrs = sum_hours(mine.into_iter());
            totals.add(&hrs);
            items.push(ItemLine {
                title: "עבודה ללא משימה".into(),
                no_task: true,
                project: (projects.len() > 1).then(|| p.name.clone()),
                ..ItemLine::hours(&hrs, 0)
            });
        }
        totals.overage_undecided_minutes = totals.overage_minutes - totals.overage_billed_minutes - totals.overage_waived_minutes;
        totals.mixed_currency = currencies.len() > 1;
        // one currency for the totals: of the hours that were valued, else of the current bank
        totals.currency = match currencies.first() {
            _ if totals.mixed_currency => None,
            Some(c) => c.clone(),
            None => banks_used.iter().find_map(|c| c.rate_currency.clone()),
        };
        if has_rate && !totals.mixed_currency {
            totals.amount_before_waiver = Some(amount_before.to_string());
            totals.waived_amount = Some(waived_amt.to_string());
            totals.final_amount = Some((amount_before - waived_amt).to_string());
        }
        // human hours and AI time are separate lines; AI cost is internal
        if let Some(a) = ai.as_ref().filter(|_| req.ai_exposure != "none") {
            totals.ai_cumulative_secs = a.cumulative_secs;
            totals.ai_wall_secs = a.wall_secs;
            if req.show_internal_cost {
                totals.ai_cost_usd = a.usd.map(|d| crate::fx::round_money(d).to_string());
                totals.ai_cost_ils = a.ils.map(|d| crate::fx::round_money(d).to_string());
            }
        }
        let mut banks = vec![];
        for c in banks_used {
            let m = self.bank_period(c, start, end, tz)?;
            banks.push(BankSummary {
                name: c.name.clone(),
                period_start: c.period_start.clone(),
                period_end: c.period_end.clone(),
                opening_minutes: m.opening_minutes,
                added_minutes: m.added_minutes,
                used_minutes: m.used_minutes,
                adjusted_minutes: m.adjusted_minutes,
                closing_minutes: m.closing_minutes,
                hourly_rate: c.hourly_rate.clone(),
                rate_currency: c.rate_currency.clone(),
            });
        }
        let fx_rate = self.rate_for(&req.period_end)?;
        let blockers = items.iter().filter(|i| i.status == "blocked").map(|i| format!("{}: {}", i.code, i.blockers.clone().unwrap_or_default())).collect();
        let next_steps = items.iter().filter_map(|i| i.next_action.as_ref().map(|n| format!("{}: {n}", i.code))).collect();
        let progress = match req.project_id {
            Some(p) => Some(self.project_progress(p)?),
            None => None,
        };
        let logos = self.report_logos(req.client_id)?;
        let own = req.logos.unwrap_or_default();
        let ready = |info: Option<LogoInfo>, own: Option<LogoPlacement>, cut: &Option<String>| -> Result<Option<(String, LogoPlacement)>> {
            let Some(i) = info.filter(|_| parts.logos) else { return Ok(None) };
            let img = (i.width, i.height);
            own.map_or(i.placement, |p| p.fit(img)).for_report(&i.data_url, img, cut.as_deref()).map(Some)
        };
        let (logo_data_url, business) = ready(logos.business, own.business, &req.logo_cuts.business)?.unzip();
        let (client_logo, client_place) = ready(logos.client.filter(|_| req.include_client_logo), own.client, &req.logo_cuts.client)?.unzip();
        Ok(Snapshot {
            format: FORMAT,
            number: String::new(),
            version: 0,
            generated_at: now(),
            request: req.clone(),
            branding: self.branding()?,
            logo_data_url: logo_data_url.unwrap_or_default(),
            client_name: client.name,
            client_contact: client.contact,
            client_logo,
            project_names: projects.into_iter().map(|p| p.name).collect(),
            progress,
            items,
            bank: banks.first().cloned(),
            banks,
            totals,
            fx_policy: "Cost of each day converted at the Bank of Israel representative rate of that day (or the last earlier rate, with its date). Amounts rounded to 2 decimals, half away from zero.".into(),
            fx_rate,
            blockers,
            next_steps,
            tz: tz.name().into(),
            entry_ids: Some(entry_ids),
            ai: ai.map(|a| a.costs),
            logo_places: LogoPair { business, client: client_place },
            logos_plain: parts.logos,
        })
    }

    /// Approved and draft time of the projects, by work date.
    fn report_entries(&self, project_ids: &[i64], start: chrono::NaiveDate, end: chrono::NaiveDate) -> Result<Vec<Entry>> {
        let mut st = self.conn.prepare(
            "SELECT t.id, t.work_item_id, t.state='approved', COALESCE(t.minutes,0), t.billable, COALESCE(-d.minutes,0), COALESCE(o.minutes,0), d.contract_id, o.contract_id
               FROM time_entries t
               LEFT JOIN bank_ledger d ON d.time_entry_id=t.id AND d.kind='deduction'
               LEFT JOIN bank_ledger o ON o.time_entry_id=t.id AND o.kind='overage'
              WHERE t.project_id=?1 AND t.work_date>=?2 AND t.work_date<=?3 AND t.state IN ('approved','draft') ORDER BY t.work_date, t.id",
        )?;
        let mut out = vec![];
        for p in project_ids {
            let rows = st.query_map(params![p, start.to_string(), end.to_string()], |r| {
                Ok(Entry {
                    id: r.get(0)?,
                    project_id: *p,
                    work_item_id: r.get(1)?,
                    approved: r.get(2)?,
                    minutes: r.get(3)?,
                    billable: r.get(4)?,
                    deducted: r.get(5)?,
                    overage: r.get(6)?,
                    banks: [r.get(7)?, r.get(8)?],
                })
            })?;
            for r in rows {
                out.push(r?);
            }
        }
        Ok(out)
    }

    /// Issue a report: snapshot + both renderings stored. `correct_number` issues a new version.
    pub fn issue_report(&self, req: &ReportRequest, actor: &str, correct_number: Option<&str>) -> Result<(String, i64)> {
        self.issue_with_logos(req, actor, correct_number, None)
    }

    /// `logos`: a report whose pictures and places are used again as they are.
    pub(crate) fn issue_with_logos(&self, req: &ReportRequest, actor: &str, correct_number: Option<&str>, logos: Option<Snapshot>) -> Result<(String, i64)> {
        if !self.actor_has_role(actor, crate::biz::ROLE_REPORT)? {
            return Err(StoreError::Invalid(format!("'{actor}' is not allowed to issue reports")));
        }
        let mut snap = self.snapshot_parts(req, Parts { ai: true, logos: logos.is_none() })?;
        if let Some(old) = logos {
            (snap.logo_data_url, snap.client_logo, snap.logo_places, snap.logos_plain) = (old.logo_data_url, old.client_logo, old.logo_places, true);
        }
        // the number is taken and used in one step, also when another window issues a report at this moment
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        let (number, version) = match correct_number {
            Some(n) => {
                let v: Option<i64> = tx.query_row("SELECT MAX(version) FROM reports WHERE number=?1", [n], |r| r.get(0))?;
                let v = v.ok_or_else(|| StoreError::Invalid("no such report".into()))?;
                (n.to_string(), v + 1)
            }
            None => (self.next_report_number()?, 1),
        };
        snap.number = number.clone();
        snap.version = version;
        let full = serde_json::to_string(&snap)?;
        let customer = serde_json::to_string(&snap.for_customer())?;
        for (kind, json, note) in [("summary", &customer, None), ("full", &full, req.note.as_ref())] {
            tx.execute(
                "INSERT INTO reports(number,version,kind,client_id,project_id,period_start,period_end,created_at,created_by,snapshot,html,note) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![number, version, kind, req.client_id, req.project_id, req.period_start, req.period_end, snap.generated_at, actor, json, render_html(&snap, kind), note],
            )?;
        }
        tx.commit()?;
        self.audit(actor, "report_issue", &format!("{number} v{version}"), "ok", None)?;
        Ok((number, version))
    }

    pub fn list_reports(&self, client_id: Option<i64>) -> Result<Vec<ReportRow>> {
        let mut st = self.conn.prepare(&format!("SELECT {ROW} FROM reports WHERE (?1 IS NULL OR client_id=?1) ORDER BY id DESC"))?;
        let rows = st.query_map([client_id], report_row)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn get_report(&self, id: i64) -> Result<ReportRow> {
        self.conn
            .query_row(&format!("SELECT {ROW} FROM reports WHERE id=?1"), [id], report_row)
            .optional()?
            .ok_or_else(|| StoreError::Invalid("הדוח לא נמצא".into()))
    }

    /// The stored html, ready to show or print.
    pub fn report_html(&self, id: i64) -> Result<(String, String, i64, String)> {
        let (html, number, version, kind): (String, String, i64, String) =
            self.conn.query_row("SELECT html, number, version, kind FROM reports WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        Ok((with_fonts(&html), number, version, kind))
    }

    pub fn customer_options(&self) -> Result<CustomerOptions> {
        Ok(self.get_setting(OPTIONS_KEY)?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    pub fn set_customer_options(&self, o: &CustomerOptions) -> Result<()> {
        self.set_setting(OPTIONS_KEY, &serde_json::to_string(o)?)
    }

    pub fn report_snapshot(&self, id: i64) -> Result<Snapshot> {
        let s: String = self.conn.query_row("SELECT snapshot FROM reports WHERE id=?1", [id], |r| r.get(0))?;
        Ok(serde_json::from_str(&s)?)
    }

    pub fn set_report_pdf(&self, id: i64, path: &str) -> Result<()> {
        self.conn.execute("UPDATE reports SET pdf_path=?2 WHERE id=?1", params![id, path])?;
        self.audit("user", "report_pdf", &id.to_string(), "ok", None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::{Contract, WorkItem};

    fn setup() -> (Store, i64, i64, i64) {
        let mut s = Store::open_in_memory().unwrap();
        let c = s.add_client("לקוח <b>בדיקה</b>", "client", Some("a@example.com"), None).unwrap();
        let p = s.add_project(c, "אתר", "retainer").unwrap();
        let k = s
            .add_contract(&Contract { client_id: c, name: "בנק 2026".into(), period_start: "2026-01-01".into(), hourly_rate: Some("250".into()), rate_currency: Some("ILS".into()), ..Default::default() }, 600, "owner")
            .unwrap();
        let w1 = s.add_work_item(&WorkItem { project_id: p, kind: "change".into(), title: "שינוי גדול".into(), request_text: Some("=HYPERLINK(\"x\") <script>alert(1)</script>".into()), weight: "1".into(), ..Default::default() }, "owner").unwrap();
        let w2 = s.add_work_item(&WorkItem { project_id: p, kind: "fix".into(), title: "באג פתוח".into(), weight: "1".into(), ..Default::default() }, "owner").unwrap();
        let e1 = s.add_manual_time(p, Some(w1), "owner", "2026-12-01", 13 * 60, None).unwrap();
        s.approve_time_entry(e1, "owner").unwrap();
        s.decide_billing(w1, "partial", 60, 120, "none", "owner", Some("מחווה")).unwrap();
        s.transition_work_item(w1, "done", "owner", None, None, None).unwrap();
        let _ = (k, w2);
        (s, c, p, w2)
    }

    fn req(c: i64, p: i64) -> ReportRequest {
        ReportRequest { client_id: c, project_id: Some(p), period_start: "2026-12-01".into(), period_end: "2026-12-31".into(), ai_exposure: "summary".into(), ..Default::default() }
    }

    #[test]
    fn both_reports_agree_and_show_open_items_without_invented_dates() {
        let (s, c, p, _w2) = setup();
        let snap = s.build_snapshot(&req(c, p)).unwrap();
        assert_eq!(snap.totals.worked_minutes, 780);
        assert_eq!(snap.totals.deducted_minutes, 600);
        assert_eq!(snap.totals.overage_minutes, 180);
        assert_eq!((snap.totals.overage_billed_minutes, snap.totals.overage_waived_minutes), (60, 120));
        assert_eq!(snap.totals.final_amount.as_deref(), Some("250"), "1h × 250");
        assert_eq!(snap.totals.waived_amount.as_deref(), Some("500"));
        assert_eq!(snap.items.len(), 2, "open item is included");
        let open = snap.items.iter().find(|i| i.title == "באג פתוח").unwrap();
        assert!(open.completed_at.is_none() && open.delivered_at.is_none());
        let (num, v) = s.issue_report(&req(c, p), "owner", None).unwrap();
        assert_eq!((num.as_str(), v), (format!("GN-{}-0001", chrono::Utc::now().format("%Y")).as_str(), 1));
        let rows = s.list_reports(Some(c)).unwrap();
        assert_eq!(rows.len(), 2);
        let full = s.report_snapshot(rows.iter().find(|r| r.kind == "full").unwrap().id).unwrap();
        let summ = s.report_snapshot(rows.iter().find(|r| r.kind == "summary").unwrap().id).unwrap();
        assert_eq!(full.totals, summ.totals);
        let (html, ..) = s.report_html(rows.iter().find(|r| r.kind == "full").unwrap().id).unwrap();
        assert!(html.contains("dir=\"rtl\""));
        assert!(html.contains("אינו חשבונית מס"));
        assert!(html.contains("בעל העסק אישר שלא לחייב"));
        assert!(!html.contains("<script>alert"), "escaped");
        assert!(!html.contains("<b>בדיקה"), "client name escaped");
        assert!(html.contains("באג פתוח"));
    }

    #[test]
    fn issued_reports_do_not_change_and_corrections_are_versions() {
        let (s, c, p, _) = setup();
        let (num, _) = s.issue_report(&req(c, p), "owner", None).unwrap();
        let before = s.list_reports(Some(c)).unwrap();
        let id = before.iter().find(|r| r.kind == "summary").unwrap().id;
        let html_before = s.report_html(id).unwrap().0;
        // change rate, logo and exchange rate afterwards
        let k = s.list_contracts(Some(c)).unwrap()[0].id;
        s.update_contract_rate(k, Some("999"), Some("ILS"), "owner").unwrap();
        s.set_branding(&crate::brand::Branding { business_name: "Other Biz".into(), ..Default::default() }, "owner").unwrap();
        s.set_manual_rate("2026-12-31", "9.99", "test", "owner").unwrap();
        assert_eq!(s.report_html(id).unwrap().0, html_before);
        assert_eq!(s.report_snapshot(id).unwrap().totals.final_amount.as_deref(), Some("250"));
        let (n2, v2) = s.issue_report(&req(c, p), "owner", Some(&num)).unwrap();
        assert_eq!((n2, v2), (num.clone(), 2));
        let latest = s.list_reports(Some(c)).unwrap();
        let v2snap = s.report_snapshot(latest.iter().find(|r| r.version == 2 && r.kind == "full").unwrap().id).unwrap();
        assert_eq!(v2snap.totals.final_amount.as_deref(), Some("999"));
        assert_eq!(v2snap.branding.business_name, "Other Biz");
        assert!(s.issue_report(&req(c, p), "intern", None).is_err());
    }

    #[test]
    fn internal_cost_hidden_by_default_and_no_rate_means_no_amounts() {
        let mut s = Store::open_in_memory().unwrap();
        let c = s.add_client("C", "client", None, None).unwrap();
        let p = s.add_project(c, "P", "adhoc").unwrap();
        let w = s.add_work_item(&WorkItem { project_id: p, kind: "development".into(), title: "x".into(), weight: "1".into(), ..Default::default() }, "owner").unwrap();
        let e = s.add_manual_time(p, Some(w), "owner", "2026-12-02", 30, None).unwrap();
        s.approve_time_entry(e, "owner").unwrap();
        let snap = s.build_snapshot(&req(c, p)).unwrap();
        assert!(snap.totals.final_amount.is_none());
        assert!(snap.totals.ai_cost_usd.is_none());
        let html = render_html(&snap, "full");
        assert!(html.contains("לא הוגדר תעריף"));
        assert!(!html.contains("עלות AI (USD)"));
        // another client's project cannot be reported under this client
        let other = s.add_client("D", "client", None, None).unwrap();
        assert!(s.build_snapshot(&ReportRequest { client_id: other, ..req(c, p) }).is_err());
    }

    #[test]
    fn long_and_empty_reports_render() {
        let (s, c, p, _) = setup();
        for i in 0..120 {
            s.add_work_item(&WorkItem { project_id: p, kind: "fix".into(), title: format!("משימה מספר {i} עם תיאור ארוך במיוחד כדי לבדוק גלישת שורות בטבלה"), weight: "1".into(), ..Default::default() }, "owner").unwrap();
        }
        let snap = s.build_snapshot(&req(c, p)).unwrap();
        assert_eq!(snap.items.len(), 122);
        let html = render_html(&snap, "full");
        assert!(html.matches("<tr>").count() > 120);
        let empty_client = s.add_client("ריק", "client", None, None).unwrap();
        let ep = s.add_project(empty_client, "ריק", "adhoc").unwrap();
        let e = render_html(&s.build_snapshot(&req(empty_client, ep)).unwrap(), "full");
        assert!(e.contains("אין דרישות או משימות בתקופה"));
    }
}
