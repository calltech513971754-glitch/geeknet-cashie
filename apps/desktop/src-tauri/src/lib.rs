//! GeekNet_Cashier desktop host: owns the collector, the stores, managed runs and the tray.

mod billing;
mod bug_report;
mod biz_cmds;
mod offers_cmds;
mod pdf;
mod browser_ext;

pub fn native_host_main(origin: &str) -> i32 {
    browser_ext::native_host_main(origin)
}
mod accounts;
mod agy_usage;
mod antigravity_local;
mod claude_app_window;
mod claude_usage;
mod codex_account;
mod demo;
mod env_probe;
mod providers;
mod report_cmds;
mod restore_cmds;
mod session_cmds;
mod sound;

use geeknet_collector::{antigravity_cli, claude_settings, codex_logs, codex_settings, gemini_desktop, gemini_settings, grok_daemon_log, grok_desktop, grok_settings};
use geeknet_core::model::RunState;
use geeknet_core::store::{Budget, Filter, Store};
use geeknet_launcher::runtime::Runtime;
use geeknet_launcher::{ManagedProcess, StopOutcome};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State};

const KEYRING_SERVICE: &str = "GeekNet_Cashier";

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    geeknet_core::redact::redact(&e.to_string())
}

#[derive(Clone, Serialize, Default)]
struct GatewayInfo {
    running: bool,
    port: u16,
    error: Option<String>,
}

#[derive(Clone, Serialize)]
struct CollectorInfo {
    running: bool,
    addr: Option<String>,
    port: u16,
    token_persisted: bool,
    error: Option<String>,
}

struct Inner {
    data_dir: PathBuf,
    demo: bool,
    store: Store,
}

pub struct AppState {
    inner: Mutex<Inner>,
    collector: Mutex<CollectorInfo>,
    collector_stats: Mutex<Option<Arc<geeknet_collector::Stats>>>,
    collector_token: Mutex<String>,
    gateway: Mutex<GatewayInfo>,
    gateway_stats: Mutex<Option<Arc<geeknet_collector::gateway::GatewayStats>>>,
    run_runtimes: Mutex<HashMap<String, Runtime>>,
    runs: Arc<Mutex<HashMap<String, ManagedProcess>>>,
    /// Last result of the Claude `/usage` check (state, time, detail), for the UI.
    claude_usage: Mutex<Value>,
    claude_usage_busy: std::sync::atomic::AtomicBool,
}

impl AppState {
    fn store<R>(&self, f: impl FnOnce(&mut Store) -> Result<R, geeknet_core::store::StoreError>) -> CmdResult<R> {
        let mut g = self.inner.lock().map_err(err)?;
        f(&mut g.store).map_err(err)
    }
    fn live_store(&self) -> CmdResult<Store> {
        let g = self.inner.lock().map_err(err)?;
        Store::open(&g.data_dir.join("cashier.sqlite")).map_err(err)
    }
}

fn keyring_entry(user: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(KEYRING_SERVICE, user).map_err(err)
}

fn machine_name() -> String {
    hostname::get().map(|h| h.to_string_lossy().into_owned()).unwrap_or_else(|_| "this-pc".into())
}

// ------------------------------------------------------------------ info / mode

#[tauri::command]
fn app_info(app: tauri::AppHandle, state: State<AppState>) -> CmdResult<Value> {
    let g = state.inner.lock().map_err(err)?;
    let c = state.collector.lock().map_err(err)?.clone();
    let stats = state.collector_stats.lock().map_err(err)?.clone();
    let health = stats.map(|s| {
        use std::sync::atomic::Ordering::Relaxed;
        json!({"accepted": s.accepted.load(Relaxed), "duplicates": s.duplicates.load(Relaxed), "rejected_auth": s.rejected_auth.load(Relaxed),
               "rejected_full": s.rejected_full.load(Relaxed), "ingest_errors": s.ingest_errors.load(Relaxed), "metrics_batches": s.metrics_batches.load(Relaxed),
               "queued": s.queued.load(Relaxed)})
    });
    Ok(json!({
        // The release workflow stamps the version into tauri.conf.json (what the updater compares);
        // the Cargo package version is not bumped, so show the app's real version.
        "version": app.package_info().version.to_string(),
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "machine": machine_name(),
        "demo": g.demo,
        "kill_switch": g.store.kill_switch().map_err(err)?,
        "schema_version": g.store.schema_version().map_err(err)?,
        "data_dir": g.data_dir.to_string_lossy(),
        "collector": c,
        "collector_health": health,
        "gateway": state.gateway.lock().map_err(err)?.clone(),
        "gateway_stats": state.gateway_stats.lock().map_err(err)?.as_ref().map(|s| {
            use std::sync::atomic::Ordering::Relaxed;
            json!({"forwarded": s.forwarded.load(Relaxed), "metered": s.metered.load(Relaxed), "blocked": s.blocked.load(Relaxed), "upstream_errors": s.upstream_errors.load(Relaxed)})
        }),
        "updater_configured": UPDATER_ON.get().copied().unwrap_or(false),
    }))
}

#[tauri::command]
fn set_demo_mode(state: State<AppState>, demo: bool) -> CmdResult<()> {
    let mut g = state.inner.lock().map_err(err)?;
    let file = if demo { "demo.sqlite" } else { "cashier.sqlite" };
    let mut s = Store::open(&g.data_dir.join(file)).map_err(err)?;
    s.seed_prices().map_err(err)?;
    if demo {
        demo::seed(&mut s).map_err(err)?;
    }
    g.store = s;
    g.demo = demo;
    Ok(())
}

// ------------------------------------------------------------------ data

#[tauri::command]
fn summary(state: State<AppState>, since: String) -> CmdResult<geeknet_core::store::Summary> {
    state.store(|s| s.summary(&since))
}

#[tauri::command]
fn list_requests(state: State<AppState>, filter: Filter) -> CmdResult<Vec<geeknet_core::store::RequestRow>> {
    state.store(|s| s.list_requests(&filter))
}

#[tauri::command]
fn export_csv(app: AppHandle, state: State<AppState>, filter: Filter) -> CmdResult<String> {
    let rows = state.store(|s| s.list_all_requests(&filter))?;
    let headers = ["time", "provider", "channel", "machine", "project", "conversation", "account", "agent", "model_requested", "model_reported", "model_displayed", "input_total", "cache_read", "cache_write", "output_total", "reasoning", "cost", "currency", "cost_state", "cost_source", "status", "demo"];
    let o = |v: &Option<String>| v.clone().unwrap_or_default();
    let n = |v: Option<u64>| v.map(|x| x.to_string()).unwrap_or_default();
    let data: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            vec![
                r.first_seen_at.clone(),
                o(&r.provider),
                o(&r.channel),
                o(&r.machine),
                o(&r.project),
                o(&r.session_name),
                r.account_label.clone().or_else(|| r.account_id.clone()).unwrap_or_default(),
                o(&r.agent),
                o(&r.model_requested),
                o(&r.model_reported),
                o(&r.model_displayed),
                n(r.usage.input_total),
                n(r.usage.cache_read),
                n(r.usage.cache_write),
                n(r.usage.output_total),
                n(r.usage.reasoning),
                o(&r.cost_amount),
                o(&r.cost_currency),
                r.cost_state.clone(),
                o(&r.cost_source),
                o(&r.status),
                r.demo.to_string(),
            ]
        })
        .collect();
    let csv = geeknet_core::export::to_csv(&headers, &data);
    let dir = app.path().download_dir().map_err(err)?;
    let path = dir.join(format!("GeekNet_Cashier_{}.csv", chrono::Local::now().format("%Y-%m-%d_%H%M%S")));
    std::fs::write(&path, csv).map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn backup_now(state: State<AppState>) -> CmdResult<String> {
    let dir = state.inner.lock().map_err(err)?.data_dir.join("backups");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let path = dir.join(format!("cashier-{}.sqlite", chrono::Utc::now().format("%Y%m%dT%H%M%SZ")));
    state.live_store()?.backup_to(&path).map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command]
fn purge_older_than_days(state: State<AppState>, days: i64) -> CmdResult<usize> {
    if days < 1 {
        return Err("days must be >= 1".into());
    }
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339();
    state.store(|s| s.purge_older_than(&cutoff))
}

#[tauri::command]
fn audit_log(state: State<AppState>) -> CmdResult<Vec<geeknet_core::store::AuditRow>> {
    state.store(|s| s.audit_log(300))
}

// ------------------------------------------------------------------ accounts

#[tauri::command]
fn list_accounts(state: State<AppState>) -> CmdResult<Vec<geeknet_core::store::Account>> {
    state.store(|s| s.list_accounts())
}

#[tauri::command]
fn add_account(state: State<AppState>, provider: String, kind: String, display_name: String) -> CmdResult<geeknet_core::store::Account> {
    state.store(|s| s.add_account(&provider, &kind, &display_name))
}

/// The key goes straight to the OS credential store (Windows Credential Manager / macOS Keychain /
/// Secret Service). It is never written to the database, logs or exports.
#[tauri::command]
fn set_account_key(state: State<AppState>, id: String, key: String) -> CmdResult<String> {
    let key = key.trim().to_string();
    if key.len() < 8 {
        return Err("המפתח קצר מדי".into());
    }
    let user = format!("account:{id}");
    keyring_entry(&user)?.set_password(&key).map_err(|e| format!("שמירה במאגר האישורים של מערכת ההפעלה נכשלה: {}", err(e)))?;
    let fp = geeknet_core::redact::key_fingerprint(&key);
    state.store(|s| s.set_account_key_ref(&id, Some(&user), Some(&fp)))?;
    state.store(|s| s.set_account_key_hash(&id, Some(&key)))?;
    state.store(|s| s.audit("user", "account_key_set", &id, "ok", None))?;
    Ok(fp)
}

