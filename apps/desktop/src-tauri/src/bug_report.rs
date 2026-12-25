//! "Report a bug" (owner's request 2026-12-20).
//!
//! Destination, chosen so it needs no setup and no secret in the app: the report is saved in the app's data
//! folder (`bug-reports/<time>/report.md` + `screenshot.png`), and the browser opens a pre-filled *new issue* page
//! in the app's GitHub repository. The person signs in to GitHub in their own browser and presses "Submit";
//! nothing is sent in the background. The screenshot cannot travel in a URL: the folder opens next to the
//! browser so it can be dragged (or pasted) into the issue.
//!
//! Privacy: the repository is public. Technical details are limited to version, Windows version, data-schema
//! version and recent app errors, all passed through `geeknet_core::redact` plus a local scrub of e-mail
//! addresses, phone numbers and the Windows user name in paths. No message content, conversation names,
//! client names or phone numbers from the app are included.

use crate::{err, AppState, CmdResult};
use base64::Engine as _;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tauri::{Manager, State};

pub const ISSUE_BASE: &str = "https://github.com/calltech513971754-glitch/geeknet-cashie/issues/new";
const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;
/// GitHub rejects very long pre-fill URLs; keep the body well under that.
const MAX_BODY_CHARS: usize = 5000;

/// Remove secrets, e-mail addresses, phone numbers and the user's name in paths.
pub fn scrub(input: &str) -> String {
    use std::sync::OnceLock;
    static RES: OnceLock<Vec<(regex::Regex, &'static str)>> = OnceLock::new();
    let res = RES.get_or_init(|| {
        vec![
            (regex::Regex::new(r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").unwrap(), "[email]"),
            (regex::Regex::new(r"(?i)(users[\\/]+)[^\\/\s]+").unwrap(), "${1}[user]"),
            (regex::Regex::new(r"(?:\+?\d[\d\- ]{7,}\d)").unwrap(), "[number]"),
        ]
    });
    let mut out = geeknet_core::redact::redact(input);
    for (re, rep) in res {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { format!("{}…", s.chars().take(max).collect::<String>()) }
}

/// Windows version as reported by `ver`, e.g. "Microsoft Windows [Version 10.0.26100.2605]". None elsewhere/unknown.
pub fn windows_version() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("cmd").args(["/C", "ver"]).creation_flags(0x0800_0000).output().ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// The technical block exactly as it will be sent (also shown in the "what is sent?" dialog).
pub fn tech_details(version: &str, os: &str, arch: &str, schema: i64, win: Option<&str>, errors: &[String]) -> String {
    let mut s = format!("- גרסה: {version}\n- מערכת: {os} / {arch}\n- Windows: {}\n- סכמת נתונים: {schema}\n", win.unwrap_or("לא ידוע"));
    if errors.is_empty() {
        s.push_str("- שגיאות אחרונות: אין\n");
    } else {
        s.push_str("- שגיאות אחרונות:\n");
        for e in errors.iter().rev().take(10) {
            s.push_str(&format!("  - {}\n", cut(&scrub(e).replace(['\r', '\n'], " "), 300)));
        }
    }
    s
}

pub fn issue_url(what: &str, details: Option<&str>, contact: Option<&str>, has_image: bool, folder_name: &str) -> String {
    let what = scrub(what.trim());
    let first = what.lines().next().unwrap_or("").trim();
    let title = format!("דיווח על תקלה: {}", cut(if first.is_empty() { "ללא תיאור" } else { first }, 80));
    let mut body = format!("### מה קרה?\n{}\n", cut(&what, 3000));
    if has_image {
        body.push_str(&format!("\n### צילום מסך\nנשמר במחשב ({folder_name}\\screenshot.png). גרור אותו לכאן לפני השליחה.\n"));
    }
    if let Some(c) = contact.map(str::trim).filter(|c| !c.is_empty()) {
        body.push_str(&format!("\n### איך לחזור אליי\n{}\n", cut(c, 120)));
    }
    if let Some(d) = details {
        body.push_str(&format!("\n### פרטים טכניים\n{d}"));
    }
    format!("{ISSUE_BASE}?title={}&body={}&labels=bug", enc(&title), enc(&cut(&body, MAX_BODY_CHARS)))
}

fn open_path(p: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(p).spawn()?;
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open").arg(p).spawn()?;
    Ok(())
}

fn open_issue(url: &str) -> std::io::Result<()> {
    debug_assert!(url.starts_with(ISSUE_BASE));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn()?;
    }
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open").arg(url).spawn()?;
    Ok(())
}

fn decode_png(b64: &str) -> Result<Vec<u8>, String> {
    let raw = b64.split_once("base64,").map(|x| x.1).unwrap_or(b64);
    let bytes = base64::engine::general_purpose::STANDARD.decode(raw.trim()).map_err(err)?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("התמונה גדולה מדי (עד 12MB)".into());
    }
    if !bytes.starts_with(&[0x89, b'P', b'N', b'G']) && !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Err("התמונה חייבת להיות PNG או JPG".into());
    }
    Ok(bytes)
}

fn app_facts(app: &tauri::AppHandle, state: &State<AppState>) -> CmdResult<(String, i64, PathBuf)> {
    let version = app.package_info().version.to_string();
    let g = state.inner.lock().map_err(err)?;
    let schema = g.store.schema_version().unwrap_or(0);
    let dir = g.data_dir.clone();
    Ok((version, schema, dir))
}

/// What the technical block would contain right now (for "what is sent?").
#[tauri::command]
pub fn bug_report_details(app: tauri::AppHandle, state: State<AppState>, errors: Vec<String>) -> CmdResult<String> {
    let (version, schema, _) = app_facts(&app, &state)?;
    Ok(tech_details(&version, std::env::consts::OS, std::env::consts::ARCH, schema, windows_version().as_deref(), &errors))
}

/// Save the report locally, open the folder (when there is a screenshot) and the pre-filled GitHub issue.
#[tauri::command]
pub fn send_bug_report(
    app: tauri::AppHandle,
    state: State<AppState>,
    what: String,
    include_details: bool,
    errors: Vec<String>,
    contact: Option<String>,
    image: Option<String>,
) -> CmdResult<Value> {
    if what.trim().is_empty() {
        return Err("כתוב מה קרה".into());
    }
    let (version, schema, data_dir) = app_facts(&app, &state)?;
    let details = include_details.then(|| tech_details(&version, std::env::consts::OS, std::env::consts::ARCH, schema, windows_version().as_deref(), &errors));
    let img = image.as_deref().filter(|s| !s.is_empty()).map(decode_png).transpose()?;
    let name = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S").to_string();
    let dir = data_dir.join("bug-reports").join(&name);
    std::fs::create_dir_all(&dir).map_err(err)?;
    let mut md = format!("# דיווח על תקלה {name}\n\n## מה קרה?\n{}\n", what.trim());
    if let Some(c) = contact.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        md.push_str(&format!("\n## איך לחזור אליי\n{c}\n"));
    }
    if let Some(d) = &details {
        md.push_str(&format!("\n## פרטים טכניים\n{d}"));
    }
    std::fs::write(dir.join("report.md"), md).map_err(err)?;
    if let Some(b) = &img {
        std::fs::write(dir.join("screenshot.png"), b).map_err(err)?;
    }
    let url = issue_url(&what, details.as_deref(), contact.as_deref(), img.is_some(), &name);
    open_issue(&url).map_err(err)?;
    if img.is_some() {
        let _ = open_path(&dir);
    }
    tracing::info!("bug report saved in bug-reports/{name}");
    Ok(json!({ "folder": dir.to_string_lossy(), "url": url, "has_image": img.is_some() }))
}

