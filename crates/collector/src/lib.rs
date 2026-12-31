//! GeekNet_Cashier local collector.
//!
//! * Listens on 127.0.0.1 only (never 0.0.0.0 by default).
//! * Every request needs `Authorization: Bearer <token>`; compared in constant time.
//! * Requests that carry a browser `Origin` header are refused (no CORS, no drive-by from web pages).
//! * Bounded queue to a single writer thread: when full we answer 503 so OTLP exporters retry
//!   (backpressure) instead of growing memory without bound.

pub mod antigravity_cli;
pub mod claude_dirs;
pub mod claude_settings;
pub mod claude_transcripts;
pub mod codex_catalog;
pub mod codex_logs;
pub mod codex_settings;
pub mod gemini_desktop;
pub mod gemini_settings;
pub mod grok_bot;
pub mod grok_daemon_log;
pub mod grok_desktop;
pub mod grok_settings;
pub mod otlp_proto;
pub mod gateway;
pub mod native;
pub mod otlp;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use geeknet_core::model::Observation;
use geeknet_core::store::Store;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::Arc;

pub const DEFAULT_PORT: u16 = 47821;
pub const QUEUE_CAPACITY: usize = 10_000;
pub const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

/// Work for the single SQLite writer thread.
#[derive(Debug, Clone)]
pub enum WriterMsg {
    Observation(Box<Observation>),
    /// From the Claude Code `SessionStart` hook: which project (folder name only) a session runs in.
    SessionProject { session_id: String, project: String },
    /// From Claude Code's own session file: its title (the user's rename or Claude Code's summary)
    /// and project folder name. The hook's project wins when both exist.
    TranscriptMeta { session_id: String, title: Option<String>, project: Option<String> },
    /// A Claude Code session seen in its own session file (`~/.claude/projects`): creates its
    /// conversation row even when no hook or telemetry from it arrived. Times are RFC 3339.
    ClaudeSession { session_id: String, channel: &'static str, started_at: String, last_at: String },
    /// From Claude Code's status line command: plan windows (% used, reset time) and conversation name.
    Status(Box<geeknet_core::plan::StatusReport>),
    /// Plan windows of another provider's tool, read from that tool's own local files.
    /// Duet's meter from claude.ai's usage page; the store finds the account it belongs to.
    ClaudePage(Box<geeknet_core::claudepage::ClaudePage>),
    ProviderStatus { report: Box<geeknet_core::plan::StatusReport>, provider: &'static str, source: &'static str },
    /// Antigravity CLI status line: quota buckets, conversation name and running token totals.
    Antigravity { report: Box<antigravity_cli::AgReport>, machine: String },
    /// From Claude Code telemetry: sign-in e-mail / organization of an account uuid.
    AccountLabel { account_id: String, email: Option<String>, organization_id: Option<String> },
    /// Claude Code gate hook: is this session's subscription switched OFF? Answered in queue order,
    /// so telemetry that arrived earlier is already stored when the question is answered.
    Gate { session_id: String, event: String, first_prompt: Option<String>, reply: SyncSender<Option<GateVerdict>> },
}

/// Why the gate hook blocks a Claude Code session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateVerdict {
    /// The session's subscription is switched OFF (subscription id).
    SubscriptionOff(String),
    /// The user stopped, paused or handed off this conversation in the app.
    Session(geeknet_core::session_ctl::SessionCtl),
}

/// Setting key: keep conversation names reported by Claude Code (default on; "0" turns it off).
pub const SETTING_SESSION_NAMES: &str = "collect_session_names";

/// Project name for a working directory: the name of the enclosing git repository's folder if there
/// is one, otherwise the folder's own name. Only the name is kept, never the full path.
pub fn project_from_cwd(cwd: &str) -> Option<String> {
    let p = std::path::Path::new(cwd.trim());
    if !p.is_absolute() {
        return None;
    }
    let root = p.ancestors().take(32).find(|a| a.join(".git").exists()).unwrap_or(p);
    root.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty())
}