#[tauri::command]
async fn test_account(state: State<'_, AppState>, id: String) -> CmdResult<providers::CheckResult> {
    let acc = state.store(|s| s.get_account(&id))?.ok_or("account not found")?;
    let res = if acc.kind == "cli" && acc.provider == "anthropic" {
        let stats = state.collector_stats.lock().map_err(err)?.clone();
        let got = stats.map(|s| s.accepted.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
        if got > 0 {
            providers::CheckResult { status: "connected", detail_he: format!("התקבלה טלמטריה מ־Claude Code ({got} אירועים)"), http_status: None, paid_call: false }
        } else {
            providers::CheckResult { status: "unverified", detail_he: "עדיין לא התקבלה טלמטריה. הגדר את Claude Code במסך ההגדרות והפעל אותו".into(), http_status: None, paid_call: false }
        }
    } else {
        let key = match &acc.key_ref {
            Some(r) => match keyring_entry(r)?.get_password() {
                Ok(k) => Some(k),
                Err(keyring::Error::NoEntry) => None,
                Err(e) => return Err(err(e)),
            },
            None => None,
        };
        match key {
            Some(k) => providers::check(&acc.provider, &acc.kind, &k).await,
            None if matches!(acc.kind.as_str(), "api" | "admin") => {
                providers::CheckResult { status: "disconnected", detail_he: "לא הוזן מפתח".into(), http_status: None, paid_call: false }
            }
            None => providers::check(&acc.provider, &acc.kind, "").await,
        }
    };
    state.store(|s| s.set_account_status(&id, res.status, &res.detail_he))?;
    state.store(|s| s.audit("user", "account_check", &id, res.status, None))?;
    Ok(res)
}

/// Import provider-reported daily costs (admin-scoped key) for reconciliation.
#[tauri::command]
async fn import_billing(state: State<'_, AppState>, id: String, days: u32) -> CmdResult<Value> {
    let acc = state.store(|s| s.get_account(&id))?.ok_or("account not found")?;
    if acc.kind != "admin" {
        return Err("ייבוא חיוב דורש חשבון מסוג Admin (מפתח עם הרשאת קריאת עלויות)".into());
    }
    let key = match &acc.key_ref {
        Some(r) => match keyring_entry(r)?.get_password() {
            Ok(k) => k,
            Err(keyring::Error::NoEntry) => return Err("לא הוזן מפתח לחשבון זה".into()),
            Err(e) => return Err(err(e)),
        },
        None => return Err("לא הוזן מפתח לחשבון זה".into()),
    };
    let res = billing::fetch(&acc.provider, &key, days).await;
    drop(key);
    let (rows, source) = match res {
        Ok(x) => x,
        Err(e) => {
            state.store(|s| s.audit("user", "billing_import", &id, "error", Some(&e)))?;
            return Err(e);
        }
    };
    // always into the live database, never the demo one
    let mut live = state.live_store()?;
    for r in &rows {
        live.upsert_billing(&acc.provider, Some(&acc.id), &r.start, &r.end, r.amount, &r.currency, source).map_err(err)?;
    }
    live.audit("user", "billing_import", &id, "ok", Some(&format!("{} periods", rows.len()))).map_err(err)?;
    Ok(json!({"periods": rows.len(), "source": source}))
}

#[tauri::command]
fn billing_overview(state: State<AppState>, days: u32) -> CmdResult<Vec<Value>> {
    let since = (chrono::Utc::now() - chrono::Duration::days(days.clamp(1, 400) as i64)).date_naive().to_string();
    state.store(|s| s.billing_overview(&since))
}

#[tauri::command]
fn disconnect_account(state: State<AppState>, id: String) -> CmdResult<()> {
    let acc = state.store(|s| s.get_account(&id))?.ok_or("account not found")?;
    if let Some(r) = acc.key_ref {
        match keyring_entry(&r)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(err(e)),
        }
    }
    state.store(|s| s.set_account_key_ref(&id, None, None))?;
    state.store(|s| s.set_account_status(&id, "disconnected", "נותק על ידי המשתמש"))?;
    state.store(|s| s.audit("user", "account_disconnect", &id, "ok", None))
}

#[tauri::command]
fn delete_account(state: State<AppState>, id: String) -> CmdResult<()> {
    disconnect_account(state.clone(), id.clone()).ok();
    state.store(|s| s.delete_account(&id))
}

// ------------------------------------------------------------------ budgets & alerts

#[tauri::command]
fn list_budget_status(state: State<AppState>) -> CmdResult<Vec<geeknet_core::store::BudgetStatus>> {
    state.store(|s| s.budget_status())
}

#[tauri::command]
fn add_budget(state: State<AppState>, budget: Budget) -> CmdResult<i64> {
    state.store(|s| s.add_budget(&budget))
}

#[tauri::command]
fn delete_budget(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.store(|s| s.delete_budget(id))
}

#[tauri::command]
fn list_alerts(state: State<AppState>, include_ack: bool) -> CmdResult<Vec<geeknet_core::store::AlertRow>> {
    state.store(|s| s.list_alerts(include_ack))
}

#[tauri::command]
fn ack_alert(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.store(|s| s.ack_alert(id))
}

#[tauri::command]
fn scan_anomalies(state: State<AppState>) -> CmdResult<usize> {
    state.store(|s| {
        let rules = geeknet_core::anomaly::Rules::default();
        let facts = s.recent_facts(rules.window_secs * 2)?;
        let alerts = geeknet_core::anomaly::evaluate(&rules, chrono::Utc::now().timestamp(), &facts);
        for a in &alerts {
            s.add_alert(a)?;
        }
        Ok(alerts.len())
    })
}

/// Loop guard: for each RUNNING managed agent, check its own recent telemetry for loop evidence.
/// Only runs this app owns are returned, because only those can be stopped honestly.
#[tauri::command]
fn loop_check(state: State<AppState>, burn_tokens: Option<u64>) -> CmdResult<Vec<Value>> {
    let ids: Vec<String> = state.runs.lock().map_err(err)?.keys().cloned().collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let rules = geeknet_core::anomaly::LoopRules { burn_tokens: burn_tokens.unwrap_or(1_000_000), ..Default::default() };
    let now = chrono::Utc::now().timestamp();
    state.store(|s| {
        let runs = s.list_runs()?;
        let mut out = vec![];
        for r in runs.iter().filter(|r| ids.contains(&r.id) && r.state == "running") {
            let facts = s.run_facts(&r.id, rules.window_secs)?;
            let signals = geeknet_core::anomaly::detect_loop(&rules, now, &facts);
            if !signals.is_empty() {
                out.push(json!({ "run_id": r.id, "label": r.label, "provider": r.provider, "project": r.project, "signals": signals }));
            }
        }
        Ok(out)
    })
}

/// Record what happened to a loop alert (continue / stop now / auto stop) in the audit log.
#[tauri::command]
fn loop_decision(state: State<AppState>, run_id: String, decision: String) -> CmdResult<()> {
    let d = match decision.as_str() {
        "continue" | "stop_now" | "auto_stop" => decision,
        _ => return Err("unknown decision".into()),
    };
    state.store(|s| s.audit("user", "loop_alert", &run_id, &d, None))
}

const AUTOSTART_ARG: &str = "--autostart";
/// Set once the app has turned autostart on by itself; after that only the user's switch decides.
const SETTING_AUTOSTART_INIT: &str = "autostart_initialized";

/// Installed builds start with Windows by default (the owner asked for it). Done once, so a user
/// who switches it off in Settings stays off. Dev builds never touch the Run key.
fn autostart_first_run(app: &AppHandle) {
    use tauri_plugin_autostart::ManagerExt;
    if cfg!(debug_assertions) {
        return;
    }
    let st = app.state::<AppState>();
    let Ok(store) = st.live_store() else { return };
    if store.get_setting(SETTING_AUTOSTART_INIT).ok().flatten().is_some() {
        return;
    }
    match app.autolaunch().enable() {
        Ok(()) => {
            let _ = store.set_setting(SETTING_AUTOSTART_INIT, "1");
            let _ = store.audit("system", "autostart", "windows_run_key", "enabled_by_default", None);
        }
        Err(e) => tracing::warn!("autostart enable failed: {e}"),
    }
}

/// Whether the app starts with Windows (read from the Run key itself, not from a cached flag).
#[tauri::command]
fn autostart_status(app: tauri::AppHandle) -> CmdResult<bool> {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().map_err(err)
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, state: State<AppState>, on: bool) -> CmdResult<bool> {
    use tauri_plugin_autostart::ManagerExt;
    let m = app.autolaunch();
    if on { m.enable() } else { m.disable() }.map_err(err)?;
    state.store(|s| {
        s.set_setting(SETTING_AUTOSTART_INIT, "1")?;
        s.audit("user", "autostart", "windows_run_key", if on { "on" } else { "off" }, None)
    })?;
    m.is_enabled().map_err(err)
}

/// Open the compact quota panel. Must be `async`: on Windows, building a webview window inside a
/// synchronous command deadlocks WebView2 and leaves an empty black/white window (tauri-apps/wry#583).
#[tauri::command]
async fn open_mini_window(app: tauri::AppHandle) -> CmdResult<()> {
    show_mini(&app).map_err(err)
}

/// Compact always-on-top quota panel (same UI bundle, `#mini` route). Re-focuses it if already open.
fn show_mini(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("mini") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(app, "mini", tauri::WebviewUrl::App("index.html#mini".into()))
        .title("GeekNet_Cashier — מכסות")
        .inner_size(380.0, 520.0)
        .min_inner_size(320.0, 300.0)
        .always_on_top(true)
        .resizable(true)
        .build()?;
    Ok(())
}

/// Small always-on-top pop-up for conversation timers (`#timers` route), bottom corner of the main
/// screen. It does not take the keyboard focus, so typing in the AI tool is not interrupted.
pub(crate) fn show_timers(app: &AppHandle) -> tauri::Result<()> {
    if let Some(w) = app.get_webview_window("timers") {
        let _ = w.unminimize();
        let _ = w.show();
        return Ok(());
    }
    let (w, h) = (420.0, 520.0);
    let mut b = tauri::WebviewWindowBuilder::new(app, "timers", tauri::WebviewUrl::App("index.html#timers".into()))
        .title("GeekNet_Cashier — טיימרים")
        .inner_size(w, h)
        .min_inner_size(340.0, 260.0)
        .always_on_top(true)
        .focused(false)
        .resizable(true);
    if let Ok(Some(m)) = app.primary_monitor() {
        let sf = m.scale_factor();
        let size = m.size().to_logical::<f64>(sf);
        let pos = m.position().to_logical::<f64>(sf);
        // bottom-left (RTL app), above the taskbar
        b = b.position(pos.x + 16.0, pos.y + (size.height - h - 72.0).max(0.0));
    }
    b.build()?;
    Ok(())
}

#[tauri::command]
fn focus_main_window(app: tauri::AppHandle) -> CmdResult<()> {
    show_main(&app)
}

pub(crate) fn show_main(app: &AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    Ok(())
}

#[tauri::command]
fn price_catalog(state: State<AppState>) -> CmdResult<Vec<geeknet_core::pricing::PriceEntry>> {
    state.store(|s| s.price_catalog())
}

#[tauri::command]
fn upsert_price(state: State<AppState>, entry: geeknet_core::pricing::PriceEntry) -> CmdResult<()> {
    let mut e = entry;
    e.manual = true;
    state.store(|s| s.upsert_price(&e))
}

// ------------------------------------------------------------------ managed runs / stop

#[tauri::command]
fn list_runs(state: State<AppState>) -> CmdResult<Vec<geeknet_core::store::ManagedRun>> {
    state.store(|s| s.list_runs())
}