/// Picture of the app window as it is on screen now (PNG, base64). Windows only: the screen area under the
/// window is copied with System.Drawing, so the window must be in front (the dialog hides itself first).
#[tauri::command]
pub async fn capture_app_window(app: tauri::AppHandle) -> CmdResult<String> {
    let w = app.get_webview_window("main").ok_or("החלון הראשי לא נמצא")?;
    let pos = w.outer_position().map_err(err)?;
    let size = w.outer_size().map_err(err)?;
    let (x, y, cw, ch) = (pos.x, pos.y, size.width, size.height);
    #[cfg(windows)]
    {
        let tmp = std::env::temp_dir().join(format!("geeknet-shot-{}.png", uuid::Uuid::new_v4()));
        let script = format!(
            "Add-Type -AssemblyName System.Drawing; \
             Add-Type -Name D -Namespace W -MemberDefinition '[DllImport(\"user32.dll\")] public static extern bool SetProcessDPIAware();'; \
             [W.D]::SetProcessDPIAware() | Out-Null; \
             $b = New-Object System.Drawing.Bitmap {cw}, {ch}; $g = [System.Drawing.Graphics]::FromImage($b); \
             $g.CopyFromScreen({x}, {y}, 0, 0, $b.Size); $b.Save('{}', [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $b.Dispose()",
            tmp.to_string_lossy().replace('\'', "''")
        );
        let out = tokio::task::spawn_blocking(move || {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).creation_flags(0x0800_0000).output()
        })
        .await
        .map_err(err)?
        .map_err(err)?;
        let bytes = std::fs::read(&tmp).map_err(|_| format!("הצילום נכשל: {}", scrub(&String::from_utf8_lossy(&out.stderr))))?;
        let _ = std::fs::remove_file(&tmp);
        Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y, cw, ch);
        Err("צילום מסך באפליקציה נתמך רק ב־Windows. אפשר לצרף תמונה או להדביק (Ctrl+V).".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_removes_email_phone_and_user_path() {
        let s = scrub(r"failed for a.b@example.com at C:\Users\Joseph\AppData 054-1234567");
        assert!(!s.contains("example.com") && !s.contains("Joseph") && !s.contains("1234567"), "{s}");
        assert!(s.contains("[email]") && s.contains("[user]") && s.contains("[number]"), "{s}");
    }

    #[test]
    fn details_list_only_the_allowed_facts_and_unknown_windows() {
        let d = tech_details("0.1.40", "windows", "x86_64", 7, None, &["boom sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789".into()]);
        assert!(d.contains("0.1.40") && d.contains("לא ידוע") && d.contains("סכמת נתונים: 7"));
        assert!(!d.contains("abcdefghijklmnop"), "{d}");
        assert!(tech_details("1", "w", "a", 1, Some("Win"), &[]).contains("שגיאות אחרונות: אין"));
    }

    #[test]
    fn issue_url_is_prefilled_on_the_repo_and_encoded() {
        let u = issue_url("הכפתור לא עובד\nפרטים", Some("- גרסה: 1"), Some(""), true, "2026-12-20_12-00-00");
        assert!(u.starts_with(ISSUE_BASE));
        assert!(!u.contains(' ') && !u.contains('\n') && u.contains("labels=bug"));
        assert!(!u.contains("%D7%90%D7%99%D7%9A%20%D7%9C%D7%97%D7%96%D7%95%D7%A8"), "empty contact must not add a section");
        assert!(u.len() < 8000 * 3);
    }

    #[test]
    fn image_must_be_png_or_jpg() {
        let png = base64::engine::general_purpose::STANDARD.encode([0x89, b'P', b'N', b'G', 1, 2]);
        assert!(decode_png(&format!("data:image/png;base64,{png}")).is_ok());
        assert!(decode_png(&base64::engine::general_purpose::STANDARD.encode(b"hello")).is_err());
    }
}
