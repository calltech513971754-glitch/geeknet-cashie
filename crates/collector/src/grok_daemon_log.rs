//! Grok Build desktop app (Windows): real per-call token counts from the app's own agent log,
//! read-only.
//!
//! Since Grok Build moved its chats to `~/.grok` (seen on the owner's PC, 2026-12-14, app
//! "Cursor" 3.34.14), its agent host writes one DEBUG line per model call to
//! `~/.grok/agent-host-daemon/daemon.log`:
//!
//! `<ISO time> DEBUG Setting token details for client token ring meta={..., modelName: "grok-4.7",
//!  usedTokens: 17043, maxTokens: 256000, inputTokens: 16857, outputTokens: 186,
//!  cacheReadTokens: 7040, cacheWriteTokens: 0}`
//!
//! `usedTokens` = input + output on every real line and cache reads are below input, so input
//! INCLUDES cache reads (the same shape as our `NormalizedUsage`). The line has no id; the call is
//! tied to its chat by the lines before it: `Selected Agent Host turn runtime {"conversationId":..,
//! "generationUUID":..}` opens a turn and `RunInference invocation=<turn>-<step>-<suffix>` precedes
//! each token line. Chat titles come from `sessions/<conversation>/meta.json` (`title`).
//!
//! Only those three kinds of line are looked at, and from them only ids, model name, time and the
//! token counters; everything else in the log is skipped. The format is undocumented (a DEBUG
//! line) and was seen in one app version: fixture-tested against the real line shapes, verified
//! on one PC. Classifier calls are logged without counts, so totals can be slightly low.

use crate::WriterMsg;
use geeknet_core::model::Observation;
use geeknet_core::usage::NormalizedUsage;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

pub const SOURCE: &str = "grok_daemon_log";
const MAX_LINE: usize = 64 * 1024;

pub fn grok_home() -> Option<PathBuf> {
    if let Some(h) = std::env::var_os("GROK_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(h));
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(home).join(".grok"))
}

pub fn daemon_dir() -> Option<PathBuf> {
    grok_home().map(|h| h.join("agent-host-daemon"))
}

/// The app's agent log exists on this PC.
pub fn present() -> bool {
    daemon_dir().is_some_and(|d| d.join("daemon.log").is_file())
}

#[derive(Debug, Default)]
pub struct LogState {
    pub offset: u64,
    /// turn id -> (conversation id, model id)
    turns: HashMap<String, (String, Option<String>)>,
    /// conversation of the turn opened last (fallback when an invocation id is unknown)
    current: Option<(String, Option<String>)>,
    last_invocation: Option<String>,
    used: HashSet<String>,
}

fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'
}

/// The value of `"key":"value"` inside a JSON-ish fragment, ids only.
fn json_str<'a>(s: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("\"{key}\"");
    let i = s.find(&pat)? + pat.len();
    let rest = s[i..].trim_start().strip_prefix(':')?.trim_start().strip_prefix('"')?;
    let end = rest.find('"')?;
    let v = &rest[..end];
    (!v.is_empty() && v.len() <= 120 && v.chars().all(is_id_char)).then_some(v)
}

/// `key: 123` or `key=123` inside the `meta={...}` part (unquoted keys).
fn meta_num(s: &str, key: &str) -> Option<u64> {
    let mut from = 0;
    while let Some(p) = s[from..].find(key) {
        let at = from + p;
        from = at + key.len();
        // whole key only
        if at > 0 && s[..at].chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let rest = s[from..].trim_start();
        let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) else { continue };
        let digits: String = rest.trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
        return digits.parse().ok();
    }
    None
}

fn meta_str(s: &str, key: &str) -> Option<String> {
    let mut from = 0;
    while let Some(p) = s[from..].find(key) {
        let at = from + p;
        from = at + key.len();
        if at > 0 && s[..at].chars().last().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let rest = s[from..].trim_start();
        let Some(rest) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) else { continue };
        let rest = rest.trim_start().trim_start_matches(['"', '\'']);
        let v: String = rest.chars().take_while(|c| is_id_char(*c)).collect();
        return (!v.is_empty() && v.len() <= 120).then_some(v);
    }
    None
}

fn line_time(line: &str) -> Option<String> {
    let first = line.split_whitespace().next()?;
    chrono::DateTime::parse_from_rfc3339(first).ok().map(|d| d.to_utc().to_rfc3339())
}

