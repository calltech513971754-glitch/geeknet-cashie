//! Local API gateway (opt-in per client): point an SDK's base URL at
//! `http://127.0.0.1:<port>/<provider>/...` and requests are forwarded to the provider's official
//! API host, with usage metered from the real response and hard budgets enforced *before* sending.
//!
//! Security model:
//! * Loopback only. Requests with a browser `Origin` header are refused (no CORS, no drive-by).
//! * Upstream hosts are a fixed allowlist; the client cannot choose a host.
//! * The client's own provider key passes through in its normal header and is never stored or
//!   logged. The gateway adds no credentials of its own, so it grants nothing a local process
//!   could not already do directly.
//! * No prompt or response content is stored: only ids, model, usage, status and timing.

use crate::WriterMsg;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Path, RawQuery, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use futures_util::StreamExt;
use geeknet_core::model::Observation;
use geeknet_core::pricing;
use geeknet_core::store::{PreflightCtx, Store, StoreError};
use geeknet_core::usage::{self, NormalizedUsage};
use rust_decimal::Decimal;
use serde_json::{json, Map, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const DEFAULT_GATEWAY_PORT: u16 = 47822;
pub const MAX_REQUEST_BYTES: usize = 32 * 1024 * 1024;
/// Output budget assumed for pre-flight when the request sets no max tokens.
pub const DEFAULT_MAX_OUTPUT_TOKENS: u64 = 8192;
/// Upper bound on SSE text kept while scanning a stream for usage.
const MAX_LINE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upstream {
    Anthropic,
    OpenAi,
    Gemini,
    Xai,
}

impl Upstream {
    pub fn from_segment(s: &str) -> Option<Self> {
        Some(match s {
            "anthropic" => Self::Anthropic,
            "openai" => Self::OpenAi,
            "gemini" => Self::Gemini,
            "xai" => Self::Xai,
            _ => return None,
        })
    }
    pub fn host(self) -> &'static str {
        match self {
            Self::Anthropic => "api.anthropic.com",
            Self::OpenAi => "api.openai.com",
            Self::Gemini => "generativelanguage.googleapis.com",
            Self::Xai => "api.x.ai",
        }
    }
    /// Provider id used in the store and price catalog.
    pub fn provider(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::Gemini => "google",
            Self::Xai => "xai",
        }
    }
}

/// Is this a generation call that costs tokens (and therefore needs pre-flight and metering)?
pub fn is_metered(up: Upstream, method: &Method, path: &str) -> bool {
    if method != Method::POST {
        return false;
    }
    let p = path.trim_end_matches('/');
    match up {
        Upstream::Anthropic => p == "v1/messages",
        Upstream::OpenAi | Upstream::Xai => p == "v1/chat/completions" || p == "v1/responses",
        Upstream::Gemini => p.contains("/models/") && (p.ends_with(":generateContent") || p.ends_with(":streamGenerateContent")),
    }
}

/// Calls that cost money but whose price we cannot tell in advance. They are forwarded as they are,
/// unless a hard budget applies: then they are refused, because the budget could not be kept.
pub fn is_paid_unpriced(up: Upstream, method: &Method, path: &str) -> bool {
    if method != Method::POST {
        return false;
    }
    let p = path.trim_end_matches('/');
    match up {
        Upstream::Anthropic => p == "v1/messages/batches" || p == "v1/complete",
        Upstream::OpenAi | Upstream::Xai => {
            ["v1/completions", "v1/embeddings", "v1/batches"].contains(&p) || ["v1/images/", "v1/audio/", "v1/videos", "v1/fine_tuning/jobs"].iter().any(|x| p.starts_with(x))
        }
        Upstream::Gemini => {
            [":embedContent", ":batchEmbedContents", ":batchGenerateContent", ":asyncBatchEmbedContent", ":predict", ":predictLongRunning"].iter().any(|x| p.ends_with(x))
                || p.ends_with("/openai/chat/completions")
                || p.ends_with("/openai/embeddings")
                || p.ends_with("/openai/images/generations")
        }
    }
}

