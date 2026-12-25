//! HTML → PDF with the browser engine already on the machine (Microsoft Edge ships with Windows 11),
//! run headless as our own short-lived child process with a private, temporary profile. Only that
//! child is ever stopped (on timeout). The PDF has selectable text and embedded font subsets.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

pub fn find_browser() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("GEEKNET_PDF_BROWSER").map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let mut c: Vec<PathBuf> = vec![];
    #[cfg(windows)]
    {
        for base in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"].iter().filter_map(std::env::var_os) {
            let b = PathBuf::from(base);
            c.push(b.join("Microsoft\\Edge\\Application\\msedge.exe"));
            c.push(b.join("Google\\Chrome\\Application\\chrome.exe"));
        }
    }
    #[cfg(not(windows))]
    {
        for p in ["/usr/bin/microsoft-edge", "/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/chromium-browser", "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"] {
            c.push(PathBuf::from(p));
        }
    }
    c.into_iter().find(|p| p.is_file())
}

fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let enc: String = s
        .chars()
        .map(|ch| match ch {
            ' ' => "%20".to_string(),
            '#' => "%23".to_string(),
            '%' => "%25".to_string(),
            '?' => "%3F".to_string(),
            c => c.to_string(),
        })
        .collect();
    if enc.starts_with('/') {
        format!("file://{enc}")
    } else {
        format!("file:///{enc}")
    }
}

pub fn print_to_pdf(html: &Path, pdf: &Path) -> Result<(), String> {
    let browser = find_browser().ok_or("לא נמצא Microsoft Edge או Chrome להפקת PDF")?;
    #[cfg(not(windows))]
    {
        let first = print_once(&browser, html, pdf, unsafe_is_root());
        // Linux distributions that restrict unprivileged user namespaces (Ubuntu 24.04 AppArmor) make Chromium's own
        // sandbox abort at start. The page is our own escaped report with no scripts, so one retry without the
        // Chromium sandbox is acceptable there. Windows always keeps the sandbox.
        match first {
            Err(e) if !unsafe_is_root() && cfg!(target_os = "linux") => print_once(&browser, html, pdf, true).map_err(|e2| format!("{e}; {e2}")),
            r => r,
        }
    }
    #[cfg(windows)]
    {
        print_once(&browser, html, pdf, false)
    }
}

fn print_once(browser: &Path, html: &Path, pdf: &Path, no_sandbox: bool) -> Result<(), String> {
    let profile = std::env::temp_dir().join(format!("geeknet-pdf-{}", uuid::Uuid::new_v4().simple()));
    let _ = std::fs::remove_file(pdf);
    let mut cmd = Command::new(browser);
    cmd.args([
        "--headless",
        "--disable-gpu",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-extensions",
        "--disable-sync",
        "--no-pdf-header-footer",
        "--run-all-compositor-stages-before-draw",
    ])
    .arg(format!("--user-data-dir={}", profile.display()))
    .arg(format!("--print-to-pdf={}", pdf.display()))
    .arg(file_url(html))
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null());
    if no_sandbox {
        cmd.arg("--no-sandbox");
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| format!("הפעלת הדפדפן נכשלה: {e}"))?;
    let t0 = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(s);
        }
        if t0.elapsed() > Duration::from_secs(90) {
            let _ = child.kill(); // our own child only
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(150));
    };
    let _ = std::fs::remove_dir_all(&profile);
    let ok = std::fs::read(pdf).map(|b| b.starts_with(b"%PDF-") && b.len() > 1000).unwrap_or(false);
    match (status, ok) {
        (_, true) => Ok(()),
        (None, _) => Err("הפקת ה-PDF חרגה מהזמן המותר".into()),
        (Some(s), false) => Err(format!("הפקת ה-PDF נכשלה (קוד {:?})", s.code())),
    }
}

#[cfg(not(windows))]
fn unsafe_is_root() -> bool {
    // Chromium refuses to start its sandbox as root (containers, CI); a normal user keeps the sandbox.
    std::fs::read_to_string("/proc/self/status").map(|s| s.lines().any(|l| l.starts_with("Uid:") && l.split_whitespace().nth(1) == Some("0"))).unwrap_or(false)
        || std::env::var_os("GEEKNET_PDF_NO_SANDBOX").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_are_absolute_and_escaped() {
        assert_eq!(file_url(Path::new("/tmp/a b#c.html")), "file:///tmp/a%20b%23c.html");
        assert_eq!(file_url(Path::new("C:\\Users\\x\\r.html")), "file:///C:/Users/x/r.html");
    }

    /// Real PDF from a real Hebrew report, when a browser is available (CI: set GEEKNET_PDF_BROWSER).
    #[test]
    fn prints_a_real_rtl_pdf_when_a_browser_exists() {
        if find_browser().is_none() {
            eprintln!("no browser: skipped (not counted as passed in QA_REPORT)");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let h = d.path().join("r.html");
        std::fs::write(&h, "<!DOCTYPE html><html dir=\"rtl\" lang=\"he\"><body><h1>דוח עבודה וניצול שעות</h1><p>בדיקה</p></body></html>").unwrap();
        let p = d.path().join("r.pdf");
        print_to_pdf(&h, &p).unwrap();
        assert!(std::fs::read(&p).unwrap().starts_with(b"%PDF-"));
    }
}
