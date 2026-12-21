//! Conversation names and project folders from Claude Code's own session files
//! (`~/.claude/projects/<folder>/<session id>.jsonl`), read-only.
//!
//! Claude Code writes a short title line into each session file: `{"type":"ai-title","aiTitle":..}`
//! (its own summary) and `{"type":"custom-title","customTitle":..}` when the user renamed the
//! session. Every message line also carries `cwd`. Only those two kinds of line and the first
//! `cwd` are looked at; prompts, answers and tool output are never parsed or kept. This names
//! sessions that ran before the app's hooks were installed, and ones whose hooks never fired.
//! Checked against real files on the owner's PC (Claude Code 2.1.345, 2026-12-14).
//!
//! Token counts: each assistant line also carries the API's own `message.usage`, `message.model`
//! and `requestId`. Only those fields are read (never the content), so sessions whose hooks and
//! telemetry never reach the app (VS Code on the client's PC, 2026-12-21: 289 sessions, 0 with
//! tokens) are counted too. The request id is the same one telemetry reports, so a request seen
//! both ways is one row (merged by provider request id, larger value kept), never counted twice.

use crate::WriterMsg;
use geeknet_core::model::Observation;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, SystemTime};

pub const SOURCE: &str = "claude_transcript";

#[derive(Debug, Default, Clone)]
pub struct FileState {
    pub offset: u64,
    pub ai_title: Option<String>,
    pub custom_title: Option<String>,
    pub cwd: Option<String>,
    /// The file holds at least one prompt line (a real conversation, not an empty shell).
    pub has_prompt: bool,
    /// Time of the first line that carries one (RFC 3339, normalized).
    pub started_at: Option<String>,
    /// Where the session ran, from the line's `entrypoint` (e.g. `cli`, `claude-vscode`).
    pub entrypoint: Option<String>,
    /// Last activity time sent with `ClaudeSession` (file modification time).
    seen_sent: Option<String>,
    /// What was last sent to the writer, so an unchanged file sends nothing.
    sent: Option<(Option<String>, Option<String>)>,
    /// Token observations read since the last [`take_usage`] call.
    usage: Vec<Observation>,
    /// Account the file's Claude Code folder signs in with (`.claude.json`), for CLI / VS Code lines.
    pub dir_account: Option<String>,
}

impl FileState {
    /// A name the user gave wins over Claude Code's own summary.
    pub fn title(&self) -> Option<String> {
        self.custom_title.clone().or_else(|| self.ai_title.clone())
    }
}

pub fn projects_dir() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h).join("projects"));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".claude").join("projects"))
}

