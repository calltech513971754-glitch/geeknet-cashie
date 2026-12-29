//! The ChatGPT account Codex is signed in to on this computer: e-mail, plan, quota windows, this month's tokens and
//! the resets saved in the account, and using one of those resets when the owner presses the button.
//!
//! Route: OpenAI's own program and its documented interface for other apps (`codex app-server`, JSON lines over
//! stdin/stdout; methods `account/read`, `account/rateLimits/read`, `account/usage/read`,
//! `account/rateLimitResetCredit/consume`). Codex uses its own sign-in; this app never reads or sees a token, opens no
//! network port and calls no OpenAI address by itself. Reading starts no model turn and uses no quota.
//!
//! A reset cannot be undone, so `use_reset` runs only from the owner's confirmed click, checks first that Codex is still
//! signed in to the account shown on the card, and repeats an attempt with an unknown end under the same key, which
//! OpenAI counts once.

use crate::{err, AppState, CmdResult};
use chrono::{DateTime, Datelike, Utc};
use geeknet_core::accountwatch::Answer;
use geeknet_core::plan::{StatusReport, WindowReport, CODEX_ACCOUNT_PREFIX};
use geeknet_core::signin::{SavedReset, SavedResets, SignIn};
use serde::Serialize;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

pub const SOURCE: &str = "codex_account";
const SETTING_POLL: &str = "codex_account_poll";
const SETTING_LAST: &str = "codex_account_last";
const SETTING_ATTEMPT: &str = "codex_reset_attempt";
const EVERY: Duration = Duration::from_secs(600);
const FIRST: Duration = Duration::from_secs(20);
const ANSWER: Duration = Duration::from_secs(30);
const MAX_LINE: usize = 1024 * 1024;

/// One reset or one read at a time.
static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

/// The Codex program: on PATH (npm / installer), or the copy inside OpenAI's own VS Code extension.
pub fn find_codex() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["codex.exe", "codex.cmd"] } else { &["codex"] };
    let on_path = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file()));
    on_path.or_else(|| {
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(home()?.join(".vscode").join("extensions")).ok()?.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("openai.chatgpt-"))).collect();
        dirs.sort_by_key(|d| std::fs::metadata(d).and_then(|m| m.modified()).ok());
        dirs.into_iter().rev().flat_map(|d| std::fs::read_dir(d.join("bin")).into_iter().flatten().flatten()).map(|e| e.path().join(names[0])).find(|p| p.is_file())
    })
}

/// A running `codex app-server`, ended when dropped.
struct Session {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Value>,
    next: i64,
}

impl Session {
    fn open(exe: &Path, cwd: &Path) -> Result<Self, String> {
        let mut c = Command::new(exe);
        c.arg("app-server").current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        let mut child = c.spawn().map_err(err)?;
        let stdin = child.stdin.take();
        let out = child.stdout.take().ok_or("no stdout")?;
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines() {
                let Ok(line) = line else { return };
                if line.len() <= MAX_LINE {
                    if let Ok(v) = serde_json::from_str::<Value>(&line) {
                        if tx.send(v).is_err() {
                            return;
                        }
                    }
                }
            }
        });
        let mut s = Session { child, stdin, lines, next: 1 };
        s.call("initialize", json!({"clientInfo": {"name": "geeknet_cashier", "title": "GeekNet_Cashier", "version": env!("CARGO_PKG_VERSION")}}))?;
        s.write(&json!({"method": "initialized"}))?;
        Ok(s)
    }

    fn write(&mut self, v: &Value) -> Result<(), String> {
        let i = self.stdin.as_mut().ok_or("closed")?;
        i.write_all(format!("{v}\n").as_bytes()).and_then(|_| i.flush()).map_err(err)
    }

    /// `Err("timeout")` / `Err("ended")` = no answer came, so what happened is not known.
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next;
        self.next += 1;
        self.write(&json!({"id": id, "method": method, "params": params}))?;
        let end = Instant::now() + ANSWER;
        loop {
            match self.lines.recv_timeout(end.saturating_duration_since(Instant::now())) {
                // other lines (notifications, requests of the server) are not for us
                Ok(v) if v.get("id").and_then(Value::as_i64) == Some(id) && v.get("method").is_none() => {
                    return match v.get("error") {
                        Some(e) => Err(format!("codex: {}", e.get("message").and_then(Value::as_str).unwrap_or("error").chars().take(200).collect::<String>())),
                        None => Ok(v.get("result").cloned().unwrap_or(Value::Null)),
                    };
                }
                Ok(_) => {}
                Err(RecvTimeoutError::Timeout) => return Err("timeout".into()),
                Err(RecvTimeoutError::Disconnected) => return Err("ended".into()),
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        drop(self.stdin.take()); // end of input: app-server leaves by itself
        for _ in 0..20 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill(); // our own child, by handle
        let _ = self.child.wait();
    }
}

