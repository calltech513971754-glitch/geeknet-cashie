//! SQLite store with migrations, idempotent ingest, canonical request matching,
//! atomic budget reservations, managed-run state and audit log.
//!
//! Observations (raw reports from each source) are kept separate from canonical requests
//! and from aggregated billing records, so the same request seen by several sources is
//! counted once, and provider billing totals are used for reconciliation only.

use crate::model::{Observation, RunState};
use crate::pricing::{self, PriceEntry};
use crate::usage::NormalizedUsage;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("budget exceeded: {0}")]
    BudgetExceeded(String),
    #[error("kill switch is active")]
    KillSwitch,
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// What the gateway knows about a request before it is sent (used to pick applicable budgets).
#[derive(Debug, Clone, Default)]
pub struct PreflightCtx {
    pub provider: String,
    pub model: Option<String>,
    pub machine: Option<String>,
    pub project: Option<String>,
    pub account_id: Option<String>,
    pub agent: Option<String>,
}

pub(crate) const MIGRATIONS: &[&str] = &[
    // v1
    r#"
    CREATE TABLE accounts (
        id TEXT PRIMARY KEY,
        provider TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('subscription','api','admin','cli')),
        display_name TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'unverified',
        key_ref TEXT,
        key_fingerprint TEXT,
        last_check_at TEXT,
        last_check_detail TEXT,
        created_at TEXT NOT NULL
    );
    CREATE TABLE requests (
        id TEXT PRIMARY KEY,
        provider TEXT,
        provider_request_id TEXT,
        correlation_id TEXT,
        channel TEXT,
        machine TEXT,
        os_user TEXT,
        account_id TEXT,
        project TEXT,
        session_id TEXT,
        agent TEXT,
        parent_agent TEXT,
        pid INTEGER,
        model_requested TEXT,
        model_reported TEXT,
        model_displayed TEXT,
        started_at TEXT,
        ended_at TEXT,
        latency_ms INTEGER,
        status TEXT,
        input_total INTEGER,
        cache_read INTEGER,
        cache_write INTEGER,
        output_total INTEGER,
        reasoning INTEGER,
        cost_amount TEXT,
        cost_currency TEXT,
        cost_state TEXT NOT NULL DEFAULT 'unknown',
        cost_source TEXT,
        match_certainty TEXT NOT NULL,
        destination_host TEXT,
        first_seen_at TEXT NOT NULL,
        last_seen_at TEXT NOT NULL,
        observation_count INTEGER NOT NULL DEFAULT 1,
        demo INTEGER NOT NULL DEFAULT 0
    );
    CREATE UNIQUE INDEX requests_provider_req ON requests(provider, provider_request_id) WHERE provider_request_id IS NOT NULL;
    CREATE INDEX requests_time ON requests(first_seen_at);
    CREATE TABLE observations (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        source TEXT NOT NULL,
        source_event_id TEXT NOT NULL,
        request_id TEXT NOT NULL REFERENCES requests(id),
        payload TEXT NOT NULL,
        received_at TEXT NOT NULL,
        UNIQUE(source, source_event_id)
    );
    CREATE TABLE billing_records (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        provider TEXT NOT NULL,
        account_id TEXT,
        period_start TEXT NOT NULL,
        period_end TEXT NOT NULL,
        amount TEXT NOT NULL,
        currency TEXT NOT NULL,
        source TEXT NOT NULL,
        imported_at TEXT NOT NULL
    );
    CREATE UNIQUE INDEX billing_unique ON billing_records(provider, COALESCE(account_id,''), period_start, period_end, source);
    CREATE TABLE budgets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        scope_kind TEXT NOT NULL CHECK (scope_kind IN ('all','account','provider','model','machine','project','agent')),
        scope_value TEXT,
        period TEXT NOT NULL CHECK (period IN ('day','month')),
        limit_amount TEXT NOT NULL,
        currency TEXT NOT NULL DEFAULT 'USD',
        thresholds TEXT NOT NULL DEFAULT '[50,80,100]',
        hard_block INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    );
    CREATE TABLE budget_reservations (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        budget_id INTEGER NOT NULL REFERENCES budgets(id),
        request_ref TEXT NOT NULL,
        amount TEXT NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('reserved','reconciled','released')),
        created_at TEXT NOT NULL
    );
    CREATE TABLE alerts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        rule TEXT NOT NULL,
        severity TEXT NOT NULL,
        title TEXT NOT NULL,
        evidence TEXT NOT NULL,
        window_secs INTEGER,
        threshold TEXT,
        certainty TEXT,
        suggested_action TEXT,
        created_at TEXT NOT NULL,
        acknowledged INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE managed_runs (
        id TEXT PRIMARY KEY,
        label TEXT NOT NULL,
        provider TEXT,
        project TEXT,
        command TEXT NOT NULL,
        pid INTEGER,
        state TEXT NOT NULL,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE audit_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        at TEXT NOT NULL,
        actor TEXT NOT NULL,
        action TEXT NOT NULL,
        target TEXT NOT NULL,
        result TEXT NOT NULL,
        detail TEXT
    );
    CREATE TABLE price_catalog (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        provider TEXT NOT NULL,
        model_pattern TEXT NOT NULL,
        effective_from TEXT NOT NULL,
        currency TEXT NOT NULL,
        input_per_mtok TEXT,
        cache_read_per_mtok TEXT,
        cache_write_per_mtok TEXT,
        output_per_mtok TEXT,
        source TEXT NOT NULL,
        manual INTEGER NOT NULL DEFAULT 1,
        UNIQUE(provider, model_pattern, effective_from)
    );
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    "#,
    // v2: long-context price tiers (rebuild table: the unique key now includes the tier)
    r#"
    CREATE TABLE price_catalog_v2 (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        provider TEXT NOT NULL,
        model_pattern TEXT NOT NULL,
        effective_from TEXT NOT NULL,
        min_prompt_tokens INTEGER NOT NULL DEFAULT 0,
        currency TEXT NOT NULL,
        input_per_mtok TEXT,
        cache_read_per_mtok TEXT,
        cache_write_per_mtok TEXT,
        output_per_mtok TEXT,
        source TEXT NOT NULL,
        manual INTEGER NOT NULL DEFAULT 1,
        UNIQUE(provider, model_pattern, effective_from, min_prompt_tokens)
    );
    INSERT INTO price_catalog_v2(provider,model_pattern,effective_from,currency,input_per_mtok,cache_read_per_mtok,cache_write_per_mtok,output_per_mtok,source,manual)
      SELECT provider,model_pattern,effective_from,currency,input_per_mtok,cache_read_per_mtok,cache_write_per_mtok,output_per_mtok,source,manual FROM price_catalog;
    DROP TABLE price_catalog;
    ALTER TABLE price_catalog_v2 RENAME TO price_catalog;
    "#,
    // v3: project of a Claude Code session, learned from its SessionStart hook (folder name only)
    r#"
    CREATE TABLE session_projects (
        session_id TEXT PRIMARY KEY,
        project TEXT NOT NULL,
        source TEXT NOT NULL,
        first_seen_at TEXT NOT NULL,
        last_seen_at TEXT NOT NULL
    );
    CREATE INDEX IF NOT EXISTS idx_requests_session ON requests(session_id);
    "#,
    // v4: subscription plan windows (5-hour / weekly / spend limit) and session names, as reported
    // by Claude Code to its status line command; e-mail/organization labels of accounts from OTEL.
    r#"
    CREATE TABLE session_meta (
        session_id TEXT PRIMARY KEY,
        session_name TEXT,
        model TEXT,
        client_version TEXT,
        source TEXT NOT NULL,
        first_seen_at TEXT NOT NULL,
        last_seen_at TEXT NOT NULL
    );
    CREATE TABLE plan_limit_snapshots (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        provider TEXT NOT NULL,
        session_id TEXT NOT NULL,
        window TEXT NOT NULL,
        used_percentage REAL NOT NULL,
        resets_at TEXT,
        used_usd TEXT,
        limit_usd TEXT,
        observed_at TEXT NOT NULL,
        source TEXT NOT NULL
    );
    CREATE INDEX idx_plan_limit_latest ON plan_limit_snapshots(session_id, window, observed_at);
    CREATE TABLE account_labels (
        account_id TEXT PRIMARY KEY,
        email TEXT,
        organization_id TEXT,
        last_seen_at TEXT NOT NULL
    );
    "#,
    // Codex quota rows written by 0.1.9 carried the import time instead of the report time;
    // the scanner rebuilds them from Codex's files (last 8 days) with the right time.
    r#"
    DELETE FROM plan_limit_snapshots WHERE source = 'codex_session_log';
    "#,
    // Which account a quota report belongs to, when the report itself is not a real conversation
    // (Claude Code `/usage`): resolved through the sign-in e-mail.
    r#"
    CREATE TABLE plan_session_account (
        session_id TEXT PRIMARY KEY,
        email TEXT NOT NULL
    );
    "#,
    // v7: business layer (master prompt 2026-12-14): subscriptions + per-subscription power policy,
    // conversations with title provenance, clients/projects/work items with status history,
    // time entries + hour bank ledger + billing decisions, exchange rates, loop-guard alerts, reports.
    r#"
    CREATE TABLE subscriptions (
        id TEXT PRIMARY KEY,
        provider TEXT NOT NULL,
        label TEXT NOT NULL,
        account_email TEXT,
        workspace TEXT,
        plan_kind TEXT,
        plan_source TEXT NOT NULL DEFAULT 'user',
        connection_kind TEXT,
        monthly_price TEXT,
        price_currency TEXT,
        archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE subscription_links (
        subscription_id TEXT NOT NULL REFERENCES subscriptions(id),
        match_kind TEXT NOT NULL CHECK (match_kind IN ('account_id','email','api_account','config_dir')),
        match_value TEXT NOT NULL,
        created_at TEXT NOT NULL,
        PRIMARY KEY (match_kind, match_value)
    );
    CREATE TABLE subscription_power (
        subscription_id TEXT PRIMARY KEY REFERENCES subscriptions(id),
        power TEXT NOT NULL CHECK (power IN ('on','off')),
        changed_at TEXT NOT NULL,
        changed_by TEXT NOT NULL,
        reason TEXT
    );
    CREATE TABLE power_results (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        subscription_id TEXT NOT NULL,
        at TEXT NOT NULL,
        channel TEXT NOT NULL,
        target TEXT NOT NULL,
        outcome TEXT NOT NULL,
        detail TEXT
    );
    ALTER TABLE accounts ADD COLUMN key_hash TEXT;
    ALTER TABLE managed_runs ADD COLUMN subscription_id TEXT;
    ALTER TABLE managed_runs ADD COLUMN process_started_at TEXT;
    ALTER TABLE managed_runs ADD COLUMN stop_reason TEXT;
    ALTER TABLE managed_runs ADD COLUMN resume_hint TEXT;

    CREATE TABLE conversations (
        id TEXT PRIMARY KEY,
        provider TEXT,
        source_session_id TEXT NOT NULL,
        tool TEXT,
        channel TEXT,
        manual_title TEXT,
        source_title TEXT,
        first_message_title TEXT,
        project_id INTEGER,
        work_item_id INTEGER,
        open_url TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        UNIQUE (provider, source_session_id)
    );

    CREATE TABLE clients (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        kind TEXT NOT NULL DEFAULT 'client' CHECK (kind IN ('client','internal')),
        contact TEXT,
        notes TEXT,
        logo TEXT,
        archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE biz_projects (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        client_id INTEGER NOT NULL REFERENCES clients(id),
        name TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('retainer','adhoc','internal')),
        archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE project_mappings (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        project_id INTEGER NOT NULL REFERENCES biz_projects(id),
        match_kind TEXT NOT NULL CHECK (match_kind IN ('folder','repo','launcher')),
        match_value TEXT NOT NULL,
        approved_by TEXT NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (match_kind, match_value)
    );
    CREATE TABLE work_items (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        code TEXT NOT NULL UNIQUE,
        project_id INTEGER NOT NULL REFERENCES biz_projects(id),
        kind TEXT NOT NULL CHECK (kind IN ('development','change','addon','fix','maintenance','other')),
        title TEXT NOT NULL,
        request_text TEXT,
        request_source TEXT,
        received_at TEXT,
        description TEXT,
        acceptance TEXT,
        outcome TEXT,
        owner TEXT,
        priority TEXT,
        planned_hours TEXT,
        budget_amount TEXT,
        budget_currency TEXT,
        planned_start TEXT,
        actual_start TEXT,
        due_date TEXT,
        completed_at TEXT,
        owner_approved_at TEXT,
        delivered_at TEXT,
        client_approved_at TEXT,
        status TEXT NOT NULL DEFAULT 'new',
        blockers TEXT,
        blocker_owner TEXT,
        next_action TEXT,
        weight TEXT NOT NULL DEFAULT '1',
        artifact_ref TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );
    CREATE TABLE work_item_events (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        work_item_id INTEGER NOT NULL REFERENCES work_items(id),
        at TEXT NOT NULL,
        actor TEXT NOT NULL,
        event TEXT NOT NULL,
        from_status TEXT,
        to_status TEXT,
        note TEXT,
        evidence TEXT
    );
    CREATE INDEX idx_wie_item ON work_item_events(work_item_id, at);
    CREATE TABLE project_notes (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        project_id INTEGER NOT NULL REFERENCES biz_projects(id),
        day TEXT NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('note','plan','blocker','decision','delivery','test','artifact')),
        text TEXT NOT NULL,
        actor TEXT NOT NULL,
        created_at TEXT NOT NULL
    );
    CREATE TABLE time_entries (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        project_id INTEGER NOT NULL REFERENCES biz_projects(id),
        work_item_id INTEGER REFERENCES work_items(id),
        user_name TEXT NOT NULL,
        source TEXT NOT NULL CHECK (source IN ('timer','manual','correction')),
        started_at TEXT,
        ended_at TEXT,
        pause_started_at TEXT,
        paused_secs INTEGER NOT NULL DEFAULT 0,
        minutes INTEGER,
        work_date TEXT NOT NULL,
        description TEXT,
        state TEXT NOT NULL CHECK (state IN ('running','paused','draft','approved','superseded','void')),
        approved_at TEXT,
        approved_by TEXT,
        supersedes INTEGER REFERENCES time_entries(id),
        created_at TEXT NOT NULL
    );
    CREATE TABLE bank_contracts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        client_id INTEGER NOT NULL REFERENCES clients(id),
        project_id INTEGER REFERENCES biz_projects(id),
        name TEXT NOT NULL,
        period_start TEXT NOT NULL,
        period_end TEXT,
        expiry_policy TEXT NOT NULL DEFAULT 'none' CHECK (expiry_policy IN ('none','rollover','expire')),
        alert_percent INTEGER,
        overage_policy TEXT NOT NULL DEFAULT 'track' CHECK (overage_policy IN ('track','bill','ask')),
        hourly_rate TEXT,
        rate_currency TEXT,
        archived INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    );
    CREATE TABLE bank_ledger (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        contract_id INTEGER NOT NULL REFERENCES bank_contracts(id),
        kind TEXT NOT NULL CHECK (kind IN ('purchase','addition','deduction','overage','adjustment','expiry','rollover')),
        minutes INTEGER NOT NULL,
        time_entry_id INTEGER REFERENCES time_entries(id),
        at TEXT NOT NULL,
        actor TEXT NOT NULL,
        note TEXT
    );
    CREATE UNIQUE INDEX bank_once_per_entry ON bank_ledger(time_entry_id, kind) WHERE time_entry_id IS NOT NULL;
    CREATE TABLE billing_decisions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        work_item_id INTEGER NOT NULL REFERENCES work_items(id),
        decision TEXT NOT NULL CHECK (decision IN ('in_bank','overage_billed','overage_waived','partial','pending','not_billable')),
        billed_minutes INTEGER NOT NULL DEFAULT 0,
        waived_minutes INTEGER NOT NULL DEFAULT 0,
        bank_effect TEXT NOT NULL DEFAULT 'none' CHECK (bank_effect IN ('none','deduct')),
        approver TEXT NOT NULL,
        reason TEXT,
        at TEXT NOT NULL,
        superseded INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE fx_rates (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        base TEXT NOT NULL,
        quote TEXT NOT NULL,
        rate_date TEXT NOT NULL,
        rate TEXT NOT NULL,
        source TEXT NOT NULL CHECK (source IN ('boi','manual')),
        fetched_at TEXT NOT NULL,
        actor TEXT,
        note TEXT,
        UNIQUE (base, quote, rate_date, source)
    );

    CREATE TABLE guard_alerts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        run_id TEXT NOT NULL,
        subscription_id TEXT,
        reason TEXT NOT NULL,
        evidence TEXT NOT NULL,
        mode TEXT NOT NULL CHECK (mode IN ('enforce','monitor')),
        created_at TEXT NOT NULL,
        deadline_at TEXT NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('pending','continued','stop_requested','stopped','stop_failed','monitor_only','dismissed')),
        decided_at TEXT,
        decided_by TEXT,
        continue_until TEXT,
        outcome TEXT
    );
    CREATE UNIQUE INDEX guard_one_pending ON guard_alerts(run_id) WHERE state = 'pending';

    CREATE TABLE reports (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        number TEXT NOT NULL,
        version INTEGER NOT NULL,
        kind TEXT NOT NULL CHECK (kind IN ('summary','full')),
        client_id INTEGER NOT NULL REFERENCES clients(id),
        project_id INTEGER REFERENCES biz_projects(id),
        period_start TEXT NOT NULL,
        period_end TEXT NOT NULL,
        created_at TEXT NOT NULL,
        created_by TEXT NOT NULL,
        snapshot TEXT NOT NULL,
        html TEXT NOT NULL,
        pdf_path TEXT,
        note TEXT,
        UNIQUE (number, version, kind)
    );
    "#,
    // v8: one automatic timer per AI conversation (starts on the first live signal, ends after
    // idle time or by hand); assigning a project turns the measured time into a draft time entry.
    r#"
    CREATE TABLE conversation_timers (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        provider TEXT NOT NULL DEFAULT '',
        session_id TEXT NOT NULL,
        tool TEXT,
        started_at TEXT NOT NULL,
        last_activity_at TEXT NOT NULL,
        ended_at TEXT,
        state TEXT NOT NULL CHECK (state IN ('running','ended','recorded','dismissed')),
        end_reason TEXT,
        project_id INTEGER REFERENCES biz_projects(id),
        work_item_id INTEGER REFERENCES work_items(id),
        time_entry_id INTEGER REFERENCES time_entries(id),
        notified_start INTEGER NOT NULL DEFAULT 0,
        notified_end INTEGER NOT NULL DEFAULT 0,
        created_at TEXT NOT NULL
    );
    CREATE INDEX conversation_timers_session ON conversation_timers(provider, session_id, id);
    CREATE INDEX conversation_timers_state ON conversation_timers(state);
    "#,
    // v9: two measuring channels. Non-billable time is measured and recorded in the project's
    // hours like any other, but approving it never touches the hour bank.
    r#"
    ALTER TABLE conversation_timers ADD COLUMN billable INTEGER NOT NULL DEFAULT 1;
    ALTER TABLE time_entries ADD COLUMN billable INTEGER NOT NULL DEFAULT 1;
    "#,
];

