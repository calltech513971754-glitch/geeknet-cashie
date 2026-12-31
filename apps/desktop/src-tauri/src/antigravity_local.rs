//! Gemini · Antigravity quota read from the Antigravity app running on this computer (IDE / agy hub).
//!
//! OFF by default; the owner switches it on in Settings. Owner's decision 2026-12-18 (decision card,
//! after being told that Google offers no read-only quota API and says third-party access to
//! Antigravity endpoints is not permitted, so the account could be flagged and this may break).
//!
//! How (the same way the open-source "Antigravity Quota" extensions do it):
//! 1. find Antigravity's own local server process (`agy.exe` or `language_server_windows_*.exe`)
//!    and read its command line: the CSRF token (`--csrf_token`, or the hub file
//!    `~/.gemini/antigravity/daemon/hub_<port>.json` when it carries `--hub-port`);
//! 2. list that process's loopback listening ports;
//! 3. POST `GetUserStatus` / `RetrieveUserQuotaSummary` to `127.0.0.1:<port>` (http, then https
//!    with the app's self-signed certificate; loopback only, nothing leaves the computer).
//!
//! Read only: nothing is changed, no process is stopped, the token is never stored or logged.

use geeknet_core::plan::{StatusReport, WindowReport};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const SETTING_ON: &str = "antigravity_local_on";
pub const SOURCE: &str = "antigravity_app_local";
const SERVICE: &str = "/exa.language_server_pb.LanguageServerService";

#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub pid: u32,
    pub port_hint: Option<u16>,
    pub csrf: String,
    pub hub: bool,
}

fn token_ok(t: &str) -> bool {
    !t.is_empty() && t.len() <= 200 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn arg<'a>(cmd: &'a str, name: &str) -> Option<&'a str> {
    let i = cmd.find(name)? + name.len();
    let rest = cmd[i..].trim_start_matches(['=', ' ', '"']);
    let end = rest.find(|c: char| c.is_whitespace() || c == '"').unwrap_or(rest.len());
    Some(&rest[..end]).filter(|s| !s.is_empty())
}

fn is_antigravity(cmd: &str) -> bool {
    let l = cmd.to_lowercase();
    l.contains("antigravity") || (l.contains("agy") && l.contains("--hub"))
}

/// Parse `Get-CimInstance Win32_Process | Select ProcessId,CommandLine | ConvertTo-Json` output.
pub fn parse_processes(stdout: &str, home: &Path) -> Vec<Candidate> {
    let Ok(v) = serde_json::from_str::<Value>(stdout.trim()) else { return vec![] };
    let items = match v {
        Value::Array(a) => a,
        o @ Value::Object(_) => vec![o],
        _ => return vec![],
    };
    let mut out = vec![];
    for it in items {
        let (Some(pid), Some(cmd)) = (it.get("ProcessId").and_then(|p| p.as_u64()), it.get("CommandLine").and_then(|c| c.as_str())) else { continue };
        if !is_antigravity(cmd) {
            continue;
        }
        let hub_port = arg(cmd, "--hub-port").and_then(|p| p.parse::<u16>().ok());
        let port_hint = arg(cmd, "--extension_server_port").and_then(|p| p.parse().ok()).or(hub_port);
        let csrf = arg(cmd, "--csrf_token").map(str::to_string).filter(|t| token_ok(t)).or_else(|| {
            let f = home.join(".gemini").join("antigravity").join("daemon").join(format!("hub_{}.json", hub_port?));
            let d: Value = serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?;
            // the file must belong to this process (a stale one from an older hub is ignored)
            if d.get("pid").and_then(|p| p.as_u64()) != Some(pid) {
                return None;
            }
            d.get("csrfToken")?.as_str().map(str::to_string).filter(|t| token_ok(t))
        });
        let Some(csrf) = csrf else { continue };
        let hub = cmd.split_whitespace().any(|a| a == "--hub" || a.starts_with("--hub="));
        out.push(Candidate { pid: pid as u32, port_hint, csrf, hub });
    }
    out
}