fn text(v: Option<&Value>, max: usize) -> Option<String> {
    v?.as_str().map(str::trim).filter(|s| !s.is_empty() && s.len() <= max && !s.chars().any(char::is_control)).map(Into::into)
}

fn unix(v: Option<&Value>) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp(v?.as_i64().filter(|s| *s > 0)?, 0)
}

/// `account/read` → e-mail and plan; `None` = signed out or not a ChatGPT sign-in (API key).
fn parse_account(v: &Value) -> Option<(Option<String>, Option<String>)> {
    let a = v.get("account").filter(|a| a.get("type").and_then(Value::as_str) == Some("chatgpt"))?;
    Some((text(a.get("email"), 320).filter(|e| e.contains('@')), text(a.get("planType"), 60).filter(|p| p != "unknown")))
}

/// `account/rateLimits/read` → quota windows (a separate limit gets its own rows) and the saved resets.
fn parse_limits(v: &Value) -> (Option<String>, Vec<WindowReport>, Option<SavedResets>) {
    let mut windows = vec![];
    let mut one = |rl: &Value| {
        let limit = rl.get("limitId").and_then(Value::as_str);
        for (k, fallback) in [("primary", "codex_primary"), ("secondary", "codex_secondary")] {
            let Some(w) = rl.get(k).filter(|w| w.is_object()) else { continue };
            let Some(pct) = w.get("usedPercent").and_then(Value::as_f64).filter(|p| p.is_finite() && *p >= 0.0) else { continue };
            let name = geeknet_collector::codex_logs::window_name(w.get("windowDurationMins").and_then(Value::as_i64), fallback, limit);
            if !windows.iter().any(|x: &WindowReport| x.window == name) && windows.len() < 12 {
                windows.push(WindowReport { window: name, used_percentage: pct, resets_at: unix(w.get("resetsAt")).map(|d| d.to_rfc3339()), used_usd: None, limit_usd: None, observed_at: None });
            }
        }
    };
    match v.get("rateLimitsByLimitId").and_then(Value::as_object).filter(|m| !m.is_empty()) {
        Some(m) => m.values().for_each(&mut one),
        None => one(v.get("rateLimits").unwrap_or(&Value::Null)),
    }
    let resets = v.get("rateLimitResetCredits").filter(|r| r.is_object()).and_then(|r| {
        let items = r
            .get("credits")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|c| c.get("status").and_then(Value::as_str) == Some("available"))
            .filter_map(|c| Some(SavedReset { id: text(c.get("id"), 200)?, expires_at: unix(c.get("expiresAt")) }))
            .take(20)
            .collect();
        Some(SavedResets { available: r.get("availableCount")?.as_i64()?.clamp(0, 1000), items })
    });
    (text(v.get("accountId"), 100), windows, resets)
}

/// `account/usage/read` → tokens of the account since the 1st of this month, by the maker's daily counts.
fn parse_month(v: &Value, now: DateTime<Utc>) -> Option<i64> {
    let month = format!("{:04}-{:02}", now.year(), now.month());
    let days = v.get("dailyUsageBuckets")?.as_array()?;
    Some(days.iter().filter(|d| d.get("startDate").and_then(Value::as_str).is_some_and(|s| s.starts_with(&month))).filter_map(|d| d.get("tokens")?.as_i64()).filter(|t| *t >= 0).sum())
}