/// What we can learn from the request before sending it.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct RequestInfo {
    pub model: Option<String>,
    pub max_output: Option<u64>,
    pub stream: bool,
}

pub fn request_info(up: Upstream, path: &str, query: Option<&str>, body: &[u8]) -> RequestInfo {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let num = |k: &str| v.get(k).and_then(|x| x.as_u64());
    match up {
        Upstream::Gemini => {
            let model = path.split("/models/").nth(1).and_then(|m| m.split(':').next()).filter(|m| !m.is_empty()).map(String::from);
            RequestInfo {
                model,
                max_output: v.pointer("/generationConfig/maxOutputTokens").and_then(|x| x.as_u64()),
                stream: path.ends_with(":streamGenerateContent") || query.is_some_and(|q| q.contains("alt=sse")),
            }
        }
        _ => RequestInfo {
            model: v.get("model").and_then(|m| m.as_str()).map(String::from),
            max_output: num("max_tokens").or_else(|| num("max_completion_tokens")).or_else(|| num("max_output_tokens")),
            stream: v.get("stream").and_then(|s| s.as_bool()).unwrap_or(false),
        },
    }
}

/// Upper-bound cost estimate for pre-flight: input ~ body bytes / 4 tokens, output = max tokens.
/// `None` when the model or its price is unknown.
pub fn preflight_estimate(catalog: &[pricing::PriceEntry], up: Upstream, info: &RequestInfo, body_len: usize) -> Option<Decimal> {
    let model = info.model.as_deref()?;
    let u = NormalizedUsage {
        input_total: Some((body_len as u64).div_ceil(4)),
        cache_read: None,
        cache_write: None,
        output_total: Some(info.max_output.unwrap_or(DEFAULT_MAX_OUTPUT_TOKENS)),
        reasoning: None,
    };
    pricing::estimate(catalog, up.provider(), Some(model), chrono::Utc::now().date_naive(), &u).ok().map(|e| e.amount)
}

/// Accumulates id / model / usage from a JSON response or from SSE `data:` events.
#[derive(Debug, Default, Clone)]
pub struct UsageAcc {
    pub id: Option<String>,
    pub model: Option<String>,
    pub usage: Map<String, Value>,
    pub error_type: Option<String>,
}

fn merge_obj(dst: &mut Map<String, Value>, src: Option<&Value>) {
    if let Some(Value::Object(m)) = src {
        for (k, v) in m {
            if !v.is_null() {
                dst.insert(k.clone(), v.clone());
            }
        }
    }
}

impl UsageAcc {
    pub fn feed(&mut self, up: Upstream, v: &Value) {
        let set = |slot: &mut Option<String>, x: Option<&Value>| {
            if let Some(s) = x.and_then(|x| x.as_str()) {
                if slot.is_none() {
                    *slot = Some(s.to_string());
                }
            }
        };
        if let Some(e) = v.get("error") {
            self.error_type = e.get("type").or(e.get("status")).and_then(|t| t.as_str()).map(String::from).or(Some("error".into()));
        }
        match up {
            Upstream::Anthropic => {
                let m = if v.get("type").and_then(|t| t.as_str()) == Some("message_start") { v.get("message").unwrap_or(v) } else { v };
                if m.get("type").and_then(|t| t.as_str()) == Some("message") {
                    set(&mut self.id, m.get("id"));
                    set(&mut self.model, m.get("model"));
                }
                merge_obj(&mut self.usage, m.get("usage"));
            }
            Upstream::OpenAi | Upstream::Xai => {
                let m = match v.get("response") {
                    Some(r) if v.get("type").and_then(|t| t.as_str()).is_some_and(|t| t.starts_with("response.")) => r,
                    _ => v,
                };
                set(&mut self.id, m.get("id"));
                set(&mut self.model, m.get("model"));
                merge_obj(&mut self.usage, m.get("usage"));
            }
            Upstream::Gemini => {
                set(&mut self.id, v.get("responseId"));
                set(&mut self.model, v.get("modelVersion"));
                merge_obj(&mut self.usage, v.get("usageMetadata"));
            }
        }
    }