/// Parse `Get-NetTCPConnection ... | Select -Expand LocalPort | ConvertTo-Json`.
pub fn parse_ports(stdout: &str) -> Vec<u16> {
    let mut p: Vec<u16> = match serde_json::from_str::<Value>(stdout.trim()) {
        Ok(Value::Array(a)) => a.iter().filter_map(|x| x.as_u64()).filter_map(|x| u16::try_from(x).ok()).collect(),
        Ok(Value::Number(n)) => n.as_u64().and_then(|x| u16::try_from(x).ok()).into_iter().collect(),
        _ => vec![],
    };
    p.sort_unstable();
    p.dedup();
    p
}

fn pct_used(q: &Value) -> Option<f64> {
    let raw = q.get("remainingFraction").or_else(|| q.get("remaining_fraction"));
    let frac = match raw {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        // proto3 drops a 0 value: with a real reset time an omitted fraction means used up
        None => match q.get("resetTime").or_else(|| q.get("reset_time")).and_then(|t| t.as_str()).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()) {
            Some(t) if t.timestamp() > 0 => Some(0.0),
            _ => Some(1.0),
        },
        _ => None,
    }?;
    (frac.is_finite() && (0.0..=1.0).contains(&frac)).then(|| ((1.0 - frac) * 1000.0).round() / 10.0)
}

fn reset(q: &Value) -> Option<String> {
    let t = q.get("resetTime").or_else(|| q.get("reset_time"))?.as_str()?;
    let d = chrono::DateTime::parse_from_rfc3339(t).ok()?;
    (d.timestamp() > 0).then(|| d.with_timezone(&chrono::Utc).to_rfc3339())
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '-' | '_' | '(' | ')')).take(50).collect::<String>().trim().to_string()
}

/// Quota windows from the two answers. The quota summary (groups → buckets with a window) wins;
/// otherwise one window per model that carries quota, models sharing the same quota merged.
pub fn parse_quota(status: &Value, summary: Option<&Value>) -> (Vec<WindowReport>, Option<String>) {
    let us = status.get("userStatus");
    let email = us.and_then(|u| u.get("email")).and_then(|e| e.as_str()).filter(|e| e.contains('@') && e.len() <= 320).map(str::to_string);
    let mut out: Vec<WindowReport> = vec![];
    fn push(out: &mut Vec<WindowReport>, base: &str, name: String, used: f64, resets_at: Option<String>) {
        if name.is_empty() {
            return;
        }
        let window = format!("{base}:{name}");
        if !out.iter().any(|w| w.window == window) && out.len() < 12 {
            out.push(WindowReport { window, used_percentage: used, resets_at, used_usd: None, limit_usd: None, observed_at: None });
        }
    }
    if let Some(groups) = summary.and_then(|s| s.pointer("/response/groups")).and_then(|g| g.as_array()) {
        for g in groups {
            let gname = clean(g.get("displayName").or_else(|| g.get("display_name")).and_then(|n| n.as_str()).unwrap_or(""));
            for b in g.get("buckets").and_then(|b| b.as_array()).into_iter().flatten() {
                let Some(used) = pct_used(b) else { continue };
                let win = b.get("window").and_then(|w| w.as_str()).unwrap_or("").to_lowercase();
                let base = if win.contains("week") || win.contains("7d") {
                    "seven_day"
                } else if win.contains("hour") || win.contains("5h") {
                    "five_hour"
                } else {
                    "quota"
                };
                let bname = clean(b.get("displayName").or_else(|| b.get("display_name")).and_then(|n| n.as_str()).unwrap_or(""));
                let name = if bname.is_empty() || bname == gname {
                    gname.clone()
                } else if gname.is_empty() {
                    bname
                } else {
                    format!("{gname} {bname}")
                };
                push(&mut out, base, name, used, reset(b));
            }
        }
    }
    if out.is_empty() {
        let models = us.and_then(|u| u.pointer("/cascadeModelConfigData/clientModelConfigs")).and_then(|m| m.as_array());
        // models that share one quota report the same numbers: list each quota once, named after its first model
        let mut seen: Vec<(u64, Option<String>)> = vec![];
        for m in models.into_iter().flatten() {
            let Some(q) = m.get("quotaInfo").or_else(|| m.get("quota_info")) else { continue };
            let Some(used) = pct_used(q) else { continue };
            let r = reset(q);
            let key = ((used * 10.0) as u64, r.clone());
            if seen.contains(&key) {
                continue;
            }
            seen.push(key);
            push(&mut out, "quota", clean(m.get("label").and_then(|l| l.as_str()).unwrap_or("")), used, r);
        }
    }
    (out, email)
}