/// Start a tool under management. For Claude Code we inject telemetry env vars pointing at the
/// local collector and tag the run's project, so its usage is attributed without editing settings.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
fn launch_managed(
    state: State<AppState>,
    label: String,
    program: String,
    args: Vec<String>,
    provider: Option<String>,
    project: Option<String>,
    cwd: Option<String>,
    via_gateway: Option<bool>,
    runtime: Option<String>,
    target: Option<String>,
    subscription_id: Option<String>,
) -> CmdResult<String> {
    if state.store(|s| s.kill_switch())? {
        return Err("מתג העצירה הכללי פעיל. כבה אותו כדי להפעיל כלים".into());
    }
    if let Some(sub) = subscription_id.as_deref().filter(|s| !s.is_empty()) {
        if state.store(|s| s.subscription_power(sub))? == "off" {
            state.store(|s| s.record_power_result(sub, "managed_runs", "launch", "blocked_new", None))?;
            return Err("המנוי כבוי (OFF). הפעל אותו כדי להריץ עבודה חדשה במסגרתו".into());
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    // Docker / WSL: the program and its args run inside the container / distro.
    let rt = match runtime.as_deref() {
        None | Some("") | Some("host") => Runtime::Host,
        Some("docker") => Runtime::Docker { image: target.clone().unwrap_or_default().trim().to_string() },
        Some("wsl") => Runtime::Wsl { distro: target.clone().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) },
        Some(other) => return Err(format!("סביבת הרצה לא מוכרת: {other}")),
    };
    if rt != Runtime::Host && via_gateway.unwrap_or(false) {
        return Err("ניתוב דרך ה־gateway זמין כרגע רק להרצה ישירה במחשב (לא בתוך Docker/WSL)".into());
    }
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let mut env: Vec<(String, String)> = vec![];
    if provider.as_deref() == Some("anthropic") && c.running {
        for (k, v) in claude_settings::wanted_env(c.port, &token) {
            env.push((k.to_string(), v));
        }
        let mut res = format!("geeknet.run_id={id}");
        if let Some(p) = &project {
            res.push_str(&format!(",geeknet.project={}", p.replace([',', '='], "_")));
        }
        env.push(("OTEL_RESOURCE_ATTRIBUTES".into(), res));
    } else if provider.as_deref() == Some("openai") && c.running {
        // Codex CLI reads its exporter from ~/.codex/config.toml (set up in Settings); the standard
        // resource variable only tags this run so the loop guard and projects can attribute it.
        let mut res = format!("geeknet.run_id={id}");
        if let Some(p) = &project {
            res.push_str(&format!(",geeknet.project={}", p.replace([',', '='], "_")));
        }
        env.push(("OTEL_RESOURCE_ATTRIBUTES".into(), res));
    }
    // Optional: route the tool's API calls through the local gateway so hard budgets and the kill
    // switch apply BEFORE a request is sent (documented base-URL overrides).
    if via_gateway.unwrap_or(false) {
        let g = state.gateway.lock().map_err(err)?.clone();
        if !g.running {
            return Err(format!("ה־gateway המקומי לא פועל: {}", g.error.unwrap_or_default()));
        }
        let base = format!("http://127.0.0.1:{}", g.port);
        match provider.as_deref() {
            Some("anthropic") => env.push(("ANTHROPIC_BASE_URL".into(), format!("{base}/anthropic"))),
            Some("openai") => env.push(("OPENAI_BASE_URL".into(), format!("{base}/openai/v1"))),
            Some("xai") => env.push(("XAI_BASE_URL".into(), format!("{base}/xai/v1"))),
            Some("google") => env.push(("GOOGLE_GEMINI_BASE_URL".into(), format!("{base}/gemini"))),
            _ => return Err("בחר ספק כדי לנתב דרך ה־gateway".into()),
        }
        if let Some(p) = &project {
            // picked up by our own tooling; harmless for others
            env.push(("GEEKNET_PROJECT".into(), p.clone()));
        }
    }
    let (program, args, env) = match &rt {
        Runtime::Host => (program, args, env),
        // Telemetry env is not forwarded into containers/distros: their loopback is not the host's.
        Runtime::Docker { image } => {
            let mut cmd = vec![];
            if !program.trim().is_empty() {
                cmd.push(program.clone());
            }
            cmd.extend(args);
            ("docker".to_string(), geeknet_launcher::runtime::docker_run_args(&id, image, &[], &cmd)?, vec![])
        }
        Runtime::Wsl { distro } => {
            let mut cmd = vec![program.clone()];
            cmd.extend(args);
            ("wsl.exe".to_string(), geeknet_launcher::runtime::wsl_run_args(&id, distro.as_deref(), &cmd)?, vec![])
        }
    };
    // Interactive tools (Claude Code is a TUI) get their own console window on Windows.
    let p = ManagedProcess::spawn_opts(&program, &args, cwd.as_deref().map(std::path::Path::new), &env, cfg!(windows)).map_err(|e| match e {
        geeknet_launcher::LaunchError::NotFound(prog, _) if prog.eq_ignore_ascii_case("claude") => {
            "Claude Code (שורת הפקודה) לא מותקן במחשב הזה. אפליקציית Claude לשולחן העבודה אינה כוללת את הפקודה claude. \
             התקנה: ב־PowerShell הרץ  irm https://claude.ai/install.ps1 | iex  ואז פתח מחדש את GeekNet_Cashier."
                .to_string()
        }
        other => err(other),
    })?;
    let pid = p.pid();
    let cmdline = format!("{program} {}", args.join(" "));
    state.store(|s| s.create_run(&id, &label, provider.as_deref(), project.as_deref(), &cmdline, Some(pid)))?;
    state.store(|s| s.set_run_subscription(&id, subscription_id.as_deref().filter(|s| !s.is_empty()), Some(&chrono::Utc::now().to_rfc3339())))?;
    state.runs.lock().map_err(err)?.insert(id.clone(), p);
    if rt != Runtime::Host {
        state.run_runtimes.lock().map_err(err)?.insert(id.clone(), rt);
    }
    Ok(id)
}

/// `grace_secs == 0` is "stop now": the owned tree is force-terminated with no polite signal.
fn stop_one(state: &AppState, id: &str, grace_secs: u64, actor: &str) -> CmdResult<String> {
    let proc_opt = state.runs.lock().map_err(err)?.remove(id);
    let Some(mut p) = proc_opt else {
        // Observed but not owned (e.g. after restart): we do not take control silently.
        return Err("הפעילות אינה בבעלות המערכת בהפעלה זו, ולכן לא נעצרה".into());
    };
    state.store(|s| s.transition_run(id, RunState::StopRequested, actor))?;
    let immediate = grace_secs == 0;
    let grace = std::time::Duration::from_secs(grace_secs.min(60));
    // Inside Docker/WSL: stop exactly our container / process group first, then the CLI process.
    let rt = state.run_runtimes.lock().map_err(err)?.remove(id);
    let inner = match &rt {
        Some(Runtime::Docker { .. }) => Some(geeknet_launcher::runtime::docker_stop(id, grace).map(|n| format!("docker containers stopped: {n}"))),
        Some(Runtime::Wsl { distro }) => Some(geeknet_launcher::runtime::wsl_stop(id, distro.as_deref(), grace).map(|found| format!("wsl process group found: {found}"))),
        _ => None,
    };
    if let Some(r) = &inner {
        let (res, detail) = match r {
            Ok(d) => ("ok", d.clone()),
            Err(e) => ("error", e.clone()),
        };
        state.store(|s| s.audit(actor, "run_stop_inner", id, res, Some(&detail)))?;
    }
    let outcome = if immediate { p.kill_now() } else { p.stop(grace) }.map_err(err)?;
    let (next, label) = match outcome {
        StopOutcome::AlreadyExited(_) => (RunState::Completed, "already_exited"),
        StopOutcome::Graceful(_) => (RunState::CancelledLocally, "graceful"),
        StopOutcome::Forced if immediate => (RunState::CancelledLocally, "stopped_now"),
        StopOutcome::Forced => (RunState::CancelledLocally, "forced"),
    };
    state.store(|s| s.transition_run(id, next, actor))?;
    state.store(|s| s.audit(actor, "run_stop", id, label, Some("עצירה מקומית; אין אישור ספק שהחיוב נעצר")))?;
    Ok(label.into())
}

// Stop commands are async so the bounded grace wait never blocks the UI thread.
#[tauri::command]
async fn stop_run(state: State<'_, AppState>, id: String, grace_secs: Option<u64>) -> CmdResult<String> {
    stop_one(&state, &id, grace_secs.unwrap_or(10), "user")
}

/// "Stop now" button next to each agent: no grace period, the run's whole process tree
/// (and its Docker container / WSL process group) is terminated immediately.
#[tauri::command]
async fn stop_run_now(state: State<'_, AppState>, id: String) -> CmdResult<String> {
    stop_one(&state, &id, 0, "user_stop_now")
}

#[tauri::command]
async fn stop_all_managed(state: State<'_, AppState>) -> CmdResult<usize> {
    stop_all(&state, "user")
}

fn stop_all(state: &AppState, actor: &str) -> CmdResult<usize> {
    let ids: Vec<String> = state.runs.lock().map_err(err)?.keys().cloned().collect();
    let mut n = 0;
    for id in ids {
        // Stop-all and the kill switch are "stop now": no grace period.
        if stop_one(state, &id, 0, actor).is_ok() {
            n += 1;
        }
    }
    Ok(n)
}

#[tauri::command]
async fn set_kill_switch(state: State<'_, AppState>, on: bool) -> CmdResult<usize> {
    state.store(|s| s.set_kill_switch(on, "user"))?;
    if on {
        stop_all(&state, "kill_switch")
    } else {
        Ok(0)
    }
}

/// Another program's settings file: `None` only when there is no file. A file that is there but cannot
/// be read (locked, not UTF-8) is an error, so that it is never replaced as if it were empty.
fn read_existing(path: &std::path::Path) -> CmdResult<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("לא ניתן לקרוא את {}. הקובץ לא שונה. ({e})", path.display())),
    }
}

// ------------------------------------------------------------------ claude code telemetry setup

#[tauri::command]
fn claude_telemetry_plan(state: State<AppState>) -> CmdResult<Value> {
    let path = claude_settings::default_settings_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let existing: Value = match read_existing(&path)? {
        Some(s) => serde_json::from_str(&s).map_err(|e| format!("settings.json פגום: {e}"))?,
        None => Value::Null,
    };
    let (script, cmd, content) = statusline_parts(&path, c.port, &token);
    let mut plan = claude_settings::plan(&existing, c.port, &token, false, Some(&cmd))?;
    // our script holds the collector token: a stale copy needs rewriting even if settings.json is current
    if !plan.statusline_conflict && std::fs::read_to_string(&script).ok().as_deref() != Some(content.as_str()) {
        plan.changed_keys.push("statusLine.script".into());
    }
    Ok(json!({
        "path": path.to_string_lossy(),
        "exists": path.exists(),
        "statusline_conflict": plan.statusline_conflict,
        "changed_keys": plan.changed_keys,
        "conflicts": plan.conflicts.iter().map(|c| json!({"key": c.key, "existing": c.existing, "wanted": c.wanted})).collect::<Vec<_>>(),
        "token_persisted": c.token_persisted,
    }))
}

