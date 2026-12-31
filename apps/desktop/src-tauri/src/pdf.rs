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
    /// An invented project: long titles in Hebrew, English and Arabic, two tools, two logos that were edited.
    fn sample() -> geeknet_core::report::Snapshot {
        use base64::Engine;
        use geeknet_core::biz::{Contract, WorkItem};
        use geeknet_core::logoplace::{Crop, LogoPair, LogoPlacement};
        use geeknet_core::model::Observation;
        use geeknet_core::report::{CustomerOptions, ReportRequest};
        let mut s = geeknet_core::store::Store::open_in_memory().unwrap();
        let c = s.add_client("חברת הדוגמה בע״מ (Example Ltd.)", "client", None, None).unwrap();
        let p = s.add_project(c, "אתר ומערכת הזמנות Example Shop, שלב ב׳", "retainer").unwrap();
        let logo = base64::engine::general_purpose::STANDARD.encode(include_bytes!("../icons/128x128.png"));
        s.set_client_logo(c, Some(&format!("data:image/png;base64,{logo}"))).unwrap();
        s.set_branding(&geeknet_core::brand::Branding { contact: Some("office@example.com · 03-0000000".into()), terms: Some("תשלום תוך 30 יום מקבלת החשבונית.\nPrices are for the work listed above.".into()), ..Default::default() }, "owner").unwrap();
        s.map_project(p, "folder", "shop", "owner").unwrap();
        s.set_manual_rate("2026-12-01", "3.65", "sample", "owner").unwrap();
        for i in 0..40u32 {
            let (provider, agent) = if i % 3 == 0 { ("openai", "Codex CLI") } else { ("anthropic", "Claude Code") };
            s.ingest(&Observation {
                source: "sample".into(),
                source_event_id: i.to_string(),
                provider: Some(provider.into()),
                session_id: Some(format!("sample-{}", i % 5)),
                project: Some("shop".into()),
                agent: Some(agent.into()),
                channel: Some(if i % 4 == 0 { "api" } else { "cli" }.into()),
                status: Some("ok".into()),
                started_at: Some(format!("2026-12-{:02}T10:00:00Z", 1 + i % 28)),
                usage: geeknet_core::usage::NormalizedUsage { input_total: Some(180_000), output_total: Some(4_200), ..Default::default() },
                source_cost_usd: (i % 13 != 0).then(|| "1.37".into()),
                ..Default::default()
            })
            .unwrap();
        }
        s.add_contract(&Contract { client_id: c, name: "בנק שעות 2026".into(), period_start: "2026-01-01".into(), hourly_rate: Some("250".into()), rate_currency: Some("ILS".into()), ..Default::default() }, 600, "owner").unwrap();
        let titles = [
            "טופס יצירת קשר חדש עם בדיקת שדות, הודעות שגיאה בעברית ושליחה לשתי כתובות",
            "Product page: new gallery, sizes table and a \"notify me\" button",
            "صفحة الهبوط باللغة العربية مع نموذج الطلب",
            "חיבור מערכת ההזמנות ל־Example CRM (גרסה 2.4), כולל סנכרון מלאי",
        ];
        for i in 0..14usize {
            let w = s
                .add_work_item(&WorkItem { project_id: p, kind: "change".into(), title: format!("{}{}", titles[i % 4], if i < 4 { String::new() } else { format!(" ({})", i + 1) }), request_text: Some("הלקוח ביקש שהעמוד ייטען מהר יותר גם בטלפון.\nPlease keep the old address working.".into()), weight: "1".into(), received_at: Some("2026-12-01".into()), ..Default::default() }, "owner")
                .unwrap();
            let e = s.add_manual_time(p, Some(w), "owner", &format!("2026-12-{:02}", 2 + i), 65, None).unwrap();
            s.approve_time_entry(e, "owner").unwrap();
            if i % 3 != 2 {
                s.transition_work_item(w, "done", "owner", None, None, Some("2026-12-20T09:00:00Z")).unwrap();
            }
        }
        // everything beyond the bank is billed, so there is a full total
        for w in s.list_work_items(Some(p), None).unwrap() {
            let over = s.work_item_minutes(w.id).unwrap().2;
            if over > 0 {
                s.decide_billing(w.id, "overage_billed", over, 0, "none", "owner", None).unwrap();
            }
        }
        let logos = LogoPair { business: Some(LogoPlacement { width: 48.0, x: 28.0, rotation: -4.0, ..LogoPlacement::auto((560, 132)) }), client: None };
        let client = LogoPlacement { crop: Crop { x: 0.1, y: 0.2, w: 0.8, h: 0.6 }, width: 24.0, x: 16.0, y: 13.0, rotation: 8.0, zoom: 1.2 };
        let mut snap = s
            .build_snapshot(&ReportRequest {
                client_id: c,
                project_id: Some(p),
                period_start: "2026-12-01".into(),
                period_end: "2026-12-31".into(),
                ai_exposure: "detailed".into(),
                show_internal_cost: true,
                include_client_logo: true,
                note: Some("דוגמה בלבד. All the data here is invented.".into()),
                customer: CustomerOptions { dates: true, bank_balance: true, ..Default::default() },
                logos: Some(logos),
                ..Default::default()
            })
            .unwrap();
        // the app gets a cut picture from its window; without a window the frame does the cutting, as in older reports
        snap.logo_places.client = Some(client.fit((128, 128)));
        (snap.number, snap.version) = ("GN-2026-0000".into(), 1);
        snap
    }

    /// The two documents of a report as real files. With GEEKNET_PDF_SAMPLES=<folder> they are kept there (CI uploads
    /// them from Windows), so a person can look at the pages that Edge really printed.
    #[test]
    fn prints_an_internal_and_a_customer_report() {
        use geeknet_core::report::{render_html, with_fonts};
        let snap = sample();
        assert!(snap.totals.final_amount.is_some() && snap.totals.overage_undecided_minutes == 0, "the sample has a total");
        let keep = std::env::var_os("GEEKNET_PDF_SAMPLES").map(PathBuf::from);
        if find_browser().is_none() {
            eprintln!("no browser: skipped (not counted as passed in QA_REPORT)");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = keep.unwrap_or_else(|| tmp.path().to_path_buf());
        std::fs::create_dir_all(&dir).unwrap();
        for (kind, name) in [("full", "sample-internal"), ("summary", "sample-customer")] {
            let (h, p) = (dir.join(format!("{name}.html")), dir.join(format!("{name}.pdf")));
            std::fs::write(&h, with_fonts(&render_html(&snap, kind))).unwrap();
            print_to_pdf(&h, &p).unwrap();
            assert!(std::fs::metadata(&p).unwrap().len() > 10_000, "{name}");
        }
    }
}
