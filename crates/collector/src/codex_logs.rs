//! Read OpenAI Codex's own local session files (`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`,
//! or `$CODEX_HOME/sessions`). The Codex CLI, the VS Code extension and the Codex app all write
//! them. Each `event_msg` of type `token_count` carries the tokens of the last model call
//! (`info.last_token_usage`) and the plan quota (`rate_limits.primary/secondary`: `used_percent`,
//! `window_minutes`, `resets_at`). Format from openai/codex `codex-rs/protocol/src/protocol.rs`
//! (`TokenCountEvent`, `RateLimitSnapshot`) and `codex-rs/history`, checked 2026-12-13.
//! Fixture-tested only.
//!
//! Read-only: these files are never changed. Only counts, model, session id, ChatGPT account id
//! and quota are read; answers, paths and tool output are skipped line by line. For the
//! conversation name: the name the user gave the thread (`session_index.jsonl`, newest entry wins,
//! codex-rs/rollout/src/session_index.rs) or else the start of the first message, the same rule
//! Codex uses for its own thread titles (codex-rs/state/src/extract.rs). Of the working folder only
//! the project folder's name is kept. Names obey the Settings switch for conversation names.

use crate::WriterMsg;
use geeknet_core::model::Observation;
use geeknet_core::plan::{StatusReport, WindowReport};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, SystemTime};

pub const SOURCE: &str = "codex_session_log";
/// A single line larger than this is skipped (big tool outputs); token lines are tiny.
const MAX_LINE: usize = 256 * 1024;

/// Per-file reading state, so each scan only reads what Codex appended since the last one.
#[derive(Debug, Default, Clone)]
pub struct FileState {
    pub offset: u64,
    pub session_id: Option<String>,
    pub account_id: Option<String>,
    pub originator: Option<String>,
    pub model: Option<String>,
    /// Not an OpenAI model provider (e.g. a local model through Codex): no tokens recorded.
    pub foreign_provider: bool,
    /// Session running total of the last call already emitted (quota-only refreshes repeat it).
    pub last_total: Option<u64>,
    /// Working folder of the session (only its project name leaves this module).
    pub cwd: Option<String>,
    /// Start of the first user message (fallback conversation name, like Codex's own title).
    pub first_prompt: Option<String>,
    /// Name and project already sent to the writer.
    pub sent_meta: Option<(Option<String>, Option<String>)>,
}

/// Title from a user message: Codex's request marker removed, first non-empty line, at most 80 chars.
pub fn title_from_prompt(text: &str) -> Option<String> {
    const MARK: &str = "## My request for Codex:";
    let t = match text.find(MARK) {
        Some(i) => &text[i + MARK.len()..],
        None => text,
    };
    let line = t.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut out: String = line.chars().filter(|c| !c.is_control()).take(80).collect();
    if line.chars().count() > 80 {
        out.push('…');
    }
    Some(out).filter(|s| !s.is_empty())
}

/// Names the user gave Codex threads: `<codex home>/session_index.jsonl`, newest line wins.
pub fn thread_names(index: &str) -> HashMap<String, String> {
    let mut m = HashMap::new();
    for line in index.lines() {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let (Some(id), Some(name)) = (v.get("id").and_then(|x| x.as_str()), v.get("thread_name").and_then(|x| x.as_str())) else { continue };
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(120).collect();
        if !id.is_empty() && id.len() <= 200 && !name.is_empty() {
            m.insert(id.to_string(), name);
        }
    }
    m
}

/// The ChatGPT desktop app makes a folder per chat when no project is chosen:
/// `Documents\Codex\<YYYY-MM-DD>\<slug of the first message>` (seen on the owner's PC). That is
/// not a project, so no project is set from it.
fn is_scratch_folder(cwd: &str) -> bool {
    let parts: Vec<&str> = cwd.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let n = parts.len();
    n >= 3 && parts[n - 3].eq_ignore_ascii_case("codex") && {
        let d = parts[n - 2].as_bytes();
        d.len() == 10 && d[4] == b'-' && d[7] == b'-' && d.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
    }
}