    pub fn normalized(&self, up: Upstream) -> NormalizedUsage {
        if self.usage.is_empty() {
            return NormalizedUsage::default();
        }
        let u = Value::Object(self.usage.clone());
        match up {
            Upstream::Anthropic => usage::from_anthropic(&u),
            Upstream::Gemini => usage::from_gemini(&u),
            Upstream::OpenAi | Upstream::Xai if self.usage.contains_key("input_tokens") => usage::from_openai_responses(&u),
            Upstream::OpenAi => usage::from_openai_chat(&u),
            Upstream::Xai => usage::from_xai_chat(&u),
        }
    }
}

/// Incremental SSE scanner: feed raw bytes, it parses complete `data:` lines.
#[derive(Debug, Default)]
pub struct SseScanner {
    pending: Vec<u8>,
}

impl SseScanner {
    pub fn push(&mut self, chunk: &[u8], up: Upstream, acc: &mut UsageAcc) {
        self.pending.extend_from_slice(chunk);
        while let Some(pos) = self.pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.pending.drain(..=pos).collect();
            let line = String::from_utf8_lossy(&line);
            if let Some(data) = line.trim_end().strip_prefix("data:") {
                if let Ok(v) = serde_json::from_str::<Value>(data.trim()) {
                    acc.feed(up, &v);
                }
            }
        }
        if self.pending.len() > MAX_LINE_BYTES {
            // a single giant line we cannot hold; drop it rather than grow without bound
            self.pending.clear();
        }
    }
}

#[derive(Debug, Default)]
pub struct GatewayStats {
    pub forwarded: AtomicU64,
    pub metered: AtomicU64,
    pub blocked: AtomicU64,
    pub upstream_errors: AtomicU64,
}

#[derive(Clone)]
struct GwState {
    client: reqwest::Client,
    store: Arc<Mutex<Store>>,
    tx: SyncSender<WriterMsg>,
    machine: Arc<String>,
    stats: Arc<GatewayStats>,
    /// Tests only: send to this loopback base instead of the provider host.
    test_base: Option<Arc<String>>,
}

fn blocked_response(status: StatusCode, kind: &str, message: &str) -> Response {
    // Not 429: SDKs retry 429 automatically, which would loop against a budget block.
    let body = json!({"type": "error", "error": {"type": kind, "message": message, "source": "GeekNet_Cashier gateway"}});
    (status, [("content-type", "application/json")], body.to_string()).into_response()
}

const HOP_HEADERS: &[&str] = &["host", "connection", "content-length", "transfer-encoding", "keep-alive", "upgrade", "te", "trailer", "proxy-authorization", "proxy-connection", "accept-encoding"];

/// Budget held for a request that has no answer yet. When the client goes away before the provider
/// answers, axum drops the handler: without this the amount stayed reserved for ever.
struct Held {
    store: Arc<Mutex<Store>>,
    ids: Vec<i64>,
}

impl Held {
    /// The answer has begun: `Meter` settles them from here.
    fn take(&mut self) -> Vec<i64> {
        std::mem::take(&mut self.ids)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        if self.ids.is_empty() {
            return;
        }
        if let Ok(s) = self.store.lock() {
            for r in self.ids.drain(..) {
                let _ = s.settle_reservation(r, false);
            }
        }
    }
}

struct Meter {
    st: GwState,
    up: Upstream,
    info: RequestInfo,
    account_id: Option<String>,
    project: Option<String>,
    agent: Option<String>,
    started: Instant,
    started_at: String,
    header_request_id: Option<String>,
    status: u16,
    reservations: Vec<i64>,
    acc: UsageAcc,
    scanner: SseScanner,
    body: Vec<u8>,
    sse: bool,
    finished: bool,
}

impl Meter {
    fn push(&mut self, chunk: &[u8]) {
        if self.sse {
            self.scanner.push(chunk, self.up, &mut self.acc);
        } else if self.body.len() + chunk.len() <= MAX_REQUEST_BYTES {
            self.body.extend_from_slice(chunk);
        }
    }