#[tauri::command]
fn claude_telemetry_apply(state: State<AppState>, force: bool) -> CmdResult<Value> {
    let path = claude_settings::default_settings_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    if !c.token_persisted {
        return Err("אסימון ה־collector לא נשמר במאגר האישורים; ההגדרה תישבר בהפעלה הבאה ולכן לא נכתבה".into());
    }
    let token = state.collector_token.lock().map_err(err)?.clone();
    let existing: Value = match read_existing(&path)? {
        Some(s) => serde_json::from_str(&s).map_err(|e| format!("settings.json פגום: {e}"))?,
        None => Value::Null,
    };
    let (script, cmd, content) = statusline_parts(&path, c.port, &token);
    let plan = claude_settings::plan(&existing, c.port, &token, force, Some(&cmd))?;
    if !plan.conflicts.is_empty() {
        return Err("קיים יעד טלמטריה אחר. לא בוצע שינוי".into());
    }
    if !plan.statusline_conflict {
        claude_settings::write_statusline_script(&script, &content).map_err(err)?;
    }
    let backup = claude_settings::apply(&path, &plan).map_err(err)?;
    state.store(|s| s.audit("user", "claude_telemetry_apply", &path.to_string_lossy(), "ok", backup.as_ref().map(|b| b.to_string_lossy().into_owned()).as_deref()))?;
    // the same for Claude Code's other folders (a second account run with CLAUDE_CONFIG_DIR)
    let others: Vec<String> = extra_claude_settings().iter().filter_map(|p| refresh_settings_file(state.inner(), p, c.port, &token, "user")).collect();
    Ok(json!({"backup": backup.map(|b| b.to_string_lossy().into_owned()), "changed_keys": plan.changed_keys, "statusline_conflict": plan.statusline_conflict, "other_folders": others}))
}

/// `settings.json` of every Claude Code folder other than `~/.claude` (see `claude_dirs`).
fn extra_claude_settings() -> Vec<std::path::PathBuf> {
    geeknet_collector::claude_dirs::config_dirs().into_iter().filter(|d| !d.is_default).map(|d| d.settings_file()).collect()
}

/// Add or refresh our own entries in one `settings.json` (backup first). Never when another telemetry
/// destination is set there. Returns the path when it was changed.
fn refresh_settings_file(state: &AppState, path: &std::path::Path, port: u16, token: &str, actor: &str) -> Option<String> {
    let existing: Value = match std::fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).ok()?,
        Err(_) => return None,
    };
    let (script, cmd, content) = statusline_parts(path, port, token);
    let plan = claude_settings::plan(&existing, port, token, false, Some(&cmd)).ok()?;
    if !plan.statusline_conflict {
        let _ = claude_settings::write_statusline_script(&script, &content);
    }
    if !plan.conflicts.is_empty() || plan.changed_keys.is_empty() {
        return None;
    }
    let backup = claude_settings::apply(path, &plan).ok()?;
    let detail = format!("{} · backup {}", plan.changed_keys.join(","), backup.map(|b| b.to_string_lossy().into_owned()).unwrap_or_default());
    let _ = state.store(|s| s.audit(actor, "claude_settings_refresh", &path.to_string_lossy(), "ok", Some(&detail)));
    Some(path.to_string_lossy().into_owned())
}

/// After an app update: when Claude Code already reports to this app (the owner opted in before),
/// add hooks that the new version needs (gate, project, names) without asking again. Only our own
/// entries are added or refreshed, always with a backup; a foreign destination is never touched.
fn refresh_claude_settings(state: &AppState) {
    let Some(path) = claude_settings::default_settings_path() else { return };
    let Ok(c) = state.collector.lock().map(|c| c.clone()) else { return };
    if !c.token_persisted || !c.running {
        return;
    }
    let Ok(token) = state.collector_token.lock().map(|t| t.clone()) else { return };
    let Some(existing) = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { return };
    let ours = existing.pointer("/env/OTEL_EXPORTER_OTLP_ENDPOINT").and_then(|v| v.as_str()) == Some(format!("http://127.0.0.1:{}", c.port).as_str());
    if !ours {
        return;
    }
    refresh_settings_file(state, &path, c.port, &token, "system");
    // the owner opted in for Claude Code: its other folders (a second account) report here too
    for p in extra_claude_settings() {
        refresh_settings_file(state, &p, c.port, &token, "system");
    }
}

/// Script path, `statusLine.command` and script content for this OS.
fn statusline_parts(settings: &std::path::Path, port: u16, token: &str) -> (std::path::PathBuf, String, String) {
    let win = cfg!(windows);
    let script = claude_settings::statusline_script_path(settings, win);
    let cmd = claude_settings::statusline_command(&script, win);
    (script.clone(), cmd, claude_settings::statusline_script(port, token, win))
}

// ------------------------------------------------------------------ subscription plans

/// Windows toast for an in-app alert (quota reset). Text is built by the app, never by a page.
#[tauri::command]
fn notify_user(app: tauri::AppHandle, title: String, body: String) -> CmdResult<()> {
    use tauri_plugin_notification::NotificationExt;
    let t: String = title.chars().take(80).collect();
    let b: String = body.chars().take(300).collect();
    app.notification().builder().title(t).body(b).show().map_err(err)
}

/// Price and extensions the user entered for one subscription card (None clears them).
#[tauri::command]
fn set_plan_extra(state: State<AppState>, provider: String, account_id: Option<String>, extra: Option<geeknet_core::plan::PlanExtra>) -> CmdResult<()> {
    state.store(|s| s.set_plan_extra(&provider, account_id.as_deref(), extra.as_ref()))
}

#[tauri::command]
fn plan_usage(state: State<AppState>) -> CmdResult<Vec<geeknet_core::plan::PlanAccountUsage>> {
    state.store(|s| s.plan_usage(chrono::Utc::now()))
}

#[tauri::command]
fn get_session_names_enabled(state: State<AppState>) -> CmdResult<bool> {
    state.store(|s| Ok(s.get_setting(geeknet_collector::SETTING_SESSION_NAMES)?.as_deref() != Some("0")))
}

#[tauri::command]
fn set_session_names_enabled(state: State<AppState>, on: bool) -> CmdResult<()> {
    state.store(|s| {
        s.set_setting(geeknet_collector::SETTING_SESSION_NAMES, if on { "1" } else { "0" })?;
        s.audit("user", "session_names", if on { "on" } else { "off" }, "ok", None)
    })
}

/// OpenAI Codex CLI: same idea as Claude Code, in `~/.codex/config.toml` `[otel]`.
#[tauri::command]
fn codex_telemetry_plan(state: State<AppState>) -> CmdResult<Value> {
    let path = codex_settings::default_config_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let existing = read_existing(&path)?.unwrap_or_default();
    let plan = codex_settings::plan(&existing, c.port, &token, false)?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "exists": path.exists(),
        "changed": plan.changed,
        "conflict": plan.conflict,
        "token_persisted": c.token_persisted,
    }))
}

#[tauri::command]
fn codex_telemetry_apply(state: State<AppState>, force: bool) -> CmdResult<Value> {
    let path = codex_settings::default_config_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    if !c.token_persisted {
        return Err("אסימון ה־collector לא נשמר במאגר האישורים; ההגדרה תישבר בהפעלה הבאה ולכן לא נכתבה".into());
    }
    let token = state.collector_token.lock().map_err(err)?.clone();
    let existing = read_existing(&path)?.unwrap_or_default();
    let plan = codex_settings::plan(&existing, c.port, &token, force)?;
    if plan.conflict.is_some() {
        return Err("קיים יעד טלמטריה אחר ב־Codex. לא בוצע שינוי".into());
    }
    let backup = if plan.changed { codex_settings::apply(&path, &plan).map_err(err)? } else { None };
    state.store(|s| s.audit("user", "codex_telemetry_apply", &path.to_string_lossy(), "ok", backup.as_ref().map(|b| b.to_string_lossy().into_owned()).as_deref()))?;
    Ok(json!({"backup": backup.map(|b| b.to_string_lossy().into_owned()), "changed": plan.changed}))
}

/// Gemini CLI: `telemetry` block of `~/.gemini/settings.json`.
#[tauri::command]
fn gemini_telemetry_plan(state: State<AppState>) -> CmdResult<Value> {
    let path = gemini_settings::default_settings_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let plan = gemini_settings::plan(&gemini_settings::read(&path)?, c.port, &token, false)?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "exists": path.exists(),
        "changed": plan.changed,
        "conflict": plan.conflict,
        "token_persisted": c.token_persisted,
    }))
}

#[tauri::command]
fn gemini_telemetry_apply(state: State<AppState>, force: bool) -> CmdResult<Value> {
    let path = gemini_settings::default_settings_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    if !c.token_persisted {
        return Err("אסימון ה־collector לא נשמר במאגר האישורים; ההגדרה תישבר בהפעלה הבאה ולכן לא נכתבה".into());
    }
    let token = state.collector_token.lock().map_err(err)?.clone();
    let plan = gemini_settings::plan(&gemini_settings::read(&path)?, c.port, &token, force)?;
    if plan.conflict.is_some() {
        return Err("קיים יעד טלמטריה אחר ב־Gemini CLI. לא בוצע שינוי".into());
    }
    let backup = if plan.changed { gemini_settings::apply(&path, &plan).map_err(err)? } else { None };
    state.store(|s| s.audit("user", "gemini_telemetry_apply", &path.to_string_lossy(), "ok", backup.as_ref().map(|b| b.to_string_lossy().into_owned()).as_deref()))?;
    Ok(json!({"backup": backup.map(|b| b.to_string_lossy().into_owned()), "changed": plan.changed}))
}

/// Antigravity CLI: our relay script as its `statusLine` (quota, conversation name, tokens).
fn antigravity_parts(port: u16, token: &str) -> CmdResult<(std::path::PathBuf, std::path::PathBuf, String, String)> {
    let path = antigravity_cli::default_settings_path().ok_or("home directory not found")?;
    let win = cfg!(windows);
    let script = claude_settings::statusline_script_path(&path, win);
    let cmd = claude_settings::statusline_command(&script, win);
    let content = claude_settings::statusline_script_to(&antigravity_cli::statusline_url(port), token, win);
    Ok((path, script, cmd, content))
}

#[tauri::command]
fn antigravity_plan(state: State<AppState>) -> CmdResult<Value> {
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let (path, _, cmd, _) = antigravity_parts(c.port, &token)?;
    let plan = antigravity_cli::plan(&antigravity_cli::read(&path)?, &cmd, false)?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "exists": path.exists(),
        "cli_folder": antigravity_cli::present(),
        "changed": plan.changed,
        "conflict": plan.conflict,
        "token_persisted": c.token_persisted,
    }))
}

#[tauri::command]
fn antigravity_apply(state: State<AppState>, force: bool) -> CmdResult<Value> {
    let c = state.collector.lock().map_err(err)?.clone();
    if !c.token_persisted {
        return Err("אסימון ה־collector לא נשמר במאגר האישורים; ההגדרה תישבר בהפעלה הבאה ולכן לא נכתבה".into());
    }
    let token = state.collector_token.lock().map_err(err)?.clone();
    let (path, script, cmd, content) = antigravity_parts(c.port, &token)?;
    let plan = antigravity_cli::plan(&antigravity_cli::read(&path)?, &cmd, force)?;
    if plan.conflict.is_some() {
        return Err("ב־Antigravity CLI כבר מוגדרת שורת סטטוס אחרת. לא בוצע שינוי".into());
    }
    if let Some(d) = script.parent() {
        std::fs::create_dir_all(d).map_err(err)?;
    }
    claude_settings::write_statusline_script(&script, &content).map_err(err)?;
    let backup = if plan.changed { antigravity_cli::apply(&path, &plan).map_err(err)? } else { None };
    state.store(|s| s.audit("user", "antigravity_statusline_apply", &path.to_string_lossy(), "ok", backup.as_ref().map(|b| b.to_string_lossy().into_owned()).as_deref()))?;
    Ok(json!({"backup": backup.map(|b| b.to_string_lossy().into_owned()), "changed": plan.changed}))
}