/// Conversation name and project of a session to send to the writer (None = nothing new).
pub fn pending_meta(st: &mut FileState, names: &HashMap<String, String>) -> Option<WriterMsg> {
    let sid = st.session_id.clone()?;
    let title = names.get(&sid).cloned().or_else(|| st.first_prompt.clone());
    let project = st.cwd.as_deref().filter(|c| !is_scratch_folder(c)).and_then(crate::project_from_cwd);
    let now = (title, project);
    if (now.0.is_none() && now.1.is_none()) || st.sent_meta.as_ref() == Some(&now) {
        return None;
    }
    st.sent_meta = Some(now.clone());
    Some(WriterMsg::TranscriptMeta { session_id: sid, title: now.0, project: now.1 })
}

#[derive(Debug, Default)]
pub struct ScanOutput {
    pub observations: Vec<Observation>,
    /// Latest quota report seen in this chunk (one per file is enough).
    pub status: Option<StatusReport>,
}

fn agent_name(originator: Option<&str>) -> String {
    let o = originator.unwrap_or("").to_ascii_lowercase();
    // ChatGPT desktop app, "Work" mode (seen on the owner's PC 2026-12-18: originator
    // "codex_work_desktop", source "vscode"): it writes the same session files as Codex.
    if o.contains("work_desktop") || o.contains("chatgpt") {
        "ChatGPT (אפליקציה)".into()
    } else if o.contains("vscode") || o.contains("vs_code") {
        "Codex (VS Code)".into()
    } else if o.contains("desktop") || o.contains("app") {
        "Codex (app)".into()
    } else if o.contains("cli") || o.contains("exec") {
        "Codex CLI".into()
    } else {
        "Codex".into()
    }
}

fn u(v: &Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|x| x.as_u64().or_else(|| x.as_i64().filter(|n| *n >= 0).map(|n| n as u64)))
}

/// Name of a quota window by its length; a separate limit keeps its id after a colon.
pub fn window_name(minutes: Option<i64>, fallback: &str, limit_id: Option<&str>) -> String {
    let base = match minutes {
        Some(300) => "five_hour".to_string(),
        Some(10080) => "seven_day".to_string(),
        _ => fallback.to_string(),
    };
    match limit_id.filter(|l| !l.is_empty() && *l != "codex") {
        // a separate quota (for example per model) gets its own row
        Some(l) => format!("{base}:{}", l.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(40).collect::<String>()),
        None => base,
    }
}

fn parse_rate_limits(rl: &Value, line_time: Option<&str>) -> Vec<WindowReport> {
    let mut out = vec![];
    let limit_id = rl.get("limit_id").and_then(|v| v.as_str());
    for (key, fallback) in [("primary", "codex_primary"), ("secondary", "codex_secondary")] {
        let Some(w) = rl.get(key).filter(|w| w.is_object()) else { continue };
        let Some(pct) = w.get("used_percent").and_then(|p| p.as_f64()).filter(|p| p.is_finite() && *p >= 0.0) else { continue };
        let minutes = w.get("window_minutes").and_then(|m| m.as_i64());
        let resets_at = w
            .get("resets_at")
            .and_then(|r| r.as_i64())
            .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
            .or_else(|| {
                // older Codex versions: seconds from the line's timestamp
                let secs = w.get("resets_in_seconds").and_then(|r| r.as_i64())?;
                let t = chrono::DateTime::parse_from_rfc3339(line_time?).ok()?;
                Some(t.with_timezone(&chrono::Utc) + chrono::Duration::seconds(secs))
            })
            .map(|d| d.to_rfc3339());
        out.push(WindowReport { window: window_name(minutes, fallback, limit_id), used_percentage: pct, resets_at, used_usd: None, limit_usd: None, observed_at: line_time.map(Into::into) });
    }
    out
}