pub struct Store {
    pub(crate) conn: Connection,
    /// What the database looked like after the last `sync_conversations` (writes of others, own writes).
    pub(crate) synced: std::cell::Cell<Option<(i64, i64)>>,
}

pub fn now() -> String {
    Utc::now().to_rfc3339()
}

fn dec_opt(s: Option<String>) -> Option<Decimal> {
    s.and_then(|v| Decimal::from_str(&v).ok())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "request_id", rename_all = "snake_case")]
pub enum IngestOutcome {
    Duplicate,
    New(String),
    Merged(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestRow {
    pub id: String,
    pub provider: Option<String>,
    pub provider_request_id: Option<String>,
    pub channel: Option<String>,
    pub machine: Option<String>,
    pub account_id: Option<String>,
    pub project: Option<String>,
    pub session_id: Option<String>,
    pub agent: Option<String>,
    /// For managed launches: the managed run id that started this agent.
    pub parent_agent: Option<String>,
    pub model_requested: Option<String>,
    pub model_reported: Option<String>,
    pub model_displayed: Option<String>,
    pub status: Option<String>,
    pub usage: NormalizedUsage,
    pub cost_amount: Option<String>,
    pub cost_currency: Option<String>,
    pub cost_state: String,
    pub cost_source: Option<String>,
    pub match_certainty: String,
    pub destination_host: Option<String>,
    pub first_seen_at: String,
    pub last_seen_at: String,
    pub observation_count: i64,
    pub demo: bool,
    /// Conversation name reported by Claude Code's status line (None = not known).
    #[serde(default)]
    pub session_name: Option<String>,
    /// Sign-in e-mail of the account, from Claude Code telemetry (None = not known).
    #[serde(default)]
    pub account_label: Option<String>,
    /// Name the user gave the project folder (None = show the folder name as detected).
    #[serde(default)]
    pub project_label: Option<String>,
    /// Conversation this request is shown under: its session id ("req:<id>" without one), or the
    /// conversation the user merged it into.
    #[serde(default)]
    pub group_key: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Filter {
    pub provider: Option<String>,
    pub machine: Option<String>,
    pub project: Option<String>,
    pub account_id: Option<String>,
    pub model: Option<String>,
    pub agent: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
    /// Keep only the newest N requests of each conversation (provider + session id), so one busy
    /// conversation can't push the others out of a short list. A request without a session id is
    /// its own conversation.
    #[serde(default)]
    pub per_session: Option<u32>,
    /// Only requests of these projects: the conversation's own project, else the one its folder is mapped to.
    #[serde(default)]
    pub project_ids: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderSummary {
    pub provider: String,
    pub requests: i64,
    pub cost_known: Option<String>,
    pub requests_without_cost: i64,
    pub tokens_known: Option<i64>,
    pub requests_without_tokens: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Summary {
    pub since: String,
    pub requests: i64,
    /// Sum of known costs (estimates). None when no request had a cost.
    pub cost_known: Option<String>,
    pub requests_without_cost: i64,
    pub tokens_known: Option<i64>,
    pub requests_without_tokens: i64,
    pub active_runs: i64,
    pub open_alerts: i64,
    pub by_provider: Vec<ProviderSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Budget {
    pub id: i64,
    pub name: String,
    pub scope_kind: String,
    pub scope_value: Option<String>,
    pub period: String,
    pub limit_amount: String,
    pub currency: String,
    pub thresholds: Vec<u32>,
    pub hard_block: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudgetStatus {
    pub budget: Budget,
    pub spent_known: String,
    pub reserved: String,
    pub requests_without_cost: i64,
    pub percent: Option<f64>,
    pub crossed_thresholds: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub provider: String,
    pub kind: String,
    pub display_name: String,
    pub status: String,
    pub key_ref: Option<String>,
    pub key_fingerprint: Option<String>,
    pub last_check_at: Option<String>,
    pub last_check_detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedRun {
    pub id: String,
    pub label: String,
    pub provider: Option<String>,
    pub project: Option<String>,
    pub command: String,
    pub pid: Option<i64>,
    pub state: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertRow {
    pub id: i64,
    pub rule: String,
    pub severity: String,
    pub title: String,
    pub evidence: String,
    pub window_secs: Option<i64>,
    pub threshold: Option<String>,
    pub certainty: Option<String>,
    pub suggested_action: Option<String>,
    pub created_at: String,
    pub acknowledged: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRow {
    pub id: i64,
    pub at: String,
    pub actor: String,
    pub action: String,
    pub target: String,
    pub result: String,
    pub detail: Option<String>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::backup_before_migration(&conn, path)?;
        Self::init(conn)
    }

    /// Upgrades never overwrite user data: before an existing database is migrated to a newer
    /// schema, a consistent snapshot is written next to it in `backups/`. Migrations only add.
    fn backup_before_migration(conn: &Connection, path: &Path) -> Result<Option<std::path::PathBuf>> {
        let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if current == 0 || current as usize >= MIGRATIONS.len() {
            return Ok(None); // brand-new file, or already current (or newer: refused later)
        }
        let dir = path.parent().unwrap_or(Path::new(".")).join("backups");
        std::fs::create_dir_all(&dir).map_err(|e| StoreError::Invalid(format!("backup dir: {e}")))?;
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("db");
        // unique name: two connections upgrading in the same second must not write into the same file
        let dest = dir.join(format!("{stem}-pre-migration-v{current}-{}-{}.sqlite", Utc::now().format("%Y%m%dT%H%M%SZ"), &uuid::Uuid::new_v4().simple().to_string()[..8]));
        conn.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
        Ok(Some(dest))
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    pub(crate) fn init(conn: Connection) -> Result<Self> {
        conn.busy_timeout(Duration::from_secs(5))?;
        // Every connection must really be in WAL mode: a connection left in rollback mode (the switch can fail
        // with "busy" while another connection is creating the file) reads the main file only and misses
        // committed pages in the WAL, e.g. a migration another connection just ran.
        for attempt in 0..100 {
            match conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get::<_, String>(0)) {
                Ok(m) if m.eq_ignore_ascii_case("wal") || m.eq_ignore_ascii_case("memory") => break,
                Err(e) if attempt == 99 => return Err(e.into()),
                _ if attempt == 99 => return Err(StoreError::Invalid("could not switch the database to WAL mode".into())),
                _ => std::thread::sleep(Duration::from_millis(50)),
            }
        }
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let mut s = Store { conn, synced: Default::default() };
        s.migrate()?;
        Ok(s)
    }

    pub fn schema_version(&self) -> Result<i64> {
        Ok(self.conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
    }

    fn migrate(&mut self) -> Result<()> {
        let current = self.schema_version()? as usize;
        if current > MIGRATIONS.len() {
            return Err(StoreError::Invalid(format!(
                "database schema v{current} is newer than this app (v{}); refusing to downgrade",
                MIGRATIONS.len()
            )));
        }
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(current) {
            let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
            // another connection (e.g. the collector's writer opening the same file) may have run this step
            // between our first read and taking the write lock: re-check under the lock.
            let now: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            if now as usize > i {
                tx.commit()?;
                continue;
            }
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as i64)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn integrity_ok(&self) -> Result<bool> {
        let r: String = self.conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
        Ok(r == "ok")
    }

    // ---------------------------------------------------------------- settings

    /// Per data source: how many observations were stored and when the last one arrived.
    /// Per provider and observation source: how many observations, and the newest. Used by the
    /// connection check (e.g. "the extension sees grok.com pages but no sent message was counted").
    pub fn provider_source_activity(&self, since: &str) -> Result<Vec<(Option<String>, String, i64, i64, Option<String>)>> {
        let mut st = self.conn.prepare(
            "SELECT r.provider, o.source, COUNT(*), SUM(CASE WHEN o.received_at >= ?1 THEN 1 ELSE 0 END), MAX(o.received_at)
               FROM observations o JOIN requests r ON r.id = o.request_id GROUP BY r.provider, o.source",
        )?;
        let rows = st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    pub fn source_activity(&self) -> Result<Vec<(String, i64, Option<String>)>> {
        let mut st = self.conn.prepare("SELECT source, COUNT(*), MAX(received_at) FROM observations GROUP BY source")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
        Ok(rows)
    }

    /// True when Codex's own telemetry already reported requests of this session (then the same
    /// calls read from its session file would count twice).
    pub fn session_has_source(&self, session_id: &str, source: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM observations o JOIN requests r ON r.id = o.request_id WHERE o.source = ?1 AND r.session_id = ?2 LIMIT 1", params![source, session_id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM settings WHERE key=?1", [key], |r| r.get(0)).optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])?;
        Ok(())
    }

    /// Display name for a project folder, kept apart from the detected folder name so automatic
    /// detection never overwrites it and folder mappings keep working. Empty clears it.
    pub fn set_project_alias(&self, folder: &str, name: Option<&str>, actor: &str) -> Result<()> {
        let folder = folder.trim();
        if folder.is_empty() || folder.chars().count() > 200 {
            return Err(StoreError::Invalid("folder must be 1-200 chars".into()));
        }
        let key = format!("project_alias:{folder}");
        let name = name.map(str::trim).filter(|n| !n.is_empty()).map(|n| n.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
        match name {
            Some(n) => self.set_setting(&key, &n)?,
            None => {
                self.conn.execute("DELETE FROM settings WHERE key=?1", [&key])?;
            }
        }
        self.audit(actor, "project_alias", folder, "ok", None)
    }

    /// Show the conversation `from` (a session id, or "req:<request id>") under the conversation `into`
    /// of the same provider; `None` undoes it. Only the display grouping changes, never usage.
    pub fn link_conversation(&self, provider: Option<&str>, from: &str, into: Option<&str>, actor: &str) -> Result<()> {
        let from = from.trim();
        let ok = |v: &str| !v.is_empty() && v.chars().count() <= 200;
        if !ok(from) {
            return Err(StoreError::Invalid("conversation key must be 1-200 chars".into()));
        }
        let p = provider.unwrap_or("");
        let key = |k: &str| format!("session_link:{p}|{k}");
        match into.map(str::trim) {
            Some(to) if to != from => {
                if !ok(to) {
                    return Err(StoreError::Invalid("conversation key must be 1-200 chars".into()));
                }
                // follow one existing link so groups stay flat, and move whatever was merged into `from`
                let to = self.get_setting(&key(to))?.unwrap_or_else(|| to.to_string());
                if to == from {
                    return Err(StoreError::Invalid("cannot merge a conversation into itself".into()));
                }
                self.set_setting(&key(from), &to)?;
                self.conn.execute(
                    "UPDATE settings SET value=?2 WHERE key LIKE ?3 ESCAPE '\\' AND value=?1",
                    params![from, to, format!("session\\_link:{}|%", p.replace('%', "\\%").replace('_', "\\_"))],
                )?;
            }
            _ => {
                self.conn.execute("DELETE FROM settings WHERE key=?1", [key(from)])?;
            }
        }
        self.audit(actor, "conversation_link", from, "ok", into)
    }

    pub fn kill_switch(&self) -> Result<bool> {
        Ok(self.get_setting("kill_switch")?.as_deref() == Some("on"))
    }

    pub fn set_kill_switch(&self, on: bool, actor: &str) -> Result<()> {
        self.set_setting("kill_switch", if on { "on" } else { "off" })?;
        self.audit(actor, if on { "kill_switch_on" } else { "kill_switch_off" }, "all_managed", "ok", None)
    }

    // ---------------------------------------------------------------- audit

    pub fn audit(&self, actor: &str, action: &str, target: &str, result: &str, detail: Option<&str>) -> Result<()> {
        let detail = detail.map(crate::redact::redact);
        self.conn.execute(
            "INSERT INTO audit_log(at,actor,action,target,result,detail) VALUES(?1,?2,?3,?4,?5,?6)",
            params![now(), actor, action, target, result, detail],
        )?;
        Ok(())
    }

    pub fn audit_log(&self, limit: u32) -> Result<Vec<AuditRow>> {
        let mut st = self.conn.prepare("SELECT id,at,actor,action,target,result,detail FROM audit_log ORDER BY id DESC LIMIT ?1")?;
        let rows = st.query_map([limit], |r| {
            Ok(AuditRow { id: r.get(0)?, at: r.get(1)?, actor: r.get(2)?, action: r.get(3)?, target: r.get(4)?, result: r.get(5)?, detail: r.get(6)? })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---------------------------------------------------------------- price catalog

    pub fn upsert_price(&self, p: &PriceEntry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO price_catalog(provider,model_pattern,effective_from,currency,input_per_mtok,cache_read_per_mtok,cache_write_per_mtok,output_per_mtok,source,manual,min_prompt_tokens)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
             ON CONFLICT(provider,model_pattern,effective_from,min_prompt_tokens) DO UPDATE SET currency=excluded.currency,input_per_mtok=excluded.input_per_mtok,
               cache_read_per_mtok=excluded.cache_read_per_mtok,cache_write_per_mtok=excluded.cache_write_per_mtok,output_per_mtok=excluded.output_per_mtok,
               source=excluded.source,manual=excluded.manual",
            params![
                p.provider,
                p.model_pattern,
                p.effective_from.to_string(),
                p.currency,
                p.input_per_mtok.map(|d| d.to_string()),
                p.cache_read_per_mtok.map(|d| d.to_string()),
                p.cache_write_per_mtok.map(|d| d.to_string()),
                p.output_per_mtok.map(|d| d.to_string()),
                p.source,
                p.manual as i64,
                p.min_prompt_tokens as i64
            ],
        )?;
        Ok(())
    }

    /// Insert the bundled, dated official price list. Never overwrites an existing row
    /// (so a user's manual correction for the same model/date/tier is kept). Returns rows added.
    /// When the list changed, estimates made from the old list are worked out again.
    pub fn seed_prices(&self) -> Result<usize> {
        let mut n = 0;
        let mut gone = 0;
        for pattern in crate::price_seed::RETIRED {
            gone += self.conn.execute("DELETE FROM price_catalog WHERE manual=0 AND provider='anthropic' AND model_pattern=?1", [pattern])?;
        }
        for p in crate::price_seed::seed() {
            n += self.conn.execute(
                "INSERT OR IGNORE INTO price_catalog(provider,model_pattern,effective_from,currency,input_per_mtok,cache_read_per_mtok,cache_write_per_mtok,output_per_mtok,source,manual,min_prompt_tokens)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,0,?10)",
                params![
                    p.provider,
                    p.model_pattern,
                    p.effective_from.to_string(),
                    p.currency,
                    p.input_per_mtok.map(|d| d.to_string()),
                    p.cache_read_per_mtok.map(|d| d.to_string()),
                    p.cache_write_per_mtok.map(|d| d.to_string()),
                    p.output_per_mtok.map(|d| d.to_string()),
                    p.source,
                    p.min_prompt_tokens as i64
                ],
            )?;
        }
        if gone > 0 {
            self.reprice_estimates()?;
        }
        Ok(n)
    }

    /// Recompute every cost that came from the bundled/edited price list, with the list as it is now.
    /// Costs reported by the tool itself (`source:`) are never touched. Issued reports keep their numbers.
    fn reprice_estimates(&self) -> Result<usize> {
        let catalog = self.price_catalog()?;
        let tx = self.conn.unchecked_transaction()?;
        let mut changed = 0;
        {
            let mut st = tx.prepare(
                "SELECT id,provider,COALESCE(model_reported,model_requested),first_seen_at,input_total,cache_read,cache_write,output_total,reasoning,cost_amount
                   FROM requests WHERE cost_state='estimate' AND cost_source LIKE 'catalog:%'",
            )?;
            type Row = (String, Option<String>, Option<String>, String, NormalizedUsage, Option<String>);
            let rows: Vec<Row> = st
                .query_map([], |r| {
                    let g = |i: usize| -> rusqlite::Result<Option<u64>> { Ok(r.get::<_, Option<i64>>(i)?.map(|v| v as u64)) };
                    let usage = NormalizedUsage { input_total: g(4)?, cache_read: g(5)?, cache_write: g(6)?, output_total: g(7)?, reasoning: g(8)? };
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, usage, r.get(9)?))
                })?
                .collect::<std::result::Result<_, _>>()?;
            for (id, provider, model, at, usage, old) in rows {
                let Some(day) = DateTime::parse_from_rfc3339(&at).ok().map(|d| d.with_timezone(&Utc).date_naive()) else { continue };
                let new = provider.as_deref().and_then(|p| pricing::estimate(&catalog, p, model.as_deref(), day, &usage).ok());
                if new.as_ref().map(|e| e.amount) == dec_opt(old) {
                    continue;
                }
                match new {
                    Some(e) => tx.execute(
                        "UPDATE requests SET cost_amount=?2, cost_currency=?3, cost_source=?4 WHERE id=?1",
                        params![id, e.amount.to_string(), e.currency, format!("catalog:{}@{}", e.price_source, e.price_effective_from)],
                    )?,
                    None => tx.execute("UPDATE requests SET cost_amount=NULL, cost_currency=NULL, cost_state='unknown', cost_source=NULL WHERE id=?1", [&id])?,
                };
                changed += 1;
            }
        }
        tx.commit()?;
        if changed > 0 {
            self.audit("system", "reprice_estimates", "requests", "ok", Some(&changed.to_string()))?;
        }
        Ok(changed)
    }

    pub fn price_catalog(&self) -> Result<Vec<PriceEntry>> {
        let mut st = self.conn.prepare(
            "SELECT provider,model_pattern,effective_from,currency,input_per_mtok,cache_read_per_mtok,cache_write_per_mtok,output_per_mtok,source,manual,min_prompt_tokens FROM price_catalog",
        )?;
        let rows = st.query_map([], |r| {
            let d: String = r.get(2)?;
            Ok(PriceEntry {
                provider: r.get(0)?,
                model_pattern: r.get(1)?,
                effective_from: NaiveDate::parse_from_str(&d, "%Y-%m-%d").unwrap_or(NaiveDate::MIN),
                currency: r.get(3)?,
                input_per_mtok: dec_opt(r.get(4)?),
                cache_read_per_mtok: dec_opt(r.get(5)?),
                cache_write_per_mtok: dec_opt(r.get(6)?),
                output_per_mtok: dec_opt(r.get(7)?),
                source: r.get(8)?,
                manual: r.get::<_, i64>(9)? != 0,
                min_prompt_tokens: r.get::<_, i64>(10)?.max(0) as u64,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---------------------------------------------------------------- ingest

    /// Idempotent ingest. Replays of the same (source, source_event_id) never change totals.
    /// Observations are attached to an existing canonical request only by provider request id
    /// or explicit correlation id; otherwise a new request is created (no guessing merges).
    pub fn ingest(&mut self, obs: &Observation) -> Result<IngestOutcome> {
        if obs.source.is_empty() || obs.source_event_id.is_empty() {
            return Err(StoreError::Invalid("source and source_event_id are required".into()));
        }
        let catalog = self.price_catalog()?;
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let dup: Option<i64> = tx
            .query_row("SELECT id FROM observations WHERE source=?1 AND source_event_id=?2", params![obs.source, obs.source_event_id], |r| r.get(0))
            .optional()?;
        if let Some(obs_id) = dup {
            // a replay may now know the account (a reader learned to read it): fill it in, nothing else
            if let Some(acc) = &obs.account_id {
                tx.execute(
                    "UPDATE requests SET account_id=?1 WHERE account_id IS NULL AND id=(SELECT request_id FROM observations WHERE id=?2)",
                    params![acc, obs_id],
                )?;
                tx.commit()?;
            }
            return Ok(IngestOutcome::Duplicate);
        }

        let existing: Option<String> = match (&obs.provider, &obs.provider_request_id, &obs.correlation_id) {
            (Some(p), Some(rid), _) => tx.query_row("SELECT id FROM requests WHERE provider=?1 AND provider_request_id=?2", params![p, rid], |r| r.get(0)).optional()?,
            (_, _, Some(cid)) => tx.query_row("SELECT id FROM requests WHERE correlation_id=?1", params![cid], |r| r.get(0)).optional()?,
            _ => None,
        };
        let ts = now();
        let at_date = obs
            .event_time
            .as_deref()
            .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
            .map(|d| d.date_naive())
            .unwrap_or_else(|| Utc::now().date_naive());

        let outcome = if let Some(id) = existing {
            // merge
            let (prev_usage, prev_model_rep, prev_cost_src, prev_cost): (NormalizedUsage, Option<String>, Option<String>, Option<String>) = tx.query_row(
                "SELECT input_total,cache_read,cache_write,output_total,reasoning,model_reported,cost_source,cost_amount FROM requests WHERE id=?1",
                [&id],
                |r| {
                    Ok((
                        NormalizedUsage {
                            input_total: r.get::<_, Option<i64>>(0)?.map(|v| v as u64),
                            cache_read: r.get::<_, Option<i64>>(1)?.map(|v| v as u64),
                            cache_write: r.get::<_, Option<i64>>(2)?.map(|v| v as u64),
                            output_total: r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
                            reasoning: r.get::<_, Option<i64>>(4)?.map(|v| v as u64),
                        },
                        r.get(5)?,
                        r.get(6)?,
                        r.get(7)?,
                    ))
                },
            )?;
            let usage = prev_usage.merge_max(&obs.usage);
            let model_rep = prev_model_rep.or(obs.model_reported.clone());
            let (cost, cur, state, src) = compute_cost(&catalog, obs, model_rep.as_deref(), at_date, &usage, prev_cost_src, prev_cost);
            tx.execute(
                "UPDATE requests SET
                   correlation_id=COALESCE(correlation_id,?2), channel=COALESCE(channel,?3), machine=COALESCE(machine,?4), account_id=COALESCE(account_id,?5),
                   project=COALESCE(project,?6), session_id=COALESCE(session_id,?7), agent=COALESCE(agent,?8), model_requested=COALESCE(model_requested,?9),
                   model_reported=?10, model_displayed=COALESCE(model_displayed,?11), status=COALESCE(?12,status), latency_ms=COALESCE(latency_ms,?13),
                   input_total=?14, cache_read=?15, cache_write=?16, output_total=?17, reasoning=?18,
                   cost_amount=?19, cost_currency=?20, cost_state=?21, cost_source=?22, destination_host=COALESCE(destination_host,?23),
                   last_seen_at=MAX(last_seen_at,?24), observation_count=observation_count+1, ended_at=COALESCE(?25,ended_at)
                 WHERE id=?1",
                params![
                    id,
                    obs.correlation_id,
                    obs.channel,
                    obs.machine,
                    obs.account_id,
                    obs.project,
                    obs.session_id,
                    obs.agent,
                    obs.model_requested,
                    model_rep,
                    obs.model_displayed,
                    obs.status,
                    obs.latency_ms.map(|v| v as i64),
                    usage.input_total.map(|v| v as i64),
                    usage.cache_read.map(|v| v as i64),
                    usage.cache_write.map(|v| v as i64),
                    usage.output_total.map(|v| v as i64),
                    usage.reasoning.map(|v| v as i64),
                    cost,
                    cur,
                    state,
                    src,
                    obs.destination_host,
                    // when it happened (a late re-read of an old event must not look like live activity)
                    obs.event_time.clone().filter(|t| t.as_str() <= ts.as_str()).unwrap_or_else(|| ts.clone()),
                    obs.ended_at
                ],
            )?;
            IngestOutcome::Merged(id)
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            let certainty = if obs.provider_request_id.is_some() || obs.correlation_id.is_some() { "exact" } else { "unmatched" };
            let (cost, cur, state, src) = compute_cost(&catalog, obs, obs.model_reported.as_deref().or(obs.model_requested.as_deref()), at_date, &obs.usage, None, None);
            tx.execute(
                "INSERT INTO requests(id,provider,provider_request_id,correlation_id,channel,machine,os_user,account_id,project,session_id,agent,parent_agent,pid,
                   model_requested,model_reported,model_displayed,started_at,ended_at,latency_ms,status,input_total,cache_read,cache_write,output_total,reasoning,
                   cost_amount,cost_currency,cost_state,cost_source,match_certainty,destination_host,first_seen_at,last_seen_at,demo)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24,?25,?26,?27,?28,?29,?30,?31,?32,?32,?33)",
                params![
                    id,
                    obs.provider,
                    obs.provider_request_id,
                    obs.correlation_id,
                    obs.channel,
                    obs.machine,
                    obs.os_user,
                    obs.account_id,
                    obs.project,
                    obs.session_id,
                    obs.agent,
                    obs.parent_agent,
                    obs.pid,
                    obs.model_requested,
                    obs.model_reported,
                    obs.model_displayed,
                    obs.started_at,
                    obs.ended_at,
                    obs.latency_ms.map(|v| v as i64),
                    obs.status,
                    obs.usage.input_total.map(|v| v as i64),
                    obs.usage.cache_read.map(|v| v as i64),
                    obs.usage.cache_write.map(|v| v as i64),
                    obs.usage.output_total.map(|v| v as i64),
                    obs.usage.reasoning.map(|v| v as i64),
                    cost,
                    cur,
                    state,
                    src,
                    certainty,
                    obs.destination_host,
                    obs.event_time.clone().unwrap_or_else(|| ts.clone()),
                    obs.demo as i64
                ],
            )?;
            IngestOutcome::New(id)
        };
        let rid = match &outcome {
            IngestOutcome::New(i) | IngestOutcome::Merged(i) => i.clone(),
            IngestOutcome::Duplicate => unreachable!(),
        };
        // A request without its own project inherits the project its session was started in.
        tx.execute(
            "UPDATE requests SET project=(SELECT sp.project FROM session_projects sp WHERE sp.session_id=requests.session_id)
             WHERE id=?1 AND project IS NULL AND session_id IS NOT NULL",
            [&rid],
        )?;
        let mut payload = serde_json::to_value(obs)?;
        if let Some(o) = payload.as_object_mut() {
            o.remove("raw_usage");
        }
        tx.execute(
            "INSERT INTO observations(source,source_event_id,request_id,payload,received_at) VALUES(?1,?2,?3,?4,?5)",
            params![obs.source, obs.source_event_id, rid, crate::redact::redact(&payload.to_string()), ts],
        )?;
        tx.commit()?;
        Ok(outcome)
    }

    /// Remember which project a session runs in and back-fill its requests that have no project yet.
    /// Returns how many requests were updated.
    pub fn set_session_project(&self, session_id: &str, project: &str, source: &str) -> Result<usize> {
        let (sid, proj) = (session_id.trim(), project.trim());
        if sid.is_empty() || proj.is_empty() || sid.len() > 200 || proj.len() > 200 {
            return Err(StoreError::Invalid("session_id and project must be 1-200 chars".into()));
        }
        let t = now();
        self.conn.execute(
            "INSERT INTO session_projects(session_id,project,source,first_seen_at,last_seen_at) VALUES(?1,?2,?3,?4,?4)
             ON CONFLICT(session_id) DO UPDATE SET project=excluded.project, source=excluded.source, last_seen_at=excluded.last_seen_at",
            params![sid, proj, source, t],
        )?;
        Ok(self.conn.execute("UPDATE requests SET project=?2 WHERE session_id=?1 AND project IS NULL", params![sid, proj])?)
    }

    pub fn session_project(&self, session_id: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT project FROM session_projects WHERE session_id=?1", [session_id], |r| r.get(0)).optional()?)
    }

    pub fn observation_count(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM observations", [], |r| r.get(0))?)
    }

    pub fn import_billing(&self, provider: &str, account_id: Option<&str>, start: &str, end: &str, amount: Decimal, currency: &str, source: &str) -> Result<bool> {
        let n = self.conn.execute(
            "INSERT OR IGNORE INTO billing_records(provider,account_id,period_start,period_end,amount,currency,source,imported_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![provider, account_id, start, end, amount.to_string(), currency, source, now()],
        )?;
        Ok(n > 0)
    }

    /// Insert or refresh a provider-reported total (today's bucket grows during the day, so a
    /// re-import replaces the earlier value for the same provider/account/period/source).
    pub fn upsert_billing(&mut self, provider: &str, account_id: Option<&str>, start: &str, end: &str, amount: Decimal, currency: &str, source: &str) -> Result<()> {
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM billing_records WHERE provider=?1 AND COALESCE(account_id,'')=COALESCE(?2,'') AND period_start=?3 AND period_end=?4 AND source=?5",
            params![provider, account_id, start, end, source],
        )?;
        tx.execute(
            "INSERT INTO billing_records(provider,account_id,period_start,period_end,amount,currency,source,imported_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            params![provider, account_id, start, end, amount.to_string(), currency, source, now()],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Every imported period since `since` (RFC 3339) with the matching per-request estimate beside it.
    pub fn billing_overview(&self, since: &str) -> Result<Vec<serde_json::Value>> {
        let mut st = self.conn.prepare(
            "SELECT provider, account_id, period_start, period_end, amount, currency, source, imported_at FROM billing_records
             WHERE period_start >= ?1 ORDER BY period_start DESC, provider",
        )?;
        let rows: Vec<(String, Option<String>, String, String, String, String, String, String)> = st
            .query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)))?
            .collect::<std::result::Result<_, _>>()?;
        let mut out = vec![];
        for (provider, account, start, end, amount, currency, source, imported) in rows {
            let rec = self.reconcile(&provider, &start, &end)?;
            out.push(serde_json::json!({
                "provider": provider, "account_id": account, "period_start": start, "period_end": end,
                "billed": amount, "currency": currency, "source": source, "imported_at": imported,
                "estimated_from_requests": rec["estimated_from_requests"], "requests_without_cost": rec["requests_without_cost"],
            }));
        }
        Ok(out)
    }

    /// Reconciliation: provider-reported total vs. sum of per-request estimates for a period.
    /// The two are compared, never added together.
    pub fn reconcile(&self, provider: &str, start: &str, end: &str) -> Result<serde_json::Value> {
        let billed: Option<String> = self
            .conn
            .query_row(
                "SELECT amount FROM billing_records WHERE provider=?1 AND period_start=?2 AND period_end=?3 ORDER BY imported_at DESC LIMIT 1",
                params![provider, start, end],
                |r| r.get(0),
            )
            .optional()?;
        let mut st = self.conn.prepare("SELECT cost_amount FROM requests WHERE provider=?1 AND first_seen_at>=?2 AND first_seen_at<?3")?;
        let mut sum = Decimal::ZERO;
        let mut missing = 0i64;
        for c in st.query_map(params![provider, start, end], |r| r.get::<_, Option<String>>(0))? {
            match dec_opt(c?) {
                Some(d) => sum += d,
                None => missing += 1,
            }
        }
        Ok(serde_json::json!({
            "provider": provider,
            "billed": billed,
            "estimated_from_requests": sum.to_string(),
            "requests_without_cost": missing,
            "difference": billed.as_deref().and_then(|b| Decimal::from_str(b).ok()).map(|b| (b - sum).to_string()),
        }))
    }

    // ---------------------------------------------------------------- queries

    /// Every request the filter matches (an export must not stop at one page).
    pub fn list_all_requests(&self, f: &Filter) -> Result<Vec<RequestRow>> {
        const PAGE: u32 = 1000;
        let mut all = vec![];
        loop {
            let page = self.list_requests(&Filter { limit: Some(PAGE), offset: Some(all.len() as u32), ..f.clone() })?;
            let last = page.len() < PAGE as usize;
            all.extend(page);
            if last {
                return Ok(all);
            }
        }
    }

    pub fn list_requests(&self, f: &Filter) -> Result<Vec<RequestRow>> {
        let mut sql = String::from(
            "SELECT id,provider,provider_request_id,channel,machine,account_id,project,session_id,agent,model_requested,model_reported,model_displayed,status,
                    input_total,cache_read,cache_write,output_total,reasoning,cost_amount,cost_currency,cost_state,cost_source,match_certainty,destination_host,
                    first_seen_at,last_seen_at,observation_count,demo,parent_agent,
                    COALESCE((SELECT COALESCE(NULLIF(trim(c.manual_title),''), NULLIF(trim(c.source_title),''), NULLIF(trim(c.first_message_title),''))
                                FROM conversations c WHERE c.source_session_id = COALESCE(requests.session_id, 'req:' || requests.id) AND c.provider IS requests.provider),
                             (SELECT NULLIF(trim(session_name),'') FROM session_meta m WHERE m.session_id = requests.session_id)),
                    (SELECT email FROM account_labels a WHERE a.account_id = requests.account_id),
                    (SELECT NULLIF(trim(value),'') FROM settings st WHERE st.key = 'project_alias:' || requests.project),
                    COALESCE((SELECT value FROM settings st WHERE st.key = 'session_link:' || COALESCE(requests.provider,'') || '|' || COALESCE(requests.session_id, 'req:' || requests.id)),
                             COALESCE(requests.session_id, 'req:' || requests.id))
               FROM requests WHERE status IS NOT 'observed'",
        );
        let mut args: Vec<String> = vec![];
        let mut push = |cond: &str, v: &Option<String>| {
            if let Some(v) = v {
                args.push(v.clone());
                sql.push_str(&format!(" AND {cond} ?{}", args.len()));
            }
        };
        push("provider =", &f.provider);
        push("machine =", &f.machine);
        push("project =", &f.project);
        push("account_id =", &f.account_id);
        push("COALESCE(model_reported, model_requested, model_displayed) =", &f.model);
        push("agent =", &f.agent);
        push("first_seen_at >=", &f.since);
        push("first_seen_at <", &f.until);
        if !f.project_ids.is_empty() {
            // the same rule as `projectsum::Belongs`, choices by hand included
            const CONV: &str = "FROM conversations c WHERE c.source_session_id=requests.session_id AND c.provider IS requests.provider";
            let project = format!("COALESCE((SELECT c.project_id {CONV}), (SELECT m.project_id FROM project_mappings m WHERE m.match_kind='folder' AND m.match_value=requests.project))");
            let rules: Vec<_> = self.all_project_rules()?.into_iter().filter(|(p, _)| f.project_ids.contains(p)).collect();
            let mut any = vec![format!("{project} IN ({})", f.project_ids.iter().filter(|p| !rules.iter().any(|r| r.0 == **p)).map(i64::to_string).collect::<Vec<_>>().join(","))];
            for (p, r) in rules {
                args.push(serde_json::to_string(&r.exclude)?);
                any.push(format!("({project}={p} AND NOT EXISTS(SELECT 1 {CONV} AND c.id IN (SELECT value FROM json_each(?{}))))", args.len()));
                args.push(serde_json::to_string(&r.include)?);
                any.push(format!("(SELECT c.id {CONV}) IN (SELECT value FROM json_each(?{}))", args.len()));
            }
            sql.push_str(&format!(" AND ({})", any.join(" OR ")));
        }
        if let Some(n) = f.per_session {
            sql.push_str(&format!(
                " AND id IN (SELECT id FROM (SELECT id, ROW_NUMBER() OVER (PARTITION BY provider, COALESCE(session_id, 'req:' || id) ORDER BY first_seen_at DESC, id DESC) AS rn
                               FROM requests WHERE status IS NOT 'observed') WHERE rn <= {})",
                n.clamp(1, 1000)
            ));
        }
        sql.push_str(&format!(" ORDER BY first_seen_at DESC, id DESC LIMIT {} OFFSET {}", f.limit.unwrap_or(200).min(1000), f.offset.unwrap_or(0)));
        let mut st = self.conn.prepare(&sql)?;
        let rows = st.query_map(rusqlite::params_from_iter(args.iter()), |r| {
            let g = |i: usize| -> rusqlite::Result<Option<u64>> { Ok(r.get::<_, Option<i64>>(i)?.map(|v| v as u64)) };
            Ok(RequestRow {
                id: r.get(0)?,
                provider: r.get(1)?,
                provider_request_id: r.get(2)?,
                channel: r.get(3)?,
                machine: r.get(4)?,
                account_id: r.get(5)?,
                project: r.get(6)?,
                session_id: r.get(7)?,
                agent: r.get(8)?,
                model_requested: r.get(9)?,
                model_reported: r.get(10)?,
                model_displayed: r.get(11)?,
                status: r.get(12)?,
                usage: NormalizedUsage { input_total: g(13)?, cache_read: g(14)?, cache_write: g(15)?, output_total: g(16)?, reasoning: g(17)? },
                cost_amount: r.get(18)?,
                cost_currency: r.get(19)?,
                cost_state: r.get(20)?,
                cost_source: r.get(21)?,
                match_certainty: r.get(22)?,
                destination_host: r.get(23)?,
                first_seen_at: r.get(24)?,
                last_seen_at: r.get(25)?,
                observation_count: r.get(26)?,
                demo: r.get::<_, i64>(27)? != 0,
                parent_agent: r.get(28)?,
                session_name: r.get(29)?,
                account_label: r.get(30)?,
                project_label: r.get(31)?,
                group_key: r.get(32)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Dashboard summary. Reading it never creates or counts anything.
    pub fn summary(&self, since: &str) -> Result<Summary> {
        let mut by: std::collections::BTreeMap<String, ProviderSummary> = Default::default();
        let mut st = self.conn.prepare("SELECT COALESCE(provider,'unknown'), cost_amount, input_total, output_total FROM requests WHERE first_seen_at >= ?1 AND status IS NOT 'observed'")?;
        let mut total = Summary { since: since.into(), ..Default::default() };
        let mut cost_sum: Option<Decimal> = None;
        let mut tok_sum: Option<i64> = None;
        let mut pcost: std::collections::HashMap<String, Option<Decimal>> = Default::default();
        let mut ptok: std::collections::HashMap<String, Option<i64>> = Default::default();
        for row in st.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<i64>>(2)?, r.get::<_, Option<i64>>(3)?)))? {
            let (p, c, i, o) = row?;
            let e = by.entry(p.clone()).or_insert_with(|| ProviderSummary { provider: p.clone(), ..Default::default() });
            e.requests += 1;
            total.requests += 1;
            match dec_opt(c) {
                Some(d) => {
                    cost_sum = Some(cost_sum.unwrap_or_default() + d);
                    let pc = pcost.entry(p.clone()).or_default();
                    *pc = Some(pc.unwrap_or_default() + d);
                }
                None => {
                    e.requests_without_cost += 1;
                    total.requests_without_cost += 1;
                }
            }
            match (i, o) {
                (Some(i), Some(o)) => {
                    tok_sum = Some(tok_sum.unwrap_or(0) + i + o);
                    let pt = ptok.entry(p.clone()).or_default();
                    *pt = Some(pt.unwrap_or(0) + i + o);
                }
                _ => {
                    e.requests_without_tokens += 1;
                    total.requests_without_tokens += 1;
                }
            }
        }
        for (p, e) in by.iter_mut() {
            e.cost_known = pcost.get(p).copied().flatten().map(|d| d.round_dp(4).to_string());
            e.tokens_known = ptok.get(p).copied().flatten();
        }
        total.cost_known = cost_sum.map(|d| d.round_dp(4).to_string());
        total.tokens_known = tok_sum;
        total.by_provider = by.into_values().collect();
        total.active_runs = self.conn.query_row("SELECT COUNT(*) FROM managed_runs WHERE state IN ('running','stop_requested')", [], |r| r.get(0))?;
        total.open_alerts = self.conn.query_row("SELECT COUNT(*) FROM alerts WHERE acknowledged=0", [], |r| r.get(0))?;
        Ok(total)
    }

    // ---------------------------------------------------------------- accounts

    pub fn add_account(&self, provider: &str, kind: &str, display_name: &str) -> Result<Account> {
        if crate::model::Provider::parse(provider).is_none() {
            return Err(StoreError::Invalid(format!("unknown provider {provider}")));
        }
        let name = display_name.trim();
        if name.is_empty() {
            return Err(StoreError::Invalid("display name required".into()));
        }
        let id = uuid::Uuid::new_v4().to_string();
        self.conn.execute(
            "INSERT INTO accounts(id,provider,kind,display_name,status,created_at) VALUES(?1,?2,?3,?4,'unverified',?5)",
            params![id, provider, kind, name, now()],
        )?;
        self.audit("user", "account_add", &id, "ok", Some(&format!("{provider}/{kind}")))?;
        self.get_account(&id)?.ok_or_else(|| StoreError::Invalid("account vanished".into()))
    }

    pub fn get_account(&self, id: &str) -> Result<Option<Account>> {
        Ok(self
            .conn
            .query_row("SELECT id,provider,kind,display_name,status,key_ref,key_fingerprint,last_check_at,last_check_detail FROM accounts WHERE id=?1", [id], row_account)
            .optional()?)
    }

    pub fn list_accounts(&self) -> Result<Vec<Account>> {
        let mut st = self.conn.prepare("SELECT id,provider,kind,display_name,status,key_ref,key_fingerprint,last_check_at,last_check_detail FROM accounts ORDER BY provider, display_name")?;
        let rows = st.query_map([], row_account)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_account_key_ref(&self, id: &str, key_ref: Option<&str>, fingerprint: Option<&str>) -> Result<()> {
        self.conn.execute("UPDATE accounts SET key_ref=?2, key_fingerprint=?3, status='unverified' WHERE id=?1", params![id, key_ref, fingerprint])?;
        Ok(())
    }

    /// Only a real check may set `connected`.
    pub fn set_account_status(&self, id: &str, status: &str, detail: &str) -> Result<()> {
        const OK: &[&str] = &["unverified", "connected", "disconnected", "missing_permission", "delayed", "reauth_required", "error"];
        if !OK.contains(&status) {
            return Err(StoreError::Invalid(format!("bad status {status}")));
        }
        self.conn.execute(
            "UPDATE accounts SET status=?2, last_check_at=?3, last_check_detail=?4 WHERE id=?1",
            params![id, status, now(), crate::redact::redact(detail)],
        )?;
        Ok(())
    }

    pub fn delete_account(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM accounts WHERE id=?1", [id])?;
        self.audit("user", "account_delete", id, "ok", None)
    }

    // ---------------------------------------------------------------- budgets

    pub fn add_budget(&self, b: &Budget) -> Result<i64> {
        Decimal::from_str(&b.limit_amount).map_err(|_| StoreError::Invalid("limit must be a decimal".into()))?;
        self.conn.execute(
            "INSERT INTO budgets(name,scope_kind,scope_value,period,limit_amount,currency,thresholds,hard_block,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![b.name, b.scope_kind, b.scope_value, b.period, b.limit_amount, b.currency, serde_json::to_string(&b.thresholds)?, b.hard_block as i64, now()],
        )?;
        let id = self.conn.last_insert_rowid();
        self.audit("user", "budget_add", &id.to_string(), "ok", Some(&b.name))?;
        Ok(id)
    }

    pub fn list_budgets(&self) -> Result<Vec<Budget>> {
        let mut st = self.conn.prepare("SELECT id,name,scope_kind,scope_value,period,limit_amount,currency,thresholds,hard_block FROM budgets ORDER BY id")?;
        let rows = st.query_map([], |r| {
            let th: String = r.get(7)?;
            Ok(Budget {
                id: r.get(0)?,
                name: r.get(1)?,
                scope_kind: r.get(2)?,
                scope_value: r.get(3)?,
                period: r.get(4)?,
                limit_amount: r.get(5)?,
                currency: r.get(6)?,
                thresholds: serde_json::from_str(&th).unwrap_or_default(),
                hard_block: r.get::<_, i64>(8)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn delete_budget(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM budget_reservations WHERE budget_id=?1", [id])?;
        self.conn.execute("DELETE FROM budgets WHERE id=?1", [id])?;
        self.audit("user", "budget_delete", &id.to_string(), "ok", None)
    }

    fn period_start(period: &str, at: DateTime<Utc>) -> String {
        let d = at.date_naive();
        let start = if period == "month" { NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap() } else { d };
        format!("{}T00:00:00+00:00", start)
    }

    fn spent_in(conn: &Connection, b: &Budget, since: &str) -> Result<(Decimal, i64)> {
        let col = match b.scope_kind.as_str() {
            "all" => None,
            "account" => Some("account_id"),
            "provider" => Some("provider"),
            "model" => Some("COALESCE(model_reported, model_requested)"),
            "machine" => Some("machine"),
            "project" => Some("project"),
            "agent" => Some("agent"),
            other => return Err(StoreError::Invalid(format!("scope {other}"))),
        };
        let sql = match col {
            None => "SELECT cost_amount, cost_currency FROM requests WHERE first_seen_at >= ?1".to_string(),
            // the provider often answers with a dated id (gpt-x -> gpt-x-2026-11-01): the budget is on either name
            Some(_) if b.scope_kind == "model" => "SELECT cost_amount, cost_currency FROM requests WHERE first_seen_at >= ?1 AND (model_requested = ?2 OR model_reported = ?2)".to_string(),
            Some(c) => format!("SELECT cost_amount, cost_currency FROM requests WHERE first_seen_at >= ?1 AND {c} = ?2"),
        };
        let mut st = conn.prepare(&sql)?;
        let mut sum = Decimal::ZERO;
        let mut missing = 0;
        let map = |r: &rusqlite::Row| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, Option<String>>(1)?));
        let rows: Vec<_> = match col {
            None => st.query_map([since], map)?.collect::<std::result::Result<_, _>>()?,
            Some(_) => st.query_map(params![since, b.scope_value.clone().unwrap_or_default()], map)?.collect::<std::result::Result<_, _>>()?,
        };
        for (amt, cur) in rows {
            match (dec_opt(amt), cur) {
                // never mix currencies without conversion
                (Some(d), Some(c)) if c == b.currency => sum += d,
                _ => missing += 1,
            }
        }
        Ok((sum, missing))
    }

    fn reserved_for(conn: &Connection, budget_id: i64) -> Result<Decimal> {
        let mut st = conn.prepare("SELECT amount FROM budget_reservations WHERE budget_id=?1 AND state='reserved'")?;
        let mut sum = Decimal::ZERO;
        for a in st.query_map([budget_id], |r| r.get::<_, String>(0))? {
            sum += Decimal::from_str(&a?).unwrap_or_default();
        }
        Ok(sum)
    }

    pub fn budget_status(&self) -> Result<Vec<BudgetStatus>> {
        let mut out = vec![];
        for b in self.list_budgets()? {
            let since = Self::period_start(&b.period, Utc::now());
            let (spent, missing) = Self::spent_in(&self.conn, &b, &since)?;
            let reserved = Self::reserved_for(&self.conn, b.id)?;
            let limit = Decimal::from_str(&b.limit_amount).unwrap_or_default();
            let pct = if limit > Decimal::ZERO { Some(((spent + reserved) / limit * Decimal::from(100)).round_dp(1).to_string().parse::<f64>().unwrap_or(0.0)) } else { None };
            let crossed = b.thresholds.iter().copied().filter(|t| pct.map(|p| p >= *t as f64).unwrap_or(false)).collect();
            out.push(BudgetStatus { budget: b, spent_known: spent.to_string(), reserved: reserved.to_string(), requests_without_cost: missing, percent: pct, crossed_thresholds: crossed });
        }
        Ok(out)
    }

    /// Atomic pre-flight reservation for requests that pass through managed control.
    /// Uses an IMMEDIATE transaction so concurrent reservations serialize on the write lock.
    pub fn reserve(&mut self, budget_id: i64, request_ref: &str, amount: Decimal) -> Result<i64> {
        if self.kill_switch()? {
            return Err(StoreError::KillSwitch);
        }
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let b = {
            let mut st = tx.prepare("SELECT id,name,scope_kind,scope_value,period,limit_amount,currency,thresholds,hard_block FROM budgets WHERE id=?1")?;
            st.query_row([budget_id], |r| {
                Ok(Budget {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    scope_kind: r.get(2)?,
                    scope_value: r.get(3)?,
                    period: r.get(4)?,
                    limit_amount: r.get(5)?,
                    currency: r.get(6)?,
                    thresholds: vec![],
                    hard_block: r.get::<_, i64>(8)? != 0,
                })
            })?
        };
        let since = Self::period_start(&b.period, Utc::now());
        let (spent, _) = Self::spent_in(&tx, &b, &since)?;
        let reserved = Self::reserved_for(&tx, b.id)?;
        let limit = Decimal::from_str(&b.limit_amount).unwrap_or_default();
        if b.hard_block && spent + reserved + amount > limit {
            drop(tx);
            self.audit("system", "budget_block", &budget_id.to_string(), "blocked", Some(&format!("spent={spent} reserved={reserved} ask={amount} limit={limit}")))?;
            return Err(StoreError::BudgetExceeded(format!("{} {}", b.name, limit)));
        }
        tx.execute(
            "INSERT INTO budget_reservations(budget_id,request_ref,amount,state,created_at) VALUES(?1,?2,?3,'reserved',?4)",
            params![budget_id, request_ref, amount.to_string(), now()],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// Gateway pre-flight: in ONE immediate transaction, check every hard-block budget that applies to
    /// this request and reserve `amount` against each. Either all reservations are made or none.
    /// `amount = None` (no price known) is refused when any hard-block budget applies, because the
    /// budget could not be guaranteed. Returns the reservation ids to settle after the response.
    pub fn preflight(&mut self, ctx: &PreflightCtx, request_ref: &str, amount: Option<Decimal>) -> Result<Vec<i64>> {
        if self.kill_switch()? {
            return Err(StoreError::KillSwitch);
        }
        let tx = self.conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let budgets: Vec<Budget> = {
            let mut st = tx.prepare("SELECT id,name,scope_kind,scope_value,period,limit_amount,currency,hard_block FROM budgets WHERE hard_block=1 ORDER BY id")?;
            let rows = st.query_map([], |r| {
                Ok(Budget {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    scope_kind: r.get(2)?,
                    scope_value: r.get(3)?,
                    period: r.get(4)?,
                    limit_amount: r.get(5)?,
                    currency: r.get(6)?,
                    thresholds: vec![],
                    hard_block: r.get::<_, i64>(7)? != 0,
                })
            })?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        let applies = |b: &Budget| {
            let v = b.scope_value.as_deref();
            match b.scope_kind.as_str() {
                "all" => true,
                "provider" => v == Some(ctx.provider.as_str()),
                "model" => v.is_some() && v == ctx.model.as_deref(),
                "machine" => v.is_some() && v == ctx.machine.as_deref(),
                "project" => v.is_some() && v == ctx.project.as_deref(),
                "account" => v.is_some() && v == ctx.account_id.as_deref(),
                "agent" => v.is_some() && v == ctx.agent.as_deref(),
                _ => false,
            }
        };
        let mut ids = vec![];
        let mut blocked: Option<String> = None;
        for b in budgets.iter().filter(|b| applies(b)) {
            let Some(amount) = amount else {
                blocked = Some(format!("{}: no known price for this model, budget cannot be guaranteed", b.name));
                break;
            };
            if b.currency != "USD" {
                blocked = Some(format!("{}: budget currency {} differs from price currency USD", b.name, b.currency));
                break;
            }
            let since = Self::period_start(&b.period, Utc::now());
            let (spent, _) = Self::spent_in(&tx, b, &since)?;
            let reserved = Self::reserved_for(&tx, b.id)?;
            let limit = Decimal::from_str(&b.limit_amount).unwrap_or_default();
            if spent + reserved + amount > limit {
                blocked = Some(format!("{} {} (spent {spent}, reserved {reserved}, this request up to {amount})", b.name, limit));
                break;
            }
            tx.execute(
                "INSERT INTO budget_reservations(budget_id,request_ref,amount,state,created_at) VALUES(?1,?2,?3,'reserved',?4)",
                params![b.id, request_ref, amount.to_string(), now()],
            )?;
            ids.push(tx.last_insert_rowid());
        }
        if let Some(why) = blocked {
            drop(tx); // rolls back any reservation made above
            self.audit("gateway", "budget_block", request_ref, "blocked", Some(&why))?;
            return Err(StoreError::BudgetExceeded(why));
        }
        tx.commit()?;
        Ok(ids)
    }

    /// After the response: the real cost is in `requests`; drop the reservation.
    pub fn settle_reservation(&self, reservation_id: i64, reconciled: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE budget_reservations SET state=?2 WHERE id=?1 AND state='reserved'",
            params![reservation_id, if reconciled { "reconciled" } else { "released" }],
        )?;
        Ok(())
    }

    // ---------------------------------------------------------------- alerts

    pub fn add_alert(&self, a: &crate::anomaly::AnomalyAlert) -> Result<i64> {
        // de-duplicate the same rule while an unacknowledged alert is open
        let open: Option<i64> = self.conn.query_row("SELECT id FROM alerts WHERE rule=?1 AND acknowledged=0", [&a.rule], |r| r.get(0)).optional()?;
        if let Some(id) = open {
            self.conn.execute("UPDATE alerts SET evidence=?2, created_at=?3 WHERE id=?1", params![id, a.evidence, now()])?;
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO alerts(rule,severity,title,evidence,window_secs,threshold,certainty,suggested_action,created_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![a.rule, a.severity, a.title_he, a.evidence, a.window_secs, a.threshold, a.certainty, a.suggested_action_he, now()],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn list_alerts(&self, include_ack: bool) -> Result<Vec<AlertRow>> {
        let sql = if include_ack {
            "SELECT id,rule,severity,title,evidence,window_secs,threshold,certainty,suggested_action,created_at,acknowledged FROM alerts ORDER BY id DESC LIMIT 500"
        } else {
            "SELECT id,rule,severity,title,evidence,window_secs,threshold,certainty,suggested_action,created_at,acknowledged FROM alerts WHERE acknowledged=0 ORDER BY id DESC"
        };
        let mut st = self.conn.prepare(sql)?;
        let rows = st.query_map([], |r| {
            Ok(AlertRow {
                id: r.get(0)?,
                rule: r.get(1)?,
                severity: r.get(2)?,
                title: r.get(3)?,
                evidence: r.get(4)?,
                window_secs: r.get(5)?,
                threshold: r.get(6)?,
                certainty: r.get(7)?,
                suggested_action: r.get(8)?,
                created_at: r.get(9)?,
                acknowledged: r.get::<_, i64>(10)? != 0,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn ack_alert(&self, id: i64) -> Result<()> {
        self.conn.execute("UPDATE alerts SET acknowledged=1 WHERE id=?1", [id])?;
        Ok(())
    }

    /// Facts for the anomaly engine over the last `secs` seconds.
    pub fn recent_facts(&self, secs: i64) -> Result<Vec<crate::anomaly::ReqFact>> {
        self.facts_where(secs, None)
    }

    /// Facts for one managed run (requests whose telemetry carries `geeknet.run_id`).
    pub fn run_facts(&self, run_id: &str, secs: i64) -> Result<Vec<crate::anomaly::ReqFact>> {
        self.facts_where(secs, Some(run_id))
    }

    fn facts_where(&self, secs: i64, run_id: Option<&str>) -> Result<Vec<crate::anomaly::ReqFact>> {
        let since = (Utc::now() - chrono::Duration::seconds(secs)).to_rfc3339();
        let mut st = self.conn.prepare(
            "SELECT first_seen_at, session_id, status, input_total, cache_read, COALESCE(provider,'')||'|'||COALESCE(model_reported,model_requested,'')||'|'||COALESCE(input_total,''), output_total
             FROM requests WHERE first_seen_at >= ?1 AND (?2 IS NULL OR parent_agent = ?2)",
        )?;
        let rows = st.query_map(params![since, run_id], |r| {
            let input: Option<i64> = r.get(3)?;
            let output: Option<i64> = r.get(6)?;
            let ts: String = r.get(0)?;
            Ok(crate::anomaly::ReqFact {
                ts: DateTime::parse_from_rfc3339(&ts).map(|d| d.timestamp()).unwrap_or(0),
                session: r.get(1)?,
                status: r.get(2)?,
                input_total: r.get::<_, Option<i64>>(3)?.map(|v| v as u64),
                cache_read: r.get::<_, Option<i64>>(4)?.map(|v| v as u64),
                fingerprint: Some(crate::redact::key_fingerprint(&r.get::<_, String>(5)?)),
                tokens_total: match (input, output) {
                    (Some(i), Some(o)) => Some((i + o).max(0) as u64),
                    _ => None,
                },
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    // ---------------------------------------------------------------- managed runs

    pub fn create_run(&self, id: &str, label: &str, provider: Option<&str>, project: Option<&str>, command: &str, pid: Option<u32>) -> Result<()> {
        if self.kill_switch()? {
            return Err(StoreError::KillSwitch);
        }
        let t = now();
        self.conn.execute(
            "INSERT INTO managed_runs(id,label,provider,project,command,pid,state,created_at,updated_at) VALUES(?1,?2,?3,?4,?5,?6,'running',?7,?7)",
            params![id, label, provider, project, crate::redact::redact(command), pid, t],
        )?;
        self.audit("user", "run_start", id, "ok", Some(label))
    }

    pub fn transition_run(&self, id: &str, next: RunState, actor: &str) -> Result<RunState> {
        let cur: String = self.conn.query_row("SELECT state FROM managed_runs WHERE id=?1", [id], |r| r.get(0))?;
        let cur = RunState::parse(&cur);
        if cur == next {
            return Ok(cur);
        }
        if !cur.can_transition_to(next) {
            self.audit(actor, "run_transition", id, "rejected", Some(&format!("{} -> {}", cur.as_str(), next.as_str())))?;
            return Err(StoreError::Invalid(format!("cannot go from {} to {}", cur.as_str(), next.as_str())));
        }
        self.conn.execute("UPDATE managed_runs SET state=?2, updated_at=?3 WHERE id=?1", params![id, next.as_str(), now()])?;
        self.audit(actor, "run_transition", id, next.as_str(), Some(&format!("{} -> {}", cur.as_str(), next.as_str())))?;
        Ok(next)
    }

    pub fn list_runs(&self) -> Result<Vec<ManagedRun>> {
        let mut st = self.conn.prepare("SELECT id,label,provider,project,command,pid,state,created_at,updated_at FROM managed_runs ORDER BY created_at DESC LIMIT 500")?;
        let rows = st.query_map([], |r| {
            Ok(ManagedRun {
                id: r.get(0)?,
                label: r.get(1)?,
                provider: r.get(2)?,
                project: r.get(3)?,
                command: r.get(4)?,
                pid: r.get(5)?,
                state: r.get(6)?,
                created_at: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// After a crash/restart, runs we believed were running are no longer owned by us.
    /// Mark them unknown; never restart them.
    /// Budget reservations of requests that were in flight are released: nobody is waiting for them.
    pub fn recover_after_restart(&self) -> Result<usize> {
        let held = self.conn.execute("UPDATE budget_reservations SET state='released' WHERE state='reserved'", [])?;
        if held > 0 {
            self.audit("system", "recover_after_restart", "budget_reservations", "released", Some(&held.to_string()))?;
        }
        let n = self.conn.execute("UPDATE managed_runs SET state='unknown', updated_at=?1 WHERE state IN ('running','stop_requested')", [now()])?;
        if n > 0 {
            self.audit("system", "recover_after_restart", "managed_runs", "marked_unknown", Some(&n.to_string()))?;
        }
        Ok(n)
    }

    // ---------------------------------------------------------------- retention / backup

    pub fn purge_older_than(&self, cutoff_rfc3339: &str) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM observations WHERE request_id IN (SELECT id FROM requests WHERE first_seen_at < ?1)", [cutoff_rfc3339])?;
        let n = tx.execute("DELETE FROM requests WHERE first_seen_at < ?1", [cutoff_rfc3339])?;
        tx.execute("DELETE FROM plan_limit_snapshots WHERE observed_at < ?1", [cutoff_rfc3339])?;
        tx.execute("DELETE FROM session_meta WHERE last_seen_at < ?1", [cutoff_rfc3339])?;
        tx.commit()?;
        self.audit("user", "purge", cutoff_rfc3339, "ok", Some(&n.to_string()))?;
        Ok(n)
    }

    /// Consistent online backup (VACUUM INTO). Credentials are never in the DB (OS keychain only).
    pub fn backup_to(&self, path: &Path) -> Result<()> {
        if path.exists() {
            return Err(StoreError::Invalid("backup target exists".into()));
        }
        self.conn.execute("VACUUM INTO ?1", [path.to_string_lossy()])?;
        Ok(())
    }
}

fn row_account(r: &rusqlite::Row) -> rusqlite::Result<Account> {
    Ok(Account {
        id: r.get(0)?,
        provider: r.get(1)?,
        kind: r.get(2)?,
        display_name: r.get(3)?,
        status: r.get(4)?,
        key_ref: r.get(5)?,
        key_fingerprint: r.get(6)?,
        last_check_at: r.get(7)?,
        last_check_detail: r.get(8)?,
    })
}

use chrono::Datelike;

/// Cost for a request. Priority: keep an earlier source cost; else a source-reported cost
/// (e.g. Claude Code's own `cost_usd`, which is itself an estimate); else the price catalog.
fn compute_cost(
    catalog: &[PriceEntry],
    obs: &Observation,
    model: Option<&str>,
    at: NaiveDate,
    usage: &NormalizedUsage,
    prev_src: Option<String>,
    prev_cost: Option<String>,
) -> (Option<String>, Option<String>, &'static str, Option<String>) {
    if let Some(c) = obs.source_cost_usd.as_deref().and_then(|c| Decimal::from_str(c).ok()) {
        // A later report from the same source with a larger cumulative cost wins; never sum.
        let best = match prev_cost.as_deref().and_then(|p| Decimal::from_str(p).ok()) {
            Some(p) if prev_src.as_deref() == Some(obs.source.as_str()) && p > c => p,
            _ => c,
        };
        return (Some(best.to_string()), Some("USD".into()), "estimate", Some(format!("source:{}", obs.source)));
    }
    if let (Some(p), Some(src)) = (prev_cost.clone(), prev_src.clone()) {
        if src.starts_with("source:") {
            return (Some(p), Some("USD".into()), "estimate", Some(src));
        }
    }
    match obs.provider.as_deref() {
        Some(provider) => match pricing::estimate(catalog, provider, model, at, usage) {
            Ok(e) => (Some(e.amount.to_string()), Some(e.currency), "estimate", Some(format!("catalog:{}@{}", e.price_source, e.price_effective_from))),
            Err(_) => (None, None, "unknown", None),
        },
        None => (None, None, "unknown", None),
    }
}

/// Converts cumulative counters (OTel cumulative sums) into deltas, handling resets.
#[derive(Default)]
pub struct CumulativeTracker {
    last: std::collections::HashMap<String, u64>,
}

impl CumulativeTracker {
    /// Returns the delta to add. A value lower than the previous one is a counter reset
    /// (process restart): the new value itself is the delta. Equal value (replay) gives 0.
    pub fn delta(&mut self, series: &str, value: u64) -> u64 {
        let d = match self.last.get(series) {
            Some(&prev) if value >= prev => value - prev,
            _ => value,
        };
        self.last.insert(series.to_string(), value);
        d
    }
}

#[cfg(test)]
mod upgrade_tests {
    use super::*;

    #[test]
    fn upgrade_backs_up_and_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cashier.sqlite");
        {
            // an install that is one schema version behind, with user data in it
            let conn = Connection::open(&path).unwrap();
            let old = MIGRATIONS.len() - 1;
            for sql in &MIGRATIONS[..old] {
                conn.execute_batch(sql).unwrap();
            }
            conn.pragma_update(None, "user_version", old as i64).unwrap();
            conn.execute("INSERT INTO settings(key, value) VALUES('kept', 'yes')", []).unwrap();
        }
        let s = Store::open(&path).unwrap();
        assert_eq!(s.schema_version().unwrap() as usize, MIGRATIONS.len());
        assert_eq!(s.get_setting("kept").unwrap().as_deref(), Some("yes"));
        let backups: Vec<_> = std::fs::read_dir(dir.path().join("backups")).unwrap().map(|e| e.unwrap().path()).collect();
        assert_eq!(backups.len(), 1);
        let b = Connection::open(&backups[0]).unwrap();
        let v: String = b.query_row("SELECT value FROM settings WHERE key='kept'", [], |r| r.get(0)).unwrap();
        assert_eq!(v, "yes");
        drop(s);
        // already current: no new backup on the next start
        let _ = Store::open(&path).unwrap();
        assert_eq!(std::fs::read_dir(dir.path().join("backups")).unwrap().count(), 1);
    }

    #[test]
    fn two_connections_opening_a_new_file_at_once_both_succeed() {
        for _ in 0..20 {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("race.sqlite");
            let hs: Vec<_> = (0..4).map(|_| { let p = path.clone(); std::thread::spawn(move || Store::open(&p).map(|_| ())) }).collect();
            for h in hs {
                h.join().unwrap().unwrap();
            }
            assert_eq!(Store::open(&path).unwrap().schema_version().unwrap() as usize, MIGRATIONS.len());
        }
    }
}

#[cfg(test)]
mod page_view_tests {
    use super::*;
    use crate::model::Observation;

    /// Opening an AI site (extension "page seen", status "observed") is not a request: it must not
    /// show as "1 counted today" or as a live-activity row. A sent message still counts.
    #[test]
    fn page_view_is_not_counted_as_request() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("c.sqlite")).unwrap();
        let base = Observation { provider: Some("google".into()), channel: Some("browser".into()), destination_host: Some("gemini.google.com".into()), ..Default::default() };
        s.ingest(&Observation { source: "chrome_ext".into(), source_event_id: "page1".into(), status: Some("observed".into()), ..base.clone() }).unwrap();
        assert_eq!(s.summary("2000").unwrap().requests, 0);
        assert!(s.list_requests(&Filter::default()).unwrap().is_empty());
        s.ingest(&Observation { source: "chrome_ext_message".into(), source_event_id: "msg:abcdefgh".into(), status: Some("ok".into()), is_final: true, ..base }).unwrap();
        assert_eq!(s.summary("2000").unwrap().requests, 1);
        assert_eq!(s.list_requests(&Filter::default()).unwrap().len(), 1);
        // the extension still shows as working (its observations are kept)
        assert!(s.source_activity().unwrap().iter().any(|(src, n, _)| src == "chrome_ext" && *n == 1));
    }

    /// The home list: one busy conversation must not push the other recent conversations out.
    #[test]
    fn per_session_keeps_other_conversations_in_a_short_list() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = Store::open(&dir.path().join("c.sqlite")).unwrap();
        let obs = |id: String, sess: Option<&str>, at: String| Observation {
            source: "test".into(),
            source_event_id: id,
            provider: Some("anthropic".into()),
            session_id: sess.map(Into::into),
            status: Some("ok".into()),
            event_time: Some(at.clone()),
            started_at: Some(at),
            is_final: true,
            ..Default::default()
        };
        s.ingest(&obs("lone".into(), None, "2026-12-20T08:00:00Z".into())).unwrap();
        for i in 0..3 {
            s.ingest(&obs(format!("q{i}"), Some("quiet"), format!("2026-12-20T09:0{i}:00Z"))).unwrap();
        }
        for i in 0..15 {
            s.ingest(&obs(format!("b{i}"), Some("busy"), format!("2026-12-20T10:{i:02}:00Z"))).unwrap();
        }
        let plain = s.list_requests(&Filter { limit: Some(10), ..Default::default() }).unwrap();
        assert!(plain.iter().all(|r| r.session_id.as_deref() == Some("busy")));
        let rows = s.list_requests(&Filter { limit: Some(10), per_session: Some(5), ..Default::default() }).unwrap();
        let n = |sess: Option<&str>| rows.iter().filter(|r| r.session_id.as_deref() == sess).count();
        assert_eq!((n(Some("busy")), n(Some("quiet")), n(None)), (5, 3, 1));
        // newest first, and the busy rows kept are its newest ones
        assert!(rows.windows(2).all(|w| w[0].first_seen_at >= w[1].first_seen_at));
        assert!(rows[0].first_seen_at.starts_with("2026-12-20T10:14"), "{}", rows[0].first_seen_at);
    }
}