/// A session id is the file stem: a UUID (letters, digits and dashes only).
pub fn session_id_of(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().to_string();
    (stem.len() >= 8 && stem.len() <= 64 && stem.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then_some(stem)
}

/// Clean a title for display: no secrets (redacted), no control characters, at most 120 chars.
pub fn clean_title(t: &str) -> Option<String> {
    // Claude Code's summary of an automated session can be the start of a machine envelope
    let plain = geeknet_core::subs::strip_markup(t).split_whitespace().collect::<Vec<_>>().join(" ");
    let red = geeknet_core::redact::redact(plain.trim());
    let s: String = red.chars().filter(|c| !c.is_control()).take(120).collect();
    let s = s.trim().to_string();
    // Claude's desktop app names every unnamed session "Local session (from a project)": a
    // placeholder, the same for all of them, so it is not kept as a name.
    (s.chars().count() >= 3 && !s.starts_with("Local session (")).then_some(s)
}

/// Read the lines appended since the last call. Only title lines and the first `cwd` are parsed;
/// a line is parsed only if it contains one of those keys, so large sessions stay cheap.
pub fn read_new(path: &Path, st: &mut FileState) -> std::io::Result<()> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len < st.offset {
        let dir_account = st.dir_account.take();
        *st = FileState { dir_account, ..FileState::default() }; // replaced
    }
    f.seek(SeekFrom::Start(st.offset))?;
    let mut r = BufReader::new(f);
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = r.read_until(b'\n', &mut line)?;
        if n == 0 || line.last() != Some(&b'\n') {
            break; // incomplete last line: read it next time
        }
        st.offset += n as u64;
        let has = |k: &[u8]| line.windows(k.len()).any(|w| w == k);
        let title_line = has(b"\"ai-title\"") || has(b"\"custom-title\"");
        let want_cwd = st.cwd.is_none() && has(b"\"cwd\"");
        let want_time = st.started_at.is_none() && has(b"\"timestamp\"");
        let want_entry = st.entrypoint.is_none() && has(b"\"entrypoint\"");
        if !st.has_prompt && has(b"\"type\":\"user\"") {
            st.has_prompt = true;
        }
        let usage_line = has(b"\"type\":\"assistant\"") && has(b"\"usage\"") && has(b"\"requestId\"");
        if !title_line && !want_cwd && !want_time && !want_entry && !usage_line {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) else { continue };
        if usage_line {
            if let Some(o) = usage_observation(path, &v, st) {
                st.usage.push(o);
            }
        }
        match v.get("type").and_then(|t| t.as_str()) {
            Some("ai-title") => {
                if let Some(t) = v.get("aiTitle").and_then(|t| t.as_str()).and_then(clean_title) {
                    st.ai_title = Some(t);
                }
            }
            Some("custom-title") => {
                if let Some(t) = v.get("customTitle").and_then(|t| t.as_str()).and_then(clean_title) {
                    st.custom_title = Some(t);
                }
            }
            _ => {}
        }
        if st.started_at.is_none() {
            st.started_at = v.get("timestamp").and_then(|t| t.as_str()).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&chrono::Utc).to_rfc3339());
        }
        if st.entrypoint.is_none() {
            st.entrypoint = v.get("entrypoint").and_then(|t| t.as_str()).filter(|t| t.len() <= 40 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).map(str::to_string);
        }
        if st.cwd.is_none() {
            if let Some(c) = v.get("cwd").and_then(|c| c.as_str()) {
                st.cwd = Some(c.to_string());
            }
        }
    }
    Ok(())
}

/// One assistant line → a token observation (API usage fields only), or `None` when the line has no
/// request id or usage. Each line is its own event (a streamed answer is written as several lines
/// with the same request id); they merge into one request, keeping the largest counts.
fn usage_observation(path: &Path, v: &serde_json::Value, st: &FileState) -> Option<Observation> {
    let ok = |s: &str, max: usize| (1..=max).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let rid = v.get("requestId").and_then(|r| r.as_str()).filter(|r| ok(r, 200))?;
    let msg = v.get("message")?;
    let usage = msg.get("usage").filter(|u| u.is_object())?;
    let norm = geeknet_core::usage::from_anthropic(usage);
    if norm.input_total.is_none() && norm.output_total.is_none() {
        return None;
    }
    let sid = session_id_of(path)?;
    let line_id = v.get("uuid").and_then(|u| u.as_str()).filter(|u| ok(u, 100)).unwrap_or("x");
    let at = v.get("timestamp").and_then(|t| t.as_str()).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&chrono::Utc).to_rfc3339());
    let entry = v.get("entrypoint").and_then(|e| e.as_str()).or(st.entrypoint.as_deref());
    let model = msg.get("model").and_then(|m| m.as_str()).filter(|m| ok(m, 100) && *m != "<synthetic>").map(str::to_string);
    let channel = channel_of(entry);
    // CLI / VS Code run with the folder's own sign-in; the desktop app's sessions name theirs in the folder path
    let account_id = match channel {
        "cli" | "vscode" | "jetbrains" => st.dir_account.clone(),
        "desktop" => st.cwd.as_deref().and_then(crate::claude_dirs::account_from_workspace_cwd),
        _ => None,
    };
    let mut raw = serde_json::Map::new();
    for k in ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"] {
        if let Some(x) = usage.get(k) {
            raw.insert(k.into(), x.clone());
        }
    }
    Some(Observation {
        source: SOURCE.into(),
        source_event_id: format!("{rid}:{line_id}"),
        provider: Some("anthropic".into()),
        provider_request_id: Some(rid.to_string()),
        channel: Some(channel.into()),
        account_id,
        project: st.cwd.as_deref().and_then(crate::project_from_cwd),
        session_id: Some(sid),
        agent: Some("Claude Code".into()),
        model_reported: model,
        status: Some("ok".into()),
        usage: norm,
        raw_usage: Some(serde_json::Value::Object(raw).to_string()),
        ended_at: at.clone(),
        event_time: at,
        is_final: true,
        ..Default::default()
    })
}