/// Process complete JSONL lines. `with_tokens = false` when Codex already sends its tokens to the
/// collector over OpenTelemetry (no double counting); the quota is read either way.
pub fn process_lines(text: &str, st: &mut FileState, machine: &str, with_tokens: bool) -> ScanOutput {
    let mut out = ScanOutput::default();
    for line in text.lines() {
        if line.len() > MAX_LINE || line.trim().is_empty() {
            continue;
        }
        // cheap filter before parsing: only four kinds of lines matter
        let first_msg = st.first_prompt.is_none() && line.contains("\"user_message\"");
        if !(line.contains("\"session_meta\"") || line.contains("\"turn_context\"") || line.contains("\"token_count\"") || first_msg) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let p = v.get("payload").unwrap_or(&Value::Null);
        let ts = v.get("timestamp").and_then(|t| t.as_str());
        match v.get("type").and_then(|t| t.as_str()) {
            Some("session_meta") => {
                st.session_id = p.get("id").and_then(|x| x.as_str()).map(|s| s.chars().take(200).collect());
                st.account_id = p.get("creator_account_id").and_then(|x| x.as_str()).map(|s| s.chars().take(200).collect());
                st.originator = p.get("originator").and_then(|x| x.as_str()).map(|s| s.chars().take(60).collect());
                st.foreign_provider = p.get("model_provider").and_then(|x| x.as_str()).is_some_and(|m| !m.eq_ignore_ascii_case("openai"));
                st.cwd = p.get("cwd").and_then(|x| x.as_str()).map(|s| s.chars().take(1000).collect());
            }
            Some("event_msg") if first_msg && p.get("type").and_then(|t| t.as_str()) == Some("user_message") => {
                st.first_prompt = p.get("message").and_then(|m| m.as_str()).and_then(title_from_prompt);
            }
            Some("turn_context") => {
                if let Some(m) = p.get("model").and_then(|x| x.as_str()) {
                    st.model = Some(m.chars().take(100).collect());
                }
            }
            Some("event_msg") if p.get("type").and_then(|t| t.as_str()) == Some("token_count") => {
                let Some(session) = st.session_id.clone() else { continue };
                if let Some(rl) = p.get("rate_limits").filter(|r| r.is_object()) {
                    let windows = parse_rate_limits(rl, ts);
                    if !windows.is_empty() {
                        // lines are chronological: a later report replaces the same window and keeps the others
                        let s = out.status.get_or_insert_with(|| StatusReport { session_id: session.clone(), session_name: None, model: None, client_version: None, windows: vec![], observed_at: None });
                        for w in windows {
                            s.windows.retain(|x| x.window != w.window);
                            s.windows.push(w);
                        }
                        s.model = st.model.clone();
                        s.observed_at = ts.map(Into::into);
                    }
                }
                if !with_tokens || st.foreign_provider {
                    continue;
                }
                let info = p.get("info").unwrap_or(&Value::Null);
                let (Some(last), Some(total)) = (info.get("last_token_usage"), info.get("total_token_usage").and_then(|t| u(t, "total_tokens"))) else { continue };
                let input = u(last, "input_tokens");
                let output = u(last, "output_tokens");
                if (input.unwrap_or(0) == 0 && output.unwrap_or(0) == 0) || st.last_total == Some(total) {
                    continue;
                }
                st.last_total = Some(total);
                // Responses API usage shape: input includes cached, output includes reasoning.
                let mut usage = json!({ "input_tokens": input, "output_tokens": output });
                if let Some(c) = u(last, "cached_input_tokens") {
                    usage["input_tokens_details"] = json!({ "cached_tokens": c });
                }
                if let Some(r) = u(last, "reasoning_output_tokens") {
                    usage["output_tokens_details"] = json!({ "reasoning_tokens": r });
                }
                out.observations.push(Observation {
                    source: SOURCE.into(),
                    // the running session total only grows, so it identifies this call; replays dedupe
                    source_event_id: format!("{session}:{total}"),
                    provider: Some("openai".into()),
                    channel: Some("cli".into()),
                    machine: Some(machine.to_string()),
                    account_id: st.account_id.clone(),
                    session_id: Some(session),
                    agent: Some(agent_name(st.originator.as_deref())),
                    model_reported: st.model.clone(),
                    ended_at: ts.map(Into::into),
                    event_time: ts.map(Into::into),
                    status: Some("ok".into()),
                    usage: geeknet_core::usage::from_openai_responses(&usage),
                    raw_usage: Some(usage.to_string()),
                    is_final: true,
                    ..Default::default()
                });
            }
            _ => {}
        }
    }
    out
}

pub fn sessions_dir() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("CODEX_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h).join("sessions"));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".codex").join("sessions"))
}

/// `rollout-*.jsonl` files changed within `max_age`, at most 4 folders deep (YYYY/MM/DD).
pub fn recent_files(root: &Path, max_age: Duration) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u8, cutoff: SystemTime, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            let p = e.path();
            if ft.is_dir() && depth < 4 {
                walk(&p, depth + 1, cutoff, out);
            } else if ft.is_file()
                && p.extension().is_some_and(|x| x == "jsonl")
                && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("rollout-"))
                && e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= cutoff)
            {
                out.push(p);
            }
        }
    }
    let mut out = vec![];
    walk(root, 0, SystemTime::now() - max_age, &mut out);
    out
}

