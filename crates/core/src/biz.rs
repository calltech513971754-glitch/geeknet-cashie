//! Clients → projects → work items → conversations/runs; human time entries; hour banks with a
//! ledger; billing decisions for overage (billed / waived / partial) that never delete work.
//!
//! Money and hours are exact: hours are kept as whole minutes, money as decimal strings.
//! Missing rate ≠ zero: amounts are `None` until a rate is defined.

use crate::store::{now, Result, Store, StoreError};
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, OptionalExtension};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

pub const STATUSES: [&str; 15] = [
    "new", "planning", "ready", "in_progress", "in_review", "blocked", "waiting_client", "waiting_owner", "done", "delivered",
    "client_approved", "paused", "cancelled", "reopened", "closed",
];
pub const KINDS: [&str; 6] = ["development", "change", "addon", "fix", "maintenance", "other"];
pub const DECISIONS: [&str; 6] = ["in_bank", "overage_billed", "overage_waived", "partial", "pending", "not_billable"];

/// Roles an actor needs for sensitive actions (master prompt §19: separate view/stop/approve/waive/report).
pub const ROLE_APPROVE_HOURS: &str = "approve_hours";
pub const ROLE_WAIVE: &str = "waive";
pub const ROLE_DELIVER: &str = "deliver";
pub const ROLE_REPORT: &str = "report";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub contact: Option<String>,
    pub notes: Option<String>,
    pub has_logo: bool,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BizProject {
    pub id: i64,
    pub client_id: i64,
    pub client_name: String,
    pub name: String,
    pub kind: String,
    pub archived: bool,
    pub mappings: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WorkItem {
    pub id: i64,
    pub code: String,
    pub project_id: i64,
    pub kind: String,
    pub title: String,
    pub request_text: Option<String>,
    pub request_source: Option<String>,
    pub received_at: Option<String>,
    pub description: Option<String>,
    pub acceptance: Option<String>,
    pub outcome: Option<String>,
    pub owner: Option<String>,
    pub priority: Option<String>,
    pub planned_hours: Option<String>,
    pub budget_amount: Option<String>,
    pub budget_currency: Option<String>,
    pub planned_start: Option<String>,
    pub actual_start: Option<String>,
    pub due_date: Option<String>,
    pub completed_at: Option<String>,
    pub owner_approved_at: Option<String>,
    pub delivered_at: Option<String>,
    pub client_approved_at: Option<String>,
    pub status: String,
    pub blockers: Option<String>,
    pub blocker_owner: Option<String>,
    pub next_action: Option<String>,
    pub weight: String,
    pub artifact_ref: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkItemEvent {
    pub id: i64,
    pub work_item_id: i64,
    pub at: String,
    pub actor: String,
    pub event: String,
    pub from_status: Option<String>,
    pub to_status: Option<String>,
    pub note: Option<String>,
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: i64,
    pub project_id: i64,
    pub work_item_id: Option<i64>,
    pub user_name: String,
    pub source: String,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub pause_started_at: Option<String>,
    pub paused_secs: i64,
    pub minutes: Option<i64>,
    pub work_date: String,
    pub description: Option<String>,
    pub state: String,
    pub approved_at: Option<String>,
    pub approved_by: Option<String>,
    pub supersedes: Option<i64>,
    pub deducted_minutes: i64,
    pub overage_minutes: i64,
    /// false = recorded work that is never charged to an hour bank.
    pub billable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Contract {
    pub id: i64,
    pub client_id: i64,
    pub project_id: Option<i64>,
    pub name: String,
    pub period_start: String,
    pub period_end: Option<String>,
    pub expiry_policy: String,
    pub alert_percent: Option<i64>,
    pub overage_policy: String,
    pub hourly_rate: Option<String>,
    pub rate_currency: Option<String>,
    pub archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerRow {
    pub id: i64,
    pub contract_id: i64,
    pub kind: String,
    pub minutes: i64,
    pub time_entry_id: Option<i64>,
    pub at: String,
    pub actor: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BankBalance {
    pub contract_id: i64,
    pub purchased_minutes: i64,
    pub added_minutes: i64,
    pub deducted_minutes: i64,
    pub adjusted_minutes: i64,
    pub overage_minutes: i64,
    pub pending_minutes: i64,
    pub balance_minutes: i64,
    pub alert: bool,
    /// Part of the bought hours that is left, in whole percent (rounded down, may be negative).
    /// None = no hours were bought, so there is nothing to compare with.
    pub left_percent: Option<i64>,
    /// "low" | "empty" while the client works on this bank now; None = enough is left, or the bank
    /// is archived, ended or replaced by a newer one.
    pub level: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillingDecision {
    pub id: i64,
    pub work_item_id: i64,
    pub decision: String,
    pub billed_minutes: i64,
    pub waived_minutes: i64,
    pub bank_effect: String,
    pub approver: String,
    pub reason: Option<String>,
    pub at: String,
    pub superseded: bool,
}

/// Part of one overage entry that the item's billing decision covers. The rest is undecided.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
pub struct BillingShare {
    pub overage_minutes: i64,
    pub billed_minutes: i64,
    pub waived_minutes: i64,
    /// The entry was already approved when the current decision was made.
    pub in_decision: bool,
}

/// Movement of a bank inside a period, by the day the work was done (`Store::bank_period`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BankPeriod {
    pub opening_minutes: i64,
    pub added_minutes: i64,
    pub used_minutes: i64,
    pub adjusted_minutes: i64,
    pub closing_minutes: i64,
}

fn txt(s: Option<&str>, max: usize) -> Option<String> {
    s.map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect())
}

fn req(s: &str, what: &str, max: usize) -> Result<String> {
    txt(Some(s), max).ok_or_else(|| StoreError::Invalid(format!("{what} required")))
}

fn date_ok(s: Option<&str>) -> Result<Option<String>> {
    match txt(s, 40) {
        None => Ok(None),
        Some(d) => {
            if NaiveDate::parse_from_str(d.get(..10).unwrap_or(""), "%Y-%m-%d").is_err() {
                return Err(StoreError::Invalid(format!("bad date {d}")));
            }
            Ok(Some(d))
        }
    }
}

fn dec_ok(s: Option<&str>) -> Result<Option<String>> {
    match txt(s, 30) {
        None => Ok(None),
        Some(v) => {
            let d = Decimal::from_str_exact(&v).map_err(|_| StoreError::Invalid(format!("bad number {v}")))?;
            if d.is_sign_negative() {
                return Err(StoreError::Invalid("negative value".into()));
            }
            Ok(Some(d.normalize().to_string()))
        }
    }
}

/// "When did it happen": an explicit date the user entered (not in the future), else now.
fn event_time(at: Option<&str>) -> Result<String> {
    match txt(at, 40) {
        None => Ok(now()),
        Some(a) => {
            let parsed = DateTime::parse_from_rfc3339(&a)
                .map(|d| d.with_timezone(&Utc))
                .or_else(|_| NaiveDate::parse_from_str(&a, "%Y-%m-%d").map(|d| d.and_hms_opt(12, 0, 0).unwrap().and_utc()))
                .map_err(|_| StoreError::Invalid(format!("bad date {a}")))?;
            if parsed > Utc::now() + chrono::Duration::minutes(5) {
                return Err(StoreError::Invalid("a date in the future cannot be recorded as done".into()));
            }
            Ok(parsed.to_rfc3339())
        }
    }
}

pub fn local_date(ts_rfc3339: &str, tz: chrono_tz::Tz) -> Option<NaiveDate> {
    DateTime::parse_from_rfc3339(ts_rfc3339).ok().map(|d| d.with_timezone(&tz).date_naive())
}

impl Store {
    pub fn report_tz(&self) -> Result<chrono_tz::Tz> {
        Ok(self.get_setting("report_tz")?.and_then(|t| t.parse().ok()).unwrap_or(chrono_tz::Asia::Jerusalem))
    }

    // ------------------------------------------------------------ roles

    /// Actors and their roles. Default: a single "owner" with every role.
    pub fn actor_has_role(&self, actor: &str, role: &str) -> Result<bool> {
        let roles: serde_json::Value = self
            .get_setting("actor_roles")?
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_else(|| serde_json::json!({ "owner": [ROLE_APPROVE_HOURS, ROLE_WAIVE, ROLE_DELIVER, ROLE_REPORT] }));
        Ok(roles.get(actor).and_then(|r| r.as_array()).is_some_and(|a| a.iter().any(|x| x.as_str() == Some(role))))
    }

    fn require_role(&self, actor: &str, role: &str) -> Result<()> {
        if self.actor_has_role(actor, role)? {
            Ok(())
        } else {
            self.audit(actor, "permission_denied", role, "denied", None)?;
            Err(StoreError::Invalid(format!("'{actor}' is not allowed to {role}")))
        }
    }

    // ------------------------------------------------------------ clients / projects

    pub fn add_client(&self, name: &str, kind: &str, contact: Option<&str>, notes: Option<&str>) -> Result<i64> {
        let name = req(name, "name", 120)?;
        let kind = if kind == "internal" { "internal" } else { "client" };
        let ts = now();
        self.conn.execute(
            "INSERT INTO clients(name,kind,contact,notes,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?5)",
            params![name, kind, txt(contact, 300), txt(notes, 2000), ts],
        )?;
        let id = self.conn.last_insert_rowid();
        self.audit("user", "client_add", &id.to_string(), "ok", None)?;
        Ok(id)
    }

    pub fn update_client(&self, c: &Client) -> Result<()> {
        let name = req(&c.name, "name", 120)?;
        self.conn.execute(
            "UPDATE clients SET name=?2, contact=?3, notes=?4, archived=?5, updated_at=?6 WHERE id=?1",
            params![c.id, name, txt(c.contact.as_deref(), 300), txt(c.notes.as_deref(), 2000), c.archived as i64, now()],
        )?;
        self.audit("user", if c.archived { "client_archive" } else { "client_update" }, &c.id.to_string(), "ok", None)
    }

    pub fn set_client_logo(&self, id: i64, data_url: Option<&str>) -> Result<()> {
        if let Some(d) = data_url {
            crate::brand::validate_logo_data_url(d)?;
        }
        self.conn.execute("UPDATE clients SET logo=?2, updated_at=?3 WHERE id=?1", params![id, data_url, now()])?;
        self.forget_logo_place(&crate::logoplace::client_key(id))?;
        self.audit("user", "client_logo", &id.to_string(), "ok", None)
    }

    pub fn client_logo(&self, id: i64) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT logo FROM clients WHERE id=?1", [id], |r| r.get(0)).optional()?.flatten())
    }

    pub fn list_clients(&self, include_archived: bool) -> Result<Vec<Client>> {
        let mut st = self.conn.prepare("SELECT id,name,kind,contact,notes,logo IS NOT NULL,archived FROM clients WHERE (?1 OR archived=0) ORDER BY kind DESC, name COLLATE NOCASE")?;
        let rows = st.query_map([include_archived], |r| {
            Ok(Client { id: r.get(0)?, name: r.get(1)?, kind: r.get(2)?, contact: r.get(3)?, notes: r.get(4)?, has_logo: r.get(5)?, archived: r.get::<_, i64>(6)? != 0 })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn get_client(&self, id: i64) -> Result<Option<Client>> {
        Ok(self.list_clients(true)?.into_iter().find(|c| c.id == id))
    }

    pub fn add_project(&self, client_id: i64, name: &str, kind: &str) -> Result<i64> {
        let name = req(name, "name", 120)?;
        if !["retainer", "adhoc", "internal"].contains(&kind) {
            return Err(StoreError::Invalid("bad project kind".into()));
        }
        if self.get_client(client_id)?.is_none() {
            return Err(StoreError::Invalid("no such client".into()));
        }
        let ts = now();
        self.conn.execute("INSERT INTO biz_projects(client_id,name,kind,created_at,updated_at) VALUES(?1,?2,?3,?4,?4)", params![client_id, name, kind, ts])?;
        let id = self.conn.last_insert_rowid();
        self.audit("user", "project_add", &id.to_string(), "ok", None)?;
        Ok(id)
    }

    pub fn update_project(&self, id: i64, name: &str, kind: &str, archived: bool) -> Result<()> {
        let name = req(name, "name", 120)?;
        if !["retainer", "adhoc", "internal"].contains(&kind) {
            return Err(StoreError::Invalid("bad project kind".into()));
        }
        self.conn.execute("UPDATE biz_projects SET name=?2, kind=?3, archived=?4, updated_at=?5 WHERE id=?1", params![id, name, kind, archived as i64, now()])?;
        self.audit("user", "project_scope_change", &id.to_string(), "ok", Some(&format!("kind={kind} archived={archived}")))
    }

    pub fn list_projects(&self, client_id: Option<i64>, include_archived: bool) -> Result<Vec<BizProject>> {
        let mut st = self.conn.prepare(
            "SELECT p.id,p.client_id,c.name,p.name,p.kind,p.archived FROM biz_projects p JOIN clients c ON c.id=p.client_id
              WHERE (?1 IS NULL OR p.client_id=?1) AND (?2 OR p.archived=0) ORDER BY c.name COLLATE NOCASE, p.name COLLATE NOCASE",
        )?;
        let mut rows: Vec<BizProject> = st
            .query_map(params![client_id, include_archived], |r| {
                Ok(BizProject { id: r.get(0)?, client_id: r.get(1)?, client_name: r.get(2)?, name: r.get(3)?, kind: r.get(4)?, archived: r.get::<_, i64>(5)? != 0, mappings: vec![] })
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut m = self.conn.prepare("SELECT project_id,match_kind,match_value FROM project_mappings")?;
        let maps: Vec<(i64, String, String)> = m.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
        for p in rows.iter_mut() {
            p.mappings = maps.iter().filter(|(id, _, _)| *id == p.id).map(|(_, k, v)| (k.clone(), v.clone())).collect();
        }
        Ok(rows)
    }

    pub fn get_project(&self, id: i64) -> Result<Option<BizProject>> {
        Ok(self.list_projects(None, true)?.into_iter().find(|p| p.id == id))
    }

    /// Map a folder / repository / launcher profile to a project. Only an explicit, user-approved
    /// mapping attributes activity; a folder name alone is never treated as a client.
    pub fn map_project(&self, project_id: i64, kind: &str, value: &str, actor: &str) -> Result<()> {
        if !["folder", "repo", "launcher"].contains(&kind) {
            return Err(StoreError::Invalid("bad mapping kind".into()));
        }
        let v = req(value, "value", 300)?;
        if self.get_project(project_id)?.is_none() {
            return Err(StoreError::Invalid("no such project".into()));
        }
        self.conn.execute(
            "INSERT INTO project_mappings(project_id,match_kind,match_value,approved_by,created_at) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(match_kind,match_value) DO UPDATE SET project_id=excluded.project_id, approved_by=excluded.approved_by",
            params![project_id, kind, v, actor, now()],
        )?;
        self.audit(actor, "project_map", &project_id.to_string(), "ok", Some(&format!("{kind}={v}")))
    }

    pub fn unmap_project(&self, kind: &str, value: &str, actor: &str) -> Result<()> {
        self.conn.execute("DELETE FROM project_mappings WHERE match_kind=?1 AND match_value=?2", params![kind, value])?;
        self.audit(actor, "project_unmap", kind, "ok", Some(value))
    }

    /// Project of an activity: explicit conversation assignment first, then an approved folder mapping.
    pub fn project_of_session(&self, session_id: Option<&str>, folder: Option<&str>) -> Result<Option<i64>> {
        if let Some(s) = session_id {
            let p: Option<i64> = self.conn.query_row("SELECT project_id FROM conversations WHERE source_session_id=?1", [s], |r| r.get(0)).optional()?.flatten();
            if p.is_some() {
                return Ok(p);
            }
        }
        if let Some(f) = folder {
            return Ok(self.conn.query_row("SELECT project_id FROM project_mappings WHERE match_kind='folder' AND match_value=?1", [f], |r| r.get(0)).optional()?);
        }
        Ok(None)
    }

    /// Folders seen in activity without an approved mapping ("ממתין לשיוך").
    pub fn unmapped_folders(&self) -> Result<Vec<(String, i64)>> {
        let mut st = self.conn.prepare(
            "SELECT project, COUNT(*) FROM requests WHERE project IS NOT NULL AND demo=0
               AND project NOT IN (SELECT match_value FROM project_mappings WHERE match_kind='folder') GROUP BY project ORDER BY COUNT(*) DESC",
        )?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ------------------------------------------------------------ work items

    pub fn add_work_item(&self, w: &WorkItem, actor: &str) -> Result<i64> {
        if self.get_project(w.project_id)?.is_none() {
            return Err(StoreError::Invalid("no such project".into()));
        }
        if !KINDS.contains(&w.kind.as_str()) {
            return Err(StoreError::Invalid("bad work item kind".into()));
        }
        let title = req(&w.title, "title", 200)?;
        let ts = now();
        let seq: i64 = self.conn.query_row("SELECT COALESCE(MAX(id),0)+1 FROM work_items", [], |r| r.get(0))?;
        let code = format!("W-{seq:04}");
        self.conn.execute(
            "INSERT INTO work_items(code,project_id,kind,title,request_text,request_source,received_at,description,acceptance,owner,priority,planned_hours,
                budget_amount,budget_currency,planned_start,due_date,status,weight,created_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,'new',?17,?18,?18)",
            params![
                code,
                w.project_id,
                w.kind,
                title,
                txt(w.request_text.as_deref(), 5000),
                txt(w.request_source.as_deref(), 200),
                date_ok(w.received_at.as_deref())?.unwrap_or_else(|| ts.clone()),
                txt(w.description.as_deref(), 5000),
                txt(w.acceptance.as_deref(), 3000),
                txt(w.owner.as_deref(), 100),
                txt(w.priority.as_deref(), 20),
                dec_ok(w.planned_hours.as_deref())?,
                dec_ok(w.budget_amount.as_deref())?,
                txt(w.budget_currency.as_deref(), 3),
                date_ok(w.planned_start.as_deref())?,
                date_ok(w.due_date.as_deref())?,
                dec_ok(Some(if w.weight.trim().is_empty() { "1" } else { &w.weight }))?.unwrap_or_else(|| "1".into()),
                ts
            ],
        )?;
        let id = self.conn.last_insert_rowid();
        self.conn.execute(
            "INSERT INTO work_item_events(work_item_id,at,actor,event,to_status,note) VALUES(?1,?2,?3,'created','new',?4)",
            params![id, ts, actor, w.request_source.as_deref()],
        )?;
        self.audit(actor, "work_item_add", &code, "ok", None)?;
        Ok(id)
    }

    /// Edit descriptive fields (not status or milestone dates: those change only through events).
    pub fn update_work_item(&self, w: &WorkItem, actor: &str) -> Result<()> {
        let title = req(&w.title, "title", 200)?;
        if !KINDS.contains(&w.kind.as_str()) {
            return Err(StoreError::Invalid("bad work item kind".into()));
        }
        let old = self.get_work_item(w.id)?.ok_or_else(|| StoreError::Invalid("no such work item".into()))?;
        self.conn.execute(
            "UPDATE work_items SET kind=?2,title=?3,request_text=?4,description=?5,acceptance=?6,outcome=?7,owner=?8,priority=?9,planned_hours=?10,
               budget_amount=?11,budget_currency=?12,planned_start=?13,due_date=?14,blockers=?15,blocker_owner=?16,next_action=?17,weight=?18,artifact_ref=?19,updated_at=?20 WHERE id=?1",
            params![
                w.id,
                w.kind,
                title,
                txt(w.request_text.as_deref(), 5000),
                txt(w.description.as_deref(), 5000),
                txt(w.acceptance.as_deref(), 3000),
                txt(w.outcome.as_deref(), 5000),
                txt(w.owner.as_deref(), 100),
                txt(w.priority.as_deref(), 20),
                dec_ok(w.planned_hours.as_deref())?,
                dec_ok(w.budget_amount.as_deref())?,
                txt(w.budget_currency.as_deref(), 3),
                date_ok(w.planned_start.as_deref())?,
                date_ok(w.due_date.as_deref())?,
                txt(w.blockers.as_deref(), 2000),
                txt(w.blocker_owner.as_deref(), 100),
                txt(w.next_action.as_deref(), 1000),
                dec_ok(Some(if w.weight.trim().is_empty() { "1" } else { &w.weight }))?.unwrap_or_else(|| "1".into()),
                txt(w.artifact_ref.as_deref(), 500),
                now()
            ],
        )?;
        // scope changes that move the progress percent leave a trace
        if old.weight != w.weight || old.planned_hours != w.planned_hours || old.acceptance != w.acceptance {
            self.conn.execute(
                "INSERT INTO work_item_events(work_item_id,at,actor,event,note) VALUES(?1,?2,?3,'scope_change',?4)",
                params![w.id, now(), actor, format!("weight {}→{}, planned hours {:?}→{:?}", old.weight, w.weight, old.planned_hours, w.planned_hours)],
            )?;
        }
        Ok(())
    }

    pub fn get_work_item(&self, id: i64) -> Result<Option<WorkItem>> {
        Ok(self.list_work_items(None, None)?.into_iter().find(|w| w.id == id))
    }

    pub fn list_work_items(&self, project_id: Option<i64>, client_id: Option<i64>) -> Result<Vec<WorkItem>> {
        let mut st = self.conn.prepare(
            "SELECT w.id,code,project_id,w.kind,title,request_text,request_source,received_at,description,acceptance,outcome,owner,priority,planned_hours,
                    budget_amount,budget_currency,planned_start,actual_start,due_date,completed_at,owner_approved_at,delivered_at,client_approved_at,status,
                    blockers,blocker_owner,next_action,weight,artifact_ref,w.created_at,w.updated_at
               FROM work_items w JOIN biz_projects p ON p.id=w.project_id
              WHERE (?1 IS NULL OR w.project_id=?1) AND (?2 IS NULL OR p.client_id=?2) ORDER BY w.id",
        )?;
        let rows = st.query_map(params![project_id, client_id], |r| {
            Ok(WorkItem {
                id: r.get(0)?,
                code: r.get(1)?,
                project_id: r.get(2)?,
                kind: r.get(3)?,
                title: r.get(4)?,
                request_text: r.get(5)?,
                request_source: r.get(6)?,
                received_at: r.get(7)?,
                description: r.get(8)?,
                acceptance: r.get(9)?,
                outcome: r.get(10)?,
                owner: r.get(11)?,
                priority: r.get(12)?,
                planned_hours: r.get(13)?,
                budget_amount: r.get(14)?,
                budget_currency: r.get(15)?,
                planned_start: r.get(16)?,
                actual_start: r.get(17)?,
                due_date: r.get(18)?,
                completed_at: r.get(19)?,
                owner_approved_at: r.get(20)?,
                delivered_at: r.get(21)?,
                client_approved_at: r.get(22)?,
                status: r.get(23)?,
                blockers: r.get(24)?,
                blocker_owner: r.get(25)?,
                next_action: r.get(26)?,
                weight: r.get(27)?,
                artifact_ref: r.get(28)?,
                created_at: r.get(29)?,
                updated_at: r.get(30)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Change status. Milestone dates are set only by the matching event, never invented:
    /// done → completed_at; delivered needs completed; client_approved needs delivered.
    /// Owner approval is a separate action and is not proof of delivery.
    pub fn transition_work_item(&self, id: i64, to: &str, actor: &str, note: Option<&str>, evidence: Option<&str>, at: Option<&str>) -> Result<WorkItem> {
        if !STATUSES.contains(&to) {
            return Err(StoreError::Invalid(format!("unknown status {to}")));
        }
        let w = self.get_work_item(id)?.ok_or_else(|| StoreError::Invalid("no such work item".into()))?;
        let when = event_time(at)?;
        match to {
            "delivered" => {
                self.require_role(actor, ROLE_DELIVER)?;
                if w.completed_at.is_none() {
                    return Err(StoreError::Invalid("cannot deliver: work is not completed".into()));
                }
            }
            "client_approved" => {
                if w.delivered_at.is_none() {
                    return Err(StoreError::Invalid("cannot record client approval: nothing was delivered".into()));
                }
                if txt(evidence, 10).is_none() && txt(note, 10).is_none() {
                    return Err(StoreError::Invalid("client approval needs a note or evidence".into()));
                }
            }
            "blocked" if txt(note, 10).is_none() => return Err(StoreError::Invalid("blocked needs a reason".into())),
            _ => {}
        }
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        match to {
            "in_progress" => {
                tx.execute("UPDATE work_items SET actual_start=COALESCE(actual_start, ?2) WHERE id=?1", params![id, when])?;
            }
            "done" => {
                tx.execute("UPDATE work_items SET completed_at=?2, actual_start=COALESCE(actual_start, ?2) WHERE id=?1", params![id, when])?;
            }
            "delivered" => {
                tx.execute("UPDATE work_items SET delivered_at=?2 WHERE id=?1", params![id, when])?;
            }
            "client_approved" => {
                tx.execute("UPDATE work_items SET client_approved_at=?2 WHERE id=?1", params![id, when])?;
            }
            "reopened" => {
                // history stays in the events; the current milestones no longer hold
                tx.execute(
                    "UPDATE work_items SET completed_at=NULL, owner_approved_at=NULL, delivered_at=NULL, client_approved_at=NULL WHERE id=?1",
                    params![id],
                )?;
            }
            "blocked" => {
                tx.execute("UPDATE work_items SET blockers=?2 WHERE id=?1", params![id, txt(note, 2000)])?;
            }
            _ => {}
        }
        tx.execute("UPDATE work_items SET status=?2, updated_at=?3 WHERE id=?1", params![id, to, now()])?;
        tx.execute(
            "INSERT INTO work_item_events(work_item_id,at,actor,event,from_status,to_status,note,evidence) VALUES(?1,?2,?3,'status',?4,?5,?6,?7)",
            params![id, when, actor, w.status, to, txt(note, 2000), txt(evidence, 500)],
        )?;
        tx.commit()?;
        self.audit(actor, "work_item_status", &w.code, "ok", Some(&format!("{}→{to}", w.status)))?;
        self.get_work_item(id)?.ok_or_else(|| StoreError::Invalid("vanished".into()))
    }

    /// Business owner approves release/delivery. Separate from delivery itself.
    pub fn owner_approve_work_item(&self, id: i64, actor: &str, note: Option<&str>) -> Result<()> {
        self.require_role(actor, ROLE_DELIVER)?;
        let w = self.get_work_item(id)?.ok_or_else(|| StoreError::Invalid("no such work item".into()))?;
        if w.completed_at.is_none() {
            return Err(StoreError::Invalid("cannot approve: work is not completed".into()));
        }
        let ts = now();
        self.conn.execute("UPDATE work_items SET owner_approved_at=?2, updated_at=?2 WHERE id=?1", params![id, ts])?;
        self.conn.execute(
            "INSERT INTO work_item_events(work_item_id,at,actor,event,note) VALUES(?1,?2,?3,'owner_approved',?4)",
            params![id, ts, actor, txt(note, 1000)],
        )?;
        self.audit(actor, "work_item_owner_approved", &w.code, "ok", None)
    }

    pub fn work_item_events(&self, id: Option<i64>, project_id: Option<i64>) -> Result<Vec<WorkItemEvent>> {
        let mut st = self.conn.prepare(
            "SELECT e.id,e.work_item_id,e.at,e.actor,e.event,e.from_status,e.to_status,e.note,e.evidence FROM work_item_events e JOIN work_items w ON w.id=e.work_item_id
              WHERE (?1 IS NULL OR e.work_item_id=?1) AND (?2 IS NULL OR w.project_id=?2) ORDER BY e.at, e.id",
        )?;
        let rows = st.query_map(params![id, project_id], |r| {
            Ok(WorkItemEvent {
                id: r.get(0)?,
                work_item_id: r.get(1)?,
                at: r.get(2)?,
                actor: r.get(3)?,
                event: r.get(4)?,
                from_status: r.get(5)?,
                to_status: r.get(6)?,
                note: r.get(7)?,
                evidence: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Progress from work items and their weights only (never from tokens or chat time).
    pub fn project_progress(&self, project_id: i64) -> Result<serde_json::Value> {
        let items = self.list_work_items(Some(project_id), None)?;
        let live: Vec<&WorkItem> = items.iter().filter(|w| !matches!(w.status.as_str(), "cancelled")).collect();
        let total: Decimal = live.iter().filter_map(|w| Decimal::from_str_exact(&w.weight).ok()).sum();
        let done: Decimal = live.iter().filter(|w| w.completed_at.is_some()).filter_map(|w| Decimal::from_str_exact(&w.weight).ok()).sum();
        let pct = (total > Decimal::ZERO).then(|| (done * Decimal::from(100) / total).round_dp(1).to_string());
        Ok(serde_json::json!({
            "items": live.len(),
            "completed": live.iter().filter(|w| w.completed_at.is_some()).count(),
            "delivered": live.iter().filter(|w| w.delivered_at.is_some()).count(),
            "client_approved": live.iter().filter(|w| w.client_approved_at.is_some()).count(),
            "blocked": live.iter().filter(|w| w.status == "blocked").count(),
            "percent": pct,
            "method": "weighted share of work items with a completion event (cancelled items excluded)",
        }))
    }

    pub fn add_project_note(&self, project_id: i64, day: &str, kind: &str, text: &str, actor: &str) -> Result<i64> {
        if !["note", "plan", "blocker", "decision", "delivery", "test", "artifact"].contains(&kind) {
            return Err(StoreError::Invalid("bad note kind".into()));
        }
        let d = date_ok(Some(day))?.ok_or_else(|| StoreError::Invalid("day required".into()))?;
        let t = req(text, "text", 4000)?;
        self.conn.execute(
            "INSERT INTO project_notes(project_id,day,kind,text,actor,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![project_id, &d[..10], kind, t, actor, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    // ------------------------------------------------------------ time entries

    fn entry_cols() -> &'static str {
        "t.id,t.project_id,t.work_item_id,t.user_name,t.source,t.started_at,t.ended_at,t.pause_started_at,t.paused_secs,t.minutes,t.work_date,t.description,t.state,t.approved_at,t.approved_by,t.supersedes,
         COALESCE((SELECT -SUM(minutes) FROM bank_ledger b WHERE b.time_entry_id=t.id AND b.kind='deduction'),0),
         COALESCE((SELECT SUM(minutes) FROM bank_ledger b WHERE b.time_entry_id=t.id AND b.kind='overage'),0),t.billable"
    }

    fn row_entry(r: &rusqlite::Row) -> rusqlite::Result<TimeEntry> {
        Ok(TimeEntry {
            id: r.get(0)?,
            project_id: r.get(1)?,
            work_item_id: r.get(2)?,
            user_name: r.get(3)?,
            source: r.get(4)?,
            started_at: r.get(5)?,
            ended_at: r.get(6)?,
            pause_started_at: r.get(7)?,
            paused_secs: r.get(8)?,
            minutes: r.get(9)?,
            work_date: r.get(10)?,
            description: r.get(11)?,
            state: r.get(12)?,
            approved_at: r.get(13)?,
            approved_by: r.get(14)?,
            supersedes: r.get(15)?,
            deducted_minutes: r.get(16)?,
            overage_minutes: r.get(17)?,
            billable: r.get(18)?,
        })
    }

    pub fn get_time_entry(&self, id: i64) -> Result<Option<TimeEntry>> {
        Ok(self.conn.query_row(&format!("SELECT {} FROM time_entries t WHERE t.id=?1", Self::entry_cols()), [id], Self::row_entry).optional()?)
    }

    pub fn list_time_entries(&self, project_id: Option<i64>, client_id: Option<i64>, from: Option<&str>, to: Option<&str>) -> Result<Vec<TimeEntry>> {
        let mut st = self.conn.prepare(&format!(
            "SELECT {} FROM time_entries t JOIN biz_projects p ON p.id=t.project_id
              WHERE (?1 IS NULL OR t.project_id=?1) AND (?2 IS NULL OR p.client_id=?2) AND (?3 IS NULL OR t.work_date>=?3) AND (?4 IS NULL OR t.work_date<=?4)
              ORDER BY t.work_date DESC, t.id DESC",
            Self::entry_cols()
        ))?;
        let rows = st.query_map(params![project_id, client_id, from, to], Self::row_entry)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    fn check_item_project(&self, project_id: i64, work_item_id: Option<i64>) -> Result<()> {
        if self.get_project(project_id)?.is_none() {
            return Err(StoreError::Invalid("no such project".into()));
        }
        if let Some(w) = work_item_id {
            let p: Option<i64> = self.conn.query_row("SELECT project_id FROM work_items WHERE id=?1", [w], |r| r.get(0)).optional()?;
            if p != Some(project_id) {
                return Err(StoreError::Invalid("work item belongs to another project".into()));
            }
        }
        Ok(())
    }

    pub fn start_timer(&self, project_id: i64, work_item_id: Option<i64>, user: &str, description: Option<&str>) -> Result<i64> {
        self.check_item_project(project_id, work_item_id)?;
        let user = req(user, "user", 100)?;
        let running: Option<i64> = self
            .conn
            .query_row("SELECT id FROM time_entries WHERE user_name=?1 AND state IN ('running','paused')", [&user], |r| r.get(0))
            .optional()?;
        if running.is_some() {
            return Err(StoreError::Invalid("a timer is already running for this user".into()));
        }
        let ts = now();
        let day = local_date(&ts, self.report_tz()?).unwrap().to_string();
        self.conn.execute(
            "INSERT INTO time_entries(project_id,work_item_id,user_name,source,started_at,work_date,description,state,created_at) VALUES(?1,?2,?3,'timer',?4,?5,?6,'running',?4)",
            params![project_id, work_item_id, user, ts, day, txt(description, 1000)],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn pause_timer(&self, id: i64) -> Result<()> {
        let n = self.conn.execute("UPDATE time_entries SET state='paused', pause_started_at=?2 WHERE id=?1 AND state='running'", params![id, now()])?;
        if n == 0 {
            return Err(StoreError::Invalid("timer is not running".into()));
        }
        Ok(())
    }

    pub fn resume_timer(&self, id: i64) -> Result<()> {
        let e = self.get_time_entry(id)?.ok_or_else(|| StoreError::Invalid("no such entry".into()))?;
        if e.state != "paused" {
            return Err(StoreError::Invalid("timer is not paused".into()));
        }
        let paused = secs_since(e.pause_started_at.as_deref());
        self.conn.execute(
            "UPDATE time_entries SET state='running', pause_started_at=NULL, paused_secs=paused_secs+?2 WHERE id=?1 AND state='paused'",
            params![id, paused],
        )?;
        Ok(())
    }

    pub fn stop_timer(&self, id: i64) -> Result<TimeEntry> {
        let e = self.get_time_entry(id)?.ok_or_else(|| StoreError::Invalid("no such entry".into()))?;
        if !matches!(e.state.as_str(), "running" | "paused") {
            return Err(StoreError::Invalid("timer is not running".into()));
        }
        let extra = if e.state == "paused" { secs_since(e.pause_started_at.as_deref()) } else { 0 };
        let total = secs_since(e.started_at.as_deref()) - e.paused_secs - extra;
        let minutes = ((total.max(0) + 30) / 60).max(0);
        self.conn.execute(
            "UPDATE time_entries SET state='draft', ended_at=?2, pause_started_at=NULL, paused_secs=paused_secs+?3, minutes=?4 WHERE id=?1",
            params![id, now(), extra, minutes],
        )?;
        self.get_time_entry(id)?.ok_or_else(|| StoreError::Invalid("vanished".into()))
    }

    pub fn add_manual_time(&self, project_id: i64, work_item_id: Option<i64>, user: &str, work_date: &str, minutes: i64, description: Option<&str>) -> Result<i64> {
        self.check_item_project(project_id, work_item_id)?;
        if !(1..=24 * 60).contains(&minutes) {
            return Err(StoreError::Invalid("minutes must be between 1 and 1440".into()));
        }
        let d = date_ok(Some(work_date))?.ok_or_else(|| StoreError::Invalid("date required".into()))?;
        self.conn.execute(
            "INSERT INTO time_entries(project_id,work_item_id,user_name,source,minutes,work_date,description,state,created_at) VALUES(?1,?2,?3,'manual',?4,?5,?6,'draft',?7)",
            params![project_id, work_item_id, req(user, "user", 100)?, minutes, &d[..10], txt(description, 1000), now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Drafts can be thrown away (audited); approved entries can only be corrected.
    pub fn void_time_entry(&self, id: i64, actor: &str) -> Result<()> {
        let n = self.conn.execute("UPDATE time_entries SET state='void' WHERE id=?1 AND state IN ('draft','running','paused')", [id])?;
        if n == 0 {
            return Err(StoreError::Invalid("only a draft can be voided; correct an approved entry instead".into()));
        }
        self.audit(actor, "time_void", &id.to_string(), "ok", None)
    }

    /// Move a draft between the two channels (billable / measured without billing).
    pub fn set_time_entry_billable(&self, id: i64, billable: bool, actor: &str) -> Result<()> {
        let n = self.conn.execute("UPDATE time_entries SET billable=?2 WHERE id=?1 AND state='draft'", params![id, billable])?;
        if n == 0 {
            return Err(StoreError::Invalid("only a draft can change; correct an approved entry first".into()));
        }
        self.audit(actor, "time_billable", &id.to_string(), "ok", Some(if billable { "billable" } else { "not_billable" }))
    }

    /// Put time that has no task on a task of the same project, so that its overage can be decided.
    /// A task that already has a billing decision is refused for approved time: that decision was
    /// made about other hours and must not spread to these.
    pub fn set_time_entry_item(&self, id: i64, work_item_id: i64, actor: &str) -> Result<()> {
        self.require_role(actor, ROLE_APPROVE_HOURS)?;
        let e = self.get_time_entry(id)?.ok_or_else(|| StoreError::Invalid("no such entry".into()))?;
        self.check_item_project(e.project_id, Some(work_item_id))?;
        if e.state == "approved" && !self.billing_decisions(work_item_id, true)?.is_empty() {
            return Err(StoreError::Invalid("this task already has a billing decision; choose another task or open a new one".into()));
        }
        let n = self.conn.execute(
            "UPDATE time_entries SET work_item_id=?2 WHERE id=?1 AND work_item_id IS NULL AND state IN ('draft','approved')",
            params![id, work_item_id],
        )?;
        if n == 0 {
            return Err(StoreError::Invalid("only a draft or approved entry without a task can be put on a task".into()));
        }
        self.audit(actor, "time_task", &id.to_string(), "ok", Some(&format!("task {work_item_id}")))
    }

    /// The bank contract that covers a project on a date (project-specific first, then client-wide).
    pub fn contract_for(&self, project_id: i64, day: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT c.id FROM bank_contracts c JOIN biz_projects p ON p.client_id=c.client_id
                  WHERE p.id=?1 AND c.archived=0 AND (c.project_id IS NULL OR c.project_id=?1) AND c.period_start<=?2 AND (c.period_end IS NULL OR c.period_end>=?2)
                  ORDER BY c.project_id IS NULL, c.period_start DESC LIMIT 1",
                params![project_id, day],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Approve an entry once. Inside a single transaction: the entry moves draft→approved (a second
    /// approval changes nothing), and the bank is charged up to its balance; the rest is overage.
    pub fn approve_time_entry(&mut self, id: i64, actor: &str) -> Result<TimeEntry> {
        self.require_role(actor, ROLE_APPROVE_HOURS)?;
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let (project_id, minutes, day, billable): (i64, Option<i64>, String, bool) = tx
            .query_row("SELECT project_id, minutes, work_date, billable FROM time_entries WHERE id=?1", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?
            .ok_or_else(|| StoreError::Invalid("no such entry".into()))?;
        let n = tx.execute("UPDATE time_entries SET state='approved', approved_at=?2, approved_by=?3 WHERE id=?1 AND state='draft'", params![id, now(), actor])?;
        if n == 1 {
            let minutes = minutes.ok_or_else(|| StoreError::Invalid("entry has no duration".into()))?;
            let contract: Option<i64> = tx
                .query_row(
                    "SELECT c.id FROM bank_contracts c JOIN biz_projects p ON p.client_id=c.client_id
                      WHERE p.id=?1 AND c.archived=0 AND (c.project_id IS NULL OR c.project_id=?1) AND c.period_start<=?2 AND (c.period_end IS NULL OR c.period_end>=?2)
                      ORDER BY c.project_id IS NULL, c.period_start DESC LIMIT 1",
                    params![project_id, day],
                    |r| r.get(0),
                )
                .optional()?;
            // measured without billing: approved as work done, the bank is not touched
            if let Some(c) = contract.filter(|_| billable) {
                let balance: i64 = tx.query_row(
                    "SELECT COALESCE(SUM(minutes),0) FROM bank_ledger WHERE contract_id=?1 AND kind<>'overage'",
                    [c],
                    |r| r.get(0),
                )?;
                let deduct = minutes.min(balance.max(0));
                let over = minutes - deduct;
                let ts = now();
                if deduct > 0 {
                    tx.execute(
                        "INSERT INTO bank_ledger(contract_id,kind,minutes,time_entry_id,at,actor,note) VALUES(?1,'deduction',?2,?3,?4,?5,'approved time')",
                        params![c, -deduct, id, ts, actor],
                    )?;
                }
                if over > 0 {
                    tx.execute(
                        "INSERT INTO bank_ledger(contract_id,kind,minutes,time_entry_id,at,actor,note) VALUES(?1,'overage',?2,?3,?4,?5,'beyond the bank')",
                        params![c, over, id, ts, actor],
                    )?;
                }
            }
        }
        tx.commit()?;
        self.audit(actor, "time_approve", &id.to_string(), if n == 1 { "ok" } else { "already_approved" }, None)?;
        self.get_time_entry(id)?.ok_or_else(|| StoreError::Invalid("vanished".into()))
    }

    /// Correct an approved entry: the old one is kept as `superseded`, its bank charge is reversed
    /// by a documented adjustment, and a new draft carries the corrected minutes.
    pub fn correct_time_entry(&mut self, id: i64, minutes: i64, reason: &str, actor: &str) -> Result<i64> {
        self.require_role(actor, ROLE_APPROVE_HOURS)?;
        let reason = req(reason, "reason", 500)?;
        if !(1..=24 * 60).contains(&minutes) {
            return Err(StoreError::Invalid("minutes must be between 1 and 1440".into()));
        }
        let old = self.get_time_entry(id)?.ok_or_else(|| StoreError::Invalid("no such entry".into()))?;
        if old.state != "approved" {
            return Err(StoreError::Invalid("only an approved entry is corrected; edit or void a draft".into()));
        }
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("UPDATE time_entries SET state='superseded' WHERE id=?1 AND state='approved'", [id])?;
        let ded: Option<(i64, i64)> = tx
            .query_row("SELECT contract_id, -minutes FROM bank_ledger WHERE time_entry_id=?1 AND kind='deduction'", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        if let Some((c, m)) = ded {
            tx.execute(
                "INSERT INTO bank_ledger(contract_id,kind,minutes,time_entry_id,at,actor,note) VALUES(?1,'adjustment',?2,?3,?4,?5,?6)",
                params![c, m, id, now(), actor, format!("correction: {reason}")],
            )?;
        }
        tx.execute(
            "INSERT INTO time_entries(project_id,work_item_id,user_name,source,started_at,ended_at,minutes,work_date,description,state,supersedes,created_at,billable)
             VALUES(?1,?2,?3,'correction',?4,?5,?6,?7,?8,'draft',?9,?10,?11)",
            params![old.project_id, old.work_item_id, old.user_name, old.started_at, old.ended_at, minutes, old.work_date, old.description, id, now(), old.billable],
        )?;
        let new_id = tx.last_insert_rowid();
        tx.commit()?;
        self.audit(actor, "time_correct", &id.to_string(), "ok", Some(&format!("→{new_id}: {reason}")))?;
        Ok(new_id)
    }

    // ------------------------------------------------------------ hour bank

    pub fn add_contract(&self, c: &Contract, purchased_minutes: i64, actor: &str) -> Result<i64> {
        if self.get_client(c.client_id)?.is_none() {
            return Err(StoreError::Invalid("no such client".into()));
        }
        if let Some(p) = c.project_id {
            if self.get_project(p)?.map(|p| p.client_id) != Some(c.client_id) {
                return Err(StoreError::Invalid("project belongs to another client".into()));
            }
        }
        if purchased_minutes < 0 {
            return Err(StoreError::Invalid("negative bank".into()));
        }
        let start = date_ok(Some(&c.period_start))?.ok_or_else(|| StoreError::Invalid("start required".into()))?;
        let end = date_ok(c.period_end.as_deref())?;
        if let Some(e) = &end {
            if e.as_str() < start.as_str() {
                return Err(StoreError::Invalid("period ends before it starts".into()));
            }
        }
        let ep = if ["none", "rollover", "expire"].contains(&c.expiry_policy.as_str()) { c.expiry_policy.as_str() } else { "none" };
        let op = if ["track", "bill", "ask"].contains(&c.overage_policy.as_str()) { c.overage_policy.as_str() } else { "track" };
        let ts = now();
        self.conn.execute(
            "INSERT INTO bank_contracts(client_id,project_id,name,period_start,period_end,expiry_policy,alert_percent,overage_policy,hourly_rate,rate_currency,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            params![c.client_id, c.project_id, req(&c.name, "name", 120)?, &start[..10], end.as_deref().map(|e| &e[..10]), ep, c.alert_percent, op, dec_ok(c.hourly_rate.as_deref())?, txt(c.rate_currency.as_deref(), 3), ts],
        )?;
        let id = self.conn.last_insert_rowid();
        if purchased_minutes > 0 {
            self.conn.execute(
                "INSERT INTO bank_ledger(contract_id,kind,minutes,at,actor,note) VALUES(?1,'purchase',?2,?3,?4,'opening bank')",
                params![id, purchased_minutes, ts, actor],
            )?;
        }
        self.audit(actor, "bank_contract_add", &id.to_string(), "ok", Some(&format!("{purchased_minutes} min")))?;
        Ok(id)
    }

    pub fn update_contract_rate(&self, id: i64, rate: Option<&str>, currency: Option<&str>, actor: &str) -> Result<()> {
        self.conn.execute("UPDATE bank_contracts SET hourly_rate=?2, rate_currency=?3 WHERE id=?1", params![id, dec_ok(rate)?, txt(currency, 3)])?;
        self.audit(actor, "bank_rate_change", &id.to_string(), "ok", rate)
    }

    /// Additions, documented adjustments (±) and expiry. Every change is a new ledger row.
    pub fn bank_entry(&self, contract_id: i64, kind: &str, minutes: i64, note: &str, actor: &str) -> Result<i64> {
        self.require_role(actor, ROLE_APPROVE_HOURS)?;
        if !["addition", "adjustment", "expiry", "rollover"].contains(&kind) {
            return Err(StoreError::Invalid("bad ledger kind".into()));
        }
        if kind == "addition" && minutes <= 0 {
            return Err(StoreError::Invalid("an addition must be positive".into()));
        }
        if kind == "expiry" && minutes >= 0 {
            return Err(StoreError::Invalid("an expiry must be negative".into()));
        }
        let note = req(note, "note", 500)?;
        self.conn.execute(
            "INSERT INTO bank_ledger(contract_id,kind,minutes,at,actor,note) VALUES(?1,?2,?3,?4,?5,?6)",
            params![contract_id, kind, minutes, now(), actor, note],
        )?;
        let id = self.conn.last_insert_rowid();
        self.audit(actor, "bank_entry", &contract_id.to_string(), kind, Some(&format!("{minutes} min: {note}")))?;
        Ok(id)
    }

    pub fn list_contracts(&self, client_id: Option<i64>) -> Result<Vec<Contract>> {
        let mut st = self.conn.prepare(
            "SELECT id,client_id,project_id,name,period_start,period_end,expiry_policy,alert_percent,overage_policy,hourly_rate,rate_currency,archived FROM bank_contracts
              WHERE (?1 IS NULL OR client_id=?1) ORDER BY period_start DESC",
        )?;
        let rows = st.query_map([client_id], |r| {
            Ok(Contract {
                id: r.get(0)?,
                client_id: r.get(1)?,
                project_id: r.get(2)?,
                name: r.get(3)?,
                period_start: r.get(4)?,
                period_end: r.get(5)?,
                expiry_policy: r.get(6)?,
                alert_percent: r.get(7)?,
                overage_policy: r.get(8)?,
                hourly_rate: r.get(9)?,
                rate_currency: r.get(10)?,
                archived: r.get::<_, i64>(11)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn ledger(&self, contract_id: i64) -> Result<Vec<LedgerRow>> {
        let mut st = self.conn.prepare("SELECT id,contract_id,kind,minutes,time_entry_id,at,actor,note FROM bank_ledger WHERE contract_id=?1 ORDER BY id")?;
        let rows = st.query_map([contract_id], |r| {
            Ok(LedgerRow { id: r.get(0)?, contract_id: r.get(1)?, kind: r.get(2)?, minutes: r.get(3)?, time_entry_id: r.get(4)?, at: r.get(5)?, actor: r.get(6)?, note: r.get(7)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// What happened in a bank between two days (inclusive). A deduction counts on the work date of
    /// its entry, like the hours in the report, and a corrected entry is netted with its reversal;
    /// the opening hours count from the first day of the bank; anything else on its day in `tz`.
    pub fn bank_period(&self, contract: &Contract, start: NaiveDate, end: NaiveDate, tz: chrono_tz::Tz) -> Result<BankPeriod> {
        let mut st = self.conn.prepare(
            "SELECT b.kind, b.minutes, b.at, t.work_date FROM bank_ledger b LEFT JOIN time_entries t ON t.id=b.time_entry_id
              WHERE b.contract_id=?1 AND b.kind<>'overage'",
        )?;
        let rows: Vec<(String, i64, String, Option<String>)> =
            st.query_map([contract.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?;
        let mut b = BankPeriod::default();
        for (kind, minutes, at, work_date) in rows {
            let plain = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok();
            let day = match (&work_date, kind.as_str()) {
                (Some(d), _) => plain(d),
                (None, "purchase") => plain(&contract.period_start),
                _ => local_date(&at, tz),
            };
            match day {
                Some(d) if d > end => continue,
                Some(d) if d >= start => {}
                _ => {
                    b.opening_minutes += minutes;
                    continue;
                }
            }
            if work_date.is_some() {
                b.used_minutes -= minutes;
            } else if matches!(kind.as_str(), "purchase" | "addition" | "rollover") {
                b.added_minutes += minutes;
            } else {
                b.adjusted_minutes += minutes;
            }
        }
        b.closing_minutes = b.opening_minutes + b.added_minutes - b.used_minutes + b.adjusted_minutes;
        Ok(b)
    }

    /// Balance as of a moment (`until` exclusive, RFC 3339), or now.
    pub fn bank_balance(&self, contract_id: i64, until: Option<&str>) -> Result<BankBalance> {
        let rows = self.ledger(contract_id)?;
        // compare moments, not text: the ledger is in UTC and `until` may carry another offset
        let until = until.map(|u| DateTime::parse_from_rfc3339(u).map_err(|_| StoreError::Invalid(format!("bad time {u}")))).transpose()?;
        let rows: Vec<&LedgerRow> = rows.iter().filter(|r| until.is_none_or(|u| DateTime::parse_from_rfc3339(&r.at).is_ok_and(|a| a < u))).collect();
        let sum = |k: &str| rows.iter().filter(|r| r.kind == k).map(|r| r.minutes).sum::<i64>();
        let purchased = sum("purchase");
        let added = sum("addition") + sum("rollover");
        let deducted = -sum("deduction");
        let adjusted = sum("adjustment") + sum("expiry");
        let overage = sum("overage");
        let balance = purchased + added - deducted + adjusted;
        // drafts that would hit this bank once approved
        let all = self.list_contracts(None)?;
        let c = all.iter().find(|c| c.id == contract_id).ok_or_else(|| StoreError::Invalid("no such contract".into()))?;
        let pending: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(t.minutes),0) FROM time_entries t JOIN biz_projects p ON p.id=t.project_id
              WHERE t.state='draft' AND t.billable=1 AND p.client_id=?1 AND (?2 IS NULL OR t.project_id=?2) AND t.work_date>=?3 AND (?4 IS NULL OR t.work_date<=?4)",
            params![c.client_id, c.project_id, c.period_start, c.period_end],
            |r| r.get(0),
        )?;
        let total_in = purchased + added;
        let alert = c.alert_percent.is_some_and(|p| total_in > 0 && (total_in - balance) * 100 >= p * total_in);
        let left_percent = (total_in > 0).then(|| (balance * 100).div_euclid(total_in));
        let level = if total_in > 0 && crate::bankalert::in_use(c, &all, &Utc::now().with_timezone(&self.report_tz()?).date_naive().to_string()) {
            crate::bankalert::level(balance, total_in, c.alert_percent)
        } else {
            None
        };
        Ok(BankBalance {
            contract_id,
            purchased_minutes: purchased,
            added_minutes: added,
            deducted_minutes: deducted,
            adjusted_minutes: adjusted,
            overage_minutes: overage,
            pending_minutes: pending,
            balance_minutes: balance,
            alert,
            left_percent,
            level: level.map(Into::into),
        })
    }

    // ------------------------------------------------------------ billing decisions

    /// Minutes of approved work on an item: worked, deducted from a bank, beyond the bank.
    pub fn work_item_minutes(&self, work_item_id: i64) -> Result<(i64, i64, i64, i64)> {
        let worked: i64 = self.conn.query_row("SELECT COALESCE(SUM(minutes),0) FROM time_entries WHERE work_item_id=?1 AND state='approved'", [work_item_id], |r| r.get(0))?;
        let pending: i64 = self.conn.query_row("SELECT COALESCE(SUM(minutes),0) FROM time_entries WHERE work_item_id=?1 AND state='draft'", [work_item_id], |r| r.get(0))?;
        let deducted: i64 = self.conn.query_row(
            "SELECT COALESCE(-SUM(b.minutes),0) FROM bank_ledger b JOIN time_entries t ON t.id=b.time_entry_id WHERE t.work_item_id=?1 AND t.state='approved' AND b.kind='deduction'",
            [work_item_id],
            |r| r.get(0),
        )?;
        let overage: i64 = self.conn.query_row(
            "SELECT COALESCE(SUM(b.minutes),0) FROM bank_ledger b JOIN time_entries t ON t.id=b.time_entry_id WHERE t.work_item_id=?1 AND t.state='approved' AND b.kind='overage'",
            [work_item_id],
            |r| r.get(0),
        )?;
        Ok((worked, deducted, overage, pending))
    }

    /// Decide how overage on a work item is billed. The work, its hours and its internal cost stay
    /// recorded whatever is decided; an earlier decision is kept as superseded.
    #[allow(clippy::too_many_arguments)]
    pub fn decide_billing(&self, work_item_id: i64, decision: &str, billed_minutes: i64, waived_minutes: i64, bank_effect: &str, approver: &str, reason: Option<&str>) -> Result<i64> {
        if !DECISIONS.contains(&decision) {
            return Err(StoreError::Invalid("bad decision".into()));
        }
        if waived_minutes > 0 || matches!(decision, "overage_waived" | "not_billable") {
            self.require_role(approver, ROLE_WAIVE)?;
            if txt(reason, 3).is_none() {
                return Err(StoreError::Invalid("a waiver needs a reason".into()));
            }
        }
        if billed_minutes < 0 || waived_minutes < 0 {
            return Err(StoreError::Invalid("negative minutes".into()));
        }
        let (_, _, overage, _) = self.work_item_minutes(work_item_id)?;
        if billed_minutes + waived_minutes > overage {
            return Err(StoreError::Invalid(format!("billed + waived ({}) exceed the overage ({overage})", billed_minutes + waived_minutes)));
        }
        match decision {
            "overage_billed" if waived_minutes > 0 => return Err(StoreError::Invalid("billed decision cannot waive".into())),
            "overage_waived" if billed_minutes > 0 => return Err(StoreError::Invalid("waived decision cannot bill".into())),
            "partial" if billed_minutes == 0 || waived_minutes == 0 => return Err(StoreError::Invalid("partial needs both billed and waived minutes".into())),
            _ => {}
        }
        let be = if bank_effect == "deduct" { "deduct" } else { "none" };
        let tx = rusqlite::Transaction::new_unchecked(&self.conn, rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("UPDATE billing_decisions SET superseded=1 WHERE work_item_id=?1 AND superseded=0", [work_item_id])?;
        tx.execute(
            "INSERT INTO billing_decisions(work_item_id,decision,billed_minutes,waived_minutes,bank_effect,approver,reason,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![work_item_id, decision, billed_minutes, waived_minutes, be, approver, txt(reason, 1000), now()],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        self.audit(approver, "billing_decision", &work_item_id.to_string(), decision, Some(&format!("billed={billed_minutes} waived={waived_minutes} bank={be}")))?;
        Ok(id)
    }

    pub fn billing_decisions(&self, work_item_id: i64, include_superseded: bool) -> Result<Vec<BillingDecision>> {
        let mut st = self.conn.prepare(
            "SELECT id,work_item_id,decision,billed_minutes,waived_minutes,bank_effect,approver,reason,at,superseded FROM billing_decisions
              WHERE work_item_id=?1 AND (?2 OR superseded=0) ORDER BY id DESC",
        )?;
        let rows = st.query_map(params![work_item_id, include_superseded], |r| {
            Ok(BillingDecision {
                id: r.get(0)?,
                work_item_id: r.get(1)?,
                decision: r.get(2)?,
                billed_minutes: r.get(3)?,
                waived_minutes: r.get(4)?,
                bank_effect: r.get(5)?,
                approver: r.get(6)?,
                reason: r.get(7)?,
                at: r.get(8)?,
                superseded: r.get::<_, i64>(9)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Which overage entries the item's billing decision covers, by entry id.
    ///
    /// A decision holds minutes for the whole item, so it is spread over the item's overage once:
    /// oldest work first (work date, then id), billed before waived, and only on entries that were
    /// already approved when it was made (a correction counts as the entry it corrects). Work that
    /// was approved later stays undecided. Decisions are replayed in order, and a revised one keeps
    /// what the earlier one gave to an entry as far as its minutes allow, so months that were
    /// already reported stay as they were. Computed from the stored rows: nothing to migrate.
    pub fn billing_shares(&self, work_item_id: i64) -> Result<std::collections::HashMap<i64, BillingShare>> {
        let mut st = self.conn.prepare(
            "WITH RECURSIVE chain(entry,id,supersedes,approved_at) AS (
                SELECT id,id,supersedes,approved_at FROM time_entries WHERE work_item_id=?1 AND state='approved'
                UNION ALL SELECT c.entry,p.id,p.supersedes,p.approved_at FROM chain c JOIN time_entries p ON p.id=c.supersedes)
             SELECT t.id, b.minutes, c.approved_at
               FROM time_entries t JOIN bank_ledger b ON b.time_entry_id=t.id AND b.kind='overage' JOIN chain c ON c.entry=t.id AND c.supersedes IS NULL
              WHERE t.work_item_id=?1 AND t.state='approved' ORDER BY t.work_date, c.id",
        )?;
        let rows: Vec<(i64, i64, Option<String>)> = st.query_map([work_item_id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
        let time = |t: &str| DateTime::parse_from_rfc3339(t).ok();
        let approved: Vec<_> = rows.iter().map(|(_, _, a)| a.as_deref().and_then(time)).collect();
        let mut shares: Vec<BillingShare> = rows.iter().map(|(_, m, _)| BillingShare { overage_minutes: *m, ..Default::default() }).collect();
        for d in self.billing_decisions(work_item_id, true)?.iter().rev() {
            let at = time(&d.at);
            let (mut bill, mut waive) = (d.billed_minutes, d.waived_minutes);
            for (s, a) in shares.iter_mut().zip(&approved) {
                s.in_decision = match (a, at) {
                    (Some(a), Some(at)) => *a <= at,
                    _ => true,
                };
                s.billed_minutes = if s.in_decision { s.billed_minutes.min(bill) } else { 0 };
                s.waived_minutes = if s.in_decision { s.waived_minutes.min(waive) } else { 0 };
                bill -= s.billed_minutes;
                waive -= s.waived_minutes;
            }
            for s in shares.iter_mut().filter(|s| s.in_decision) {
                let b = bill.min(s.overage_minutes - s.billed_minutes - s.waived_minutes);
                s.billed_minutes += b;
                bill -= b;
                let w = waive.min(s.overage_minutes - s.billed_minutes - s.waived_minutes);
                s.waived_minutes += w;
                waive -= w;
            }
        }
        Ok(rows.iter().map(|r| r.0).zip(shares).collect())
    }

    /// Overage minutes of an item that no billing decision covers yet.
    pub fn work_item_undecided(&self, work_item_id: i64) -> Result<i64> {
        Ok(self.billing_shares(work_item_id)?.values().map(|s| s.overage_minutes - s.billed_minutes - s.waived_minutes).sum())
    }
}

fn secs_since(ts: Option<&str>) -> i64 {
    ts.and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|d| (Utc::now() - d.with_timezone(&Utc)).num_seconds()).unwrap_or(0)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn seed(s: &Store) -> (i64, i64) {
        let c = s.add_client("לקוח א", "client", None, None).unwrap();
        let p = s.add_project(c, "אתר", "retainer").unwrap();
        (c, p)
    }

    pub fn item(s: &Store, p: i64, title: &str, kind: &str) -> i64 {
        s.add_work_item(&WorkItem { project_id: p, kind: kind.into(), title: title.into(), weight: "1".into(), ..Default::default() }, "owner").unwrap()
    }

    #[test]
    fn clients_projects_and_mappings() {
        let s = Store::open_in_memory().unwrap();
        let c = s.add_client("Acme", "client", None, None).unwrap();
        let g = s.add_client("GeekNet", "internal", None, None).unwrap();
        let p1 = s.add_project(c, "Retainer", "retainer").unwrap();
        let p2 = s.add_project(c, "One-off", "adhoc").unwrap();
        let _p3 = s.add_project(g, "Internal", "internal").unwrap();
        assert_eq!(s.list_projects(Some(c), false).unwrap().len(), 2);
        assert!(s.add_project(999, "x", "adhoc").is_err());
        assert!(s.add_project(c, "x", "weird").is_err());
        s.map_project(p1, "folder", "acme-site", "owner").unwrap();
        assert_eq!(s.project_of_session(None, Some("acme-site")).unwrap(), Some(p1));
        // a folder that merely looks like a client is not attributed
        assert_eq!(s.project_of_session(None, Some("acme-other")).unwrap(), None);
        // remapping moves it (documented), never duplicates
        s.map_project(p2, "folder", "acme-site", "owner").unwrap();
        assert_eq!(s.project_of_session(None, Some("acme-site")).unwrap(), Some(p2));
        assert_eq!(s.list_projects(None, false).unwrap().iter().map(|p| p.mappings.len()).sum::<usize>(), 1);
        // archive
        s.update_project(p1, "Retainer", "retainer", true).unwrap();
        assert_eq!(s.list_projects(Some(c), false).unwrap().len(), 1);
        assert_eq!(s.list_projects(Some(c), true).unwrap().len(), 2);
    }

    #[test]
    fn status_flow_keeps_completion_delivery_and_client_approval_apart() {
        let s = Store::open_in_memory().unwrap();
        let (_, p) = seed(&s);
        let w = item(&s, p, "Login page", "development");
        let got = s.get_work_item(w).unwrap().unwrap();
        assert_eq!(got.code, "W-0001");
        assert!(got.completed_at.is_none() && got.delivered_at.is_none());
        // cannot deliver or get client approval before completion
        assert!(s.transition_work_item(w, "delivered", "owner", None, None, None).is_err());
        assert!(s.transition_work_item(w, "client_approved", "owner", Some("ok"), None, None).is_err());
        assert!(s.transition_work_item(w, "blocked", "owner", None, None, None).is_err(), "blocked needs reason");
        s.transition_work_item(w, "in_progress", "owner", None, None, None).unwrap();
        assert!(s.get_work_item(w).unwrap().unwrap().actual_start.is_some());
        assert!(s.transition_work_item(w, "done", "owner", None, None, Some("2999-01-01")).is_err(), "no future dates");
        let done = s.transition_work_item(w, "done", "owner", None, None, None).unwrap();
        assert!(done.completed_at.is_some() && done.delivered_at.is_none());
        s.owner_approve_work_item(w, "owner", Some("release ok")).unwrap();
        let wi = s.get_work_item(w).unwrap().unwrap();
        assert!(wi.owner_approved_at.is_some() && wi.delivered_at.is_none(), "owner approval is not delivery");
        let del = s.transition_work_item(w, "delivered", "owner", None, Some("email 12/14"), None).unwrap();
        assert!(del.delivered_at.is_some() && del.client_approved_at.is_none(), "delivery is not client approval");
        assert!(s.transition_work_item(w, "client_approved", "owner", None, None, None).is_err(), "needs evidence");
        s.transition_work_item(w, "client_approved", "owner", Some("client wrote OK"), None, None).unwrap();
        // reopen clears current milestones, history remains
        let re = s.transition_work_item(w, "reopened", "owner", Some("bug found"), None, None).unwrap();
        assert!(re.completed_at.is_none() && re.delivered_at.is_none());
        let ev = s.work_item_events(Some(w), None).unwrap();
        assert!(ev.iter().any(|e| e.to_status.as_deref() == Some("delivered")));
        assert!(ev.iter().any(|e| e.event == "owner_approved"));
        assert!(ev.iter().all(|e| !e.actor.is_empty()));
        // unauthorised actor cannot deliver
        s.transition_work_item(w, "done", "owner", None, None, None).unwrap();
        assert!(s.transition_work_item(w, "delivered", "intern", None, None, None).is_err());
    }

    #[test]
    fn progress_comes_from_items_not_tokens() {
        let s = Store::open_in_memory().unwrap();
        let (_, p) = seed(&s);
        let a = item(&s, p, "A", "development");
        let _b = item(&s, p, "B", "fix");
        let c = item(&s, p, "C", "addon");
        s.transition_work_item(a, "done", "owner", None, None, None).unwrap();
        s.transition_work_item(c, "cancelled", "owner", None, None, None).unwrap();
        let pr = s.project_progress(p).unwrap();
        assert_eq!(pr["percent"], "50");
        assert!(pr["method"].as_str().unwrap().contains("weighted"));
        let empty = s.add_project(s.add_client("X", "client", None, None).unwrap(), "e", "adhoc").unwrap();
        assert!(s.project_progress(empty).unwrap()["percent"].is_null());
    }

    #[test]
    fn bank_10h_with_13h_worked_keeps_all_hours_and_overage_waiver() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let w = item(&s, p, "Big change", "change");
        let k = s
            .add_contract(&Contract { client_id: c, name: "2026 bank".into(), period_start: "2026-01-01".into(), period_end: Some("2026-12-31".into()), alert_percent: Some(80), ..Default::default() }, 600, "owner")
            .unwrap();
        let e1 = s.add_manual_time(p, Some(w), "owner", "2026-12-01", 8 * 60, Some("part 1")).unwrap();
        let e2 = s.add_manual_time(p, Some(w), "owner", "2026-12-02", 5 * 60, Some("part 2")).unwrap();
        let bal = s.bank_balance(k, None).unwrap();
        assert_eq!((bal.balance_minutes, bal.pending_minutes), (600, 780), "drafts do not deduct");
        s.approve_time_entry(e1, "owner").unwrap();
        // approving twice deducts once
        s.approve_time_entry(e1, "owner").unwrap();
        s.approve_time_entry(e2, "owner").unwrap();
        let bal = s.bank_balance(k, None).unwrap();
        assert_eq!(bal.deducted_minutes, 600);
        assert_eq!(bal.overage_minutes, 180);
        assert_eq!(bal.balance_minutes, 0);
        assert!(bal.alert);
        let (worked, deducted, overage, _) = s.work_item_minutes(w).unwrap();
        assert_eq!((worked, deducted, overage), (780, 600, 180), "all 13 hours stay visible");
        // waiver needs reason and role; cannot exceed overage
        assert!(s.decide_billing(w, "overage_waived", 0, 180, "none", "owner", None).is_err());
        assert!(s.decide_billing(w, "overage_waived", 0, 180, "none", "intern", Some("goodwill")).is_err());
        assert!(s.decide_billing(w, "overage_waived", 0, 200, "none", "owner", Some("goodwill")).is_err());
        // partial: 1h billed, 2h waived
        s.decide_billing(w, "partial", 60, 120, "none", "owner", Some("goodwill on 2h")).unwrap();
        s.decide_billing(w, "overage_waived", 0, 180, "none", "owner", Some("goodwill")).unwrap();
        let ds = s.billing_decisions(w, true).unwrap();
        assert_eq!(ds.len(), 2);
        assert_eq!(ds.iter().filter(|d| !d.superseded).count(), 1);
        assert_eq!(ds[0].approver, "owner");
        // the waiver did not delete work or change the bank
        assert_eq!(s.work_item_minutes(w).unwrap().0, 780);
        assert_eq!(s.bank_balance(k, None).unwrap().balance_minutes, 0);
    }

    #[test]
    fn corrections_leave_a_trace_and_do_not_double_deduct() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let k = s.add_contract(&Contract { client_id: c, name: "b".into(), period_start: "2026-01-01".into(), ..Default::default() }, 600, "owner").unwrap();
        let e = s.add_manual_time(p, None, "owner", "2026-12-01", 120, None).unwrap();
        // approved entries cannot be voided
        s.approve_time_entry(e, "owner").unwrap();
        assert!(s.void_time_entry(e, "owner").is_err());
        assert_eq!(s.bank_balance(k, None).unwrap().balance_minutes, 480);
        let n = s.correct_time_entry(e, 90, "typo: 1.5h", "owner").unwrap();
        assert_eq!(s.get_time_entry(e).unwrap().unwrap().state, "superseded");
        assert_eq!(s.bank_balance(k, None).unwrap().balance_minutes, 600, "old charge reversed by an adjustment");
        s.approve_time_entry(n, "owner").unwrap();
        assert_eq!(s.bank_balance(k, None).unwrap().balance_minutes, 510);
        assert!(s.ledger(k).unwrap().iter().any(|r| r.kind == "adjustment" && r.note.as_deref().unwrap().contains("typo")));
        // the same entry cannot be corrected twice
        assert!(s.correct_time_entry(e, 60, "again", "owner").is_err());
    }

    #[test]
    fn timer_start_pause_stop_and_client_separation() {
        let s = Store::open_in_memory().unwrap();
        let (_, p) = seed(&s);
        let other_client = s.add_client("B", "client", None, None).unwrap();
        let p_other = s.add_project(other_client, "B site", "adhoc").unwrap();
        let w_other = item(&s, p_other, "B item", "fix");
        // a work item of another client cannot be booked on this project
        assert!(s.start_timer(p, Some(w_other), "owner", None).is_err());
        let t = s.start_timer(p, None, "owner", Some("x")).unwrap();
        assert!(s.start_timer(p, None, "owner", None).is_err(), "one running timer per user");
        s.pause_timer(t).unwrap();
        s.resume_timer(t).unwrap();
        let e = s.stop_timer(t).unwrap();
        assert_eq!(e.state, "draft");
        assert_eq!(e.minutes, Some(0));
        assert!(s.add_manual_time(p, None, "owner", "2026-12-01", 0, None).is_err());
        assert!(s.add_manual_time(p, None, "owner", "not-a-date", 10, None).is_err());
        assert_eq!(s.list_time_entries(None, Some(other_client), None, None).unwrap().len(), 0);
    }

    #[test]
    fn bank_without_rate_has_no_amounts_and_expiry_needs_explicit_entry() {
        let s = Store::open_in_memory().unwrap();
        let (c, _) = seed(&s);
        let k = s.add_contract(&Contract { client_id: c, name: "b".into(), period_start: "2026-01-01".into(), ..Default::default() }, 60, "owner").unwrap();
        assert!(s.list_contracts(Some(c)).unwrap()[0].hourly_rate.is_none());
        assert!(s.bank_entry(k, "expiry", 30, "x", "owner").is_err());
        s.bank_entry(k, "expiry", -60, "contract ended", "owner").unwrap();
        assert_eq!(s.bank_balance(k, None).unwrap().balance_minutes, 0);
        assert!(s.add_contract(&Contract { client_id: c, name: "b".into(), period_start: "2026-05-01".into(), period_end: Some("2026-01-01".into()), ..Default::default() }, 60, "owner").is_err());
    }

    #[test]
    fn overage_without_a_task_can_be_put_on_a_task_and_decided() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        s.add_contract(&Contract { client_id: c, name: "b".into(), period_start: "2026-01-01".into(), ..Default::default() }, 0, "owner").unwrap();
        let e = s.add_manual_time(p, None, "owner", "2026-12-01", 60, None).unwrap();
        s.approve_time_entry(e, "owner").unwrap();
        let decided = item(&s, p, "Old", "fix");
        let e2 = s.add_manual_time(p, Some(decided), "owner", "2026-12-02", 30, None).unwrap();
        s.approve_time_entry(e2, "owner").unwrap();
        s.decide_billing(decided, "overage_billed", 30, 0, "none", "owner", None).unwrap();
        assert!(s.set_time_entry_item(e, decided, "owner").is_err(), "the old decision must not spread to these hours");
        let w = item(&s, p, "Support", "maintenance");
        assert!(s.set_time_entry_item(e, w, "intern").is_err());
        let other = s.add_project(c, "Other", "adhoc").unwrap();
        assert!(s.set_time_entry_item(e, item(&s, other, "x", "fix"), "owner").is_err(), "a task of another project");
        s.set_time_entry_item(e, w, "owner").unwrap();
        assert!(s.set_time_entry_item(e, item(&s, p, "Third", "fix"), "owner").is_err(), "only once");
        assert_eq!((s.work_item_undecided(w).unwrap(), s.work_item_undecided(decided).unwrap()), (60, 0));
        s.decide_billing(w, "overage_waived", 0, 60, "none", "owner", Some("goodwill")).unwrap();
        assert_eq!(s.work_item_undecided(w).unwrap(), 0);
        // new overage on the same task is undecided again
        let e3 = s.add_manual_time(p, Some(w), "owner", "2026-12-03", 15, None).unwrap();
        s.approve_time_entry(e3, "owner").unwrap();
        assert_eq!(s.work_item_undecided(w).unwrap(), 15);
    }

    #[test]
    fn bank_balance_compares_moments_not_text() {
        let s = Store::open_in_memory().unwrap();
        let (c, _) = seed(&s);
        let k = s.add_contract(&Contract { client_id: c, name: "b".into(), period_start: "2026-01-01".into(), ..Default::default() }, 60, "owner").unwrap();
        // the same moment written in two offsets, one second either side of the purchase
        let at = DateTime::parse_from_rfc3339(&s.ledger(k).unwrap()[0].at).unwrap().with_timezone(&chrono::FixedOffset::west_opt(11 * 3600).unwrap());
        let until = |secs| (at + chrono::Duration::seconds(secs)).to_rfc3339();
        assert_eq!(s.bank_balance(k, Some(&until(1))).unwrap().balance_minutes, 60);
        assert_eq!(s.bank_balance(k, Some(&until(-1))).unwrap().balance_minutes, 0);
    }
}