/// Keep our Antigravity relay script current (new port/token) once the user has set it up.
fn refresh_antigravity_script(state: &AppState) {
    let Ok(c) = state.collector.lock().map(|c| c.clone()) else { return };
    if !c.token_persisted || !c.running {
        return;
    }
    let Ok(token) = state.collector_token.lock().map(|t| t.clone()) else { return };
    let Ok((path, script, cmd, content)) = antigravity_parts(c.port, &token) else { return };
    let ours = antigravity_cli::read(&path).ok().and_then(|v| v.pointer("/statusLine/command").and_then(|x| x.as_str()).map(|x| x == cmd)).unwrap_or(false);
    if ours {
        let _ = claude_settings::write_statusline_script(&script, &content);
    }
}

/// Grok Build: `[telemetry]` table of `~/.grok/config.toml` (CLI). The desktop app needs no setup.
#[tauri::command]
fn grok_telemetry_plan(state: State<AppState>) -> CmdResult<Value> {
    let path = grok_settings::default_config_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let plan = grok_settings::plan(&read_existing(&path)?.unwrap_or_default(), c.port, &token, false)?;
    Ok(json!({
        "path": path.to_string_lossy(),
        "exists": path.exists(),
        "cli_present": grok_settings::present(),
        "desktop_present": grok_desktop::present() || grok_daemon_log::present(),
        "changed": plan.changed,
        "conflict": plan.conflict,
        "token_persisted": c.token_persisted,
    }))
}

#[tauri::command]
fn grok_telemetry_apply(state: State<AppState>, force: bool) -> CmdResult<Value> {
    let path = grok_settings::default_config_path().ok_or("home directory not found")?;
    let c = state.collector.lock().map_err(err)?.clone();
    if !c.token_persisted {
        return Err("אסימון ה־collector לא נשמר במאגר האישורים; ההגדרה תישבר בהפעלה הבאה ולכן לא נכתבה".into());
    }
    let token = state.collector_token.lock().map_err(err)?.clone();
    let existing = read_existing(&path)?.unwrap_or_default();
    let plan = grok_settings::plan(&existing, c.port, &token, force)?;
    if plan.conflict.is_some() {
        return Err("קיים יעד טלמטריה אחר ב־Grok Build. לא בוצע שינוי".into());
    }
    let backup = if plan.changed { grok_settings::apply(&path, &plan).map_err(err)? } else { None };
    state.store(|s| s.audit("user", "grok_telemetry_apply", &path.to_string_lossy(), "ok", backup.as_ref().map(|b| b.to_string_lossy().into_owned()).as_deref()))?;
    Ok(json!({"backup": backup.map(|b| b.to_string_lossy().into_owned()), "changed": plan.changed}))
}

/// One `/usage` check (for one Claude Code folder) → state; the windows are stored under the account's e-mail.
fn claude_usage_one(store: &Store, app: &AppHandle, exe: Option<&str>, cwd: &std::path::Path, dir: Option<&std::path::Path>, who: &mut Vec<Option<claude_usage::Auth>>) -> Result<Value, String> {
    let (auth, outcome) = claude_usage::check_who(exe, cwd, dir);
    who.push(auth);
    Ok(match outcome {
        claude_usage::Outcome::Report { windows, email } => {
            let sid = geeknet_core::plan::usage_session_id(email.as_deref());
            if let Some(e) = &email {
                store.set_session_email(&sid, e).map_err(err)?;
            }
            let n = windows.len();
            let report = geeknet_core::plan::StatusReport { session_id: sid, session_name: None, model: None, client_version: None, windows, observed_at: None };
            if store.record_status(&report, "anthropic", claude_usage::SOURCE).map_err(err)? {
                let _ = app.emit("data-changed", ());
            }
            json!({"state": "ok", "windows": n})
        }
        claude_usage::Outcome::LoginNeeded => json!({"state": "login_needed"}),
        claude_usage::Outcome::NotFound => json!({"state": "not_found"}),
        claude_usage::Outcome::NoReport => json!({"state": "no_report"}),
        claude_usage::Outcome::Charged => {
            store.set_setting(claude_usage::SETTING_BLOCKED, "1").map_err(err)?;
            store.audit("system", "claude_usage_check", "/usage", "stopped: the command reached a model", None).map_err(err)?;
            json!({"state": "charged"})
        }
        claude_usage::Outcome::Failed(e) => json!({"state": "error", "detail": err(e)}),
    })
}

/// The Claude accounts signed in on this computer: what `auth status` answered per folder, else the account that
/// folder's own state file names. Saved only when every folder was asked, so an account is never dropped by a failure.
fn save_claude_sign_ins(store: &Store, who: &[Option<claude_usage::Auth>], dirs: &[Option<geeknet_collector::claude_dirs::ClaudeDir>]) -> CmdResult<()> {
    let now = chrono::Utc::now();
    let before = store.sign_ins("anthropic", now).map_err(err)?.unwrap_or_default();
    let mut list: Vec<geeknet_core::signin::SignIn> = vec![];
    let mut asked = false;
    for (auth, dir) in who.iter().zip(dirs) {
        let file = dir.as_ref().map(|d| d.account()).unwrap_or_default();
        if auth.as_ref().is_some_and(|a| !a.logged_in) {
            asked = true;
            continue;
        }
        let a = auth.clone().unwrap_or_default();
        let email = a.email.or(file.email.clone());
        if email.is_none() && file.account_id.is_none() {
            asked |= auth.is_some();
            continue;
        }
        asked = true;
        let same = email.is_some() && email.as_deref().map(str::to_lowercase) == file.email.as_deref().map(str::to_lowercase);
        let account_id = file.account_id.filter(|_| same);
        // the id and the e-mail belong together: without this the quota of an account with no conversation yet has no owner
        if let (Some(id), Some(e)) = (&account_id, &email) {
            store.set_account_label(id, Some(e), file.organization_id.as_deref()).map_err(err)?;
        }
        // without its limits this check can't tell Ultra from Max: what the last full check found stays
        let known_ultra = !a.limits_read && email.is_some() && before.iter().any(|s| s.email == email && s.plan.as_deref() == Some("ultra"));
        let plan = if a.plan.as_deref() == Some("max") && known_ultra { Some("ultra".into()) } else { a.plan };
        if !list.iter().any(|s| s.email == email && s.account_id == account_id) {
            list.push(geeknet_core::signin::SignIn { provider: "anthropic".into(), account_id, email, plan, seen_at: now, resets: None, month_tokens: None });
        }
    }
    if asked {
        store.set_sign_ins("anthropic", &list).map_err(err)?;
    }
    Ok(())
}

/// One word for the header: a working account anywhere beats a folder without a sign-in.
fn claude_state(accounts: &[Value]) -> &'static str {
    let any = |w: &str| accounts.iter().any(|a| a["state"] == w);
    ["charged", "ok", "error", "no_report", "login_needed", "not_found"].into_iter().find(|w| any(w)).unwrap_or("not_found")
}

/// What one folder says about its account. No answer from `auth status` = not known, never "signed out".
fn claude_answer(auth: Option<&claude_usage::Auth>, file: &geeknet_collector::claude_dirs::DirAccount) -> geeknet_core::accountwatch::Answer {
    use geeknet_core::accountwatch::Answer;
    match auth {
        None => Answer::Unknown,
        Some(a) if !a.logged_in => Answer::SignedOut,
        Some(a) => {
            let same = a.email.is_none() || matches!((&a.email, &file.email), (Some(x), Some(y)) if x.eq_ignore_ascii_case(y));
            Answer::SignedIn { account_id: file.account_id.clone().filter(|_| same), email: a.email.clone().or(file.email.clone()) }
        }
    }
}

/// Run Claude Code's `/usage` once and store the plan windows (incl. per model). `manual` = the
/// user asked: clears a previous "charged" stop. Returns the new state.
fn claude_usage_run(state: &AppState, app: &AppHandle, manual: bool) -> Value {
    use std::sync::atomic::Ordering;
    if state.claude_usage_busy.swap(true, Ordering::SeqCst) {
        return state.claude_usage.lock().map(|v| v.clone()).unwrap_or(json!({"state": "busy"}));
    }
    let result = (|| -> Result<Value, String> {
        let store = state.live_store()?;
        if manual {
            store.set_setting(claude_usage::SETTING_BLOCKED, "0").map_err(err)?;
        } else if store.get_setting(claude_usage::SETTING_BLOCKED).map_err(err)?.as_deref() == Some("1") {
            return Ok(json!({"state": "charged"}));
        }
        let exe: Option<String> = None;
        let cwd = state.inner.lock().map_err(err)?.data_dir.clone();
        let mut places = geeknet_collector::claude_dirs::config_dirs();
        // Claude Code's usual folder is asked also before it exists, unless he only works from others
        if places.is_empty() {
            places.push(geeknet_collector::claude_dirs::usual_dir().ok_or("home directory not found")?);
        }
        let known = store.watched_accounts().map_err(err)?;
        let (mut who, mut dirs, mut accounts, mut answers) = (vec![], vec![], vec![], vec![]);
        for d in places {
            let place = accounts::place_of(&d);
            let dir = (!d.is_default).then_some(d.root.as_path());
            let mut one = vec![];
            let mut r = claude_usage_one(&store, app, exe.as_deref(), &cwd, dir, &mut one)?;
            // an account that was signed in here and suddenly is not: asked once more before anything is said
            if r["state"] == "login_needed" && known.iter().any(|w| w.connected && w.provider == "anthropic" && w.place == place) {
                std::thread::sleep(std::time::Duration::from_secs(5));
                one.clear();
                r = claude_usage_one(&store, app, exe.as_deref(), &cwd, dir, &mut one)?;
            }
            let mut auth = one.pop().flatten();
            // the sign-in is there, but Claude Code says that it has to be done again
            if r["state"] == "login_needed" {
                if let Some(a) = auth.as_mut() {
                    a.logged_in = false;
                }
            }
            let email = auth.as_ref().and_then(|a| a.email.clone()).or_else(|| d.account().email);
            accounts.push(json!({"place": place, "folder": d.root.to_string_lossy(), "usual": d.is_default, "added": accounts::is_added(&store, &d.root), "email": email, "state": r["state"]}));
            who.push(auth);
            dirs.push(Some(d));
            if r["state"] == "charged" {
                break;
            }
        }
        let first = json!({"state": claude_state(&accounts), "accounts": accounts});
        if first["state"] != "charged" {
            save_claude_sign_ins(&store, &who, &dirs)?;
            for (auth, dir) in who.iter().zip(&dirs) {
                let Some(d) = dir else { continue };
                answers.push((accounts::place_of(d), claude_answer(auth.as_ref(), &d.account())));
            }
            store.watch_accounts("anthropic", &answers, true).map_err(err)?;
            let _ = app.emit("accounts-changed", ());
            let _ = app.emit("data-changed", ()); // the cards say who is signed in
        }
        Ok(first)
    })();
    let mut v = result.unwrap_or_else(|e| json!({"state": "error", "detail": e}));
    v["at"] = json!(chrono::Utc::now().to_rfc3339());
    if let Ok(mut g) = state.claude_usage.lock() {
        *g = v.clone();
    }
    state.claude_usage_busy.store(false, Ordering::SeqCst);
    v
}