#[derive(Debug, Clone, PartialEq)]
struct Reading {
    who: SignIn,
    windows: Vec<WindowReport>,
}

/// `Ok(None)` = Codex is there but signed out (or uses an API key, which has no plan).
fn read(s: &mut Session, now: DateTime<Utc>) -> Result<Option<Reading>, String> {
    let Some((email, plan)) = parse_account(&s.call("account/read", json!({"refreshToken": false}))?) else { return Ok(None) };
    let (account_id, windows, resets) = parse_limits(&s.call("account/rateLimits/read", json!({}))?);
    // older Codex versions have no such method: the month then stays unknown
    let month_tokens = s.call("account/usage/read", json!({})).ok().and_then(|v| parse_month(&v, now));
    Ok(Some(Reading { who: SignIn { provider: "openai".into(), account_id, email, plan, seen_at: now, resets, month_tokens }, windows }))
}

/// Some Codex versions leave the account's id out. The newest session file names the account that was used last;
/// it is taken only when nothing here says that this id belongs to another e-mail.
fn fill_id(store: &geeknet_core::store::Store, r: &mut Reading) -> CmdResult<()> {
    if r.who.account_id.is_none() {
        if let Some((id, ..)) = geeknet_collector::codex_logs::last_account() {
            let known = store.account_email(&id).map_err(err)?;
            if known.is_none_or(|k: String| r.who.email.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(&k))) {
                r.who.account_id = Some(id);
            }
        }
    }
    Ok(())
}

fn save(state: &AppState, r: Option<&Reading>) -> CmdResult<()> {
    let store = state.live_store()?;
    let Some(r) = r else { return store.set_sign_ins("openai", &[]).map_err(err) };
    store.set_sign_ins("openai", std::slice::from_ref(&r.who)).map_err(err)?;
    if let (Some(id), Some(email)) = (&r.who.account_id, &r.who.email) {
        store.set_account_label(id, Some(email), None).map_err(err)?;
        let session_id = format!("{CODEX_ACCOUNT_PREFIX}{id}");
        store.set_session_email(&session_id, email).map_err(err)?;
        store.record_status(&StatusReport { session_id, session_name: None, model: None, client_version: None, windows: r.windows.clone(), observed_at: None }, "openai", SOURCE).map_err(err)?;
    }
    Ok(())
}

fn data_dir(state: &AppState) -> CmdResult<PathBuf> {
    Ok(state.inner.lock().map_err(err)?.data_dir.clone())
}

/// One read. Without the Codex program, the newest Codex session file still says which account and plan were used.
pub fn check(state: &AppState) -> Value {
    let _one = BUSY.lock();
    let now = Utc::now();
    let res = (|| -> Result<&'static str, String> {
        let Some(exe) = find_codex() else {
            let Some((account_id, plan, seen_at)) = geeknet_collector::codex_logs::last_account() else { return Ok("not_found") };
            state.live_store()?.set_sign_ins("openai", &[SignIn { provider: "openai".into(), account_id: Some(account_id), email: None, plan, seen_at, resets: None, month_tokens: None }]).map_err(err)?;
            return Ok("files_only");
        };
        let mut r = read(&mut Session::open(&exe, &data_dir(state)?)?, now)?;
        // signed in a moment ago and suddenly not: asked once more before it is called a disconnection
        if r.is_none() && state.live_store()?.watched_accounts().map_err(err)?.iter().any(|w| w.provider == "openai" && w.connected) {
            std::thread::sleep(Duration::from_secs(5));
            r = read(&mut Session::open(&exe, &data_dir(state)?)?, now)?;
        }
        if let Some(r) = r.as_mut() {
            fill_id(&state.live_store()?, r)?;
        }
        save(state, r.as_ref())?;
        let who = match &r {
            Some(r) => Answer::SignedIn { account_id: r.who.account_id.clone(), email: r.who.email.clone() },
            None => Answer::SignedOut,
        };
        state.live_store()?.watch_accounts("openai", &[("codex".into(), who)], true).map_err(err)?;
        Ok(if r.is_some() { "ok" } else { "login_needed" })
    })();
    let v = match res {
        Ok(s) => json!({"state": s, "at": now.to_rfc3339()}),
        Err(e) => json!({"state": "error", "detail": geeknet_core::redact::redact(&e), "at": now.to_rfc3339()}),
    };
    let _ = state.live_store().and_then(|s| s.set_setting(SETTING_LAST, &v.to_string()).map_err(err));
    v
}

