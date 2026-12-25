//! Gemini · Antigravity quota without an open CLI window: every 5 minutes, when the Antigravity CLI
//! (`agy`) is installed, run its own documented `agy usage --json` (no model turn, no tokens used) and
//! store the quota buckets. The status line only fires inside an interactive `agy` session, so this
//! keeps the quota fresh between sessions. Read-only; nothing is sent anywhere but the local writer.

use geeknet_collector::{antigravity_cli, WriterMsg};
use std::path::PathBuf;
use std::sync::mpsc::SyncSender;
use std::time::Duration;

const EVERY: Duration = Duration::from_secs(300);

/// `%LOCALAPPDATA%\agy\bin\agy.exe` (the official installer's place), else `agy` on PATH.
pub fn find_agy() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "agy.exe" } else { "agy" };
    let local = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("agy").join("bin").join(exe));
    local.filter(|p| p.is_file()).or_else(|| {
        std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(exe)).find(|p| p.is_file())
    })
}

pub fn spawn(tx: SyncSender<WriterMsg>, machine: String) {
    let _ = std::thread::Builder::new().name("geeknet-agy-usage".into()).spawn(move || loop {
        if let Some(exe) = find_agy() {
            let cwd = std::env::temp_dir();
            match crate::claude_usage::run_capture(&exe, &["usage", "--json"], &cwd, Duration::from_secs(30)) {
                Ok(out) => match serde_json::from_str(out.trim()).ok().and_then(|v| antigravity_cli::parse_usage(&v, chrono::Utc::now())) {
                    Some(r) => {
                        if tx.send(WriterMsg::Antigravity { report: Box::new(r), machine: machine.clone() }).is_err() {
                            return;
                        }
                    }
                    None => tracing::debug!("agy usage: no quota in output (not signed in?)"),
                },
                Err(e) => tracing::debug!("agy usage failed: {}", geeknet_core::redact::redact(&e)),
            }
        }
        std::thread::sleep(EVERY);
    });
}
