//! Detect optional local components. Detection only: finding a binary is not "support".

use serde::Serialize;
use std::process::Command;


#[derive(Debug, Serialize)]
pub struct Component {
    pub name: &'static str,
    pub detected: bool,
    pub detail: String,
    pub support_he: &'static str,
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let mut c = Command::new(cmd);
    c.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let child = c.output();
    match child {
        Ok(o) if o.status.success() => {
            let s = String::from_utf8_lossy(&o.stdout).replace('\0', "");
            Some(s.lines().next().unwrap_or("").trim().to_string())
        }
        _ => None,
    }
}

pub fn probe() -> Vec<Component> {
    let claude = run("claude", &["--version"]);
    let docker = run("docker", &["version", "--format", "{{.Client.Version}}"]);
    #[cfg(windows)]
    let wsl = run("wsl.exe", &["--status"]).or_else(|| run("wsl.exe", &["-l", "-q"]));
    #[cfg(not(windows))]
    let wsl: Option<String> = std::hint::black_box(None);
    let node = run("node", &["--version"]);
    vec![
        Component { name: "Claude Code CLI", detected: claude.is_some(), detail: claude.unwrap_or_default(), support_he: "טלמטריה רשמית (OTLP) והפעלה מנוהלת" },
        Component { name: "Docker", detected: docker.is_some(), detail: docker.unwrap_or_default(), support_he: "זיהוי בלבד בגרסה זו; עצירה תכוון רק ל־container שהמערכת הפעילה" },
        Component { name: "WSL", detected: wsl.is_some(), detail: wsl.unwrap_or_default(), support_he: "זיהוי בלבד בגרסה זו; אין כיבוי גורף של WSL" },
        Component { name: "Node.js", detected: node.is_some(), detail: node.unwrap_or_default(), support_he: "נדרש לחלק מכלי ה־CLI" },
    ]
}