/// Quota reports of the app are not conversations: one id per sign-in (no e-mail inside).
pub fn session_id(email: Option<&str>) -> String {
    let p = geeknet_collector::antigravity_cli::SESSION_PREFIX;
    match email {
        Some(e) => format!("{p}quota:{}", geeknet_collector::antigravity_cli::account_id(e)),
        None => format!("{p}quota:default"),
    }
}

pub fn report(email: Option<&str>, windows: Vec<WindowReport>) -> StatusReport {
    StatusReport { session_id: session_id(email), session_name: None, model: None, client_version: None, windows, observed_at: None }
}

#[cfg(windows)]
fn powershell(script: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .creation_flags(0x0800_0000)
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
fn powershell(_script: &str) -> Option<String> {
    None
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)
}

async fn post(client: &reqwest::Client, tls: bool, port: u16, csrf: &str, method: &str) -> Option<Value> {
    let url = format!("{}://127.0.0.1:{port}{SERVICE}/{method}", if tls { "https" } else { "http" });
    let body = json!({"metadata": {"ideName": "antigravity", "extensionName": "antigravity", "locale": "en"}});
    let r = client.post(url).header("Connect-Protocol-Version", "1").header("X-Codeium-Csrf-Token", csrf).json(&body).send().await.ok()?;
    if !r.status().is_success() {
        return None;
    }
    r.json().await.ok()
}

#[derive(Debug)]
pub enum Outcome {
    Report { windows: Vec<WindowReport>, email: Option<String> },
    NotRunning,
    NoAnswer,
}

