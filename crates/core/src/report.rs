//! Client reports (master prompt §17): one snapshot, two levels of detail.
//!
//! The snapshot is computed once from the database and stored with the report (branding, logo,
//! rates, decisions and exchange rates as they were). Both the summary and the full report are
//! rendered from that same snapshot, so their totals always agree, and later changes to a rate,
//! a logo or an exchange rate never change a report that was already issued. A correction is a
//! new version of the same report number. This is not a tax invoice.

use crate::biz::local_date;
use crate::brand::Branding;
use crate::store::{now, Result, Store, StoreError};
use crate::timeline::SeriesFilter;
use base64::Engine;
use rusqlite::{params, OptionalExtension};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

const DEFAULT_LOGO: &[u8] = include_bytes!("../../../apps/desktop/src/assets/geeknet-logo.png");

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
    pub note: Option<String>,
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
        let client = self.get_client(req.client_id)?.ok_or_else(|| StoreError::Invalid("no such client".into()))?;
        let start = chrono::NaiveDate::parse_from_str(&req.period_start, "%Y-%m-%d").map_err(|_| StoreError::Invalid("bad period start".into()))?;
        let end = chrono::NaiveDate::parse_from_str(&req.period_end, "%Y-%m-%d").map_err(|_| StoreError::Invalid("bad period end".into()))?;
        if end < start {
            return Err(StoreError::Invalid("period ends before it starts".into()));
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
            let series = self.daily_series(&SeriesFilter { from: req.period_start.clone(), to: req.period_end.clone(), work_item_id: Some(w.id), ..Default::default() })?;
            let models: Vec<String> = if req.ai_exposure == "detailed" {
                let mut st = self.conn.prepare(
                    "SELECT DISTINCT COALESCE(r.model_reported, r.model_requested) FROM requests r JOIN conversations c ON c.source_session_id=r.session_id
                      WHERE c.work_item_id=?1 AND COALESCE(r.model_reported, r.model_requested) IS NOT NULL",
                )?;
                let m: Vec<String> = st.query_map([w.id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
                m
            } else {
                vec![]
            };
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
                ai_cost_usd: if req.ai_exposure != "none" && req.show_internal_cost { series.totals.cost_usd } else { None },
                ai_models: models,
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
        // AI totals for the project(s): human hours and AI time are separate lines; AI cost is internal
        let mut cum: Option<i64> = None;
        let mut wall: Option<i64> = None;
        let mut usd: Option<Decimal> = None;
        let mut ils: Option<Decimal> = None;
        for p in &pids {
            let sr = self.daily_series(&SeriesFilter { from: req.period_start.clone(), to: req.period_end.clone(), project_id: Some(*p), ..Default::default() })?;
            if let Some(v) = sr.totals.ai_cumulative_secs {
                cum = Some(cum.unwrap_or(0) + v);
            }
            if let Some(v) = sr.totals.ai_wall_secs {
                wall = Some(wall.unwrap_or(0) + v);
            }
            if let Some(v) = sr.totals.cost_usd.as_deref().and_then(|v| Decimal::from_str_exact(v).ok()) {
                usd = Some(usd.unwrap_or_default() + v);
            }
            if let Some(v) = sr.totals.cost_ils.as_deref().and_then(|v| Decimal::from_str_exact(v).ok()) {
                ils = Some(ils.unwrap_or_default() + v);
            }
        }
        if req.ai_exposure != "none" {
            totals.ai_cumulative_secs = cum;
            totals.ai_wall_secs = wall;
            if req.show_internal_cost {
                totals.ai_cost_usd = usd.map(|d| crate::fx::round_money(d).to_string());
                totals.ai_cost_ils = ils.map(|d| crate::fx::round_money(d).to_string());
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
        let blockers = items.iter().filter(|i| i.status == "blocked").map(|i| format!("{} — {}", i.code, i.blockers.clone().unwrap_or_default())).collect();
        let next_steps = items.iter().filter_map(|i| i.next_action.as_ref().map(|n| format!("{} — {n}", i.code))).collect();
        let progress = match req.project_id {
            Some(p) => Some(self.project_progress(p)?),
            None => None,
        };
        let logo = match self.brand_logo()? {
            Some(l) => l,
            None => format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(DEFAULT_LOGO)),
        };
        Ok(Snapshot {
            number: String::new(),
            version: 0,
            generated_at: now(),
            request: req.clone(),
            branding: self.branding()?,
            logo_data_url: logo,
            client_name: client.name,
            client_contact: client.contact,
            client_logo: if req.include_client_logo { self.client_logo(req.client_id)? } else { None },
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
        if !self.actor_has_role(actor, crate::biz::ROLE_REPORT)? {
            return Err(StoreError::Invalid(format!("'{actor}' is not allowed to issue reports")));
        }
        let mut snap = self.build_snapshot(req)?;
        let (number, version) = match correct_number {
            Some(n) => {
                let v: Option<i64> = self.conn.query_row("SELECT MAX(version) FROM reports WHERE number=?1", [n], |r| r.get(0))?;
                let v = v.ok_or_else(|| StoreError::Invalid("no such report".into()))?;
                (n.to_string(), v + 1)
            }
            None => (self.next_report_number()?, 1),
        };
        snap.number = number.clone();
        snap.version = version;
        let json = serde_json::to_string(&snap)?;
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        for kind in ["summary", "full"] {
            tx.execute(
                "INSERT INTO reports(number,version,kind,client_id,project_id,period_start,period_end,created_at,created_by,snapshot,html,note) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                params![number, version, kind, req.client_id, req.project_id, req.period_start, req.period_end, snap.generated_at, actor, json, render_html(&snap, kind), req.note],
            )?;
        }
        tx.commit()?;
        self.audit(actor, "report_issue", &format!("{number} v{version}"), "ok", None)?;
        Ok((number, version))
    }

    pub fn list_reports(&self, client_id: Option<i64>) -> Result<Vec<ReportRow>> {
        let mut st = self.conn.prepare(
            "SELECT id,number,version,kind,client_id,project_id,period_start,period_end,created_at,created_by,pdf_path,note FROM reports WHERE (?1 IS NULL OR client_id=?1) ORDER BY id DESC",
        )?;
        let rows = st.query_map([client_id], |r| {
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
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn report_html(&self, id: i64) -> Result<(String, String, i64, String)> {
        Ok(self.conn.query_row("SELECT html, number, version, kind FROM reports WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?)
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

// ---------------------------------------------------------------- rendering

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c if c.is_control() && c != '\n' => {}
            c => o.push(c),
        }
    }
    o
}

fn hours(m: i64) -> String {
    let sign = if m < 0 { "-" } else { "" };
    let m = m.abs();
    format!("{sign}{}:{:02}", m / 60, m % 60)
}

fn day(s: Option<&str>, tz: chrono_tz::Tz) -> String {
    match s {
        None => "—".into(),
        Some(d) if d.len() == 10 => d.to_string(),
        Some(d) => local_date(d, tz).map(|d| d.format("%d/%m/%Y").to_string()).unwrap_or_else(|| "—".into()),
    }
}

fn status_he(s: &str) -> &'static str {
    match s {
        "new" => "חדש",
        "planning" => "בתכנון",
        "ready" => "מוכן לעבודה",
        "in_progress" => "בביצוע",
        "in_review" => "בבדיקה",
        "blocked" => "חסום",
        "waiting_client" => "ממתין ללקוח",
        "waiting_owner" => "ממתין לאישור בעל העסק",
        "done" => "בוצע",
        "delivered" => "נמסר ללקוח",
        "client_approved" => "אושר על ידי הלקוח",
        "paused" => "מושהה",
        "cancelled" => "בוטל",
        "reopened" => "נפתח מחדש",
        "closed" => "נסגר",
        _ => "לא ידוע",
    }
}

fn kind_he(s: &str) -> &'static str {
    match s {
        "development" => "פיתוח",
        "change" => "שינוי",
        "addon" => "תוסף",
        "fix" => "תיקון",
        "maintenance" => "תחזוקה",
        _ => "אחר",
    }
}

fn decision_he(s: Option<&str>) -> &'static str {
    match s {
        Some("in_bank") => "כלול בבנק",
        Some("overage_billed") => "חריגה לחיוב",
        Some("overage_waived") => "חריגה ללא חיוב",
        Some("partial") => "חיוב חלקי",
        Some("not_billable") => "לא לחיוב",
        Some("pending") | None => "ממתין להחלטה",
        _ => "—",
    }
}

fn money(v: Option<&str>, cur: Option<&str>) -> String {
    match v {
        Some(v) => format!("<span dir=\"ltr\">{} {}</span>", esc(v), esc(cur.unwrap_or(""))),
        None => "—".into(),
    }
}

fn line_title(i: &ItemLine) -> String {
    match &i.project {
        Some(p) => format!("{} · {}", esc(&i.title), esc(p)),
        None => esc(&i.title),
    }
}

fn hours_cell(i: &ItemLine) -> String {
    let row = |k: &str, m: i64| format!("<div>{k}: <span class=\"ltr\">{}</span></div>", hours(m));
    let mut c = row("בוצעו", i.worked_minutes) + &row("מהבנק", i.deducted_minutes) + &row("חריגה", i.overage_minutes) + &row("חריגה ללא חיוב", i.waived_minutes);
    if i.non_billable_minutes > 0 {
        c += &row("עבודה בלי חיוב", i.non_billable_minutes);
    }
    if i.uncovered_minutes > 0 {
        c += &row("לא מכוסות בבנק", i.uncovered_minutes);
    }
    if i.pending_minutes > 0 {
        c += &format!("<div class=\"muted\">טרם אושרו: <span class=\"ltr\">{}</span></div>", hours(i.pending_minutes));
    }
    c
}

fn billing_cell(i: &ItemLine, cur: Option<&str>) -> String {
    if i.overage_minutes == 0 {
        // only what is true for all of the line's hours
        return match i.worked_minutes {
            w if w > 0 && w == i.non_billable_minutes => "<div>עבודה בלי חיוב</div>",
            w if w > 0 && w == i.uncovered_minutes => "<div>לא מכוסה בבנק שעות</div>",
            _ => "<div>במסגרת הבנק / ללא חריגה</div>",
        }
        .to_string();
    }
    let cur = i.currency.as_deref().or(cur);
    let mut c = format!("<div>{}</div><div>סכום: {}</div>", decision_he(i.decision.as_deref()), money(i.amount.as_deref(), cur));
    if let Some(w) = i.waived_amount.as_deref().filter(|w| *w != "0") {
        c += &format!("<div>נמחל: {}</div>", money(Some(w), cur));
    }
    if i.undecided_minutes > 0 {
        c += &format!("<div>ממתין להחלטה: <span class=\"ltr\">{}</span></div>", hours(i.undecided_minutes));
    }
    if let Some(r) = &i.decision_reason {
        c += &format!("<div class=\"muted\">סיבה: {} ({})</div>", esc(r), esc(i.decision_by.as_deref().unwrap_or("")));
    }
    c
}

/// Self-contained HTML (inline CSS, logo as data URL), printed to PDF by the desktop host.
pub fn render_html(s: &Snapshot, kind: &str) -> String {
    let tz: chrono_tz::Tz = s.tz.parse().unwrap_or(chrono_tz::Asia::Jerusalem);
    let b = &s.branding;
    let color = if crate::brand::valid_color(&b.color) { b.color.as_str() } else { "#7c4dff" };
    let title = if kind == "full" { "פירוט עבודה וחיוב — דוח מלא" } else { "דוח עבודה וניצול שעות — דוח מסכם" };
    let t = &s.totals;
    let cur = t.currency.as_deref();
    let mut h = String::new();
    h.push_str(&format!(
        r#"<!DOCTYPE html><html lang="he" dir="rtl"><head><meta charset="utf-8"><title>{num} {title}</title><style>
@page {{ size: {page}; margin: 18mm 14mm 20mm 14mm;
  @bottom-center {{ content: "עמוד " counter(page) " מתוך " counter(pages); font: 9pt 'Segoe UI', Arial, 'DejaVu Sans', sans-serif; color: #666; }}
  @bottom-left {{ content: "{num_css} · גרסה {ver}"; font: 9pt 'Segoe UI', Arial, 'DejaVu Sans', sans-serif; color: #666; }} }}
* {{ box-sizing: border-box; }}
body {{ font-family: 'Segoe UI', Arial, 'Noto Sans Hebrew', 'DejaVu Sans', sans-serif; font-size: 10pt; color: #1d1d29; margin: 0; }}
header {{ display: flex; justify-content: space-between; align-items: center; border-bottom: 3px solid {color}; padding-bottom: 8px; margin-bottom: 10px; }}
header img.logo {{ max-height: 48px; max-width: 220px; }}
header img.client {{ max-height: 40px; max-width: 160px; }}
h1 {{ font-size: 16pt; margin: 0 0 4px; color: {color}; }}
h2 {{ font-size: 12pt; margin: 14px 0 6px; color: {color}; break-after: avoid; }}
.meta {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px 16px; margin: 8px 0; }}
.meta div span {{ color: #666; }}
table {{ width: 100%; border-collapse: collapse; margin: 4px 0 8px; }}
thead {{ display: table-header-group; }}
tr {{ break-inside: avoid; }}
th, td {{ border: 1px solid #d9d6ea; padding: 3px 5px; text-align: right; vertical-align: top; }}
th {{ background: #f1eefc; font-weight: 600; }}
td.n, th.n {{ text-align: left; direction: ltr; unicode-bidi: embed; white-space: nowrap; }}
.ltr {{ direction: ltr; unicode-bidi: isolate; }}
.note {{ background: #fff8e6; border: 1px solid #f0d58a; padding: 6px 8px; margin: 6px 0; }}
.muted {{ color: #666; font-size: 9pt; }}
.disclaimer {{ margin-top: 14px; font-size: 8.5pt; color: #555; border-top: 1px solid #ddd; padding-top: 6px; }}
.small td, .small th {{ font-size: 8.5pt; }}
</style></head><body>"#,
        num = esc(&s.number),
        num_css = s.number.replace(['"', '\\'], ""),
        ver = s.version,
        title = title,
        page = if kind == "full" { "A4 landscape" } else { "A4" },
        color = color,
    ));
    h.push_str("<header><div>");
    h.push_str(&format!("<h1>{}</h1><div>{}</div>", title, esc(&b.business_name)));
    for line in [&b.contact, &b.address, &b.business_id, &b.header].into_iter().flatten() {
        h.push_str(&format!("<div class=\"muted\">{}</div>", esc(line)));
    }
    h.push_str("</div><div style=\"text-align:left\">");
    if s.logo_data_url.starts_with("data:image/png;base64,") || s.logo_data_url.starts_with("data:image/jpeg;base64,") {
        h.push_str(&format!("<img class=\"logo\" alt=\"{}\" src=\"{}\">", esc(&b.business_name), esc(&s.logo_data_url)));
    }
    if let Some(cl) = s.client_logo.as_deref().filter(|l| l.starts_with("data:image/png;base64,") || l.starts_with("data:image/jpeg;base64,")) {
        h.push_str(&format!("<div class=\"muted\">לוגו הלקוח</div><img class=\"client\" alt=\"{}\" src=\"{}\">", esc(&s.client_name), esc(cl)));
    }
    h.push_str("</div></header>");
    h.push_str("<div class=\"meta\">");
    for (k, v) in [
        ("מספר דוח", format!("<span class=\"ltr\">{}</span> (גרסה {})", esc(&s.number), s.version)),
        ("תאריך הפקה", day(Some(&s.generated_at), tz)),
        ("תקופה", format!("<span class=\"ltr\">{} – {}</span>", esc(&s.request.period_start), esc(&s.request.period_end))),
        ("לקוח", esc(&s.client_name)),
        ("פרויקט", esc(&s.project_names.join(", "))),
        ("אזור זמן", format!("<span class=\"ltr\">{}</span>", esc(&s.tz))),
    ] {
        h.push_str(&format!("<div><span>{k}:</span> {v}</div>"));
    }
    h.push_str("</div>");
    if let Some(p) = &s.progress {
        let pct = p["percent"].as_str().map(|v| format!("{v}%")).unwrap_or_else(|| "לא ניתן לחשב".into());
        h.push_str(&format!(
            "<h2>מצב הפרויקט</h2><div>{} משימות · {} הושלמו · {} נמסרו · {} אושרו ע\"י הלקוח · {} חסומות · התקדמות: {} <span class=\"muted\">(שיטה: חלק משוקלל של משימות שהושלמו)</span></div>",
            p["items"], p["completed"], p["delivered"], p["client_approved"], p["blocked"], esc(&pct)
        ));
    }
    // hours
    h.push_str("<h2>סיכום שעות</h2><table><thead><tr><th>סעיף</th><th class=\"n\">שעות</th></tr></thead><tbody>");
    for (k, v) in [
        ("שעות עבודה שאושרו בתקופה", t.worked_minutes),
        ("מתוכן נוכו מבנק השעות", t.deducted_minutes),
        ("מתוכן מעבר לבנק (חריגה)", t.overage_minutes),
        ("חריגה שאושרה לחיוב", t.overage_billed_minutes),
        ("חריגה ללא חיוב (ויתור)", t.overage_waived_minutes),
        ("חריגה שממתינה להחלטה", t.overage_undecided_minutes),
        ("מתוכן עבודה בלי חיוב", t.non_billable_minutes),
        ("מתוכן לא מכוסות בבנק שעות", t.uncovered_minutes),
        ("שעות שטרם אושרו", t.pending_minutes),
    ] {
        h.push_str(&format!("<tr><td>{k}</td><td class=\"n\">{}</td></tr>", hours(v)));
    }
    h.push_str("</tbody></table>");
    if t.overage_waived_minutes > 0 {
        h.push_str(&format!(
            "<div class=\"note\">בוצעו {} שעות מעבר לבנק; בעל העסק אישר שלא לחייב בגין {} מהן.</div>",
            hours(t.overage_minutes),
            hours(t.overage_waived_minutes)
        ));
    }
    // reports stored before `banks` existed hold only `bank`
    let banks: Vec<&BankSummary> = if s.banks.is_empty() { s.bank.iter().collect() } else { s.banks.iter().collect() };
    for bk in &banks {
        h.push_str(&format!("<h2>בנק שעות — {}</h2><table><thead><tr><th>יתרת פתיחה</th><th>תוספות</th><th>ניצול</th><th>התאמות</th><th>יתרת סגירה</th></tr></thead><tbody><tr>", esc(&bk.name)));
        for v in [bk.opening_minutes, bk.added_minutes, bk.used_minutes, bk.adjusted_minutes, bk.closing_minutes] {
            h.push_str(&format!("<td class=\"n\">{}</td>", hours(v)));
        }
        h.push_str("</tr></tbody></table>");
        if bk.closing_minutes < 0 {
            h.push_str("<div class=\"muted\">יתרה שלילית: בתקופה נוצלו יותר שעות ממה שנרשם בבנק עד סופה.</div>");
        }
    }
    if banks.is_empty() {
        h.push_str("<div class=\"muted\">לא הוגדר בנק שעות ללקוח/לפרויקט בתקופה זו.</div>");
    }
    // money only when a rate exists
    h.push_str("<h2>חיוב</h2>");
    if t.final_amount.is_some() {
        h.push_str(&format!(
            "<table><thead><tr><th>סכום לפני ויתור</th><th>סכום שנמחל</th><th>סכום סופי</th></tr></thead><tbody><tr><td class=\"n\">{}</td><td class=\"n\">{}</td><td class=\"n\">{}</td></tr></tbody></table>",
            money(t.amount_before_waiver.as_deref(), cur),
            money(t.waived_amount.as_deref(), cur),
            money(t.final_amount.as_deref(), cur)
        ));
        if t.unpriced_minutes > 0 {
            h.push_str(&format!("<div class=\"muted\">לא כולל {} שעות חריגה שלבנק שלהן לא הוגדר תעריף.</div>", hours(t.unpriced_minutes)));
        }
    } else if t.mixed_currency {
        h.push_str("<div class=\"muted\">התעריפים במטבעות שונים, ולכן אין סכום כולל. הסכומים מופיעים ליד כל משימה בדוח המלא.</div>");
    } else {
        h.push_str("<div class=\"muted\">לא הוגדר תעריף — לא חושבו סכומים. השעות מתועדות במלואן.</div>");
    }
    if s.request.ai_exposure != "none" {
        h.push_str("<h2>זמן AI</h2><table><thead><tr><th>זמן AI מצטבר</th><th>זמן קיר (ללא חפיפות)</th>");
        if s.request.show_internal_cost {
            h.push_str("<th>עלות AI (USD)</th><th>עלות AI (₪)</th>");
        }
        h.push_str("</tr></thead><tbody><tr>");
        let sec = |v: Option<i64>| v.map(|v| hours(v / 60)).unwrap_or_else(|| "לא ידוע".into());
        h.push_str(&format!("<td class=\"n\">{}</td><td class=\"n\">{}</td>", sec(t.ai_cumulative_secs), sec(t.ai_wall_secs)));
        if s.request.show_internal_cost {
            h.push_str(&format!("<td class=\"n\">{}</td><td class=\"n\">{}</td>", money(t.ai_cost_usd.as_deref(), Some("USD")), money(t.ai_cost_ils.as_deref(), Some("ILS"))));
        }
        h.push_str("</tr></tbody></table><div class=\"muted\">זמן AI אינו שעות עבודה לחיוב ואינו מנוכה מבנק השעות.</div>");
        if s.request.show_internal_cost {
            match &s.fx_rate {
                Some(r) => h.push_str(&format!(
                    "<div class=\"muted\">שער: דולר אחד = <span class=\"ltr\">{}</span> ₪ · מקור: {} · תאריך שער: <span class=\"ltr\">{}</span>. {}</div>",
                    esc(&r.rate),
                    if r.source == "boi" { "בנק ישראל (שער יציג)" } else { "שער ידני" },
                    esc(&r.rate_date),
                    "כל יום הומר לפי השער של אותו יום (או האחרון שפורסם לפניו)."
                )),
                None => h.push_str("<div class=\"muted\">אין שער חליפין שמור — ההמרה לשקלים אינה זמינה.</div>"),
            }
        }
    }
    // work items
    if kind == "full" {
        h.push_str("<h2>פירוט דרישות ומשימות</h2><table class=\"small\"><thead><tr><th style=\"width:7%\">מזהה</th><th style=\"width:27%\">מה הלקוח ביקש · מה בוצע בפועל</th><th style=\"width:9%\">סוג · סטטוס</th><th style=\"width:17%\">תאריכים</th><th style=\"width:7%\">אחראי</th><th style=\"width:12%\">שעות</th><th style=\"width:12%\">חיוב</th><th>הערה</th></tr></thead><tbody>");
        for i in &s.items {
            if i.no_task {
                h.push_str(&format!(
                    "<tr><td class=\"n\">—</td><td colspan=\"4\"><b>{}</b><div class=\"muted\">שעות שנרשמו בפרויקט בלי לשייך אותן למשימה.</div></td><td>{}</td><td>{}</td><td>—</td></tr>",
                    line_title(i),
                    hours_cell(i),
                    billing_cell(i, cur),
                ));
                continue;
            }
            let req_text = i.request.clone().unwrap_or_else(|| i.title.clone());
            let note = [i.blockers.as_deref().map(|b| format!("חסם: {b}")), i.next_action.as_deref().map(|n| format!("הבא: {n}")), i.artifact_ref.as_deref().map(|a| format!("תוצר: {a}"))]
                .into_iter()
                .flatten()
                .map(|x| esc(&x))
                .collect::<Vec<_>>()
                .join("<br>");
            let mut extra = String::new();
            if !i.ai_models.is_empty() {
                extra = format!("<div class=\"muted\">מודלים: <span class=\"ltr\">{}</span></div>", esc(&i.ai_models.join(", ")));
            }
            if let Some(c) = &i.ai_cost_usd {
                extra.push_str(&format!("<div class=\"muted\">עלות AI פנימית: {}</div>", money(Some(c), Some("USD"))));
            }
            let dates = [
                ("בקשה", i.received_at.as_deref()),
                ("התחלה", i.actual_start.as_deref()),
                ("השלמה", i.completed_at.as_deref()),
                ("מסירה", i.delivered_at.as_deref()),
                ("אישור לקוח", i.client_approved_at.as_deref()),
            ]
            .iter()
            .map(|(k, v)| format!("<div>{k}: <span class=\"ltr\">{}</span></div>", day(*v, tz)))
            .collect::<String>();
            h.push_str(&format!(
                "<tr><td class=\"n\">{}</td><td><b>{}</b><div>{}</div><div class=\"muted\">בוצע: {}</div>{}</td><td>{}<br><b>{}</b></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&i.code),
                esc(&i.title),
                esc(&req_text),
                esc(i.outcome.as_deref().unwrap_or("—")),
                extra,
                kind_he(&i.kind),
                status_he(&i.status),
                dates,
                esc(i.owner.as_deref().unwrap_or("—")),
                hours_cell(i),
                billing_cell(i, cur),
                if note.is_empty() { "—".to_string() } else { note },
            ));
        }
        if s.items.is_empty() {
            h.push_str("<tr><td colspan=\"8\">אין דרישות או משימות בתקופה.</td></tr>");
        }
        h.push_str("</tbody></table>");
    } else {
        h.push_str("<h2>עיקרי העבודה</h2><table><thead><tr><th>מזהה</th><th>משימה</th><th>סטטוס</th><th class=\"n\">שעות</th></tr></thead><tbody>");
        for i in &s.items {
            let (code, status) = if i.no_task { ("—", "—") } else { (i.code.as_str(), status_he(&i.status)) };
            h.push_str(&format!("<tr><td class=\"n\">{}</td><td>{}</td><td>{}</td><td class=\"n\">{}</td></tr>", esc(code), line_title(i), status, hours(i.worked_minutes)));
        }
        if s.items.is_empty() {
            h.push_str("<tr><td colspan=\"4\">אין דרישות או משימות בתקופה.</td></tr>");
        }
        h.push_str("</tbody></table>");
    }
    if !s.blockers.is_empty() || !s.next_steps.is_empty() {
        h.push_str("<h2>חסמים והשלב הבא</h2><ul>");
        for x in s.blockers.iter().chain(s.next_steps.iter()) {
            h.push_str(&format!("<li>{}</li>", esc(x)));
        }
        h.push_str("</ul>");
    }
    if let Some(n) = &s.request.note {
        h.push_str(&format!("<div class=\"note\">{}</div>", esc(n)));
    }
    if let Some(terms) = &b.terms {
        h.push_str(&format!("<h2>הערות ותנאים</h2><div>{}</div>", esc(terms).replace('\n', "<br>")));
    }
    h.push_str(&format!(
        "<div class=\"disclaimer\">מסמך זה אינו חשבונית מס ואינו קבלה. הוא מפרט עבודה, שעות וניצול בנק שעות לפי הנתונים שתועדו. {}</div>",
        b.footer.as_deref().map(esc).unwrap_or_default()
    ));
    h.push_str("</body></html>");
    h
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