#[derive(Debug, Default)]
pub struct Stats {
    pub accepted: AtomicU64,
    pub duplicates: AtomicU64,
    pub rejected_auth: AtomicU64,
    pub rejected_full: AtomicU64,
    pub ingest_errors: AtomicU64,
    pub metrics_batches: AtomicU64,
    pub queued: AtomicU64,
    pub sessions_mapped: AtomicU64,
}

#[derive(Clone)]
struct AppState {
    token: Arc<String>,
    tx: SyncSender<WriterMsg>,
    stats: Arc<Stats>,
    machine: Arc<String>,
}

pub struct CollectorHandle {
    pub addr: SocketAddr,
    pub stats: Arc<Stats>,
    /// Queue to the writer thread (shared with the API gateway).
    pub tx: SyncSender<WriterMsg>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl CollectorHandle {
    pub fn shutdown(&mut self) {
        if let Some(s) = self.shutdown.take() {
            let _ = s.send(());
        }
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn authorized(st: &AppState, h: &HeaderMap) -> Result<(), StatusCode> {
    if h.contains_key("origin") {
        st.stats.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return Err(StatusCode::FORBIDDEN);
    }
    let got = h.get("authorization").and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if st.token.is_empty() || !ct_eq(got.as_bytes(), st.token.as_bytes()) {
        st.stats.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

fn enqueue(st: &AppState, obs: Vec<Observation>) -> Result<usize, StatusCode> {
    enqueue_msgs(st, obs.into_iter().map(|o| WriterMsg::Observation(Box::new(o))))
}

fn enqueue_msgs(st: &AppState, msgs: impl IntoIterator<Item = WriterMsg>) -> Result<usize, StatusCode> {
    let mut n = 0;
    for o in msgs {
        match st.tx.try_send(o) {
            Ok(()) => {
                st.stats.queued.fetch_add(1, Ordering::Relaxed);
                n += 1
            }
            Err(TrySendError::Full(_)) => {
                st.stats.rejected_full.fetch_add(1, Ordering::Relaxed);
                return Err(StatusCode::SERVICE_UNAVAILABLE);
            }
            Err(TrySendError::Disconnected(_)) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
        }
    }
    Ok(n)
}

async fn logs(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let ct = h.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !ct.starts_with("application/json") {
        // We only implement OTLP http/json. Claude Code must use OTEL_EXPORTER_OTLP_PROTOCOL=http/json.
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let (obs, _) = otlp::observations_from_logs(&v, &st.machine);
    let labels = otlp::account_labels_from_logs(&v);
    enqueue(&st, obs)?;
    enqueue_msgs(&st, labels.into_iter().map(|(account_id, email, organization_id)| WriterMsg::AccountLabel { account_id, email, organization_id }))?;
    Ok(Json(json!({})))
}

/// Grok Build cannot keep collector headers in its config file (only in environment variables), so
/// its config points at `/grok/<key>`; the key is derived from the collector token and opens only
/// these two routes. Grok Build sends OTLP protobuf.
fn grok_authorized(st: &AppState, h: &HeaderMap, key: &str) -> Result<(), StatusCode> {
    if h.contains_key("origin") {
        st.stats.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return Err(StatusCode::FORBIDDEN);
    }
    if st.token.is_empty() || !ct_eq(key.as_bytes(), grok_settings::path_key(&st.token).as_bytes()) {
        st.stats.rejected_auth.fetch_add(1, Ordering::Relaxed);
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

async fn grok_logs(State(st): State<AppState>, Path(key): Path<String>, h: HeaderMap, body: Bytes) -> Result<StatusCode, StatusCode> {
    grok_authorized(&st, &h, &key)?;
    let ct = h.get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("");
    let v: Value = if ct.starts_with("application/json") {
        serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?
    } else {
        otlp_proto::logs_request_to_json(&body).ok_or(StatusCode::BAD_REQUEST)?
    };
    let (obs, _) = otlp::observations_from_logs(&v, &st.machine);
    // only Grok Build records may come in through this key
    enqueue(&st, obs.into_iter().filter(|o| o.source == "grok_build_otel").collect())?;
    // an empty body is a valid (empty) ExportLogsServiceResponse in protobuf
    Ok(StatusCode::OK)
}

async fn grok_metrics(State(st): State<AppState>, Path(key): Path<String>, h: HeaderMap, _body: Bytes) -> Result<StatusCode, StatusCode> {
    grok_authorized(&st, &h, &key)?;
    st.stats.metrics_batches.fetch_add(1, Ordering::Relaxed);
    Ok(StatusCode::OK)
}

async fn metrics(State(st): State<AppState>, h: HeaderMap, _body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    // Metrics are cumulative aggregates of the same requests the log events describe.
    // They are used only as a liveness signal, never added to cost/token totals.
    st.stats.metrics_batches.fetch_add(1, Ordering::Relaxed);
    Ok(Json(json!({})))
}

async fn observation(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    // authenticate before parsing anything
    authorized(&st, &h)?;
    let mut o: Observation = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    o.demo = false;
    enqueue(&st, vec![o])?;
    Ok(Json(json!({"queued": 1})))
}

/// Conversation name seen by the browser extension (tab title on an approved site), sent by the
/// native host: `{"session_id": "<host>:<id>", "title": …}`. Obeys the conversation-names switch.
async fn conversation_name(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let sid = v.get("session_id").and_then(|x| x.as_str()).unwrap_or("");
    if sid.is_empty() || sid.len() > 200 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let title = v.get("title").and_then(|x| x.as_str()).map(|t| t.chars().filter(|c| !c.is_control()).take(120).collect::<String>());
    enqueue_msgs(&st, [WriterMsg::TranscriptMeta { session_id: sid.to_string(), title, project: None }])?;
    Ok(Json(json!({})))
}

/// Source of the Grok plan's weekly usage: the numbers grok.com's own "Usage & Billing" page shows the owner,
/// sent by the browser extension when that page is open.
pub const GROK_PAGE_SOURCE: &str = "grok_dashboard_page";

/// Build the Grok plan status from `/ingest/plan_usage` (already validated by the native host; checked again here).
pub fn grok_plan_status(v: &Value) -> Option<geeknet_core::plan::StatusReport> {
    let pct = v.get("used_percentage")?.as_f64().filter(|p| p.is_finite() && (0.0..=100.0).contains(p))?;
    let resets_at = v
        .get("resets_on")
        .and_then(|d| d.as_str())
        .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().to_rfc3339());
    let plan = v.get("plan").and_then(|p| p.as_str()).filter(|p| p.len() <= 20 && p.chars().all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '+'));
    Some(geeknet_core::plan::StatusReport {
        session_id: "grok:plan".into(),
        session_name: None,
        model: None,
        client_version: Some(match plan { Some(p) => format!("grok.com · {p}"), None => "grok.com".into() }),
        windows: vec![geeknet_core::plan::WindowReport { window: "seven_day".into(), used_percentage: pct, resets_at, used_usd: None, limit_usd: None, observed_at: None }],
        observed_at: None,
    })
}

async fn grok_plan_usage(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let r = grok_plan_status(&v).ok_or(StatusCode::BAD_REQUEST)?;
    enqueue_msgs(&st, [WriterMsg::ProviderStatus { report: Box::new(r), provider: "xai", source: GROK_PAGE_SOURCE }])?;
    Ok(Json(json!({})))
}

/// Duet's meter as claude.ai's own usage page shows it, sent by the browser extension while that page is open.
async fn claude_page_usage(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let p: geeknet_core::claudepage::ClaudePage = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    if !p.valid() {
        return Err(StatusCode::BAD_REQUEST);
    }
    enqueue_msgs(&st, [WriterMsg::ClaudePage(Box::new(p))])?;
    Ok(Json(json!({})))
}

/// Claude Code `"type": "http"` hook endpoint. Only `SessionStart` is registered by the app; it
/// carries no prompt content. We read `session_id` and `cwd` and drop everything else.
async fn claude_hook(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let sid = v.get("session_id").and_then(|x| x.as_str()).unwrap_or("");
    let cwd = v.get("cwd").and_then(|x| x.as_str()).unwrap_or("");
    if sid.is_empty() || sid.len() > 200 {
        return Err(StatusCode::BAD_REQUEST);
    }
    if let Some(project) = project_from_cwd(cwd) {
        enqueue_msgs(&st, [WriterMsg::SessionProject { session_id: sid.to_string(), project }])?;
    }
    Ok(Json(json!({})))
}

/// Claude Code `UserPromptSubmit` / `PreToolUse` http hook: blocks new prompts and tool calls of a
/// session whose subscription is OFF. Documented hook output (code.claude.com/docs/en/hooks):
/// `{"decision":"block","reason":…}` for prompts, `permissionDecision: "deny"` for tools; `{}` allows.
/// If the app is not running the hook fails and Claude Code continues: control depends on the app.
async fn claude_gate(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let sid = v.get("session_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let event = v.get("hook_event_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if sid.is_empty() || sid.len() > 200 {
        return Err(StatusCode::BAD_REQUEST);
    }
    // The prompt is used only to make a short local conversation title (redacted, 60 chars, only
    // while the conversation has no better name, and only if "titles from content" is on). Never logged.
    let first_prompt = (event == "UserPromptSubmit")
        .then(|| v.get("prompt").and_then(|x| x.as_str()).map(|p| p.chars().take(400).collect::<String>()))
        .flatten();
    let (rtx, rrx) = sync_channel::<Option<GateVerdict>>(1);
    enqueue_msgs(&st, [WriterMsg::Gate { session_id: sid, event: event.clone(), first_prompt, reply: rtx }])?;
    let blocked = tokio::task::spawn_blocking(move || rrx.recv_timeout(std::time::Duration::from_secs(3)).ok().flatten())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(gate_answer(&event, blocked.as_ref())))
}

/// The hook's answer. A subscription OFF denies the step; a stop / pause / hand-off also ends the
/// turn (`continue: false`, documented at code.claude.com/docs/en/hooks), so Claude stops spending
/// tokens at that step instead of trying again.
pub fn gate_answer(event: &str, verdict: Option<&GateVerdict>) -> Value {
    use geeknet_core::session_ctl::SessionCtl;
    let Some(v) = verdict else { return json!({}) };
    let (reason, end_turn) = match v {
        GateVerdict::SubscriptionOff(_) => ("GeekNet_Cashier: this subscription is switched OFF. Turn it ON in the app to continue.", false),
        GateVerdict::Session(SessionCtl::Stop) => ("GeekNet_Cashier: stopped by the user from the app. Type a new prompt to go on.", true),
        GateVerdict::Session(SessionCtl::Pause) => ("GeekNet_Cashier: this conversation is paused. Press Resume in the app to continue.", true),
        GateVerdict::Session(SessionCtl::HandedOff) => ("GeekNet_Cashier: this conversation was handed off to a new session. Continue in the new session.", true),
    };
    let mut out = match event {
        "PreToolUse" => json!({ "hookSpecificOutput": { "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason } }),
        _ => json!({ "decision": "block", "reason": reason }),
    };
    if end_turn && event == "PreToolUse" {
        out["continue"] = json!(false);
        out["stopReason"] = json!(reason);
    }
    out
}

/// Claude Code status line command (our small script posts its stdin JSON here). Only the plan
/// windows, the conversation name, the model id and the client version are kept. The answer is the
/// short text the script prints in Claude Code's status bar.
async fn claude_statusline(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<String, StatusCode> {
    authorized(&st, &h)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let r = geeknet_core::plan::parse_statusline(&v, true).ok_or(StatusCode::BAD_REQUEST)?;
    let text = geeknet_core::plan::status_line_text(&r);
    enqueue_msgs(&st, [WriterMsg::Status(Box::new(r))])?;
    Ok(text)
}

/// Antigravity CLI status line (same relay script as Claude Code, its own route).
async fn antigravity_statusline(State(st): State<AppState>, h: HeaderMap, body: Bytes) -> Result<String, StatusCode> {
    authorized(&st, &h)?;
    let v: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let r = antigravity_cli::parse(&v, true, chrono::Utc::now()).ok_or(StatusCode::BAD_REQUEST)?;
    let text = geeknet_core::plan::status_line_text(&r.status);
    enqueue_msgs(&st, [WriterMsg::Antigravity { report: Box::new(r), machine: st.machine.to_string() }])?;
    Ok(text)
}

async fn health(State(st): State<AppState>, h: HeaderMap) -> Result<Json<Value>, StatusCode> {
    authorized(&st, &h)?;
    let s = &st.stats;
    Ok(Json(json!({
        "status": "ok",
        "accepted": s.accepted.load(Ordering::Relaxed),
        "duplicates": s.duplicates.load(Ordering::Relaxed),
        "rejected_auth": s.rejected_auth.load(Ordering::Relaxed),
        "rejected_full": s.rejected_full.load(Ordering::Relaxed),
        "ingest_errors": s.ingest_errors.load(Ordering::Relaxed),
        "metrics_batches": s.metrics_batches.load(Ordering::Relaxed),
        "queued": s.queued.load(Ordering::Relaxed),
        "sessions_mapped": s.sessions_mapped.load(Ordering::Relaxed),
    })))
}

pub fn router(token: String, tx: SyncSender<WriterMsg>, stats: Arc<Stats>, machine: String) -> Router {
    let st = AppState { token: Arc::new(token), tx, stats, machine: Arc::new(machine) };
    Router::new()
        .route("/v1/logs", post(logs))
        .route("/v1/metrics", post(metrics))
        // Gemini CLI always exports traces too; accepted (authenticated) and discarded.
        .route("/v1/traces", post(metrics))
        .route("/grok/{key}/v1/logs", post(grok_logs))
        .route("/grok/{key}/v1/metrics", post(grok_metrics))
        .route("/ingest/observation", post(observation))
        .route("/ingest/conversation", post(conversation_name))
        .route("/ingest/plan_usage", post(grok_plan_usage))
        .route("/ingest/claude_usage", post(claude_page_usage))
        .route("/hooks/claude", post(claude_hook))
        .route("/hooks/claude/statusline", post(claude_statusline))
        .route("/hooks/claude/gate", post(claude_gate))
        .route("/hooks/antigravity/statusline", post(antigravity_statusline))
        .route("/health", get(health))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(st)
}

/// A live signal of a conversation for its automatic hour-bank timer (see `geeknet_core::convtimer`).
/// A new timer wakes the UI so the pop-up appears at once. Errors never stop ingest.
fn conv_timer_touch(store: &Store, provider: Option<&str>, session_id: &str, tool: Option<&str>, at: Option<&str>, on_ingest: &Option<Box<dyn Fn() + Send>>) {
    match store.touch_conv_timer(provider, session_id, tool, at) {
        Ok(Some(_)) => {
            if let Some(cb) = on_ingest {
                cb();
            }
        }
        Ok(None) => {}
        Err(e) => tracing::warn!("conversation timer failed: {}", geeknet_core::redact::redact(&e.to_string())),
    }
}

/// The Google account Antigravity (CLI or app) says it is signed in to.
pub fn antigravity_sign_in(email: &str, plan: Option<String>) -> geeknet_core::signin::SignIn {
    geeknet_core::signin::SignIn { provider: antigravity_cli::PROVIDER.into(), account_id: Some(antigravity_cli::account_id(email)), email: Some(email.into()), plan, seen_at: chrono::Utc::now(), resets: None, month_tokens: None }
}

/// Spawn the writer thread that owns the SQLite connection.
/// Store one Antigravity status line report: account label, quota windows, and the tokens added
/// since the last report of the same conversation (running totals kept in settings).
pub fn record_antigravity(store: &mut Store, r: &antigravity_cli::AgReport, machine: &str) -> geeknet_core::store::Result<bool> {
    let mut changed = false;
    if let Some(e) = &r.email {
        changed |= store.set_account_label(&antigravity_cli::account_id(e), Some(e), None)?;
        store.note_sign_in(antigravity_sign_in(e, None))?;
        let who = geeknet_core::accountwatch::Answer::SignedIn { account_id: None, email: Some(e.clone()) };
        store.watch_accounts(antigravity_cli::PROVIDER, &[("agy".into(), who)], false)?;
        store.set_session_email(&r.status.session_id, e)?;
    }
    changed |= store.record_status(&r.status, antigravity_cli::PROVIDER, antigravity_cli::SOURCE)?;
    if let Some((i, o)) = r.totals {
        let key = format!("antigravity_totals:{}", r.status.session_id);
        let prev = store.get_setting(&key)?.and_then(|v| {
            let (a, b) = v.split_once(',')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        });
        if let Some(obs) = antigravity_cli::delta_observation(r, prev, machine, chrono::Utc::now()) {
            if matches!(store.ingest(&obs)?, geeknet_core::store::IngestOutcome::New(_) | geeknet_core::store::IngestOutcome::Merged(_)) {
                changed = true;
            }
        }
        store.set_setting(&key, &format!("{i},{o}"))?;
    }
    Ok(changed)
}

pub fn spawn_writer(db: PathBuf, stats: Arc<Stats>, on_ingest: Option<Box<dyn Fn() + Send>>) -> SyncSender<WriterMsg> {
    let (tx, rx) = sync_channel::<WriterMsg>(QUEUE_CAPACITY);
    std::thread::Builder::new()
        .name("geeknet-writer".into())
        .spawn(move || {
            let mut store = match Store::open(&db) {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!("collector cannot open db: {e}");
                    return;
                }
            };
            while let Ok(msg) = rx.recv() {
                stats.queued.fetch_sub(1, Ordering::Relaxed);
                let mut o = match msg {
                    WriterMsg::Observation(o) => o,
                    WriterMsg::Status(mut r) => {
                        if store.get_setting(SETTING_SESSION_NAMES).ok().flatten().as_deref() == Some("0") {
                            r.session_name = None;
                        }
                        match store.record_status(&r, "anthropic", "claude_code_statusline") {
                            Ok(true) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("status report failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::ClaudePage(p) => {
                        match store.record_claude_page(&p, chrono::Utc::now()) {
                            Ok(Some(true)) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(Some(false)) => {}
                            Ok(None) => tracing::info!("Claude usage page: not stored, it fits no single account known here"),
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("Claude usage page failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::ProviderStatus { report, provider, source } => {
                        if source == GROK_PAGE_SOURCE {
                            // the page names the plan, never the account
                            let plan = report.client_version.as_deref().and_then(|v| v.strip_prefix("grok.com · ")).map(str::to_string);
                            let who = geeknet_core::signin::SignIn { provider: provider.into(), account_id: None, email: None, plan, seen_at: chrono::Utc::now(), resets: None, month_tokens: None };
                            if let Err(e) = store.note_sign_in(who) {
                                tracing::warn!("sign-in note failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        match store.record_status(&report, provider, source) {
                            Ok(true) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("provider status failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::Antigravity { mut report, machine } => {
                        if store.get_setting(SETTING_SESSION_NAMES).ok().flatten().as_deref() == Some("0") {
                            report.status.session_name = None;
                        }
                        match record_antigravity(&mut store, &report, &machine) {
                            Ok(true) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("antigravity status failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::AccountLabel { account_id, email, organization_id } => {
                        match store.set_account_label(&account_id, email.as_deref(), organization_id.as_deref()) {
                            Ok(true) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("account label failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::Gate { session_id, event, first_prompt, reply } => {
                        let blocked = match store.session_gate(&session_id, &event).ok().flatten() {
                            Some(c) => Some(GateVerdict::Session(c)),
                            None => store.claude_session_gate(&session_id).ok().flatten().map(GateVerdict::SubscriptionOff),
                        };
                        if blocked.is_none() {
                            conv_timer_touch(&store, Some("anthropic"), &session_id, Some("Claude Code"), None, &on_ingest);
                        }
                        if let Some(p) = first_prompt.filter(|_| blocked.is_none()) {
                            let _ = store.ensure_conversation("anthropic", &session_id, "Claude Code");
                            let _ = store.set_conversation_first_message("anthropic", &session_id, &p);
                        }
                        if let Some(GateVerdict::SubscriptionOff(sub)) = &blocked {
                            let _ = store.record_power_result(sub, "claude_code_hooks", &session_id, "blocked_new", None);
                        }
                        let _ = reply.try_send(blocked);
                        continue;
                    }
                    WriterMsg::ClaudeSession { session_id, channel, started_at, last_at } => {
                        match store.ensure_conversation_seen("anthropic", &session_id, "Claude Code", channel, &started_at, &last_at) {
                            Ok(true) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("transcript session failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::TranscriptMeta { session_id, title, project } => {
                        let names_on = store.get_setting(SETTING_SESSION_NAMES).ok().flatten().as_deref() != Some("0");
                        let title = title.filter(|_| names_on);
                        match store.set_transcript_meta(&session_id, title.as_deref(), project.as_deref()) {
                            Ok(true) => {
                                if let Some(cb) = &on_ingest {
                                    cb();
                                }
                            }
                            Ok(false) => {}
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("transcript meta failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                    WriterMsg::SessionProject { session_id, project } => {
                        let r = store.set_session_project(&session_id, &project, "claude_hook");
                        // SessionStart: the conversation's timer starts now (after the folder is known,
                        // so an approved folder mapping can pre-assign the project)
                        conv_timer_touch(&store, Some("anthropic"), &session_id, Some("Claude Code"), None, &on_ingest);
                        match r {
                            Ok(n) => {
                                stats.sessions_mapped.fetch_add(1, Ordering::Relaxed);
                                if n > 0 {
                                    if let Some(cb) = &on_ingest {
                                        cb();
                                    }
                                }
                            }
                            Err(e) => {
                                stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("session project failed: {}", geeknet_core::redact::redact(&e.to_string()));
                            }
                        }
                        continue;
                    }
                };
                // Codex session file lines of a session that Codex telemetry already reported: skip (no double count).
                if o.source == codex_logs::SOURCE && o.session_id.as_deref().is_some_and(|s| store.session_has_source(s, "codex_otel").unwrap_or(false)) {
                    stats.duplicates.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                // Session-file tokens carry the account of their Claude Code folder (`.claude.json`). When that
                // file could not be read: VS Code and the terminal share Claude Code's own sign-in, so they
                // belong to the account `claude auth status` reports now.
                if o.source == claude_transcripts::SOURCE && o.account_id.is_none() && matches!(o.channel.as_deref(), Some("vscode" | "cli")) {
                    o.account_id = store.claude_cli_login_account().ok().flatten();
                }
                if !o.demo {
                    if let Some(sid) = o.session_id.as_deref() {
                        let at = o.event_time.as_deref().or(o.started_at.as_deref());
                        conv_timer_touch(&store, o.provider.as_deref(), sid, o.agent.as_deref(), at, &on_ingest);
                    }
                }
                match store.ingest(&o) {
                    Ok(geeknet_core::store::IngestOutcome::Duplicate) => {
                        stats.duplicates.fetch_add(1, Ordering::Relaxed);
                    }
                    Ok(_) => {
                        stats.accepted.fetch_add(1, Ordering::Relaxed);
                        if let Some(cb) = &on_ingest {
                            cb();
                        }
                    }
                    Err(e) => {
                        stats.ingest_errors.fetch_add(1, Ordering::Relaxed);
                        tracing::warn!("ingest failed: {}", geeknet_core::redact::redact(&e.to_string()));
                    }
                }
            }
        })
        .expect("spawn writer");
    tx
}

/// Bind on loopback and serve until shutdown. `port = 0` picks a free port (tests).
pub async fn start(db: PathBuf, token: String, port: u16, machine: String, on_ingest: Option<Box<dyn Fn() + Send>>) -> std::io::Result<CollectorHandle> {
    let stats = Arc::new(Stats::default());
    let tx = spawn_writer(db, stats.clone(), on_ingest);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let addr = listener.local_addr()?;
    let (stx, srx) = tokio::sync::oneshot::channel::<()>();
    let app = router(token, tx.clone(), stats.clone(), machine);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = srx.await;
            })
            .await;
    });
    Ok(CollectorHandle { addr, stats, tx, shutdown: Some(stx) })
}

/// 256-bit random token for the loopback collector.
pub fn new_token() -> String {
    format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple())
}