/// Token observations read since the last call.
pub fn take_usage(st: &mut FileState) -> Vec<WriterMsg> {
    std::mem::take(&mut st.usage).into_iter().map(|o| WriterMsg::Observation(Box::new(o))).collect()
}

/// Session files changed within `max_age` (one folder per project).
pub fn recent_files(root: &Path, max_age: Duration) -> Vec<PathBuf> {
    let cutoff = SystemTime::now() - max_age;
    let mut out = vec![];
    let Ok(rd) = std::fs::read_dir(root) else { return out };
    for d in rd.flatten() {
        if !d.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(d.path()) else { continue };
        for e in files.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "jsonl") && e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m >= cutoff) {
                out.push(p);
            }
        }
    }
    out
}

/// What to send for one file after reading it (None = nothing new).
pub fn pending(path: &Path, st: &mut FileState) -> Option<WriterMsg> {
    let sid = session_id_of(path)?;
    let project = st.cwd.as_deref().and_then(crate::project_from_cwd);
    let now = (st.title(), project.clone());
    if now.0.is_none() && now.1.is_none() {
        return None;
    }
    if st.sent.as_ref() == Some(&now) {
        return None;
    }
    st.sent = Some(now.clone());
    Some(WriterMsg::TranscriptMeta { session_id: sid, title: now.0, project: now.1 })
}

/// The app's channel name for Claude Code's `entrypoint` value.
pub fn channel_of(entrypoint: Option<&str>) -> &'static str {
    match entrypoint {
        Some(e) if e.contains("vscode") => "vscode",
        Some(e) if e.contains("jetbrains") => "jetbrains",
        Some(e) if e.contains("desktop") => "desktop",
        Some(e) if e.starts_with("sdk") => "sdk",
        _ => "cli",
    }
}

/// A conversation row for a session found in its own file, so a session whose hooks and telemetry
/// never reached the app (e.g. a VS Code extension session) is still listed. Times only; no tokens.
/// Sent again only when the file was written since (its modification time moved).
pub fn pending_session(path: &Path, st: &mut FileState) -> Option<WriterMsg> {
    if !st.has_prompt {
        return None;
    }
    let sid = session_id_of(path)?;
    let last = std::fs::metadata(path).and_then(|m| m.modified()).ok().map(|m| chrono::DateTime::<chrono::Utc>::from(m).to_rfc3339())?;
    if st.seen_sent.as_deref() == Some(last.as_str()) {
        return None;
    }
    st.seen_sent = Some(last.clone());
    let started_at = st.started_at.clone().unwrap_or_else(|| last.clone());
    Some(WriterMsg::ClaudeSession { session_id: sid, channel: channel_of(st.entrypoint.as_deref()), started_at, last_at: last })
}