/// One read of Antigravity's own quota (only when the owner switched it on). Returns the state shown in Settings.
async fn antigravity_local_run(app: &AppHandle) -> Value {
    let out = antigravity_local::check().await;
    let st = app.state::<AppState>();
    let v = match out {
        antigravity_local::Outcome::Report { windows, email } => {
            let n = windows.len();
            let r = antigravity_local::report(email.as_deref(), windows);
            let saved = st.store(|s| {
                let mut changed = false;
                if let Some(e) = &email {
                    changed |= s.set_account_label(&antigravity_cli::account_id(e), Some(e), None)?;
                    s.note_sign_in(geeknet_collector::antigravity_sign_in(e, None))?;
                    let who = geeknet_core::accountwatch::Answer::SignedIn { account_id: None, email: Some(e.clone()) };
                    s.watch_accounts("google", &[("antigravity".into(), who)], false)?;
                    s.set_session_email(&r.session_id, e)?;
                }
                changed |= s.record_status(&r, antigravity_cli::PROVIDER, antigravity_local::SOURCE)?;
                Ok(changed)
            });
            if saved.as_ref().is_ok_and(|c| *c) {
                let _ = app.emit("data-changed", ());
            }
            match saved {
                Ok(_) => json!({"state": if n > 0 { "ok" } else { "no_quota" }, "quotas": n}),
                Err(e) => json!({"state": "error", "detail": e}),
            }
        }
        antigravity_local::Outcome::NotRunning => json!({"state": "not_running"}),
        antigravity_local::Outcome::NoAnswer => json!({"state": "no_answer"}),
    };
    let mut v = v;
    v["at"] = json!(chrono::Utc::now().to_rfc3339());
    let _ = st.store(|s| s.set_setting("antigravity_local_last", &v.to_string()));
    v
}

fn antigravity_local_on(state: &AppState) -> bool {
    state.live_store().ok().and_then(|s| s.get_setting(antigravity_local::SETTING_ON).ok()).flatten().as_deref() == Some("1")
}

#[tauri::command]
fn antigravity_local_state(state: State<AppState>) -> CmdResult<Value> {
    let s = state.live_store()?;
    let mut v: Value = s.get_setting("antigravity_local_last").map_err(err)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({"state": "never"}));
    v["on"] = json!(s.get_setting(antigravity_local::SETTING_ON).map_err(err)?.as_deref() == Some("1"));
    Ok(v)
}

#[tauri::command]
async fn set_antigravity_local(app: AppHandle, on: bool) -> CmdResult<Value> {
    {
        let st = app.state::<AppState>();
        let s = st.live_store()?;
        s.set_setting(antigravity_local::SETTING_ON, if on { "1" } else { "0" }).map_err(err)?;
        s.audit("user", "antigravity_local", if on { "on" } else { "off" }, "ok", None).map_err(err)?;
    }
    Ok(if on { antigravity_local_run(&app).await } else { json!({"state": "off", "on": false}) })
}

#[tauri::command]
async fn antigravity_local_refresh(app: AppHandle) -> CmdResult<Value> {
    if !antigravity_local_on(&app.state::<AppState>()) {
        return Err("הקריאה מ־Antigravity כבויה".into());
    }
    Ok(antigravity_local_run(&app).await)
}

#[tauri::command]
fn claude_usage_state(state: State<AppState>) -> CmdResult<Value> {
    let mut v = state.claude_usage.lock().map_err(err)?.clone();
    let store = state.live_store()?;
    v["auto"] = json!(store.get_setting(claude_usage::SETTING_POLL).map_err(err)?.as_deref() != Some("0"));
    Ok(v)
}

#[tauri::command]
async fn claude_usage_refresh(app: AppHandle) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        claude_usage_run(&st, &app, true)
    })
    .await
    .map_err(err)
}

#[tauri::command]
fn set_claude_usage_auto(state: State<AppState>, on: bool) -> CmdResult<()> {
    let store = state.live_store()?;
    store.set_setting(claude_usage::SETTING_POLL, if on { "1" } else { "0" }).map_err(err)?;
    store.audit("user", "claude_usage_auto", if on { "on" } else { "off" }, "ok", None).map_err(err)
}

/// Per tool: is it connected, and did data really arrive? `state` is one of
/// `counted` (data arrived), `waiting` (connected, nothing arrived yet), `not_connected`.
/// Nothing is assumed: "counted" only when observations from that tool are stored.
#[tauri::command]
fn browser_extension_status() -> Value {
    browser_ext::status()
}

#[tauri::command]
fn browser_extension_setup(state: State<AppState>) -> CmdResult<Value> {
    let r = browser_ext::setup()?;
    state.store(|s| s.audit("user", "browser_extension_setup", r["folder"].as_str().unwrap_or(""), "ok", Some(&r["registered"].to_string())))?;
    Ok(r)
}

#[tauri::command]
fn tool_status(state: State<AppState>) -> CmdResult<Value> {
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let activity = state.store(|s| s.source_activity())?;
    let seen = |sources: &[&str]| -> (i64, Option<String>) {
        let mut n = 0;
        let mut last: Option<String> = None;
        for (src, count, at) in &activity {
            if sources.contains(&src.as_str()) {
                n += count;
                if at > &last {
                    last = at.clone();
                }
            }
        }
        (n, last)
    };
    let entry = |id: &str, connected: bool, sources: &[&str]| {
        let (n, last) = seen(sources);
        let st = if n > 0 { "counted" } else if connected { "waiting" } else { "not_connected" };
        json!({"tool": id, "state": st, "observations": n, "last_at": last})
    };
    let claude_ok = claude_settings::default_settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| claude_settings::plan(&v, c.port, &token, false, None).ok())
        .is_some_and(|p| p.conflicts.is_empty() && p.changed_keys.is_empty());
    let codex_ok = codex_logs::sessions_dir().is_some_and(|d| d.is_dir())
        || codex_settings::default_config_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| codex_settings::points_here(&t, c.port, &token));
    let gemini_ok = gemini_settings::default_settings_path()
        .and_then(|p| gemini_settings::read(&p).ok())
        .filter(|v| !v.is_null())
        .and_then(|v| gemini_settings::plan(&v, c.port, &token, false).ok())
        .is_some_and(|p| p.conflict.is_none() && !p.changed);
    let antigravity_ok = antigravity_parts(c.port, &token)
        .ok()
        .and_then(|(p, _, cmd, _)| antigravity_cli::read(&p).ok().and_then(|v| v.pointer("/statusLine/command").and_then(|x| x.as_str()).map(|x| x == cmd)))
        .unwrap_or(false);
    let grok_ok = grok_desktop::present()
        || grok_daemon_log::present()
        || grok_settings::default_config_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| grok_settings::points_here(&t, c.port, &token));
    Ok(json!([
        entry("grok_build", grok_ok, &[grok_daemon_log::SOURCE, grok_desktop::SOURCE, "grok_build_otel"]),
        entry("claude_code", claude_ok, &["claude_code_otel"]),
        entry("codex", codex_ok, &[codex_logs::SOURCE, "codex_otel"]),
        entry("gemini_cli", gemini_ok, &["gemini_cli_otel"]),
        entry("antigravity_cli", antigravity_ok, &[antigravity_cli::SOURCE]),
        // installed but never measurable: no local record, no telemetry (see gemini_desktop.rs)
        json!({"tool": "gemini_app", "state": if gemini_desktop::present() { "unsupported" } else { "not_connected" }, "observations": 0, "last_at": null}),
        entry("gateway", state.gateway.lock().map_err(err)?.running, &["gateway"]),
        entry("browser", browser_ext::installed(), &["chrome_ext", "chrome_ext_message"]),
    ]))
}

/// Connection check per provider: each step is a real local check (files present, configuration
/// pointing here, data actually received), never a guess. Paid calls are never made.
#[tauri::command]
fn provider_diagnostics(state: State<AppState>) -> CmdResult<Value> {
    let since = (chrono::Utc::now() - chrono::Duration::hours(24)).to_rfc3339();
    let act = state.store(|s| s.provider_source_activity(&since))?;
    let get = |prov: &str, src: &str| act.iter().find(|(p, s, ..)| p.as_deref() == Some(prov) && s == src).map(|(_, _, n, d, at)| json!({ "total": n, "day": d, "last_at": at }));
    let ext = browser_ext::installed();
    let c = state.collector.lock().map_err(err)?.clone();
    let token = state.collector_token.lock().map_err(err)?.clone();
    let gemini_cfg = gemini_settings::default_settings_path()
        .and_then(|p| gemini_settings::read(&p).ok())
        .filter(|v| !v.is_null())
        .and_then(|v| gemini_settings::plan(&v, c.port, &token, false).ok())
        .is_some_and(|p| p.conflict.is_none() && !p.changed);
    let grok_cli_cfg = grok_settings::default_config_path().and_then(|p| std::fs::read_to_string(p).ok()).is_some_and(|t| grok_settings::points_here(&t, c.port, &token));
    let web = |prov: &str| json!({ "extension_installed": ext, "pages": get(prov, "chrome_ext"), "messages": get(prov, "chrome_ext_message") });
    Ok(json!({
        "collector_running": c.running,
        "anthropic": { "web": web("anthropic"), "otel": get("anthropic", "claude_code_otel") },
        "openai": { "web": web("openai"), "codex_files": get("openai", codex_logs::SOURCE), "otel": get("openai", "codex_otel") },
        "google": { "web": web("google"), "desktop_app_present": gemini_desktop::present(), "cli_configured": gemini_cfg, "otel": get("google", "gemini_cli_otel") },
        "xai": { "web": web("xai"), "desktop_present": grok_desktop::present() || grok_daemon_log::present(), "desktop": get("xai", grok_desktop::SOURCE), "desktop_log": get("xai", grok_daemon_log::SOURCE), "cli_configured": grok_cli_cfg, "otel": get("xai", "grok_build_otel") },
    }))
}

#[tauri::command]
fn probe_environment() -> Vec<env_probe::Component> {
    env_probe::probe()
}

// ------------------------------------------------------------------ setup