fn poll_on(state: &AppState) -> bool {
    state.live_store().ok().and_then(|s| s.get_setting(SETTING_POLL).ok()).flatten().as_deref() != Some("0")
}

pub fn spawn(app: AppHandle) {
    let _ = std::thread::Builder::new().name("geeknet-codex-account".into()).spawn(move || {
        std::thread::sleep(FIRST);
        loop {
            let st = app.state::<AppState>();
            if poll_on(&st) {
                check(&st);
                let _ = app.emit("data-changed", ());
                let _ = app.emit("accounts-changed", ());
                crate::offers_cmds::announce(&app);
            }
            std::thread::sleep(EVERY);
        }
    });
}

#[tauri::command]
pub fn codex_account_state(state: State<AppState>) -> CmdResult<Value> {
    let s = state.live_store()?;
    let mut v: Value = s.get_setting(SETTING_LAST).map_err(err)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({"state": "never"}));
    v["auto"] = json!(poll_on(&state));
    Ok(v)
}

#[tauri::command]
pub async fn codex_account_refresh(app: AppHandle) -> CmdResult<Value> {
    tauri::async_runtime::spawn_blocking(move || {
        let v = check(&app.state::<AppState>());
        let _ = app.emit("data-changed", ());
        let _ = app.emit("accounts-changed", ());
        let _ = app.emit("offers-changed", ());
        v
    })
    .await
    .map_err(err)
}

#[tauri::command]
pub fn set_codex_account_auto(state: State<AppState>, on: bool) -> CmdResult<()> {
    let s = state.live_store()?;
    s.set_setting(SETTING_POLL, if on { "1" } else { "0" }).map_err(err)?;
    s.audit("user", "codex_account_auto", if on { "on" } else { "off" }, "ok", None).map_err(err)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetOutcome {
    /// used; the windows were reset
    Reset,
    /// nothing to reset now; the saved reset was not used
    NothingToReset,
    /// the account holds no saved reset
    NoCredit,
    /// Codex is signed in to another account than the card shows; nothing was used
    OtherAccount,
    /// no answer arrived: it may or may not have been used
    Unknown,
}

/// Which saved reset to use: the one shown, or `None` for a count without details.
fn chosen(have: &Reading, account: Option<&str>, credit: Option<&str>) -> Result<Option<String>, ResetOutcome> {
    if account.is_none() || have.who.account_id.as_deref() != account {
        return Err(ResetOutcome::OtherAccount);
    }
    let r = have.who.resets.as_ref().filter(|r| r.available > 0).ok_or(ResetOutcome::NoCredit)?;
    match credit {
        Some(c) if r.items.iter().any(|i| i.id == c) => Ok(Some(c.into())),
        // the one on the card is gone: another one is never used in its place
        Some(_) => Err(ResetOutcome::NoCredit),
        None => Ok(None),
    }
}

/// The key of an attempt whose end is not known is used again for the same reset, so it counts once.
/// Without the reset's own id it is remembered for a day only: later on it would be another reset.
fn attempt_key(old: Option<&str>, account: &str, credit: Option<&str>, now: DateTime<Utc>) -> String {
    let same = old
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v["account"].as_str() == Some(account) && v["credit"].as_str() == credit)
        .filter(|v| credit.is_some() || v["at"].as_i64().is_some_and(|t| now.timestamp() - t < 86_400));
    same.and_then(|v| v["key"].as_str().map(Into::into)).unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
}

