//! Per-conversation control of Claude Code sessions from the app: stop now, pause / resume and hand
//! off to a new session. Enforced by the app's Claude Code gate hook (see collector `claude_gate`),
//! so it works only for Claude Code (CLI or the Code tab of the Claude desktop app) with the hook
//! installed. Chats on claude.ai, in the desktop chat window, Codex and Grok cannot be stopped from
//! outside; the UI says so instead of showing a button.

use super::{err, AppState, CmdResult};
use geeknet_collector::{claude_settings, claude_transcripts};
use geeknet_core::session_ctl::SessionCtl;
use serde_json::{json, Value};
use tauri::State;

const ACTOR: &str = "owner";

fn gate_installed() -> bool {
    claude_settings::default_settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_some_and(|v| claude_settings::gate_installed(&v))
}

/// Controls in force, and whether the hook that enforces them is installed.
#[tauri::command]
pub fn session_controls(state: State<AppState>) -> CmdResult<Value> {
    let rows = state.store(|s| s.list_session_ctl())?;
    Ok(json!({ "gate_installed": gate_installed(), "sessions": rows }))
}

/// action: stop | pause | close (clear the old session for good) | resume
#[tauri::command]
pub fn session_control(state: State<AppState>, session_id: String, action: String) -> CmdResult<()> {
    let ctl = match action.as_str() {
        "stop" => Some(SessionCtl::Stop),
        "pause" => Some(SessionCtl::Pause),
        "close" => Some(SessionCtl::HandedOff),
        "resume" => None,
        _ => return Err("unknown action".into()),
    };
    if ctl.is_some() && !gate_installed() {
        return Err("שער Claude Code לא מותקן ב־settings.json, ולכן אין דרך לעצור את השיחה. הפעל קודם \"ניטור בזמן אמת\" במסך הבית או בהגדרות".into());
    }
    state.store(|s| s.set_session_ctl(&session_id, ctl, ACTOR))
}

/// Characters that cmd.exe would treat specially even inside quotes.
#[cfg_attr(not(windows), allow(dead_code))]
fn cmd_safe(s: &str) -> bool {
    !s.chars().any(|c| matches!(c, '"' | '%' | '^' | '\n' | '\r' | '!'))
}

#[cfg(windows)]
fn launch_agent(exe: &std::path::Path, extra: &[&str], cwd: Option<&str>, prompt: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe_s = exe.to_string_lossy();
    if !cmd_safe(&exe_s) || !cmd_safe(prompt) || cwd.is_some_and(|c| !cmd_safe(c)) {
        return Err("נתיב עם תווים מיוחדים".into());
    }
    let mut c = std::process::Command::new("cmd");
    c.raw_arg("/c start \"GeekNet_Cashier hand-off\"");
    if let Some(d) = cwd.filter(|d| std::path::Path::new(d).is_dir()) {
        c.raw_arg(format!("/D \"{d}\""));
    }
    c.raw_arg(format!("\"{exe_s}\""));
    for a in extra {
        c.raw_arg(a);
    }
    c.raw_arg(format!("\"{prompt}\""));
    c.creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(err)
}

#[cfg(not(windows))]
fn launch_agent(_exe: &std::path::Path, _extra: &[&str], _cwd: Option<&str>, _prompt: &str) -> Result<(), String> {
    Err("פתיחת חלון חדש נתמכת ב־Windows בלבד".into())
}

fn find_on_path(names: &[&str]) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// Hand off: write a note from the old session's file (no model, no tokens), close the old session
/// for good (the gate blocks it), and, if asked, open a new Claude Code window in the same folder
/// that starts by reading the note. The prompt is returned so the UI can copy it to the clipboard.
#[tauri::command]
/// target: "claude" (same agent, default), "sonnet" / "opus" (Claude Code on another model), "codex".
pub fn session_handoff(state: State<AppState>, session_id: String, launch: bool, target: Option<String>) -> CmdResult<Value> {
    let target = target.unwrap_or_else(|| "claude".into());
    if !matches!(target.as_str(), "claude" | "sonnet" | "opus" | "codex") {
        return Err("unknown target".into());
    }
    if !gate_installed() {
        return Err("שער Claude Code לא מותקן ב־settings.json, ולכן אין דרך לסגור את השיחה הישנה. הפעל קודם \"ניטור בזמן אמת\"".into());
    }
    let root = claude_transcripts::projects_dir().ok_or("תיקיית Claude Code לא נמצאה")?;
    let file = claude_transcripts::find_session_file(&root, &session_id).ok_or("קובץ השיחה של Claude Code לא נמצא במחשב הזה")?;
    let h = claude_transcripts::build_handoff(&file).map_err(err)?;
    let now = chrono::Utc::now();
    let md = claude_transcripts::handoff_markdown(&h, &now.to_rfc3339());
    let dir = state.inner.lock().map_err(err)?.data_dir.join("handoffs");
    std::fs::create_dir_all(&dir).map_err(err)?;
    let short: String = session_id.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let path = dir.join(format!("handoff-{}-{short}.md", now.format("%Y%m%d-%H%M%S")));
    std::fs::write(&path, &md).map_err(err)?;
    let prompt = format!("Read the hand-off note at {} and continue that work from where it stopped. Check the files and git status first.", path.to_string_lossy());
    state.store(|s| s.set_session_ctl(&session_id, Some(SessionCtl::HandedOff), ACTOR))?;
    let mut launched = false;
    let mut launch_error: Option<String> = None;
    if launch {
        let (exe, extra, missing): (Option<std::path::PathBuf>, &[&str], &str) = match target.as_str() {
            "codex" => (find_on_path(&["codex.exe", "codex.cmd", "codex"]), &[], "Codex CLI (codex) לא נמצא במחשב"),
            t => {
                let configured = state.store(|s| s.get_setting(crate::claude_usage::SETTING_EXE))?;
                let extra: &[&str] = match t {
                    "sonnet" => &["--model", "sonnet"],
                    "opus" => &["--model", "opus"],
                    _ => &[],
                };
                (crate::claude_usage::find_claude(configured.as_deref()), extra, "Claude Code (claude.exe) לא נמצא במחשב")
            }
        };
        match exe {
            Some(exe) => match launch_agent(&exe, extra, h.cwd.as_deref(), &prompt) {
                Ok(()) => launched = true,
                Err(e) => launch_error = Some(e),
            },
            None => launch_error = Some(missing.into()),
        }
    }
    Ok(json!({
        "path": path.to_string_lossy(),
        "prompt": prompt,
        "cwd": h.cwd,
        "title": h.title,
        "requests": h.requests.len(),
        "files": h.files.len(),
        "target": target,
        "launched": launched,
        "launch_error": launch_error,
    }))
}