/// Background reader: every 60 s, pick up new lines from recent Claude Code session files, in every
/// Claude Code folder on this computer (see [`crate::claude_dirs`]).
pub fn spawn_scanner(tx: SyncSender<WriterMsg>) {
    let _ = std::thread::Builder::new().name("geeknet-claude-transcripts".into()).spawn(move || {
        let mut states: HashMap<PathBuf, FileState> = HashMap::new();
        let mut labels_sent: Vec<crate::claude_dirs::DirAccount> = vec![];
        loop {
            for dir in crate::claude_dirs::config_dirs() {
                let acc = dir.account();
                if let Some(id) = acc.account_id.clone().filter(|_| !labels_sent.contains(&acc)) {
                    labels_sent.push(acc.clone());
                    if tx.send(WriterMsg::AccountLabel { account_id: id, email: acc.email.clone(), organization_id: acc.organization_id.clone() }).is_err() {
                        return;
                    }
                }
                let root = dir.projects();
                if !root.is_dir() {
                    continue;
                }
                for path in recent_files(&root, Duration::from_secs(30 * 24 * 3600)) {
                    let st = states.entry(path.clone()).or_default();
                    st.dir_account = acc.account_id.clone();
                    if read_new(&path, st).is_err() {
                        continue;
                    }
                    // the row first, so the name and folder below land on it
                    if let Some(m) = pending_session(&path, st) {
                        if tx.send(m).is_err() {
                            return;
                        }
                    }
                    if let Some(m) = pending(&path, st) {
                        if tx.send(m).is_err() {
                            return;
                        }
                    }
                    for m in take_usage(st) {
                        if tx.send(m).is_err() {
                            return;
                        }
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

/// The session file of `session_id` in any Claude Code folder on this computer.
pub fn find_session_file_anywhere(session_id: &str) -> Option<PathBuf> {
    crate::claude_dirs::config_dirs().iter().find_map(|d| find_session_file(&d.projects(), session_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_titles_and_cwd_only_and_custom_title_wins() {
        let dir = std::env::temp_dir().join(format!("geeknet-tr-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("C--proj")).unwrap();
        let p = dir.join("C--proj").join("4fc27a22-6413-43fa-bb99-b2d66db21b48.jsonl");
        // an absolute path on every OS (on Windows "/tmp/x" is not absolute)
        let cwd = dir.join("MyProject");
        let user = serde_json::json!({"type":"user","cwd": cwd.to_string_lossy(),"sessionId":"4fc27a22-6413-43fa-bb99-b2d66db21b48","message":{"role":"user","content":"SECRET PROMPT sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAA"}}).to_string();
        let lines = [
            r#"{"type":"queue-operation","operation":"enqueue"}"#.to_string(),
            user,
            r#"{"type":"ai-title","aiTitle":"Fix the export button","sessionId":"4fc27a22-6413-43fa-bb99-b2d66db21b48"}"#.to_string(),
        ];
        std::fs::write(&p, lines.join("\n") + "\n").unwrap();
        let mut st = FileState::default();
        read_new(&p, &mut st).unwrap();
        assert_eq!(st.title().as_deref(), Some("Fix the export button"));
        assert_eq!(st.cwd.as_deref(), Some(cwd.to_string_lossy().as_ref()));
        match pending(&p, &mut st) {
            Some(WriterMsg::TranscriptMeta { session_id, title, project }) => {
                assert_eq!(session_id, "4fc27a22-6413-43fa-bb99-b2d66db21b48");
                assert_eq!(title.as_deref(), Some("Fix the export button"));
                assert_eq!(project.as_deref(), Some("MyProject"));
            }
            _ => panic!("expected meta"),
        }
        assert!(pending(&p, &mut st).is_none(), "unchanged file sends nothing");
        // appended rename + a partial line
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        use std::io::Write;
        let renamed = r#"{"type":"custom-title","customTitle":"  My name\u0007 for it  "}"#;
        write!(f, "{renamed}\n{{\"type\":\"ai-title\",\"aiTi").unwrap();
        drop(f);
        read_new(&p, &mut st).unwrap();
        assert_eq!(st.title().as_deref(), Some("My name for it"));
        assert!(matches!(pending(&p, &mut st), Some(WriterMsg::TranscriptMeta { .. })));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_vscode_session_without_hooks_still_gets_a_row() {
        let dir = std::env::temp_dir().join(format!("geeknet-tr-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("D--Ori-Workspace")).unwrap();
        let p = dir.join("D--Ori-Workspace").join("7676fdbc-f936-4deb-b28b-493aee39ea74.jsonl");
        // only an empty shell: no row
        std::fs::write(&p, "{\"type\":\"queue-operation\",\"operation\":\"enqueue\",\"timestamp\":\"2026-12-20T11:40:00.000Z\"}\n").unwrap();
        let mut st = FileState::default();
        read_new(&p, &mut st).unwrap();
        assert!(pending_session(&p, &mut st).is_none());
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        use std::io::Write;
        let line = r#"{"type":"user","entrypoint":"claude-vscode","cwd":"D:\\Ori-Workspace","timestamp":"2026-12-20T11:41:00.000Z","message":{"role":"user","content":"hi"}}"#;
        writeln!(f, "{line}").unwrap();
        drop(f);
        read_new(&p, &mut st).unwrap();
        match pending_session(&p, &mut st) {
            Some(WriterMsg::ClaudeSession { session_id, channel, started_at, last_at }) => {
                assert_eq!(session_id, "7676fdbc-f936-4deb-b28b-493aee39ea74");
                assert_eq!(channel, "vscode");
                assert!(started_at.starts_with("2026-12-20T11:40:00"), "{started_at}");
                assert!(!last_at.is_empty());
            }
            _ => panic!("expected a session row"),
        }
        assert!(pending_session(&p, &mut st).is_none(), "unchanged file sends nothing");
        assert_eq!(channel_of(Some("cli")), "cli");
        assert_eq!(channel_of(None), "cli");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_from_assistant_lines_only_usage_and_one_request_per_id() {
        let dir = std::env::temp_dir().join(format!("geeknet-tr-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(dir.join("D--Ori-Workspace")).unwrap();
        let p = dir.join("D--Ori-Workspace").join("7676fdbc-f936-4deb-b28b-493aee39ea74.jsonl");
        let a = |uuid: &str, out: u64| {
            serde_json::json!({"type":"assistant","entrypoint":"claude-vscode","cwd":"D:\\Ori-Workspace","uuid":uuid,"timestamp":"2026-12-20T11:41:05.000Z",
                "requestId":"req_011CabcDEF","message":{"id":"msg_01X","model":"claude-sonnet-5-5","role":"assistant",
                "content":[{"type":"text","text":"SECRET ANSWER"}],
                "usage":{"input_tokens":3,"cache_creation_input_tokens":1000,"cache_read_input_tokens":20000,"output_tokens":out}}})
            .to_string()
        };
        let lines = [
            r#"{"type":"user","entrypoint":"claude-vscode","cwd":"D:\Ori-Workspace","timestamp":"2026-12-20T11:41:00.000Z","message":{"role":"user","content":"hi"}}"#.to_string(),
            a("u-1", 5),
            a("u-2", 420),
            r#"{"type":"assistant","requestId":"req_x","message":{"model":"<synthetic>","usage":"none"}}"#.to_string(),
        ];
        std::fs::write(&p, lines.join("\n") + "\n").unwrap();
        let mut st = FileState::default();
        read_new(&p, &mut st).unwrap();
        let msgs = take_usage(&mut st);
        assert_eq!(msgs.len(), 2);
        let WriterMsg::Observation(o) = &msgs[1] else { panic!() };
        assert_eq!(o.provider_request_id.as_deref(), Some("req_011CabcDEF"));
        assert_eq!(o.source_event_id, "req_011CabcDEF:u-2");
        assert_eq!(o.channel.as_deref(), Some("vscode"));
        assert_eq!(o.session_id.as_deref(), Some("7676fdbc-f936-4deb-b28b-493aee39ea74"));
        assert_eq!(o.model_reported.as_deref(), Some("claude-sonnet-5-5"));
        assert_eq!(o.usage.input_total, Some(21003));
        assert_eq!(o.usage.cache_read, Some(20000));
        assert_eq!(o.usage.output_total, Some(420));
        assert!(!format!("{o:?}").contains("SECRET"), "content is never kept");
        assert!(take_usage(&mut st).is_empty(), "taken once");
        // merged into one request in the store, largest output kept
        let mut store = geeknet_core::store::Store::open_in_memory().unwrap();
        for m in msgs {
            let WriterMsg::Observation(o) = m else { panic!() };
            store.ingest(&o).unwrap();
            store.ingest(&o).unwrap(); // replay after a restart changes nothing
        }
        let rows = store.list_requests(&geeknet_core::store::Filter::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].usage.output_total, Some(420));
        assert!(rows[0].last_seen_at.starts_with("2026-12-20T11:41"), "an old line is not live activity: {}", rows[0].last_seen_at);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn titles_are_redacted_and_bad_ids_skipped() {
        assert!(clean_title("key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA").is_some_and(|t| !t.contains("AAAAAAAAAAAAAAAA")));
        assert!(clean_title("   ").is_none());
        assert!(clean_title("Local session (from a project)").is_none());
        assert!(clean_title("<relay from=\"coordinator\" session=\"session_01S8936Y3uKbLXez1").is_none());
        assert_eq!(clean_title("<b>Printer</b> setup").as_deref(), Some("Printer setup"));
        assert!(session_id_of(Path::new("/x/../a b.jsonl")).is_none());
        assert!(session_id_of(Path::new("/x/7676fdbc-f936-4deb-b28b-493aee39ea74.jsonl")).is_some());
    }
}

// ---------------------------------------------------------------- hand-off

/// A hand-off note for one session, built locally from its session file when the user asks for it
/// (no model call, no tokens). Only what is needed to go on is taken: the title, folder, branch, the
/// user's last requests, Claude's last answer and the files it edited. Secrets are redacted.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Handoff {
    pub session_id: String,
    pub title: Option<String>,
    pub cwd: Option<String>,
    pub git_branch: Option<String>,
    pub requests: Vec<String>,
    pub last_answer: Option<String>,
    pub files: Vec<String>,
}

/// The session file of a session id (searched in every project folder).
pub fn find_session_file(root: &Path, session_id: &str) -> Option<PathBuf> {
    if !session_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') || session_id.len() < 8 {
        return None;
    }
    let name = format!("{session_id}.jsonl");
    std::fs::read_dir(root).ok()?.flatten().map(|d| d.path().join(&name)).find(|p| p.is_file())
}

fn clip(s: &str, max: usize) -> String {
    let red = geeknet_core::redact::redact(s.trim());
    let mut out: String = red.chars().filter(|c| *c == '\n' || !c.is_control()).take(max).collect();
    if red.chars().count() > max {
        out.push('…');
    }
    out
}

fn texts(content: &serde_json::Value) -> Vec<String> {
    match content {
        serde_json::Value::String(s) => vec![s.clone()],
        serde_json::Value::Array(a) => a
            .iter()
            .filter(|i| i.get("type").and_then(|t| t.as_str()) == Some("text"))
            .filter_map(|i| i.get("text").and_then(|t| t.as_str()).map(str::to_string))
            .collect(),
        _ => vec![],
    }
}

pub fn build_handoff(path: &Path) -> std::io::Result<Handoff> {
    let session_id = session_id_of(path).unwrap_or_default();
    let f = std::fs::File::open(path)?;
    let mut st = FileState::default();
    read_new(path, &mut st)?;
    let mut h = Handoff { session_id, title: st.title(), cwd: st.cwd.clone(), ..Default::default() };
    let mut requests: Vec<String> = vec![];
    let mut files: Vec<String> = vec![];
    for line in BufReader::new(f).lines() {
        let Ok(line) = line else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else { continue };
        if let Some(b) = v.get("gitBranch").and_then(|b| b.as_str()).filter(|b| !b.is_empty()) {
            h.git_branch = Some(b.to_string());
        }
        let msg = v.get("message");
        match v.get("type").and_then(|t| t.as_str()) {
            Some("user") if v.get("isMeta").and_then(|m| m.as_bool()) != Some(true) => {
                for t in msg.and_then(|m| m.get("content")).map(texts).unwrap_or_default() {
                    let plain = geeknet_core::subs::strip_markup(&t);
                    if plain.trim().chars().count() >= 2 && !plain.trim_start().starts_with('/') {
                        requests.push(clip(&plain, 600));
                    }
                }
            }
            Some("assistant") => {
                let content = msg.and_then(|m| m.get("content"));
                let t = content.map(texts).unwrap_or_default().join("\n");
                if !t.trim().is_empty() {
                    h.last_answer = Some(clip(&t, 2500));
                }
                for item in content.and_then(|c| c.as_array()).into_iter().flatten() {
                    let edit = matches!(item.get("name").and_then(|n| n.as_str()), Some("Edit" | "Write" | "MultiEdit" | "NotebookEdit"));
                    if let Some(fp) = item.get("input").and_then(|i| i.get("file_path").or_else(|| i.get("notebook_path"))).and_then(|p| p.as_str()).filter(|_| edit) {
                        files.retain(|x| x != fp);
                        files.push(fp.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    let keep = requests.len().saturating_sub(8);
    h.requests = requests.split_off(keep);
    let keep = files.len().saturating_sub(40);
    h.files = files.split_off(keep);
    Ok(h)
}

/// Markdown of a hand-off note (English headings: it is read by Claude in the new session).
pub fn handoff_markdown(h: &Handoff, made_at: &str) -> String {
    let mut s = String::new();
    s.push_str(&format!("# Hand-off: {}\n\n", h.title.as_deref().unwrap_or("Claude Code session")));
    s.push_str(&format!("Made by GeekNet_Cashier at {made_at} from session `{}` (that session is now closed).\n", h.session_id));
    s.push_str("Built from the old session's file without a model: the requests below are the user's own words.\n\n");
    if let Some(c) = &h.cwd {
        s.push_str(&format!("- Working folder: `{c}`\n"));
    }
    if let Some(b) = &h.git_branch {
        s.push_str(&format!("- Git branch: `{b}`\n"));
    }
    s.push_str("\n## The user's last requests (oldest first)\n\n");
    if h.requests.is_empty() {
        s.push_str("(none found)\n");
    }
    for (i, r) in h.requests.iter().enumerate() {
        s.push_str(&format!("{}. {}\n", i + 1, r.replace('\n', "\n   ")));
    }
    s.push_str("\n## Files edited in that session\n\n");
    if h.files.is_empty() {
        s.push_str("(none)\n");
    }
    for f in &h.files {
        s.push_str(&format!("- `{f}`\n"));
    }
    s.push_str("\n## Claude's last answer\n\n");
    s.push_str(h.last_answer.as_deref().unwrap_or("(none found)"));
    s.push_str("\n\n## What to do now\n\nCheck the current state of the files and `git status` first, then continue the last request. Do not redo finished work.\n");
    s
}

#[cfg(test)]
mod handoff_tests {
    use super::*;

    #[test]
    fn handoff_takes_requests_answer_and_edited_files_and_redacts() {
        let dir = std::env::temp_dir().join(format!("gn-handoff-{}", std::process::id()));
        let proj = dir.join("C--work-app");
        std::fs::create_dir_all(&proj).unwrap();
        let sid = "0123abcd-0000-1111-2222-333344445555";
        let lines = [
            r#"{"type":"user","cwd":"C:\\work\\app","gitBranch":"feat/x","message":{"role":"user","content":"Fix the export button, key sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAA"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Looking."},{"type":"tool_use","name":"Edit","input":{"file_path":"C:\\work\\app\\src\\a.ts"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"<local-command-caveat>x</local-command-caveat>"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Done: export works."}]}}"#,
            r#"{"type":"ai-title","aiTitle":"Fix export button"}"#,
        ];
        std::fs::write(proj.join(format!("{sid}.jsonl")), lines.join("\n") + "\n").unwrap();
        let p = find_session_file(&dir, sid).expect("found");
        let h = build_handoff(&p).unwrap();
        assert_eq!(h.title.as_deref(), Some("Fix export button"));
        assert_eq!(h.git_branch.as_deref(), Some("feat/x"));
        assert_eq!(h.requests.len(), 1);
        assert!(!h.requests[0].contains("sk-ant-api03-AAAA"), "{}", h.requests[0]);
        assert_eq!(h.last_answer.as_deref(), Some("Done: export works."));
        assert_eq!(h.files, vec!["C:\\work\\app\\src\\a.ts".to_string()]);
        let md = handoff_markdown(&h, "2026-12-17T00:00:00Z");
        assert!(md.contains("feat/x") && md.contains("Fix the export button"));
        assert!(find_session_file(&dir, "../etc").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