    fn finish(&mut self, outcome: &str) {
        if self.finished {
            return;
        }
        self.finished = true;
        if !self.sse && !self.body.is_empty() {
            if let Ok(v) = serde_json::from_slice::<Value>(&self.body) {
                self.acc.feed(self.up, &v);
            }
            self.body.clear();
        }
        let usage = self.acc.normalized(self.up);
        let status = if outcome != "complete" {
            outcome.to_string()
        } else if (200..300).contains(&self.status) {
            "ok".to_string()
        } else {
            self.acc.error_type.clone().unwrap_or_else(|| format!("http_{}", self.status))
        };
        let obs = Observation {
            source: "gateway".into(),
            source_event_id: uuid::Uuid::new_v4().to_string(),
            provider: Some(self.up.provider().into()),
            provider_request_id: self.header_request_id.clone().or_else(|| self.acc.id.clone()),
            channel: Some("api".into()),
            machine: Some(self.st.machine.to_string()),
            account_id: self.account_id.clone(),
            project: self.project.clone(),
            agent: self.agent.clone(),
            model_requested: self.info.model.clone(),
            model_reported: self.acc.model.clone(),
            started_at: Some(self.started_at.clone()),
            ended_at: Some(chrono::Utc::now().to_rfc3339()),
            latency_ms: Some(self.started.elapsed().as_millis() as u64),
            status: Some(status),
            usage,
            raw_usage: if self.acc.usage.is_empty() { None } else { Some(Value::Object(self.acc.usage.clone()).to_string()) },
            destination_host: Some(self.up.host().into()),
            event_time: Some(self.started_at.clone()),
            is_final: true,
            ..Default::default()
        };
        if self.st.tx.try_send(WriterMsg::Observation(Box::new(obs))).is_ok() {
            self.st.stats.metered.fetch_add(1, Ordering::Relaxed);
        }
        if let Ok(s) = self.st.store.lock() {
            for r in self.reservations.drain(..) {
                let _ = s.settle_reservation(r, true);
            }
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        // the client went away before the stream ended
        self.finish("client_disconnected");
    }
}

/// The provider key a client sent (x-api-key, Authorization: Bearer, x-goog-api-key or `key=`).
fn request_key(headers: &HeaderMap, query: Option<&str>) -> Option<String> {
    let h = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    h("x-api-key")
        .or_else(|| h("authorization").and_then(|a| a.strip_prefix("Bearer ").map(|k| k.trim().to_string())))
        .or_else(|| h("x-goog-api-key"))
        .or_else(|| query.and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("key=").map(str::to_string))))
}