fn collector_token() -> (String, bool) {
    match keyring_entry("collector-token").and_then(|e| match e.get_password() {
        Ok(t) => Ok(t),
        Err(keyring::Error::NoEntry) => {
            let t = geeknet_collector::new_token();
            e.set_password(&t).map_err(err)?;
            Ok(t)
        }
        Err(e) => Err(err(e)),
    }) {
        Ok(t) => (t, true),
        // No silent plaintext fallback: an ephemeral token is used and the UI says so.
        Err(_) => (geeknet_collector::new_token(), false),
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "פתיחת GeekNet_Cashier", true, None::<&str>)?;
    let mini = MenuItem::with_id(app, "mini", "חלון מכסות קטן", true, None::<&str>)?;
    let status = MenuItem::with_id(app, "status", "ניטור: פעיל כל עוד האפליקציה רצה", false, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop_all", "עצירת כל הפעילות המנוהלת", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "יציאה מלאה (עוצר את הניטור)", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &mini, &status, &sep, &stop, &sep, &quit])?;
    let mut b = TrayIconBuilder::with_id("main").tooltip("GeekNet_Cashier").menu(&menu).show_menu_on_left_click(true);
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.on_menu_event(|app, ev| match ev.id.as_ref() {
        "open" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        "mini" => {
            let _ = show_mini(app);
        }
        "stop_all" => {
            let st = app.state::<AppState>();
            let n = stop_all(&st, "tray").unwrap_or(0);
            let _ = app.emit("managed-stopped", n);
        }
        "quit" => {
            let st = app.state::<AppState>();
            let _ = stop_all(&st, "quit");
            app.exit(0);
        }
        _ => {}
    })
    .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
/// The updater is enabled only in builds whose config carries an updater public key
/// (added by the release workflow); otherwise the app says "not configured" honestly.
fn updater_pubkey_configured(ctx: &tauri::Context<tauri::Wry>) -> bool {
    ctx.config().plugins.0.get("updater").and_then(|u| u.get("pubkey")).and_then(|p| p.as_str()).is_some_and(|p| !p.trim().is_empty())
}

static UPDATER_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> CmdResult<Value> {
    if !UPDATER_ON.get().copied().unwrap_or(false) {
        return Ok(json!({"configured": false}));
    }
    use tauri_plugin_updater::UpdaterExt;
    let u = app.updater().map_err(err)?;
    match u.check().await.map_err(err)? {
        Some(up) => {
            set_main_title(&app, Some(&up.version));
            Ok(json!({"configured": true, "available": true, "version": up.version, "notes": up.body, "date": up.date.map(|d| d.to_string())}))
        }
        None => {
            set_main_title(&app, None);
            Ok(json!({"configured": true, "available": false}))
        }
    }
}

/// Main window title: the installed version, and a dot with the new version while an update waits.
fn main_title(version: &str, pending: Option<&str>) -> String {
    match pending {
        Some(v) => format!("GeekNet_Cashier {version}  ● עדכון {v} ממתין"),
        None => format!("GeekNet_Cashier {version}"),
    }
}

fn set_main_title(app: &AppHandle, pending: Option<&str>) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_title(&main_title(&app.package_info().version.to_string(), pending));
    }
}

/// Download, verify the signature (done by the plugin) and run the installer. Refused while managed
/// runs are active so an update never interrupts them; never restarts the app silently.
#[tauri::command]
async fn install_update(app: tauri::AppHandle, state: State<'_, AppState>) -> CmdResult<String> {
    if !UPDATER_ON.get().copied().unwrap_or(false) {
        return Err("עדכון אוטומטי לא מוגדר בגרסה זו".into());
    }
    let active = state.runs.lock().map_err(err)?.len();
    if active > 0 {
        return Err(format!("ריצות מנוהלות פעילות עכשיו: {active}. לפני העדכון צריך לעצור הכל במסך סוכנים, או להמתין לסיום"));
    }
    use tauri_plugin_updater::UpdaterExt;
    let u = app.updater().map_err(err)?;
    let Some(up) = u.check().await.map_err(err)? else { return Ok("אין עדכון זמין".into()) };
    let v = up.version.clone();
    up.download_and_install(|_, _| {}, || {}).await.map_err(|e| format!("העדכון נכשל ולא הותקן (החתימה או ההורדה לא תקינות): {}", err(e)))?;
    state.store(|s| s.audit("user", "update_installed", &v, "ok", None))?;
    Ok(format!("גרסה {v} הותקנה. כדי להשלים צריך לסגור את האפליקציה ולפתוח אותה מחדש"))
}

pub fn run() {
    let ctx = tauri::generate_context!();
    let updater_on = updater_pubkey_configured(&ctx);
    let _ = UPDATER_ON.set(updater_on);
    // single-instance must be the first plugin
    let mut builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.set_focus();
        }
    }));
    if updater_on {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    // Start with Windows (current user's Run key; no admin rights, no service).
    builder = builder.plugin(tauri_plugin_notification::init());
    builder = builder.plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![AUTOSTART_ARG])));
    builder
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let live = data_dir.join("cashier.sqlite");
            // a restore the user asked for: the files are swapped here, before anything opens them
            restore_cmds::on_start(app.handle(), &data_dir)?;
            let store = Store::open(&live).map_err(|e| Box::<dyn std::error::Error>::from(err(e)))?;
            // Runs from a previous session are no longer owned: never restart them.
            store.recover_after_restart().ok();
            // Bundled dated official prices (never overwrites user edits).
            store.seed_prices().ok();
            accounts::load(&store, &data_dir);
            let (token, persisted) = collector_token();
            let runs: Arc<Mutex<HashMap<String, ManagedProcess>>> = Default::default();
            app.manage(AppState {
                inner: Mutex::new(Inner { data_dir: data_dir.clone(), demo: false, store }),
                collector: Mutex::new(CollectorInfo { running: false, addr: None, port: geeknet_collector::DEFAULT_PORT, token_persisted: persisted, error: None }),
                collector_stats: Mutex::new(None),
                collector_token: Mutex::new(token.clone()),
                gateway: Mutex::new(GatewayInfo { running: false, port: geeknet_collector::gateway::DEFAULT_GATEWAY_PORT, error: None }),
                gateway_stats: Mutex::new(None),
                run_runtimes: Mutex::new(HashMap::new()),
                runs: runs.clone(),
                claude_usage: Mutex::new(json!({"state": "never"})),
                claude_usage_busy: Default::default(),
            });

            // Claude plan usage per model: first check 30 s after start, then every 10 minutes
            {
                let h = app.handle().clone();
                std::thread::Builder::new().name("geeknet-claude-usage".into()).spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(30));
                    loop {
                        let st = h.state::<AppState>();
                        let auto = st.live_store().ok().and_then(|s| s.get_setting(claude_usage::SETTING_POLL).ok()).flatten().as_deref() != Some("0");
                        if auto {
                            claude_usage_run(&st, &h, false);
                        }
                        std::thread::sleep(std::time::Duration::from_secs(600));
                    }
                })?;
            }

            // Antigravity's own quota (only when switched on): every 5 minutes
            {
                let h = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(40)).await;
                    loop {
                        if antigravity_local_on(&h.state::<AppState>()) {
                            antigravity_local_run(&h).await;
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                    }
                });
            }

            // collector
            let handle = app.handle().clone();
            let h2 = handle.clone();
            let started = tauri::async_runtime::block_on(geeknet_collector::start(
                live.clone(),
                token,
                geeknet_collector::DEFAULT_PORT,
                machine_name(),
                Some(Box::new(move || {
                    // at most one refresh a second: a first full read of old session files ingests
                    // tens of thousands of lines, and one event each flooded the screens (seen on the
                    // client's PC, 2026-12-21). The screens also reload every 30 s.
                    use std::sync::atomic::{AtomicI64, Ordering};
                    static LAST: AtomicI64 = AtomicI64::new(0);
                    let now = chrono::Utc::now().timestamp_millis();
                    if now - LAST.load(Ordering::Relaxed) >= 1000 {
                        LAST.store(now, Ordering::Relaxed);
                        let _ = h2.emit("data-changed", ());
                    }
                })),
            ));
            {
                let st = handle.state::<AppState>();
                let mut c = st.collector.lock().unwrap();
                match started {
                    Ok(h) => {
                        c.running = true;
                        c.addr = Some(h.addr.to_string());
                        *st.collector_stats.lock().unwrap() = Some(h.stats.clone());
                        // Codex's own session files: tokens + plan quota, no setup needed
                        codex_logs::spawn_scanner(h.tx.clone(), machine_name(), h.addr.port(), st.collector_token.lock().unwrap().clone());
                        // ChatGPT desktop app, Chat mode: conversation names and activity (tokens unknown)
                        geeknet_collector::codex_catalog::spawn_scanner(h.tx.clone(), machine_name());
                        // Antigravity CLI: its own `agy usage --json` every 5 min (quota only, no turns)
                        agy_usage::spawn(h.tx.clone(), machine_name());
                        browser_ext::refresh_if_installed();
                        browser_ext::write_collector_port(h.addr.port());
                        // Claude Code session files: conversation names + project folder, read-only
                        geeknet_collector::claude_transcripts::spawn_scanner(h.tx.clone());
                        // Grok Build desktop app: sent messages from its own local state, read-only
                        grok_desktop::spawn_scanner(h.tx.clone(), machine_name());
                        // Grok Build's agent log (~/.grok): real token counts per model call, read-only
                        grok_daemon_log::spawn_scanner(h.tx.clone(), machine_name());
                        // Grok Bot desktop app: its weekly usage meter, from its own local cache file
                        geeknet_collector::grok_bot::spawn_scanner(h.tx.clone());
                        // API gateway shares the collector's writer queue
                        let gw = tauri::async_runtime::block_on(geeknet_collector::gateway::start_gateway(
                            live.clone(),
                            h.tx.clone(),
                            geeknet_collector::gateway::DEFAULT_GATEWAY_PORT,
                            machine_name(),
                        ));
                        let mut g = st.gateway.lock().unwrap();
                        match gw {
                            Ok(gh) => {
                                g.running = true;
                                *st.gateway_stats.lock().unwrap() = Some(gh.stats.clone());
                                std::mem::forget(gh);
                            }
                            Err(e) => g.error = Some(err(e)),
                        }
                        // keep the server alive for the app lifetime
                        std::mem::forget(h);
                    }
                    Err(e) => {
                        // e.g. port busy because another instance/agent uses it: shown in UI, not hidden
                        c.error = Some(err(e));
                    }
                }
            }

            // the collector state lock is released here: bring our Claude Code hooks up to date
            refresh_claude_settings(&handle.state::<AppState>());
            refresh_antigravity_script(&handle.state::<AppState>());

            // supervise managed processes: mark exits as completed/failed
            let h3 = handle.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let st = h3.state::<AppState>();
                let mut finished = vec![];
                if let Ok(mut m) = st.runs.lock() {
                    for (id, p) in m.iter_mut() {
                        if let Ok(Some(s)) = p.try_wait() {
                            finished.push((id.clone(), s.success()));
                        }
                    }
                    for (id, _) in &finished {
                        m.remove(id);
                    }
                }
                if let Ok(mut rr) = st.run_runtimes.lock() {
                    for (id, _) in &finished {
                        rr.remove(id);
                    }
                }
                for (id, ok) in finished {
                    let _ = st.store(|s| s.transition_run(&id, if ok { RunState::Completed } else { RunState::Failed }, "system"));
                    let _ = h3.emit("data-changed", ());
                }
            });

            // loop guard deadlines, stop queue, heartbeat and exchange rates live in the background
            biz_cmds::spawn_background(handle.clone());
            offers_cmds::spawn(handle.clone());
            codex_account::spawn(handle.clone());
            build_tray(app)?;
            set_main_title(app.handle(), None);
            autostart_first_run(app.handle());
            Ok(())
        })
        .on_window_event(|w, e| {
            // Closing the window hides it; monitoring continues until "Quit" in the tray.
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                let _ = w.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            import_billing,
            billing_overview,
            check_update,
            install_update,
            set_demo_mode,
            summary,
            plan_usage,
            get_session_names_enabled,
            set_session_names_enabled,
            list_requests,
            export_csv,
            backup_now,
            restore_cmds::list_backups,
            restore_cmds::check_backup,
            restore_cmds::restore_backup,
            restore_cmds::restore_result,
            restore_cmds::dismiss_restore_result,
            restore_cmds::open_backups_folder,
            purge_older_than_days,
            audit_log,
            list_accounts,
            add_account,
            set_account_key,
            test_account,
            disconnect_account,
            delete_account,
            list_budget_status,
            add_budget,
            delete_budget,
            list_alerts,
            ack_alert,
            scan_anomalies,
            price_catalog,
            upsert_price,
            list_runs,
            launch_managed,
            stop_run,
            stop_all_managed,
            stop_run_now,
            loop_check,
            loop_decision,
            focus_main_window,
            open_mini_window,
            autostart_status,
            set_autostart,
            browser_extension_setup,
            browser_extension_status,
            set_kill_switch,
            claude_telemetry_plan,
            claude_telemetry_apply,
            codex_telemetry_plan,
            codex_telemetry_apply,
            gemini_telemetry_plan,
            gemini_telemetry_apply,
            antigravity_plan,
            set_plan_extra,
            antigravity_local_state,
            set_antigravity_local,
            antigravity_local_refresh,
            notify_user,
            antigravity_apply,
            grok_telemetry_plan,
            grok_telemetry_apply,
            tool_status,
            claude_usage_state,
            claude_usage_refresh,
            set_claude_usage_auto,
            accounts::lost_accounts,
            accounts::lost_account_seen,
            accounts::connect_account,
            accounts::remove_added_account,
            codex_account::codex_account_state,
            codex_account::codex_account_refresh,
            codex_account::set_codex_account_auto,
            codex_account::codex_use_reset,
            probe_environment,
            provider_diagnostics,
            session_cmds::session_controls,
            session_cmds::session_control,
            session_cmds::session_handoff,
            biz_cmds::conv_timers,
            biz_cmds::conv_timer_action,
            biz_cmds::set_conv_timer_settings,
            biz_cmds::set_fable_alarm,
            biz_cmds::play_fable_chime,
            biz_cmds::claude_app_fable,
            biz_cmds::claude_app_probe,
            biz_cmds::claude_app_focus,
            biz_cmds::open_timers_window,
            biz_cmds::hide_timers_window,
            biz_cmds::open_conv_timer_link,
            biz_cmds::open_conversation,
            biz_cmds::subscriptions_overview,
            biz_cmds::add_subscription,
            biz_cmds::update_subscription,
            biz_cmds::link_subscription,
            biz_cmds::unlink_subscription,
            biz_cmds::delete_subscription,
            biz_cmds::set_subscription_power,
            biz_cmds::list_conversations,
            biz_cmds::conversation_sum,
            biz_cmds::saved_sums,
            biz_cmds::save_sum,
            biz_cmds::delete_sum,
            biz_cmds::conversation_filters,
            biz_cmds::assign_conversations,
            biz_cmds::project_costs,
            biz_cmds::project_rules,
            biz_cmds::save_project_rules,
            biz_cmds::choose_project_conversations,
            biz_cmds::project_view,
            biz_cmds::save_project_view,
            biz_cmds::export_project_csv,
            biz_cmds::rename_conversation,
            biz_cmds::rename_session,
            biz_cmds::set_project_alias,
            biz_cmds::link_conversation,
            biz_cmds::assign_conversation,
            biz_cmds::open_safe_url,
            biz_cmds::get_titles_from_content,
            biz_cmds::set_titles_from_content,
            biz_cmds::biz_overview,
            biz_cmds::add_client,
            biz_cmds::update_client,
            biz_cmds::set_client_logo,
            biz_cmds::add_biz_project,
            biz_cmds::update_biz_project,
            biz_cmds::map_project,
            biz_cmds::unmap_project,
            biz_cmds::list_work_items,
            biz_cmds::add_work_item,
            biz_cmds::update_work_item,
            biz_cmds::transition_work_item,
            biz_cmds::owner_approve_work_item,
            biz_cmds::work_item_history,
            biz_cmds::add_project_note,
            biz_cmds::project_timeline,
            biz_cmds::list_time_entries,
            biz_cmds::set_time_entry_billable,
            biz_cmds::set_time_entry_item,
            biz_cmds::timer_action,
            biz_cmds::add_manual_time,
            biz_cmds::approve_time_entry,
            biz_cmds::correct_time_entry,
            biz_cmds::add_contract,
            biz_cmds::update_contract_rate,
            biz_cmds::bank_entry,
            biz_cmds::bank_ledger,
            biz_cmds::decide_billing,
            biz_cmds::fx_status,
            biz_cmds::fx_refresh,
            biz_cmds::fx_set_manual,
            biz_cmds::daily_series,
            biz_cmds::get_report_tz,
            biz_cmds::set_report_tz,
            biz_cmds::get_branding,
            biz_cmds::set_branding,
            biz_cmds::set_brand_logo,
            biz_cmds::preview_report,
            biz_cmds::issue_report,
            biz_cmds::check_report_hours,
            biz_cmds::reissue_report,
            biz_cmds::list_reports,
            biz_cmds::report_html,
            biz_cmds::export_report_pdf,
            biz_cmds::open_reports_folder,
            report_cmds::report_logos,
            report_cmds::save_logo_places,
            report_cmds::get_customer_options,
            report_cmds::set_customer_options,
            report_cmds::report_file_state,
            report_cmds::open_report_pdf,
            report_cmds::approve_report_pdf,
            report_cmds::report_share_draft,
            report_cmds::share_report,
            bug_report::bug_report_details,
            bug_report::send_bug_report,
            bug_report::sent_bug_reports,
            bug_report::capture_app_window,
            offers_cmds::offers_state,
            offers_cmds::offers_refresh,
            offers_cmds::answer_offers,
            offers_cmds::set_offers_popup,
            offers_cmds::open_offer,
            biz_cmds::guard_alerts,
            biz_cmds::guard_decide,
            biz_cmds::get_guard_config,
            biz_cmds::set_guard_config
        ])
        .run(ctx)
        .expect("error while running GeekNet_Cashier");
}

