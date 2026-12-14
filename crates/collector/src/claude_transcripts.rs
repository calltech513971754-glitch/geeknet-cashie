//! Conversation names and project folders from Claude Code's own session files
//! (`~/.claude/projects/<folder>/<session id>.jsonl`), read-only.
//!
//! Claude Code writes a short title line into each session file: `{"type":"ai-title","aiTitle":..}`
//! (its own summary) and `{"type":"custom-title","customTitle":..}` when the user renamed the
//! session. Every message line also carries `cwd`. Only those two kinds of line and the first
//! `cwd` are looked at; prompts, answers and tool output are never parsed or kept. This names
//! sessions that ran before the app's hooks were installed, and ones whose hooks never fired.
//! Checked against real files on the owner's PC (Claude Code 2.1.345, 2026-12-14).

use crate::WriterMsg;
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
    /// What was last sent to the writer, so an unchanged file sends nothing.
    sent: Option<(Option<String>, Option<String>)>,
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
        *st = FileState::default(); // replaced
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
        if !title_line && !want_cwd {
            continue;
        }
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&line) else { continue };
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
        if st.cwd.is_none() {
            if let Some(c) = v.get("cwd").and_then(|c| c.as_str()) {
                st.cwd = Some(c.to_string());
            }
        }
    }
    Ok(())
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

/// Background reader: every 60 s, pick up new title lines from recent Claude Code session files.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>) {
    let _ = std::thread::Builder::new().name("geeknet-claude-transcripts".into()).spawn(move || {
        let mut states: HashMap<PathBuf, FileState> = HashMap::new();
        loop {
            if let Some(root) = projects_dir().filter(|r| r.is_dir()) {
                for path in recent_files(&root, Duration::from_secs(30 * 24 * 3600)) {
                    let st = states.entry(path.clone()).or_default();
                    if read_new(&path, st).is_err() {
                        continue;
                    }
                    if let Some(m) = pending(&path, st) {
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