/// One read. Only 127.0.0.1 is contacted.
pub async fn check() -> Outcome {
    let Some(home) = home() else { return Outcome::NotRunning };
    let procs = powershell(
        "Get-CimInstance Win32_Process -Filter \"name='agy.exe' or name='language_server_windows_x64.exe' or name='language_server_windows_arm.exe'\" | Select-Object ProcessId,CommandLine | ConvertTo-Json",
    )
    .unwrap_or_default();
    let cands = parse_processes(&procs, &home);
    if cands.is_empty() {
        return Outcome::NotRunning;
    }
    let Ok(client) = reqwest::Client::builder()
        // the app's own self-signed certificate on loopback; the URL is always 127.0.0.1
        .danger_accept_invalid_certs(true)
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
    else {
        return Outcome::NoAnswer;
    };
    for c in cands {
        let mut ports = parse_ports(
            &powershell(&format!(
                "@(Get-NetTCPConnection -OwningProcess {} -ErrorAction SilentlyContinue | Where-Object {{ $_.State -eq 'Listen' -or (($_.LocalAddress -eq '127.0.0.1' -or $_.LocalAddress -eq '::1') -and $_.RemotePort -eq 0) }} | Select-Object -ExpandProperty LocalPort -Unique) | ConvertTo-Json",
                c.pid
            ))
            .unwrap_or_default(),
        );
        if let Some(h) = c.port_hint {
            ports.retain(|p| *p != h);
            ports.insert(0, h);
        }
        for port in ports.into_iter().take(12) {
            for tls in if c.hub { [false, true] } else { [true, false] } {
                if let Some(st) = post(&client, tls, port, &c.csrf, "GetUserStatus").await.filter(|v| v.get("userStatus").is_some_and(|u| u.is_object())) {
                    let summary = post(&client, tls, port, &c.csrf, "RetrieveUserQuotaSummary").await;
                    let (windows, email) = parse_quota(&st, summary.as_ref());
                    return Outcome::Report { windows, email };
                }
            }
        }
    }
    Outcome::NoAnswer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_antigravity_server_and_its_token() {
        let d = tempfile::tempdir().unwrap();
        let ps = r#"[{"ProcessId":10,"CommandLine":"C:\\Users\\u\\AppData\\Local\\Programs\\Antigravity\\resources\\bin\\language_server_windows_x64.exe --csrf_token abc-123 --extension_server_port 51000"},
                     {"ProcessId":11,"CommandLine":"C:\\other\\language_server_windows_x64.exe --csrf_token zzz"},
                     {"ProcessId":12,"CommandLine":"agy.exe --hub --hub-port 52000"}]"#;
        let dd = d.path().join(".gemini").join("antigravity").join("daemon");
        std::fs::create_dir_all(&dd).unwrap();
        std::fs::write(dd.join("hub_52000.json"), r#"{"pid":12,"csrfToken":"hub-tok"}"#).unwrap();
        let c = parse_processes(ps, d.path());
        assert_eq!(c, vec![
            Candidate { pid: 10, port_hint: Some(51000), csrf: "abc-123".into(), hub: false },
            Candidate { pid: 12, port_hint: Some(52000), csrf: "hub-tok".into(), hub: true },
        ]);
        // a hub file left by another process is ignored
        std::fs::write(dd.join("hub_52000.json"), r#"{"pid":99,"csrfToken":"old"}"#).unwrap();
        assert_eq!(parse_processes(ps, d.path()).len(), 1);
        assert_eq!(parse_ports("[51001, 51000, 51000]"), vec![51000, 51001]);
        assert_eq!(parse_ports("51000"), vec![51000]);
        assert!(parse_ports("").is_empty());
    }

    #[test]
    fn quota_from_models_merges_shared_quotas() {
        let st = json!({"userStatus": {"email": "me@example.com", "cascadeModelConfigData": {"clientModelConfigs": [
            {"label": "Gemini 3 Pro (High)", "quotaInfo": {"remainingFraction": 0.993, "resetTime": "2026-12-18T22:54:00Z"}},
            {"label": "Gemini 3 Pro (Low)", "quotaInfo": {"remainingFraction": 0.993, "resetTime": "2026-12-18T22:54:00Z"}},
            {"label": "Claude Sonnet", "quotaInfo": {"resetTime": "2026-12-19T01:17:00Z"}},
            {"label": "GPT", "quotaInfo": {}},
            {"label": "No quota"}
        ]}}});
        let (w, email) = parse_quota(&st, None);
        assert_eq!(email.as_deref(), Some("me@example.com"));
        let got: Vec<_> = w.iter().map(|x| (x.window.as_str(), x.used_percentage)).collect();
        assert_eq!(got, vec![("quota:Gemini 3 Pro (High)", 0.7), ("quota:Claude Sonnet", 100.0), ("quota:GPT", 0.0)]);
    }

    #[test]
    fn quota_summary_groups_win() {
        let st = json!({"userStatus": {"cascadeModelConfigData": {"clientModelConfigs": [{"label": "x", "quotaInfo": {"remainingFraction": 0.1}}]}}});
        let sum = json!({"response": {"groups": [{"displayName": "Gemini", "buckets": [
            {"displayName": "Weekly", "window": "WEEKLY", "remainingFraction": 0.6, "resetTime": "2026-12-20T00:00:00Z"},
            {"displayName": "5 hours", "window": "FIVE_HOUR", "remainingFraction": 1.0}
        ]}]}});
        let (w, email) = parse_quota(&st, Some(&sum));
        assert!(email.is_none());
        let got: Vec<_> = w.iter().map(|x| (x.window.as_str(), x.used_percentage, x.resets_at.is_some())).collect();
        assert_eq!(got, vec![("seven_day:Gemini Weekly", 40.0, true), ("five_hour:Gemini 5 hours", 0.0, false)]);
    }
}