async fn forward(State(st): State<GwState>, method: Method, Path((seg, rest)): Path<(String, String)>, RawQuery(query): RawQuery, headers: HeaderMap, body: Bytes) -> Response {
    if headers.contains_key("origin") {
        return blocked_response(StatusCode::FORBIDDEN, "geeknet_origin_refused", "browser requests are not accepted");
    }
    let Some(up) = Upstream::from_segment(&seg) else {
        return blocked_response(StatusCode::NOT_FOUND, "geeknet_unknown_provider", "use /anthropic, /openai, /gemini or /xai");
    };
    if rest.contains("..") || rest.contains("://") || rest.starts_with('/') {
        return blocked_response(StatusCode::BAD_REQUEST, "geeknet_bad_path", "invalid path");
    }
    let mut url = match &st.test_base {
        Some(b) => format!("{b}/{rest}"),
        None => format!("https://{}/{}", up.host(), rest),
    };
    if let Some(q) = &query {
        url.push('?');
        url.push_str(q);
    }
    let Ok(parsed) = reqwest::Url::parse(&url) else {
        return blocked_response(StatusCode::BAD_REQUEST, "geeknet_bad_path", "invalid path");
    };
    let host_ok = match &st.test_base {
        Some(_) => parsed.host_str() == Some("127.0.0.1"),
        None => parsed.host_str() == Some(up.host()) && parsed.scheme() == "https",
    };
    if !host_ok {
        return blocked_response(StatusCode::BAD_REQUEST, "geeknet_bad_path", "invalid path");
    }

    let hdr = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s.len() <= 200);
    let project = hdr("x-geeknet-project");
    let agent = hdr("x-geeknet-agent");
    let metered = is_metered(up, &method, &rest);
    let info = if metered { request_info(up, &rest, query.as_deref(), &body) } else { RequestInfo::default() };
    let request_ref = uuid::Uuid::new_v4().to_string();

    let mut held = Held { store: st.store.clone(), ids: vec![] };
    let mut account_id = None;
    if method != Method::GET && method != Method::HEAD {
        let pre = {
            let Ok(mut s) = st.store.lock() else {
                return blocked_response(StatusCode::INTERNAL_SERVER_ERROR, "geeknet_internal", "store unavailable");
            };
            // Which stored API connection this key belongs to (by its hash; the key is never stored).
            let account = request_key(&headers, query.as_deref()).and_then(|k| s.account_by_key(&k).ok().flatten());
            account_id = account.clone();
            if let Ok(Some(sub)) = s.blocked_by_power(account.as_deref()) {
                drop(s);
                st.stats.blocked.fetch_add(1, Ordering::Relaxed);
                if let Ok(s2) = st.store.lock() {
                    let _ = s2.record_power_result(&sub, "gateway", up.provider(), "blocked_new", None);
                }
                return blocked_response(StatusCode::FORBIDDEN, "geeknet_subscription_off", "this subscription is switched OFF in GeekNet_Cashier: request not sent");
            }
            let unpriced = is_paid_unpriced(up, &method, &rest);
            if metered || unpriced {
                let info = if unpriced { request_info(up, &rest, query.as_deref(), &body) } else { info.clone() };
                let estimate = if unpriced { None } else { s.price_catalog().ok().and_then(|cat| preflight_estimate(&cat, up, &info, body.len())) };
                let ctx = PreflightCtx { provider: up.provider().into(), model: info.model.clone(), machine: Some(st.machine.to_string()), project: project.clone(), account_id: account.clone(), agent: agent.clone() };
                s.preflight(&ctx, &request_ref, estimate)
            } else if s.kill_switch().unwrap_or(true) {
                Err(StoreError::KillSwitch)
            } else {
                Ok(vec![])
            }
        };
        match pre {
            Ok(ids) => held.ids = ids,
            Err(StoreError::KillSwitch) => {
                st.stats.blocked.fetch_add(1, Ordering::Relaxed);
                return blocked_response(StatusCode::FORBIDDEN, "geeknet_kill_switch", "GeekNet_Cashier kill switch is on: request not sent");
            }
            Err(StoreError::BudgetExceeded(why)) => {
                st.stats.blocked.fetch_add(1, Ordering::Relaxed);
                return blocked_response(StatusCode::FORBIDDEN, "geeknet_budget_exceeded", &format!("hard budget would be exceeded, request not sent: {why}"));
            }
            Err(e) => return blocked_response(StatusCode::INTERNAL_SERVER_ERROR, "geeknet_internal", &geeknet_core::redact::redact(&e.to_string())),
        }
    }

    let mut out = st.client.request(method.clone(), parsed);
    for (k, v) in headers.iter() {
        let name = k.as_str();
        if HOP_HEADERS.contains(&name) || name.starts_with("x-geeknet-") {
            continue;
        }
        out = out.header(k, v);
    }
    // plain bodies so usage can be read from the response
    out = out.header("accept-encoding", "identity").body(body);

    let started = Instant::now();
    let started_at = chrono::Utc::now().to_rfc3339();
    let resp = match out.send().await {
        Ok(r) => r,
        Err(e) => {
            drop(held);
            st.stats.upstream_errors.fetch_add(1, Ordering::Relaxed);
            let msg = geeknet_core::redact::redact(&e.to_string());
            return blocked_response(StatusCode::BAD_GATEWAY, "geeknet_upstream_unreachable", &msg);
        }
    };
    st.stats.forwarded.fetch_add(1, Ordering::Relaxed);
    let status = resp.status().as_u16();
    let mut rh = HeaderMap::new();
    for (k, v) in resp.headers().iter() {
        if HOP_HEADERS.contains(&k.as_str()) {
            continue;
        }
        if let (Ok(n), Ok(val)) = (HeaderName::from_bytes(k.as_str().as_bytes()), HeaderValue::from_bytes(v.as_bytes())) {
            rh.append(n, val);
        }
    }
    let sse = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).is_some_and(|c| c.starts_with("text/event-stream"));
    let header_request_id = ["request-id", "x-request-id"].iter().find_map(|k| resp.headers().get(*k).and_then(|v| v.to_str().ok()).map(String::from));

    let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
    if !metered {
        let stream = resp.bytes_stream();
        let mut r = Response::new(Body::from_stream(stream));
        *r.status_mut() = code;
        *r.headers_mut() = rh;
        return r;
    }
    let mut meter = Meter {
        st: st.clone(),
        up,
        info,
        account_id,
        project,
        agent,
        started,
        started_at,
        header_request_id,
        status,
        reservations: held.take(),
        acc: UsageAcc::default(),
        scanner: SseScanner::default(),
        body: vec![],
        sse,
        finished: false,
    };
    let mut upstream = resp.bytes_stream();
    let stream = async_stream::stream! {
        loop {
            match upstream.next().await {
                Some(Ok(chunk)) => {
                    meter.push(&chunk);
                    yield Ok::<Bytes, std::io::Error>(chunk);
                }
                Some(Err(e)) => {
                    meter.finish("upstream_stream_error");
                    yield Err(std::io::Error::other(geeknet_core::redact::redact(&e.to_string())));
                    break;
                }
                None => {
                    meter.finish("complete");
                    break;
                }
            }
        }
    };
    let mut r = Response::new(Body::from_stream(stream));
    *r.status_mut() = code;
    *r.headers_mut() = rh;
    r
}

