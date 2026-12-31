//! "Report a fault" (owner's requests 2026-12-20 and 2026-12-29).
//!
//! A report goes straight from the app to a private inbox in the owner's own Cloudflare account
//! (`cloud/reports/worker.js`): no GitHub page, no sign-in. The address only accepts reports; nobody can read one
//! through it, so the app needs no key and carries none. A copy stays in the app's data folder
//! (`bug-reports/<time>/`), also when sending fails, and the same report can then be sent again (`ref` keeps it one).
//!
//! Privacy: sent only on the owner's click. What the person wrote and the picture they chose go as they are; the
//! technical details are limited to version, Windows version, data-schema version and recent app errors, all passed
//! through `geeknet_core::redact` plus a local scrub of e-mail addresses, phone numbers and the Windows user name in
//! paths. No message content, conversation names, client names or phone numbers from the app are included.

use crate::{err, AppState, CmdResult};
use base64::Engine as _;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{Manager, State};

/// Accepts a report and answers its number. Write-only: there is no way to read reports here.
pub const REPORT_URL: &str = "https://geeknet-cashier-reports.calltech513971754.workers.dev/report";
const SETTING_SENT: &str = "bug_reports_sent";
const MAX_IMAGE_BYTES: usize = 2_500_000;

/// Remove secrets, e-mail addresses, phone numbers and the user's name in paths.
pub fn scrub(input: &str) -> String {
    use std::sync::OnceLock;
    static RES: OnceLock<Vec<(regex::Regex, &'static str)>> = OnceLock::new();
    let res = RES.get_or_init(|| {
        vec![
            // anything around an @, in any language and also when it is no correct address (or is written for a link)
            (regex::Regex::new(r"(?i)\S+(?:@|＠|%40)\S*").unwrap(), "[email]"),
            (regex::Regex::new(r"(?i)(users[\\/]+)[^\\/\r\n:*?<>|]+").unwrap(), "${1}[user]"),
            (regex::Regex::new(r"(?:\+?\d[\d\- ]{7,}\d)").unwrap(), "[number]"),
        ]
    });
    let mut out = geeknet_core::redact::redact(input);
    for (re, rep) in res {
        out = re.replace_all(&out, *rep).into_owned();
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

/// Only what the server needs; empty fields stay out.
fn body(version: &str, what: &str, details: Option<&str>, contact: Option<&str>, image: Option<&[u8]>, reference: &str) -> Value {
    let mut v = json!({"app": "GeekNet_Cashier", "version": version, "what": cut(what.trim(), 4000), "ref": reference});
    if let Some(d) = details {
        v["details"] = json!(cut(d, 6000));
    }
    if let Some(c) = contact.map(str::trim).filter(|c| !c.is_empty()) {
        v["contact"] = json!(cut(c, 120));
    }
    if let Some(i) = image {
        v["image"] = json!(base64::engine::general_purpose::STANDARD.encode(i));
    }
    v
}

/// Post one report; the answer is its number.
async fn post(url: &str, body: &Value) -> Result<String, String> {
    let client = reqwest::Client::builder().timeout(Duration::from_secs(45)).redirect(reqwest::redirect::Policy::none()).user_agent("GeekNet_Cashier").build().map_err(err)?;
    let res = client.post(url).json(body).send().await.map_err(|_| "אין חיבור לשרת הדיווחים".to_string())?;
    let status = res.status().as_u16();
    if status == 429 {
        return Err("נשלחו הרבה דיווחים ברצף. אפשר לנסות שוב בעוד דקה".into());
    }
    if !(200..300).contains(&status) {
        return Err(format!("שרת הדיווחים לא קיבל את הדיווח (HTTP {status})"));
    }
    let v: Value = res.json().await.map_err(err)?;
    v["id"].as_str().filter(|s| (6..=40).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).map(Into::into).ok_or_else(|| "לא התקבל מספר דיווח".into())
}

fn decode_png(b64: &str) -> Result<Vec<u8>, String> {
    let raw = b64.split_once("base64,").map(|x| x.1).unwrap_or(b64);
    let bytes = base64::engine::general_purpose::STANDARD.decode(raw.trim()).map_err(err)?;
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err("התמונה גדולה מדי (עד 2.5MB)".into());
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

/// Save the report on this computer and send it to the private inbox. `reference` is the page's id of this report:
/// sending the same one again after a failure never makes a second report.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn send_bug_report(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    what: String,
    include_details: bool,
    errors: Vec<String>,
    contact: Option<String>,
    image: Option<String>,
    reference: String,
) -> CmdResult<Value> {
    if what.trim().is_empty() {
        return Err("כתוב מה קרה".into());
    }
    let reference = uuid::Uuid::parse_str(&reference).map_err(err)?.to_string();
    let (version, schema, data_dir) = app_facts(&app, &state)?;
    let details = include_details.then(|| tech_details(&version, std::env::consts::OS, std::env::consts::ARCH, schema, windows_version().as_deref(), &errors));
    let img = image.as_deref().filter(|s| !s.is_empty()).map(decode_png).transpose()?;
    let dir = data_dir.join("bug-reports").join(&reference);
    let copy = save_copy(&dir, &what, details.as_deref(), contact.as_deref(), img.as_deref());
    let id = post(REPORT_URL, &body(&version, &what, details.as_deref(), contact.as_deref(), img.as_deref(), &reference)).await?;
    if copy.is_ok() {
        let _ = std::fs::write(dir.join("number.txt"), &id);
    }
    tracing::info!("bug report {id} sent");
    let first: String = what.trim().lines().next().unwrap_or("").chars().take(100).collect();
    let row = json!({"id": id, "at": chrono::Utc::now().to_rfc3339(), "what": first, "has_image": img.is_some()});
    state.store(|s| {
        let mut list: Vec<Value> = s.get_setting(SETTING_SENT)?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        list.retain(|r| r["id"] != row["id"]);
        list.insert(0, row.clone());
        list.truncate(50);
        s.set_setting(SETTING_SENT, &serde_json::to_string(&list)?)
    })?;
    Ok(row)
}

/// Reports sent from this computer, newest first (number, time, first line).
#[tauri::command]
pub fn sent_bug_reports(state: State<AppState>) -> CmdResult<Value> {
    Ok(state.store(|s| s.get_setting(SETTING_SENT))?.and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!([])))
}

fn save_copy(dir: &Path, what: &str, details: Option<&str>, contact: Option<&str>, img: Option<&[u8]>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut md = format!("# דיווח על תקלה\n\n## מה קרה?\n{}\n", what.trim());
    if let Some(c) = contact.map(str::trim).filter(|c| !c.is_empty()) {
        md.push_str(&format!("\n## איך לחזור אליי\n{c}\n"));
    }
    if let Some(d) = details {
        md.push_str(&format!("\n## פרטים טכניים\n{d}"));
    }
    std::fs::write(dir.join("report.md"), md)?;
    if let Some(b) = img {
        std::fs::write(dir.join(if b.starts_with(&[0xFF]) { "screenshot.jpg" } else { "screenshot.png" }), b)?;
    }
    Ok(())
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
    fn scrub_removes_addresses_that_are_not_correct_too() {
        for t in ["bad address: דנה.כהן@חברה", "x dana@host y", "to <dana@@site.co.il>", "dana@", "דנה＠example.com", "mailto:dana%40example.com", "danaדנה@example.com"] {
            let s = scrub(t);
            assert!(s.contains("[email]") && !["דנה", "dana", "חברה", "example", "host", "site"].iter().any(|x| s.contains(x)), "{s}");
        }
        assert_eq!(scrub("database error: busy"), "database error: busy");
    }

    #[test]
    fn details_list_only_the_allowed_facts_and_unknown_windows() {
        let d = tech_details("0.1.40", "windows", "x86_64", 7, None, &["boom sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789".into()]);
        assert!(d.contains("0.1.40") && d.contains("לא ידוע") && d.contains("סכמת נתונים: 7"));
        assert!(!d.contains("abcdefghijklmnop"), "{d}");
        assert!(tech_details("1", "w", "a", 1, Some("Win"), &[]).contains("שגיאות אחרונות: אין"));
    }

    #[test]
    fn the_body_holds_only_what_was_chosen() {
        let b = body("0.1.66", " נתקע ", None, Some(" "), None, "r");
        assert_eq!(b, json!({"app": "GeekNet_Cashier", "version": "0.1.66", "what": "נתקע", "ref": "r"}));
        let b = body("1", "x", Some("- גרסה: 1"), Some("a@b.co"), Some(&[0xFF, 0xD8, 0xFF]), "r");
        assert_eq!((b["details"].as_str(), b["contact"].as_str(), b["image"].as_str()), (Some("- גרסה: 1"), Some("a@b.co"), Some("/9j/")));
    }

    #[tokio::test]
    async fn sends_and_reads_the_number_and_says_why_it_failed() {
        use std::io::{Read, Write};
        let serve = |answer: &'static str| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/report", l.local_addr().unwrap());
            std::thread::spawn(move || {
                let (mut c, _) = l.accept().unwrap();
                let mut buf = [0u8; 8192];
                let _ = c.read(&mut buf).unwrap();
                c.write_all(answer.as_bytes()).unwrap();
            });
            url
        };
        let ok = serve("HTTP/1.1 201 Created\r\ncontent-length: 27\r\nconnection: close\r\n\r\n{\"id\":\"GC-20261229-7F3KQ2\"}");
        assert_eq!(post(&ok, &json!({})).await.unwrap(), "GC-20261229-7F3KQ2");
        let busy = serve("HTTP/1.1 429 Too Many\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        assert!(post(&busy, &json!({})).await.unwrap_err().contains("דקה"));
        assert!(post("http://127.0.0.1:9/report", &json!({})).await.unwrap_err().contains("אין חיבור"));
    }

    /// Sends one marked test report to the real inbox. Run by hand only: `cargo test -p geeknet-cashier --lib -- --ignored real_report`.
    #[tokio::test]
    #[ignore]
    async fn real_report_arrives() {
        let r = "0b0e7a52-3f0c-4c53-9d0e-2a1f6d3c9b77";
        let img = include_bytes!("../icons/icon.png");
        let b = body("test", "דיווח ניסיון, אפשר למחוק", Some("- test"), None, Some(img), r);
        let id = post(REPORT_URL, &b).await.unwrap();
        assert!(id.starts_with("GC-"), "{id}");
        assert_eq!(post(REPORT_URL, &b).await.unwrap(), id, "the same report twice is one report");
    }

    #[test]
    fn image_must_be_png_or_jpg() {
        let png = base64::engine::general_purpose::STANDARD.encode([0x89, b'P', b'N', b'G', 1, 2]);
        assert!(decode_png(&format!("data:image/png;base64,{png}")).is_ok());
        assert!(decode_png(&base64::engine::general_purpose::STANDARD.encode(b"hello")).is_err());
    }
}