/// Read what was appended to `path` since `st.offset` (complete lines only).
pub fn read_new(path: &Path, st: &mut FileState) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len < st.offset {
        *st = FileState::default(); // file was replaced
    }
    f.seek(SeekFrom::Start(st.offset))?;
    let mut buf = Vec::new();
    f.take(64 * 1024 * 1024).read_to_end(&mut buf)?;
    let end = buf.iter().rposition(|b| *b == b'\n').map(|i| i + 1).unwrap_or(0);
    buf.truncate(end);
    st.offset += end as u64;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Account id, plan and time of the newest Codex session file (last 8 days): what is known without the Codex program.
pub fn last_account() -> Option<(String, Option<String>, chrono::DateTime<chrono::Utc>)> {
    let newest = recent_files(&sessions_dir()?, Duration::from_secs(8 * 24 * 3600)).into_iter().filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p))).max()?;
    let mut f = FileState::default();
    let (id, plan) = account_in(&read_new(&newest.1, &mut f).ok()?)?;
    Some((id, plan, newest.0.into()))
}

/// The account id of a session file and the last plan word its quota lines carry.
fn account_in(text: &str) -> Option<(String, Option<String>)> {
    let (mut id, mut plan) = (None, None);
    for line in text.lines().filter(|l| l.len() <= MAX_LINE && (l.contains("\"session_meta\"") || l.contains("\"plan_type\""))) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        let word = |p: &str| v.pointer(p).and_then(|x| x.as_str()).filter(|s| !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).map(str::to_string);
        id = word("/payload/creator_account_id").or(id);
        plan = word("/payload/rate_limits/plan_type").or(plan);
    }
    Some((id?, plan))
}

/// True when `~/.codex/config.toml` already exports Codex telemetry to this app.
fn otel_points_here(port: u16, token: &str) -> bool {
    let Some(p) = crate::codex_settings::default_config_path() else { return false };
    let Ok(text) = std::fs::read_to_string(p) else { return false };
    crate::codex_settings::points_here(&text, port, token)
}