fn use_reset(state: &AppState, exe: &Path, account: Option<&str>, credit: Option<&str>) -> Result<ResetOutcome, String> {
    let _one = BUSY.lock();
    let mut s = Session::open(exe, &data_dir(state)?)?;
    let Some(mut have) = read(&mut s, Utc::now())? else { return Ok(ResetOutcome::OtherAccount) };
    fill_id(&state.live_store()?, &mut have)?;
    let credit = match chosen(&have, account, credit) {
        Ok(c) => c,
        Err(o) => {
            save(state, Some(&have))?;
            return Ok(o);
        }
    };
    let store = state.live_store()?;
    let acc = account.unwrap_or_default();
    let key = attempt_key(store.get_setting(SETTING_ATTEMPT).map_err(err)?.as_deref(), acc, credit.as_deref(), Utc::now());
    store.set_setting(SETTING_ATTEMPT, &json!({"account": acc, "credit": credit, "key": key, "at": Utc::now().timestamp()}).to_string()).map_err(err)?;
    let mut params = json!({"idempotencyKey": key});
    if let Some(c) = &credit {
        params["creditId"] = json!(c);
    }
    let out = match s.call("account/rateLimitResetCredit/consume", params) {
        Ok(v) => match v["outcome"].as_str() {
            Some("reset") | Some("alreadyRedeemed") => ResetOutcome::Reset,
            Some("nothingToReset") => ResetOutcome::NothingToReset,
            Some("noCredit") => ResetOutcome::NoCredit,
            _ => ResetOutcome::Unknown,
        },
        Err(e) if e == "timeout" || e == "ended" => ResetOutcome::Unknown,
        Err(e) => {
            store.audit("user", "codex_reset", "openai", "error", Some(&geeknet_core::redact::redact(&e))).map_err(err)?;
            return Err(e);
        }
    };
    if out != ResetOutcome::Unknown {
        store.set_setting(SETTING_ATTEMPT, "").map_err(err)?;
    }
    store.audit("user", "codex_reset", "openai", &serde_json::to_string(&out).unwrap_or_default().replace('"', ""), None).map_err(err)?;
    if let Ok(mut r) = read(&mut s, Utc::now()) {
        if let Some(r) = r.as_mut() {
            fill_id(&store, r)?;
        }
        save(state, r.as_ref())?;
    }
    Ok(out)
}