pub fn gateway_router(db: PathBuf, tx: SyncSender<WriterMsg>, machine: String, stats: Arc<GatewayStats>) -> Result<Router, StoreError> {
    build_router(db, tx, machine, stats, None)
}

/// Test hook: forward to a loopback mock instead of the real provider hosts.
#[doc(hidden)]
pub fn gateway_router_for_tests(db: PathBuf, tx: SyncSender<WriterMsg>, stats: Arc<GatewayStats>, loopback_port: u16) -> Result<Router, StoreError> {
    build_router(db, tx, "TEST".into(), stats, Some(format!("http://127.0.0.1:{loopback_port}")))
}

fn build_router(db: PathBuf, tx: SyncSender<WriterMsg>, machine: String, stats: Arc<GatewayStats>, test_base: Option<String>) -> Result<Router, StoreError> {
    let client = reqwest::Client::builder()
        .connect_timeout(std::time::Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| StoreError::Invalid(e.to_string()))?;
    let store = Store::open(&db)?;
    let st = GwState { client, store: Arc::new(Mutex::new(store)), tx, machine: Arc::new(machine), stats, test_base: test_base.map(Arc::new) };
    Ok(Router::new().route("/{seg}/{*rest}", any(forward)).layer(DefaultBodyLimit::max(MAX_REQUEST_BYTES)).with_state(st))
}