/// Background reader: every 30 s, read new lines from recent Codex session files.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>, machine: String, port: u16, token: String) {
    let _ = std::thread::Builder::new().name("geeknet-codex-logs".into()).spawn(move || {
        let mut states: HashMap<PathBuf, FileState> = HashMap::new();
        loop {
            if let Some(root) = sessions_dir().filter(|r| r.is_dir()) {
                let with_tokens = !otel_points_here(port, &token);
                let names = root.parent().and_then(|h| std::fs::read_to_string(h.join("session_index.jsonl")).ok()).map(|t| thread_names(&t)).unwrap_or_default();
                for path in recent_files(&root, Duration::from_secs(8 * 24 * 3600)) {
                    let st = states.entry(path.clone()).or_default();
                    let Ok(text) = read_new(&path, st) else { continue };
                    let out = process_lines(&text, st, &machine, with_tokens);
                    if let Some(m) = pending_meta(st, &names) {
                        if tx.send(m).is_err() {
                            return;
                        }
                    }
                    for o in out.observations {
                        if tx.send(WriterMsg::Observation(Box::new(o))).is_err() {
                            return;
                        }
                    }
                    if let Some(r) = out.status {
                        if tx.send(WriterMsg::ProviderStatus { report: Box::new(r), provider: "openai", source: SOURCE }).is_err() {
                            return;
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(30));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> String {
        [
            r#"{"timestamp":"2026-12-13T04:00:00.000Z","type":"session_meta","payload":{"id":"th-1","timestamp":"2026-12-13T04:00:00Z","cwd":"C:\\secret\\path","originator":"codex_vscode","cli_version":"0.80.0","creator_account_id":"acct-9","model_provider":"openai","base_instructions":{"text":"SECRET INSTRUCTIONS"}}}"#,
            r#"{"timestamp":"2026-12-13T04:00:01.000Z","type":"turn_context","payload":{"cwd":"C:\\secret\\path","model":"gpt-5.5-codex"}}"#,
            r#"{"timestamp":"2026-12-13T04:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"SECRET PROMPT token_count"}]}}"#,
            r#"{"timestamp":"2026-12-13T04:00:05.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":20,"total_tokens":1050},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":20,"total_tokens":1050}},"rate_limits":{"limit_id":"codex","primary":{"used_percent":12.5,"window_minutes":300,"resets_at":1765600000},"secondary":{"used_percent":3.0,"window_minutes":10080,"resets_at":1766000000},"plan_type":"plus"}}}"#,
            // same totals again (quota-only refresh): no second request
            r#"{"timestamp":"2026-12-13T04:00:06.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":20,"total_tokens":1050},"last_token_usage":{"input_tokens":1000,"cached_input_tokens":800,"output_tokens":50,"reasoning_output_tokens":20,"total_tokens":1050}},"rate_limits":{"primary":{"used_percent":13.0,"window_minutes":300,"resets_at":1765600000}}}}"#,
            r#"{"timestamp":"2026-12-13T04:01:00.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":3000,"cached_input_tokens":2600,"output_tokens":90,"reasoning_output_tokens":30,"total_tokens":3090},"last_token_usage":{"input_tokens":2000,"cached_input_tokens":1800,"output_tokens":40,"reasoning_output_tokens":10,"total_tokens":2040}},"rate_limits":null}}"#,
        ]
        .join("\n")
            + "\n"
    }

    #[test]
    fn reads_tokens_and_quota_and_nothing_private() {
        let mut st = FileState::default();
        let out = process_lines(&fixture(), &mut st, "PC", true);
        let ids: Vec<_> = out.observations.iter().map(|o| o.source_event_id.as_str()).collect();
        assert_eq!(ids, vec!["th-1:1050", "th-1:3090"]);
        let o = &out.observations[0];
        assert_eq!(o.provider.as_deref(), Some("openai"));
        assert_eq!(o.agent.as_deref(), Some("Codex (VS Code)"));
        assert_eq!(o.model_reported.as_deref(), Some("gpt-5.5-codex"));
        assert_eq!(o.account_id.as_deref(), Some("acct-9"));
        assert_eq!(o.usage.input_total, Some(1000));
        assert_eq!(o.usage.cache_read, Some(800));
        assert_eq!(o.usage.output_total, Some(50));
        let last = out.observations.last().unwrap();
        assert_eq!(last.usage.input_total, Some(2000));
        let s = out.status.unwrap();
        assert_eq!(s.session_id, "th-1");
        // a later primary-only report updates 5h and keeps the weekly window from the earlier line
        let w: Vec<_> = s.windows.iter().map(|w| (w.window.as_str(), w.used_percentage)).collect();
        assert_eq!(w, vec![("seven_day", 3.0), ("five_hour", 13.0)]);
        assert_eq!(s.observed_at.as_deref(), Some("2026-12-13T04:00:06.000Z"));
        let dump = serde_json::to_string(&out.observations).unwrap();
        assert!(!dump.contains("SECRET") && !dump.contains("secret"));
    }

    #[test]
    fn conversation_name_and_project() {
        let d = tempfile::tempdir().unwrap();
        let proj = d.path().join("ClientSite");
        std::fs::create_dir_all(proj.join(".git")).unwrap();
        let cwd = proj.join("src").to_string_lossy().replace('\\', "\\\\");
        let meta = format!(r#"{{"timestamp":"t","type":"session_meta","payload":{{"id":"th-2","cwd":"{cwd}","originator":"Codex Desktop","model_provider":"openai"}}}}"#);
        let text = [
            meta.as_str(),
            r#"{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"<context>x</context>\n## My request for Codex:\n  תקן את דף התשלום  \nעוד שורה"}}"#,
            r#"{"timestamp":"t","type":"event_msg","payload":{"type":"user_message","message":"second message"}}"#,
        ]
        .join("\n")
            + "\n";
        let mut st = FileState::default();
        process_lines(&text, &mut st, "PC", true);
        assert_eq!(st.first_prompt.as_deref(), Some("תקן את דף התשלום"));
        let no_names = HashMap::new();
        let Some(WriterMsg::TranscriptMeta { session_id, title, project }) = pending_meta(&mut st, &no_names) else { panic!() };
        assert_eq!((session_id.as_str(), title.as_deref(), project.as_deref()), ("th-2", Some("תקן את דף התשלום"), Some("ClientSite")));
        assert!(pending_meta(&mut st, &no_names).is_none(), "sent once");
        // a name the user gave the thread wins, newest line first
        let names = thread_names("{\"id\":\"th-2\",\"thread_name\":\"old\",\"updated_at\":\"a\"}\nbad\n{\"id\":\"th-2\",\"thread_name\":\"דף תשלום\",\"updated_at\":\"b\"}\n");
        let Some(WriterMsg::TranscriptMeta { title, .. }) = pending_meta(&mut st, &names) else { panic!() };
        assert_eq!(title.as_deref(), Some("דף תשלום"));
        assert_eq!(title_from_prompt(&"א".repeat(100)).unwrap().chars().count(), 81);
        assert_eq!(agent_name(Some("Codex Desktop")), "Codex (app)");
        assert_eq!(agent_name(Some("codex_work_desktop")), "ChatGPT (אפליקציה)");
        assert!(is_scratch_folder(r"C:\Users\U\Documents\Codex\2026-12-18\geeknet-test-reply"));
        assert!(!is_scratch_folder(r"C:\Users\U\source\ClientSite"));
    }

    #[test]
    fn account_and_plan_of_a_session_file() {
        let t = "{\"type\":\"session_meta\",\"payload\":{\"id\":\"s\",\"creator_account_id\":\"acct-9\"}}\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"plan_type\":\"plus\"}}}\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"token_count\",\"rate_limits\":{\"plan_type\":null}}}";
        assert_eq!(account_in(t), Some(("acct-9".into(), Some("plus".into()))));
        assert_eq!(account_in("{\"type\":\"session_meta\",\"payload\":{\"id\":\"s\"}}"), None);
    }

    #[test]
    fn quota_windows_and_separate_limits() {
        let w = parse_rate_limits(&json!({"limit_id":"codex","primary":{"used_percent":1.0,"window_minutes":300,"resets_at":1765600000},"secondary":{"used_percent":3.0,"window_minutes":10080}}), None);
        assert_eq!(w.iter().map(|x| x.window.as_str()).collect::<Vec<_>>(), vec!["five_hour", "seven_day"]);
        assert!(w[0].resets_at.is_some() && w[1].resets_at.is_none());
        let other = parse_rate_limits(&json!({"limit_id":"gpt-5.5-mini","secondary":{"used_percent":9.0,"window_minutes":10080}}), None);
        assert_eq!(other[0].window, "seven_day:gpt-55-mini");
        let old = parse_rate_limits(&json!({"primary":{"used_percent":5.0,"window_minutes":60,"resets_in_seconds":120}}), Some("2026-12-13T04:00:00Z"));
        assert_eq!(old[0].window, "codex_primary");
        assert!(old[0].resets_at.as_deref().unwrap().starts_with("2026-12-13T04:02:00"));
    }

    #[test]
    fn no_tokens_when_otel_already_counts_them_or_other_provider() {
        let mut st = FileState::default();
        let out = process_lines(&fixture(), &mut st, "PC", false);
        assert!(out.observations.is_empty() && out.status.is_some());
        let mut st = FileState::default();
        let local = fixture().replace(r#""model_provider":"openai""#, r#""model_provider":"ollama""#);
        assert!(process_lines(&local, &mut st, "PC", true).observations.is_empty());
    }

    #[test]
    fn reads_only_appended_complete_lines() {
        let d = tempfile::tempdir().unwrap();
        let day = d.path().join("2026").join("12").join("13");
        std::fs::create_dir_all(&day).unwrap();
        let f = day.join("rollout-2026-12-13T04-00-00-th-1.jsonl");
        let all = fixture();
        let (a, b) = all.split_at(all.len() - 20);
        std::fs::write(&f, a).unwrap();
        assert_eq!(recent_files(d.path(), Duration::from_secs(3600)), vec![f.clone()]);
        let mut st = FileState::default();
        let first = read_new(&f, &mut st).unwrap();
        assert!(first.ends_with('\n') && !first.contains("3090"));
        std::fs::write(&f, format!("{a}{b}")).unwrap();
        let second = read_new(&f, &mut st).unwrap();
        assert!(second.contains("3090") && second.lines().count() == 1);
        assert_eq!(read_new(&f, &mut st).unwrap(), "");
    }

    #[test]
    fn quota_and_tokens_reach_the_subscription_card() {
        let d = tempfile::tempdir().unwrap();
        let mut store = geeknet_core::store::Store::open(&d.path().join("t.sqlite")).unwrap();
        let mut st = FileState::default();
        let now = chrono::Utc::now();
        let fx = fixture().replace("1765600000", &(now.timestamp() + 3600).to_string()).replace("2026-12-13T04", &now.format("%Y-%m-%dT%H").to_string());
        let out = process_lines(&fx, &mut st, "PC", true);
        for o in &out.observations {
            store.ingest(o).unwrap();
            store.ingest(o).unwrap(); // replay after restart: no double counting
        }
        assert!(store.record_status(&out.status.unwrap(), "openai", SOURCE).unwrap());
        let plans = store.plan_usage(now).unwrap();
        assert_eq!(plans.len(), 1);
        let p = &plans[0];
        assert_eq!((p.provider.as_str(), p.account_id.as_deref()), ("openai", Some("acct-9")));
        assert_eq!(p.windows.len(), 2);
        let w = &p.windows[0];
        assert_eq!(w.window, "five_hour");
        assert_eq!(w.used_percentage, Some(13.0));
        assert_eq!(w.requests_in_window, Some(2));
        assert_eq!(store.source_activity().unwrap(), vec![(SOURCE.to_string(), 2, store.source_activity().unwrap()[0].2.clone())]);
    }

    /// Two sessions in the last week: the newest REPORT wins, not the last file scanned, also after a restart.
    #[test]
    fn newest_report_wins_across_sessions_and_restarts() {
        let d = tempfile::tempdir().unwrap();
        let store = geeknet_core::store::Store::open(&d.path().join("t.sqlite")).unwrap();
        let now = chrono::Utc::now();
        let reset = now.timestamp() + 3600;
        let file = |id: &str, mins_ago: i64, pct: f64| {
            let ts = (now - chrono::Duration::minutes(mins_ago)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
            format!(
                "{{\"timestamp\":\"{ts}\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"creator_account_id\":\"acct-9\",\"model_provider\":\"openai\"}}}}\n{{\"timestamp\":\"{ts}\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":null,\"rate_limits\":{{\"primary\":{{\"used_percent\":{pct},\"window_minutes\":300,\"resets_at\":{reset}}}}}}}}}\n"
            )
        };
        let a = file("A", 10, 40.0); // older session, freshest report
        let b = file("B", 70, 10.0); // newer session file, older report
        for _restart in 0..2 {
            for text in [&a, &b] {
                let out = process_lines(text, &mut FileState::default(), "PC", true);
                store.record_status(&out.status.unwrap(), "openai", SOURCE).unwrap();
            }
            let plans = store.plan_usage(now).unwrap();
            let all: Vec<_> = plans.iter().flat_map(|p| p.windows.iter()).filter(|w| w.window == "five_hour").map(|w| w.used_percentage).collect();
            assert_eq!(all, vec![Some(40.0)]);
        }
    }

    /// A later per-model line must not make an earlier main-quota line look newer than it is.
    #[test]
    fn each_window_keeps_its_own_time() {
        let d = tempfile::tempdir().unwrap();
        let store = geeknet_core::store::Store::open(&d.path().join("t.sqlite")).unwrap();
        let now = chrono::Utc::now();
        let reset = now.timestamp() + 3600;
        let ts = |mins_ago: i64| (now - chrono::Duration::minutes(mins_ago)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        let meta = |id: &str| format!("{{\"timestamp\":\"{}\",\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"creator_account_id\":\"acct-9\",\"model_provider\":\"openai\"}}}}\n", ts(200));
        let line = |mins_ago: i64, limit: &str, pct: f64| {
            format!("{{\"timestamp\":\"{}\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":null,\"rate_limits\":{{\"limit_id\":\"{limit}\",\"primary\":{{\"used_percent\":{pct},\"window_minutes\":300,\"resets_at\":{reset}}}}}}}}}\n", ts(mins_ago))
        };
        let a = meta("A") + &line(120, "codex", 10.0) + &line(5, "mini", 77.0);
        let b = meta("B") + &line(60, "codex", 40.0);
        for text in [&b, &a] {
            let out = process_lines(text, &mut FileState::default(), "PC", true);
            store.record_status(&out.status.unwrap(), "openai", SOURCE).unwrap();
        }
        let plans = store.plan_usage(now).unwrap();
        let w: Vec<_> = plans.iter().flat_map(|p| p.windows.iter()).map(|w| (w.window.clone(), w.used_percentage)).collect();
        assert!(w.contains(&("five_hour".to_string(), Some(40.0))), "{w:?}");
        assert!(w.contains(&("five_hour:mini".to_string(), Some(77.0))), "{w:?}");
    }
}