/// Use one saved reset. Called only by the confirmation button; `account_id` and `credit_id` are those on the card.
#[tauri::command]
pub async fn codex_use_reset(app: AppHandle, account_id: Option<String>, credit_id: Option<String>) -> CmdResult<ResetOutcome> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        if st.inner.lock().map_err(err)?.demo {
            return Err("במצב הדגמה לא מבצעים איפוס".into());
        }
        let exe = find_codex().ok_or("Codex לא נמצא במחשב הזה. אפשר לאפס באפליקציית ChatGPT: הגדרות, Usage & billing")?;
        let r = use_reset(&st, &exe, account_id.as_deref(), credit_id.as_deref());
        let _ = app.emit("data-changed", ());
        let _ = app.emit("offers-changed", ());
        r
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limits() -> Value {
        // the shape of openai/codex app-server-protocol v2 (GetAccountRateLimitsResponse), checked 2026-12-29
        json!({
            "ordinaryUsageAllowed": true, "accountId": "acct-1",
            "rateLimits": {"limitId": "codex", "primary": {"usedPercent": 42, "windowDurationMins": 300, "resetsAt": 1798560000}},
            "rateLimitsByLimitId": {
                "codex": {"limitId": "codex", "planType": "plus", "primary": {"usedPercent": 42, "windowDurationMins": 300, "resetsAt": 1798560000}, "secondary": {"usedPercent": 7, "windowDurationMins": 10080, "resetsAt": null}},
                "mini": {"limitId": "mini", "primary": {"usedPercent": 1, "windowDurationMins": 10080, "resetsAt": 1798560000}, "secondary": null}
            },
            "rateLimitResetCredits": {"availableCount": 2, "credits": [
                {"id": "c1", "resetType": "codexRateLimits", "status": "available", "grantedAt": 1, "expiresAt": 1798700000, "title": null, "description": null},
                {"id": "c0", "resetType": "codexRateLimits", "status": "redeemed", "grantedAt": 1, "expiresAt": null, "title": null, "description": null}]}
        })
    }

    #[test]
    fn reads_account_windows_resets_and_month() {
        assert_eq!(parse_account(&json!({"account": {"type": "chatgpt", "email": "a@b.co", "planType": "plus", "workspaceName": null}})), Some((Some("a@b.co".into()), Some("plus".into()))));
        assert_eq!(parse_account(&json!({"account": null})), None);
        assert_eq!(parse_account(&json!({"account": {"type": "apiKey"}})), None);
        let (id, w, r) = parse_limits(&limits());
        assert_eq!(id.as_deref(), Some("acct-1"));
        assert_eq!(w.iter().map(|w| (w.window.as_str(), w.used_percentage, w.resets_at.is_some())).collect::<Vec<_>>(), [("five_hour", 42.0, true), ("seven_day", 7.0, false), ("seven_day:mini", 1.0, true)]);
        let r = r.unwrap();
        assert_eq!((r.available, r.items.len(), r.items[0].id.as_str()), (2, 1, "c1"), "a used reset is not offered");
        assert!(parse_limits(&json!({"rateLimits": {}, "rateLimitResetCredits": null})).2.is_none(), "not reported is not zero");
        let days = json!({"dailyUsageBuckets": [{"startDate": "2026-11-30", "tokens": 5}, {"startDate": "2026-12-01", "tokens": 7}, {"startDate": "2026-12-29", "tokens": 8}]});
        assert_eq!(parse_month(&days, "2026-12-29T10:00:00Z".parse().unwrap()), Some(15));
        assert_eq!(parse_month(&json!({"dailyUsageBuckets": null}), Utc::now()), None);
    }

    #[test]
    fn only_the_reset_on_the_card_of_the_same_account() {
        let (account_id, windows, resets) = parse_limits(&limits());
        let r = Reading { who: SignIn { provider: "openai".into(), account_id, email: None, plan: None, seen_at: Utc::now(), resets, month_tokens: None }, windows };
        assert_eq!(chosen(&r, Some("acct-1"), Some("c1")), Ok(Some("c1".into())));
        assert_eq!(chosen(&r, Some("acct-1"), None), Ok(None));
        assert_eq!(chosen(&r, Some("acct-1"), Some("c9")), Err(ResetOutcome::NoCredit));
        assert_eq!(chosen(&r, Some("acct-2"), Some("c1")), Err(ResetOutcome::OtherAccount));
        assert_eq!(chosen(&r, None, Some("c1")), Err(ResetOutcome::OtherAccount));
        let k = attempt_key(None, "acct-1", Some("c1"), Utc::now());
        let old = json!({"account": "acct-1", "credit": "c1", "key": k}).to_string();
        assert_eq!(attempt_key(Some(&old), "acct-1", Some("c1"), Utc::now()), k, "an attempt without an answer is repeated, not doubled");
        assert_ne!(attempt_key(Some(&old), "acct-1", Some("c2"), Utc::now()), k);
        assert_ne!(attempt_key(Some(""), "acct-1", Some("c1"), Utc::now()), k);
    }

    /// A stand-in for `codex app-server`: the talk itself, line by line, and that the program ends with us.
    #[cfg(unix)]
    #[test]
    fn talks_to_a_stand_in_and_ends_it() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("codex");
        let script = format!(
            r#"#!/bin/sh
[ "$1" = app-server ] || exit 3
while read -r l; do
  echo "$l" >> got.txt
  id=$(echo "$l" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$l" in
    *'"initialize"'*) echo '{{"method":"note","params":{{}}}}'; echo "{{\"id\":$id,\"result\":{{}}}}";;
    *account/read*) echo "{{\"id\":$id,\"result\":{{\"account\":{{\"type\":\"chatgpt\",\"email\":\"a@b.co\",\"planType\":\"plus\"}}}}}}";;
    *rateLimits/read*) echo '{{"id":'$id',"result":{limits}}}';;
    *usage/read*) echo "{{\"id\":$id,\"error\":{{\"code\":-1,\"message\":\"no such method\"}}}}";;
    *consume*) echo "{{\"id\":$id,\"result\":{{\"outcome\":\"nothingToReset\"}}}}";;
  esac
