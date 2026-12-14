//! Writes sample report HTML files built from SYNTHETIC data (clearly labelled) for QA and docs.
//! Usage: cargo run -p geeknet-core --example sample_report -- <out_dir>
use geeknet_core::biz::{Contract, WorkItem};
use geeknet_core::report::{render_html, ReportRequest};
use geeknet_core::store::Store;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let mut s = Store::open_in_memory().unwrap();
    s.set_manual_rate("2026-12-01", "3.65", "SYNTHETIC sample rate", "owner").unwrap();
    let c = s.add_client("לקוח לדוגמה (נתונים סינתטיים)", "client", Some("demo@example.com"), None).unwrap();
    let p = s.add_project(c, "אתר תדמית — דוגמה", "retainer").unwrap();
    s.add_contract(&Contract { client_id: c, name: "בנק שעות 2026 (דוגמה)".into(), period_start: "2026-01-01".into(), hourly_rate: Some("250".into()), rate_currency: Some("ILS".into()), alert_percent: Some(80), ..Default::default() }, 10 * 60, "owner").unwrap();
    let kinds = ["development", "change", "addon", "fix", "maintenance"];
    let statuses = ["done", "in_progress", "blocked", "new", "delivered"];
    let mut ids = vec![];
    for i in 0..36 {
        let w = s
            .add_work_item(&WorkItem {
                project_id: p,
                kind: kinds[i % 5].into(),
                title: format!("דרישה {} — {}", i + 1, ["עמוד בית", "טופס צור קשר", "חיבור לתשלומים", "תיקון תצוגה במובייל", "עדכון גרסה"][i % 5]),
                request_text: Some(format!("הלקוח ביקש: {} (נתון סינתטי)", ["להוסיף באנר", "לשנות צבעים", "לחבר סליקה", "לתקן חיתוך טקסט", "לעדכן ספריות"][i % 5])),
                owner: Some("יוסף".into()),
                weight: "1".into(),
                ..Default::default()
            }, "owner")
            .unwrap();
        ids.push(w);
        let st = statuses[i % 5];
        if st != "new" {
            s.transition_work_item(w, "in_progress", "owner", None, None, None).unwrap();
        }
        if st == "blocked" {
            s.transition_work_item(w, "blocked", "owner", Some("ממתין לחומרים מהלקוח"), None, None).unwrap();
        }
        if st == "done" || st == "delivered" {
            let e = s.add_manual_time(p, Some(w), "owner", "2026-12-02", 20 + (i as i64 % 4) * 10, Some("עבודה")).unwrap();
            s.approve_time_entry(e, "owner").unwrap();
            s.transition_work_item(w, "done", "owner", None, None, None).unwrap();
        }
        if st == "delivered" {
            s.transition_work_item(w, "delivered", "owner", None, Some("נשלח במייל"), None).unwrap();
        }
    }
    // the 13-hours-on-a-10-hour-bank case
    let big = ids[0];
    let e = s.add_manual_time(p, Some(big), "owner", "2026-12-03", 8 * 60, Some("שינוי גדול")).unwrap();
    s.approve_time_entry(e, "owner").unwrap();
    let (_, _, over, _) = s.work_item_minutes(big).unwrap();
    s.decide_billing(big, "partial", 60, over - 60, "none", "owner", Some("מחווה ללקוח (סינתטי)")).unwrap();
    s.set_branding(&geeknet_core::brand::Branding { header: Some("דוח לדוגמה — נתונים סינתטיים בלבד".into()), terms: Some("תשלום שוטף + 30.\nנתונים סינתטיים.".into()), ..Default::default() }, "owner").unwrap();
    let req = ReportRequest { client_id: c, project_id: Some(p), period_start: "2026-12-01".into(), period_end: "2026-12-31".into(), ai_exposure: "summary".into(), note: Some("דוח לדוגמה עם נתונים סינתטיים מסומנים.".into()), ..Default::default() };
    let (num, _) = s.issue_report(&req, "owner", None).unwrap();
    let snap = s.build_snapshot(&req).unwrap();
    let mut snap = snap;
    snap.number = num;
    snap.version = 1;
    for kind in ["summary", "full"] {
        std::fs::write(format!("{out}/sample-report-{kind}.html"), render_html(&snap, kind)).unwrap();
    }
    // empty report
    let c2 = s.add_client("לקוח ריק (סינתטי)", "client", None, None).unwrap();
    let p2 = s.add_project(c2, "ללא פעילות", "adhoc").unwrap();
    let mut e = s.build_snapshot(&ReportRequest { client_id: c2, project_id: Some(p2), ..req.clone() }).unwrap();
    e.number = "GN-SAMPLE-EMPTY".into();
    e.version = 1;
    std::fs::write(format!("{out}/sample-report-empty.html"), render_html(&e, "full")).unwrap();
    println!("ok {}", snap.totals.worked_minutes);
}