/// The state of a running app over a data folder of a test.
#[cfg(all(test, unix))] // its only user runs a stand-in program that is a shell script
pub(crate) fn test_state(dir: &std::path::Path) -> AppState {
    AppState {
        inner: Mutex::new(Inner { data_dir: dir.to_path_buf(), demo: false, store: Store::open(&dir.join("cashier.sqlite")).unwrap() }),
        collector: Mutex::new(CollectorInfo { running: false, addr: None, port: 0, token_persisted: false, error: None }),
        collector_stats: Mutex::new(None),
        collector_token: Mutex::new(String::new()),
        gateway: Mutex::new(GatewayInfo::default()),
        gateway_stats: Mutex::new(None),
        run_runtimes: Mutex::new(HashMap::new()),
        runs: Default::default(),
        claude_usage: Mutex::new(Value::Null),
        claude_usage_busy: Default::default(),
    }
}

#[cfg(test)]
mod sign_in_tests {
    use super::{claude_usage::Auth, save_claude_sign_ins};
    use geeknet_collector::claude_dirs::ClaudeDir;
    use geeknet_core::store::Store;

    #[test]
    fn claude_accounts_follow_every_folder_and_a_failed_check_drops_none() {
        let d = tempfile::tempdir().unwrap();
        let folder = |name: &str, id: &str, email: &str| {
            let root = d.path().join(name);
            std::fs::create_dir_all(&root).unwrap();
            std::fs::write(root.join(".claude.json"), format!(r#"{{"oauthAccount":{{"accountUuid":"{id}","emailAddress":"{email}"}}}}"#)).unwrap();
            Some(ClaudeDir { root, is_default: false })
        };
        let dirs = [folder("one", "account-1", "one@example.com"), folder("two", "account-2", "two@example.com")];
        let auth = |email: &str, plan: &str| Some(Auth { logged_in: true, email: Some(email.into()), plan: Some(plan.into()), limits_read: false });
        let s = Store::open_in_memory().unwrap();
        let now = || s.sign_ins("anthropic", chrono::Utc::now()).unwrap().map(|l| l.into_iter().map(|a| (a.account_id.unwrap_or_default(), a.email.unwrap_or_default(), a.plan)).collect::<Vec<_>>());
        save_claude_sign_ins(&s, &[None, None], &[None, None]).unwrap();
        assert_eq!(now(), None, "nothing was answered: nothing is claimed");
        save_claude_sign_ins(&s, &[auth("ONE@example.com", "max"), auth("two@example.com", "pro")], &dirs).unwrap();
        assert_eq!(now().unwrap(), [("account-1".to_string(), "ONE@example.com".to_string(), Some("max".to_string())), ("account-2".into(), "two@example.com".into(), Some("pro".into()))]);
        // one check failed: the folder's own file still names its account
        save_claude_sign_ins(&s, &[None, auth("two@example.com", "pro")], &dirs).unwrap();
        assert_eq!(now().unwrap().into_iter().map(|a| a.0).collect::<Vec<_>>(), ["account-1", "account-2"]);
        // signed in as somebody else than the file says: the file's account id is not put on that e-mail
        save_claude_sign_ins(&s, &[auth("new@example.com", "max"), Some(Auth::default())], &dirs).unwrap();
        assert_eq!(now().unwrap(), [(String::new(), "new@example.com".to_string(), Some("max".to_string()))]);
        save_claude_sign_ins(&s, &[Some(Auth::default()), Some(Auth::default())], &dirs).unwrap();
        assert_eq!(now(), Some(vec![]), "signed out everywhere");
    }

    #[test]
    fn ultra_stays_until_the_limits_say_otherwise() {
        let s = Store::open_in_memory().unwrap();
        let check = |plan: &str, limits_read: bool| {
            save_claude_sign_ins(&s, &[Some(Auth { logged_in: true, email: Some("one@example.com".into()), plan: Some(plan.into()), limits_read })], &[None]).unwrap();
            s.sign_ins("anthropic", chrono::Utc::now()).unwrap().unwrap()[0].plan.clone().unwrap()
        };
        assert_eq!(check("max", false), "max");
        assert_eq!(check("ultra", true), "ultra");
        assert_eq!(check("max", false), "ultra", "the limits were not read this time");
        assert_eq!(check("max", true), "max", "a five-hour limit is back");
        assert_eq!(check("ultra", true), "ultra");
        assert_eq!(check("pro", false), "pro", "another plan is another plan");
    }
}

#[cfg(test)]
mod title_tests {
    #[test]
    fn title_carries_version_and_marks_a_waiting_update() {
        assert_eq!(super::main_title("0.1.58", None), "GeekNet_Cashier 0.1.58");
        let t = super::main_title("0.1.58", Some("0.1.59"));
        assert!(t.starts_with("GeekNet_Cashier 0.1.58") && t.contains('●') && t.contains("0.1.59"));
    }
}