done
echo ended >> got.txt
"#,
            limits = limits()
        );
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut s = loop {
            match Session::open(&exe, d.path()) {
                Err(e) if e.contains("busy") => std::thread::sleep(Duration::from_millis(25)),
                r => break r.unwrap(),
            }
        };
        let r = read(&mut s, Utc::now()).unwrap().unwrap();
        assert_eq!((r.who.email.as_deref(), r.who.plan.as_deref(), r.windows.len(), r.who.month_tokens), (Some("a@b.co"), Some("plus"), 3, None));
        assert_eq!(s.call("account/rateLimitResetCredit/consume", json!({"idempotencyKey": "k", "creditId": "c1"})).unwrap()["outcome"], "nothingToReset");
        drop(s);
        let got = std::fs::read_to_string(d.path().join("got.txt")).unwrap();
        assert!(got.ends_with("ended\n") && got.contains(r#""method":"initialized""#), "{got}");
    }

    /// The part that cannot be undone, end to end: no answer → "not known" and the same key again, so OpenAI counts it once;
    /// a clear answer → the key is forgotten, and a later reset gets a new one. Another account → nothing is asked.
    #[cfg(unix)]
    #[test]
    fn an_attempt_without_an_answer_is_repeated_under_the_same_key() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("codex");
        // mode.txt: "silent" = the program ends at the reset without answering
        let script = format!(
            r#"#!/bin/sh
while read -r l; do
  id=$(echo "$l" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$l" in
    *'"initialize"'*) echo "{{\"id\":$id,\"result\":{{}}}}";;
    *account/read*) echo "{{\"id\":$id,\"result\":{{\"account\":{{\"type\":\"chatgpt\",\"email\":\"a@b.co\",\"planType\":\"plus\"}}}}}}";;
    *rateLimits/read*) echo '{{"id":'$id',"result":{limits}}}';;
    *usage/read*) echo "{{\"id\":$id,\"error\":{{\"code\":-1,\"message\":\"no such method\"}}}}";;
    *consume*) echo "$l" >> consume.txt; [ "$(cat mode.txt)" = silent ] && exit 0; echo "{{\"id\":$id,\"result\":{{\"outcome\":\"reset\"}}}}";;
  esac
done
"#,
            limits = limits()
        );
        std::fs::write(&exe, script).unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        let state = crate::test_state(d.path());
        let run = |mode: &str, account: &str| {
            std::fs::write(d.path().join("mode.txt"), mode).unwrap();
            loop {
                match use_reset(&state, &exe, Some(account), Some("c1")) {
                    Err(e) if e.contains("busy") => std::thread::sleep(Duration::from_millis(25)),
                    r => break r.unwrap(),
                }
            }
        };
        let keys = || -> Vec<String> {
            let t = std::fs::read_to_string(d.path().join("consume.txt")).unwrap_or_default();
            t.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["params"]["idempotencyKey"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(run("answer", "acct-other"), ResetOutcome::OtherAccount);
        assert!(keys().is_empty(), "nothing is asked for another account");
        assert_eq!(run("silent", "acct-1"), ResetOutcome::Unknown);
        assert_eq!(run("answer", "acct-1"), ResetOutcome::Reset);
        assert_eq!(run("answer", "acct-1"), ResetOutcome::Reset);
        let k = keys();
        assert_eq!(k.len(), 3);
        assert_eq!(k[0], k[1], "the second try is the same attempt");
        assert_ne!(k[1], k[2], "a new reset after a clear answer is a new attempt");
        let log = state.live_store().unwrap().audit_log(10).unwrap();
        assert_eq!(log.iter().filter(|a| a.action == "codex_reset").map(|a| a.result.as_str()).collect::<Vec<_>>(), ["reset", "reset", "unknown"]);
    }

    /// The real program, signed out: run by hand with CODEX_TEST_EXE set. Reads only; uses nothing.
    #[test]
    #[ignore]
    fn real_codex_signed_out() {
        let exe = PathBuf::from(std::env::var("CODEX_TEST_EXE").unwrap());
        let mut s = Session::open(&exe, &std::env::temp_dir()).unwrap();
        assert_eq!(read(&mut s, Utc::now()).unwrap(), None);
    }
}