pub struct GatewayHandle {
    pub addr: SocketAddr,
    pub stats: Arc<GatewayStats>,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl GatewayHandle {
    pub fn shutdown(&mut self) {
        if let Some(s) = self.shutdown.take() {
            let _ = s.send(());
        }
    }
}

/// Bind the gateway on loopback. `port = 0` picks a free port (tests).
pub async fn start_gateway(db: PathBuf, tx: SyncSender<WriterMsg>, port: u16, machine: String) -> std::io::Result<GatewayHandle> {
    let stats = Arc::new(GatewayStats::default());
    let app = gateway_router(db, tx, machine, stats.clone()).map_err(std::io::Error::other)?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
    let addr = listener.local_addr()?;
    let (stx, srx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = srx.await;
            })
            .await;
    });
    Ok(GatewayHandle { addr, stats, shutdown: Some(stx) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metered_endpoints() {
        assert!(is_metered(Upstream::Anthropic, &Method::POST, "v1/messages"));
        assert!(!is_metered(Upstream::Anthropic, &Method::POST, "v1/messages/count_tokens"));
        assert!(!is_metered(Upstream::OpenAi, &Method::GET, "v1/models"));
        assert!(is_metered(Upstream::OpenAi, &Method::POST, "v1/responses"));
        assert!(is_metered(Upstream::Gemini, &Method::POST, "v1beta/models/gemini-x:streamGenerateContent"));
    }

    #[test]
    fn request_info_reads_model_max_and_stream() {
        let i = request_info(Upstream::Anthropic, "v1/messages", None, br#"{"model":"claude-x","max_tokens":100,"stream":true}"#);
        assert_eq!(i, RequestInfo { model: Some("claude-x".into()), max_output: Some(100), stream: true });
        let g = request_info(Upstream::Gemini, "v1beta/models/gemini-2.5-pro:streamGenerateContent", Some("alt=sse"), br#"{"generationConfig":{"maxOutputTokens":50}}"#);
        assert_eq!(g, RequestInfo { model: Some("gemini-2.5-pro".into()), max_output: Some(50), stream: true });
    }

    #[test]
    fn anthropic_stream_usage_is_cumulative_not_summed() {
        let mut acc = UsageAcc::default();
        let mut sc = SseScanner::default();
        let sse = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"type\":\"message\",\"id\":\"msg_1\",\"model\":\"claude-x\",\"usage\":{\"input_tokens\":10,\"cache_read_input_tokens\":90,\"output_tokens\":1}}}\n\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":20}}\n\nevent: message_delta\ndata: {\"type\":\"message_delta\",\"usage\":{\"output_tokens\":42}}\n\n";
        // split in awkward places
        let b = sse.as_bytes();
        for c in b.chunks(7) {
            sc.push(c, Upstream::Anthropic, &mut acc);
        }
        let u = acc.normalized(Upstream::Anthropic);
        assert_eq!(acc.id.as_deref(), Some("msg_1"));
        assert_eq!(u.input_total, Some(100));
        assert_eq!(u.cache_read, Some(90));
        assert_eq!(u.output_total, Some(42));
    }

    #[test]
    fn openai_shapes() {
        let mut a = UsageAcc::default();
        a.feed(Upstream::OpenAi, &serde_json::json!({"id":"chatcmpl-1","model":"gpt-x","usage":{"prompt_tokens":10,"completion_tokens":5}}));
        assert_eq!(a.normalized(Upstream::OpenAi).total(), Some(15));
        let mut r = UsageAcc::default();
        r.feed(Upstream::OpenAi, &serde_json::json!({"type":"response.created","response":{"id":"resp_1","model":"gpt-x","usage":null}}));
        r.feed(Upstream::OpenAi, &serde_json::json!({"type":"response.completed","response":{"id":"resp_1","usage":{"input_tokens":7,"output_tokens":3}}}));
        assert_eq!(r.id.as_deref(), Some("resp_1"));
        assert_eq!(r.normalized(Upstream::OpenAi).total(), Some(10));
        // chat stream without include_usage -> unknown, not zero
        let mut n = UsageAcc::default();
        n.feed(Upstream::OpenAi, &serde_json::json!({"id":"c","choices":[{"delta":{"content":"hi"}}]}));
        assert_eq!(n.normalized(Upstream::OpenAi).total(), None);
    }

    #[test]
    fn gemini_last_usage_wins() {
        let mut a = UsageAcc::default();
        a.feed(Upstream::Gemini, &serde_json::json!({"responseId":"r1","modelVersion":"gemini-x","usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":1}}));
        a.feed(Upstream::Gemini, &serde_json::json!({"usageMetadata":{"promptTokenCount":5,"candidatesTokenCount":9,"thoughtsTokenCount":2}}));
        let u = a.normalized(Upstream::Gemini);
        assert_eq!((u.input_total, u.output_total, u.reasoning), (Some(5), Some(11), Some(2)));
    }
}