/// Parse one log line; returns an observation for a token line.
pub fn parse_line(line: &str, machine: &str, st: &mut LogState) -> Option<Observation> {
    if line.contains("Selected Agent Host turn runtime") {
        let conv = json_str(line, "conversationId").or_else(|| json_str(line, "sessionId"))?.to_string();
        let model = json_str(line, "modelId").map(str::to_string);
        if let Some(turn) = json_str(line, "generationUUID").or_else(|| json_str(line, "turnId")) {
            st.turns.insert(turn.to_string(), (conv.clone(), model.clone()));
            if st.turns.len() > 5000 {
                st.turns.clear();
            }
        }
        st.current = Some((conv, model));
        return None;
    }
    if let Some(i) = line.find("RunInference invocation=") {
        let id: String = line[i + "RunInference invocation=".len()..].chars().take_while(|c| is_id_char(*c)).collect();
        st.last_invocation = (!id.is_empty() && id.len() <= 200).then_some(id);
        return None;
    }
    if !line.contains("Setting token details") {
        return None;
    }
    let meta = line.find("meta=").map(|i| &line[i..]).unwrap_or(line);
    let input = meta_num(meta, "inputTokens");
    let output = meta_num(meta, "outputTokens");
    if input.unwrap_or(0) == 0 && output.unwrap_or(0) == 0 {
        return None; // no real counts
    }
    let time = line_time(line)?;
    let invocation = st.last_invocation.take();
    // the turn whose id starts the invocation id
    let from_turn = invocation.as_deref().and_then(|inv| st.turns.iter().find(|(t, _)| inv.starts_with(t.as_str())).map(|(_, v)| v.clone()));
    let (conv, turn_model) = from_turn.or_else(|| st.current.clone()).map(|(c, m)| (Some(c), m)).unwrap_or((None, None));
    let id = match invocation {
        Some(inv) if !st.used.contains(&inv) => inv,
        _ => format!("{}:{}:{}", time, input.unwrap_or(0), output.unwrap_or(0)),
    };
    if !st.used.insert(id.clone()) {
        return None;
    }
    let model = meta_str(meta, "modelName").or(turn_model);
    // the app can run other vendors' models too; an unknown name stays Grok's
    let provider = model.as_deref().and_then(crate::grok_desktop::provider_of).unwrap_or("xai");
    let cache_read = meta_num(meta, "cacheReadTokens").filter(|c| *c > 0);
    let cache_write = meta_num(meta, "cacheWriteTokens").filter(|c| *c > 0);
    Some(Observation {
        source: SOURCE.into(),
        source_event_id: format!("grok-daemon:{id}"),
        provider: Some(provider.into()),
        provider_request_id: None,
        correlation_id: None,
        channel: Some("desktop".into()),
        machine: Some(machine.to_string()),
        os_user: None,
        account_id: None,
        project: None,
        session_id: conv,
        agent: Some(if provider == "xai" { "Grok Build (app)" } else { "Grok Build / Cursor (app)" }.into()),
        parent_agent: None,
        pid: None,
        model_requested: None,
        model_reported: model,
        model_displayed: None,
        started_at: None,
        ended_at: Some(time.clone()),
        latency_ms: None,
        status: Some("ok".into()),
        usage: NormalizedUsage { input_total: input.filter(|v| *v > 0), output_total: output, cache_read, cache_write, reasoning: None },
        raw_usage: None,
        source_cost_usd: None,
        destination_host: None,
        event_time: Some(time),
        is_final: true,
        demo: false,
    })
}

/// Read what the app appended since the last call. A shorter file (rotated or rewritten) is read
/// from the start again; ids already sent are dropped by the store.
pub fn read_new(path: &Path, machine: &str, st: &mut LogState) -> std::io::Result<Vec<Observation>> {
    let mut f = std::fs::File::open(path)?;
    let len = f.metadata()?.len();
    if len < st.offset {
        // a fresh state reads the same lines into the same ids, which the store already has
        *st = LogState::default();
    }
    f.seek(SeekFrom::Start(st.offset))?;
    let mut r = BufReader::new(f);
    let mut out = vec![];
    let mut buf = Vec::new();
    loop {
        buf.clear();
        let n = r.read_until(b'\n', &mut buf)?;
        if n == 0 || buf.last() != Some(&b'\n') {
            break; // incomplete last line: read it next time
        }
        st.offset += n as u64;
        if n > MAX_LINE {
            continue;
        }
        let line = String::from_utf8_lossy(&buf);
        if let Some(o) = parse_line(&line, machine, st) {
            out.push(o);
        }
    }
    Ok(out)
}

/// Chat title from `sessions/<id>/meta.json`.
pub fn session_title(dir: &Path, session_id: &str) -> Option<String> {
    if session_id.is_empty() || !session_id.chars().all(is_id_char) || session_id.contains("..") {
        return None;
    }
    let p = dir.join("sessions").join(session_id).join("meta.json");
    let f = std::fs::File::open(p).ok()?;
    if f.metadata().ok()?.len() > 256 * 1024 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_reader(f).ok()?;
    v.get("title").and_then(|t| t.as_str()).and_then(crate::claude_transcripts::clean_title)
}

/// Background reader: every 30 seconds, new token lines of the app's agent log.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>, machine: String) {
    let _ = std::thread::Builder::new().name("geeknet-grok-daemon-log".into()).spawn(move || {
        let mut st = LogState::default();
        let mut titles: HashMap<String, String> = HashMap::new();
        loop {
            if let Some(dir) = daemon_dir() {
                let path = dir.join("daemon.log");
                if path.is_file() {
                    match read_new(&path, &machine, &mut st) {
                        Ok(obs) => {
                            let mut sessions = HashSet::new();
                            for o in obs {
                                if let Some(s) = &o.session_id {
                                    sessions.insert(s.clone());
                                }
                                if tx.send(WriterMsg::Observation(Box::new(o))).is_err() {
                                    return;
                                }
                            }
                            // titles can be set after the first call: look again for active chats
                            for sid in sessions {
                                if let Some(t) = session_title(&dir, &sid) {
                                    if titles.get(&sid) != Some(&t) {
                                        titles.insert(sid.clone(), t.clone());
                                        if tx.send(WriterMsg::TranscriptMeta { session_id: sid, title: Some(t), project: None }).is_err() {
                                            return;
                                        }
                                    }
                                }
                            }
                        }
                        Err(e) => tracing::debug!("grok agent log not read: {e}"),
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

    // Line shapes copied from a real daemon.log (owner's PC, 2026-12-14), ids replaced.
    const TURN: &str = r#"@anysphere/agent-host:turn-routing: Selected Agent Host turn runtime {"runtime":"managed-local","disposition":"expected","reason":"eligible","conversationId":"11111111-1111-1111-1111-111111111111","generationUUID":"22222222-2222-2222-2222-222222222222","actionCase":"userMessageAction","modelId":"grok-4.7"}"#;
    const INV0: &str = "[agent-harness] gen 07a749af1fff (00fb7c7a250c from 436f5c2cb953): RunInference invocation=22222222-2222-2222-2222-222222222222-0-2jlw";
    const INV1: &str = "[agent-harness] gen 07a749af1fff (00fb7c7a250c from 436f5c2cb953): RunInference invocation=22222222-2222-2222-2222-222222222222-1-a9z0";
    const TOK0: &str = r#"2026-12-14T12:10:19.488Z DEBUG Setting token details for client token ring meta={module_version: "07a749af1fff", module_channel: "stable", serving: "module", harness_revision: "2", module_publish_version: "744", module_sequence: "744", module_commit: "00fb7c7a250ca72de7d54ac5e38ccf0fc08491f2", module_built: "20261212-005616", loop: "local_loop", action: "userMessageAction", modelName: "grok-4.7", usedTokens: 17043, maxTokens: 256000, inputTokens: 16857, outputTokens: 186, cacheReadTokens: 7040, cacheWriteTokens: 0}"#;
    const TOK1: &str = r#"2026-12-14T12:10:25.001Z DEBUG Setting token details for client token ring meta={module_version: "07a749af1fff", loop: "local_loop", action: "userMessageAction", modelName: "grok-4.7", usedTokens: 18100, maxTokens: 256000, inputTokens: 18000, outputTokens: 100, cacheReadTokens: 16800, cacheWriteTokens: 0}"#;
    const CLASSIFIER: &str = r#"2026-12-14T12:10:59.634Z INFO  smart_mode.classifier_call.started meta={module_version: "07a749af1fff", loop: "local_loop", action: "userMessageAction", modelName: "grok-4.7", toolName: "WEB_FETCH", toolId: "SECRET TOOL", mode: "enforce", actionKind: "web_fetch"}"#;
    const END: &str = r#"agent-host:storage: Turn terminal blob reads {"component":"storage","sessionId":"11111111-1111-1111-1111-111111111111","turnId":"22222222-2222-2222-2222-222222222222","source":"host_sqlite","count":0,"hits":0,"misses":0,"errors":0}"#;

    #[test]
    fn token_lines_become_requests_of_their_chat() {
        let mut st = LogState::default();
        let mut obs = vec![];
        for l in [TURN, INV0, TOK0, "    at stack continuation SECRET", INV1, TOK1, CLASSIFIER, END] {
            obs.extend(parse_line(l, "pc", &mut st));
        }
        assert_eq!(obs.len(), 2);
        let o = &obs[0];
        assert_eq!(o.source, SOURCE);
        assert_eq!(o.source_event_id, "grok-daemon:22222222-2222-2222-2222-222222222222-0-2jlw");
        assert_eq!(o.provider.as_deref(), Some("xai"));
        assert_eq!(o.session_id.as_deref(), Some("11111111-1111-1111-1111-111111111111"));
        assert_eq!(o.model_reported.as_deref(), Some("grok-4.7"));
        assert_eq!(o.event_time.as_deref(), Some("2026-12-14T12:10:19.488+00:00"));
        assert_eq!((o.usage.input_total, o.usage.output_total, o.usage.cache_read, o.usage.cache_write), (Some(16857), Some(186), Some(7040), None));
        assert_eq!(o.usage.input_uncached(), Some(16857 - 7040), "input includes cache reads");
        assert_eq!(obs[1].source_event_id, "grok-daemon:22222222-2222-2222-2222-222222222222-1-a9z0");
        assert!(!format!("{obs:?}").contains("SECRET"));
    }

    #[test]
    fn file_is_read_incrementally_and_unfinished_lines_wait() {
        let dir = std::env::temp_dir().join(format!("geeknet-grok-log-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("daemon.log");
        std::fs::write(&p, format!("{TURN}\n{INV0}\n{}", &TOK0[..40])).unwrap();
        let mut st = LogState::default();
        assert!(read_new(&p, "pc", &mut st).unwrap().is_empty());
        std::fs::write(&p, format!("{TURN}\n{INV0}\n{TOK0}\n")).unwrap();
        assert_eq!(read_new(&p, "pc", &mut st).unwrap().len(), 1);
        assert!(read_new(&p, "pc", &mut st).unwrap().is_empty(), "nothing new");
        // rewritten shorter with the same lines first: read again, the same ids come out
        std::fs::write(&p, format!("{TURN}\n{INV0}\n{TOK0}\n")).unwrap();
        st.offset += 1_000_000; // as if the old file had been longer
        let again = read_new(&p, "pc", &mut st).unwrap();
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].source_event_id, "grok-daemon:22222222-2222-2222-2222-222222222222-0-2jlw");
        // title
        let s = dir.join("sessions").join("11111111-1111-1111-1111-111111111111");
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(s.join("meta.json"), r#"{"schemaVersion":1,"sessionId":"11111111-1111-1111-1111-111111111111","title":"Slack integration benefits","isArchived":false}"#).unwrap();
        assert_eq!(session_title(&dir, "11111111-1111-1111-1111-111111111111").as_deref(), Some("Slack integration benefits"));
        assert_eq!(session_title(&dir, "../x"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_token_line_without_counts_or_a_turn_is_handled() {
        let mut st = LogState::default();
        assert!(parse_line(&TOK0.replace("inputTokens: 16857, outputTokens: 186", "inputTokens: 0, outputTokens: 0"), "pc", &mut st).is_none());
        // no turn seen (log started mid-turn): counted, chat unknown
        let o = parse_line(TOK0, "pc", &mut st).unwrap();
        assert_eq!(o.session_id, None);
        assert_eq!(o.usage.output_total, Some(186));
        let o = parse_line(&TOK1.replace("grok-4.7", "claude-fable-5"), "pc", &mut st).unwrap();
        assert_eq!(o.provider.as_deref(), Some("anthropic"));
    }
}
