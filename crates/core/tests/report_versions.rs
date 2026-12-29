//! One snapshot, two documents: the internal report shows the AI work by tool, and the customer's version can't.
use geeknet_core::biz::{Contract, WorkItem};
use geeknet_core::logoplace::{LogoPair, LogoPlacement};
use geeknet_core::model::Observation;
use geeknet_core::report::{render_html, with_fonts, CustomerOptions, ManualTotal, ReportRequest, Snapshot};
use geeknet_core::reporthtml::{customer_check, INTERNAL_MARK};
use geeknet_core::store::Store;
use geeknet_core::usage::NormalizedUsage;

fn everything() -> CustomerOptions {
    CustomerOptions { hours_per_task: true, dates: true, outcome: true, amounts: true, bank_balance: true, terms: true }
}

fn req(c: i64, p: i64) -> ReportRequest {
    ReportRequest {
        client_id: c,
        project_id: Some(p),
        period_start: "2026-12-01".into(),
        period_end: "2026-12-31".into(),
        ai_exposure: "detailed".into(),
        show_internal_cost: true,
        include_client_logo: true,
        note: Some("zz-note".into()),
        customer: everything(),
        ..Default::default()
    }
}

/// A project with AI work of two tools and two accounts, a bank, a billed task and one with trouble inside the business.
fn setup() -> (Store, i64, i64, i64) {
    let mut s = Store::open_in_memory().unwrap();
    let c = s.add_client("לקוח <b>לדוגמה</b>", "client", Some("דנה, 050-1234567"), None).unwrap();
    let p = s.add_project(c, "אתר Example Site (שלב ב)", "retainer").unwrap();
    s.map_project(p, "folder", "site", "owner").unwrap();
    s.set_manual_rate("2026-12-01", "4", "test", "owner").unwrap();
    for (i, provider, agent, api, cost) in
        [("1", "anthropic", "zz-tool-a", true, Some("10.5")), ("2", "anthropic", "zz-tool-a", false, Some("1000")), ("3", "openai", "zz-tool-b", false, None), ("4", "openai", "zz-tool-b", false, Some("2"))]
    {
        s.ingest(&Observation {
            source: "t".into(),
            source_event_id: i.into(),
            provider: Some(provider.into()),
            session_id: Some(format!("zz-session-{i}")),
            account_id: Some(format!("zz-account-{i}@example.com")),
            project: Some("site".into()),
            agent: Some(agent.into()),
            model_reported: Some("zz-model-9".into()),
            status: Some("ok".into()),
            channel: Some(if api { "api" } else { "cli" }.into()),
            started_at: Some("2026-12-10T10:00:00Z".into()),
            usage: NormalizedUsage { input_total: Some(1_000_000), output_total: Some(500), ..Default::default() },
            source_cost_usd: cost.map(Into::into),
            ..Default::default()
        })
        .unwrap();
    }
    s.add_contract(&Contract { client_id: c, name: "בנק 2026".into(), period_start: "2026-01-01".into(), hourly_rate: Some("1250".into()), rate_currency: Some("ILS".into()), ..Default::default() }, 60, "owner").unwrap();
    let item = |title: &str| WorkItem { project_id: p, kind: "change".into(), title: title.into(), weight: "1".into(), request_text: Some("zz-request".into()), owner: Some("zz-owner".into()), ..Default::default() };
    let w = s.add_work_item(&item("טופס Contact us, גרסה 2"), "owner").unwrap();
    s.update_work_item(&WorkItem { outcome: Some("טופס חדש\nNew form".into()), ..s.get_work_item(w).unwrap().unwrap() }, "owner").unwrap();
    let blocked = s.add_work_item(&item("דף נחיתה"), "owner").unwrap();
    s.transition_work_item(blocked, "blocked", "owner", Some("zz-stuck"), None, None).unwrap();
    let e = s.add_manual_time(p, Some(w), "owner", "2026-12-02", 240, Some("zz-description")).unwrap();
    s.approve_time_entry(e, "owner").unwrap();
    s.decide_billing(w, "partial", 120, 60, "none", "owner", Some("zz-reason")).unwrap();
    s.transition_work_item(w, "done", "owner", None, None, Some("2026-12-03T09:00:00Z")).unwrap();
    (s, c, p, w)
}

/// The same snapshot with marked words in every place that is not the customer's business.
fn poisoned(s: &Snapshot) -> Snapshot {
    let mut s = s.clone();
    s.tz = "Asia/Jerusalem".into();
    s.client_contact = Some("zz-contact".into());
    s.blockers = vec!["zz-blocker".into()];
    s.next_steps = vec!["zz-next".into()];
    s.fx_policy = "zz-policy".into();
    s.totals.ai_cost_usd = Some("987654.32".into());
    s.totals.ai_cost_ils = Some("987654.32".into());
    s.totals.ai_cumulative_secs = Some(987654);
    s.request.note = Some("zz-note".into());
    for i in &mut s.items {
        i.ai_models = vec!["zz-model-9".into(), "claude-opus-5-5".into()];
        i.ai_cost_usd = Some("987654.32".into());
        i.blockers = Some("zz-blocker".into());
        i.next_action = Some("zz-next".into());
        i.artifact_ref = Some("zz-artifact".into());
        i.decision_reason = Some("zz-reason".into());
        i.decision_by = Some("zz-approver".into());
    }
    s
}

/// Fonts and logos are base64 and could hold any short word by chance.
fn visible(html: &str) -> String {
    let re = regex::Regex::new(r"base64,[A-Za-z0-9+/=]+").unwrap();
    re.replace_all(html, "").to_lowercase()
}

const SECRET: &[&str] = &[
    "zz-", "987654", "987,654", "anthropic", "openai", "claude", "codex", "gemini", "grok", "chatgpt", "ai", "בינה", "מודל", "טוקנ", "סוכנ", "אומדן", "1,012", "1012", "10.50", "asia/", "jerusalem", "אזור זמן", "חסום", "חסם", "נמחל", "ויתור", "סיבה",
    "פנימי", "@example",
];

#[test]
fn no_tool_model_account_or_ai_cost_can_reach_the_customer() {
    let (s, c, p, _) = setup();
    let snap = s.build_snapshot(&req(c, p)).unwrap();
    let full = poisoned(&snap);
    assert_eq!(full.ai.as_ref().unwrap().by_tool.len(), 2, "the snapshot does hold the tools");
    let customer = render_html(&full, "summary");
    let seen = visible(&with_fonts(&customer));
    // the css has the words "main", "contain": look for AI as a word there, and for all the others anywhere
    let body = seen.split_once("</style>").unwrap();
    let word = regex::Regex::new(r"(?-u:\b)ai(?-u:\b)").unwrap();
    for w in SECRET {
        let found = if *w == "ai" { word.is_match(body.1) } else { body.1.contains(w) || body.0.contains(w) };
        assert!(!found, "'{w}' is in the customer's version");
    }
    assert!(customer.contains("טופס Contact us, גרסה 2") && customer.contains("New form"), "his own texts are there");
    // the same words are in the internal one, so the test does look for the right thing; an account is in neither
    let internal = visible(&render_html(&full, "full"));
    for w in ["zz-tool-a", "zz-tool-b", "zz-model-9", "zz-reason", "zz-blocker", "zz-note", "anthropic", "openai", "1,012.50"] {
        assert!(internal.contains(w), "{w}");
    }
    assert!(!internal.contains("zz-account") && !internal.contains("@example"));

    // what is stored and what the screen gets for the customer's row
    s.issue_report(&req(c, p), "owner", None).unwrap();
    let rows = s.list_reports(Some(c)).unwrap();
    let row = rows.iter().find(|r| r.for_customer()).unwrap();
    let stored = serde_json::to_string(&s.report_snapshot(row.id).unwrap()).unwrap();
    let to_screen = serde_json::to_string(row).unwrap();
    let draft = serde_json::to_string(&s.share_draft(row.id).unwrap()).unwrap();
    for (what, text) in [("snapshot", stored), ("row", to_screen), ("share draft", draft), ("html", s.report_html(row.id).unwrap().0)] {
        let text = visible(&text);
        for w in SECRET.iter().filter(|w| !["ai", "asia/", "jerusalem", "@example", "סיבה"].contains(w)) {
            assert!(!text.contains(w), "'{w}' is in the {what} of the customer's row");
        }
    }
    let inner = rows.iter().find(|r| r.kind == "full").unwrap();
    assert_eq!((inner.for_customer(), inner.note.as_deref(), inner.format), (false, Some("zz-note"), 2));
}

#[test]
fn the_internal_report_adds_up_the_ai_work_by_tool() {
    let (s, c, p, _) = setup();
    let html = render_html(&s.build_snapshot(&req(c, p)).unwrap(), "full");
    assert!(html.contains("סך הכול על סוכני AI"));
    // 10.5 really charged + 1002 estimated = 1012.5 dollars, 4050 shekels; one request has no price
    for x in ["10.50 $", "1,002.00 $", "1,012.50 $", "42.00 ₪", "4,050.00 ₪", "4,002,000"] {
        assert!(html.contains(&format!("<bdi dir=\"ltr\">{x}</bdi>")), "{x}");
    }
    assert!(html.contains("ולא חיוב") && html.contains("הסכומים לא כוללים <bdi dir=\"ltr\">1</bdi> בקשות שהמחיר שלהן לא ידוע"));
    assert!(html.contains("לא ידוע</td>"), "the second tool: whether something was charged is not known, and not 0");
    // the mark is on the first page and in the margin of every page
    assert!(html.contains(&format!("@top-center {{ content: \"{INTERNAL_MARK}\"")) && html.contains(&format!("<div class=\"mark\">{INTERNAL_MARK}</div>")));

    // without a rate the shekels are not known, and no work is said as no work
    let mut snap = s.build_snapshot(&req(c, p)).unwrap();
    for r in snap.ai.as_mut().unwrap().by_tool.iter_mut() {
        r.api_ils = None;
        r.estimate_ils = None;
    }
    assert!(render_html(&snap, "full").contains("בשקלים: לא ידוע"));
    snap.ai = Some(Default::default());
    assert!(render_html(&snap, "full").contains("לא נמצאה עבודת AI"));
    snap.ai = None;
    assert!(render_html(&snap, "full").contains("עבודת ה־AI לא נספרה"));
}

#[test]
fn the_customer_sees_tasks_hours_and_a_total_and_each_part_can_be_hidden() {
    let (s, c, p, _) = setup();
    s.set_branding(&geeknet_core::brand::Branding { terms: Some("תשלום תוך 30 יום".into()), ..Default::default() }, "owner").unwrap();
    let html = |f: &dyn Fn(&mut ReportRequest)| {
        let mut r = req(c, p);
        f(&mut r);
        render_html(&s.build_snapshot(&r).unwrap(), "summary")
    };
    let all = html(&|_| ());
    for x in ["סיכום עבודה", "לקוח &lt;b&gt;לדוגמה&lt;/b&gt;", "<td>בוצע</td>", "<td>בביצוע</td>", ">03/12/2026<", ">4:00<", ">2,500.00 ₪<", "סך הכול לתשלום", "יתרה בבנק השעות: <bdi", "תשלום תוך 30 יום", "אינו חשבונית מס"] {
        assert!(all.contains(x), "{x}");
    }
    assert!(all.contains("New form"));
    assert!(!html(&|r| r.customer.hours_per_task = false).contains("<th style=\"width:20mm\">שעות"));
    assert!(!html(&|r| r.customer.dates = false).contains("03/12/2026"));
    assert!(!html(&|r| r.customer.outcome = false).contains("New form"));
    assert!(!html(&|r| r.customer.amounts = false).contains('₪'));
    assert!(!html(&|r| r.customer.bank_balance = false).contains("בבנק השעות"));
    assert!(!html(&|r| r.customer.terms = false).contains("30 יום"));

    // a total typed by hand replaces the computed one and the amounts of the lines
    let typed = |amount: &str, currency: &str| Some(ManualTotal { amount: amount.into(), currency: currency.into() });
    let by_hand = html(&|r| r.manual_total = typed("900", "USD"));
    assert!(by_hand.contains(">900.00 $<") && !by_hand.contains("2,500.00"));
    for (a, cur) in [("-1", "ILS"), ("abc", "ILS"), ("1.234", "ILS"), ("5", "<b>")] {
        assert!(s.build_snapshot(&ReportRequest { manual_total: typed(a, cur), ..req(c, p) }).is_err(), "{a} {cur}");
    }
}

#[test]
fn a_total_that_would_be_too_small_is_not_shown_and_the_reason_is_given() {
    let (mut s, c, p, _) = setup();
    let ok = customer_check(&s.build_snapshot(&req(c, p)).unwrap());
    assert_eq!((ok.total.as_deref(), ok.currency.as_deref(), ok.total_missing.len(), ok.ai_words.len()), (Some("2500"), Some("ILS"), 0, 0));
    let w = s.add_work_item(&WorkItem { project_id: p, kind: "fix".into(), title: "חיבור Claude לאתר".into(), weight: "1".into(), ..Default::default() }, "owner").unwrap();
    let e = s.add_manual_time(p, Some(w), "owner", "2026-12-05", 30, None).unwrap();
    s.approve_time_entry(e, "owner").unwrap();
    let snap = s.build_snapshot(&req(c, p)).unwrap();
    assert!(!render_html(&snap, "summary").contains("סך הכול לתשלום"));
    let k = customer_check(&snap);
    assert_eq!((k.total, k.total_missing, k.undecided_minutes), (None, vec!["undecided"], 30));
    assert_eq!(k.ai_words, ["חיבור Claude לאתר"], "a tool that he wrote himself in a title is pointed out");
}

#[test]
fn everything_that_reads_from_left_to_right_is_isolated() {
    let (s, c, p, _) = setup();
    let snap = s.build_snapshot(&req(c, p)).unwrap();
    let re = |x: &str| regex::Regex::new(x).unwrap();
    let (iso_date, isolated, number) = (re(r"\d{4}-\d{2}-\d{2}"), re(r"<bdi[^>]*>[^<]*</bdi>|<[^>]*>"), re(r"\d[:/.]\d"));
    for kind in ["summary", "full"] {
        let html = render_html(&snap, kind);
        let body = html.split_once("</style>").unwrap().1;
        assert!(html.contains("<html lang=\"he\" dir=\"rtl\">") && !body.contains("<script"));
        assert!(body.contains("<bdi dir=\"ltr\">01/12/2026</bdi> עד <bdi dir=\"ltr\">31/12/2026</bdi>"), "{kind}");
        assert!(body.contains("<bdi>אתר Example Site (שלב ב)</bdi>") && body.contains("<bdi>טופס Contact us, גרסה 2</bdi>"), "{kind}");
        assert!(!iso_date.is_match(&visible(body)), "{kind}: no date like 2026-12-01");
        // no number, amount or hour outside an isolate
        let bare = isolated.replace_all(body, " ").into_owned();
        assert!(!bare.contains('₪') && !bare.contains('$'), "{kind}");
        assert!(!number.is_match(&bare), "{kind}: {bare}");
    }
}

#[test]
fn fonts_are_added_when_shown_and_arabic_only_when_needed() {
    let (s, c, p, _) = setup();
    let html = render_html(&s.build_snapshot(&req(c, p)).unwrap(), "summary");
    assert!(html.len() < 120_000, "not stored: {}", html.len());
    let ready = with_fonts(&html);
    assert_eq!((ready.matches("@font-face").count(), ready.contains("font-family:\"Noto Sans Arabic\"")), (2, false));
    assert!(ready.len() < 200_000, "{}", ready.len());
    let arabic = with_fonts(&html.replace("דף נחיתה", "صفحة الهبوط"));
    assert_eq!(arabic.matches("@font-face").count(), 3);
    assert_eq!(with_fonts("<html>old</html>"), "<html>old</html>");
}

#[test]
fn a_report_keeps_the_places_of_its_logos() {
    let (s, c, p, _) = setup();
    let mut r = req(c, p);
    let place = LogoPlacement { width: 40.0, x: 60.0, rotation: -12.0, ..LogoPlacement::auto((560, 132)) };
    r.logos = Some(LogoPair { business: Some(place), client: None });
    s.issue_report(&r, "owner", None).unwrap();
    let row = &s.list_reports(Some(c)).unwrap()[0];
    let snap = s.report_snapshot(row.id).unwrap();
    assert_eq!(snap.logo_places.business, Some(place));
    let html = s.report_html(row.id).unwrap().0;
    assert!(html.contains("right:40.000mm") && html.contains("transform:rotate(-12.0deg)"));
    // for this report only
    assert!(!s.report_logos(c).unwrap().business.unwrap().saved);
    let next = s.build_snapshot(&req(c, p)).unwrap();
    assert_eq!(next.logo_places.business, Some(LogoPlacement::auto((560, 132))));
    // hostile numbers are pulled back into the strip
    r.logos = Some(LogoPair { business: Some(LogoPlacement { width: 1e9, x: -1e9, zoom: 0.0, ..place }), client: None });
    let b = s.build_snapshot(&r).unwrap().logo_places.business.unwrap();
    assert!(b.width <= 178.0 && b.x > 0.0 && b.zoom >= 0.25);
}

#[test]
fn a_corrected_version_keeps_the_note_and_the_choices_from_either_row() {
    let (s, c, p, _) = setup();
    s.issue_report(&req(c, p), "owner", None).unwrap();
    let customer = s.list_reports(Some(c)).unwrap().into_iter().find(|r| r.for_customer()).unwrap();
    assert_eq!(s.check_issued_report(customer.id).unwrap().state, "match");
    assert_eq!(s.reissue_report(customer.id, "owner", Default::default()).unwrap().1, 2);
    let full = s.list_reports(Some(c)).unwrap().into_iter().find(|r| r.version == 2 && r.kind == "full").unwrap();
    assert_eq!(full.note.as_deref(), Some("zz-note"));
    let snap = s.report_snapshot(full.id).unwrap();
    assert!(snap.request.show_internal_cost && snap.ai.is_some() && snap.request.customer == everything());
}

#[test]
fn the_choices_for_the_customer_are_remembered() {
    let s = Store::open_in_memory().unwrap();
    assert_eq!(s.customer_options().unwrap(), CustomerOptions::default());
    s.set_customer_options(&everything()).unwrap();
    assert_eq!(s.customer_options().unwrap(), everything());
}

/// A PNG of this size with invented data in it.
fn png(w: u32, h: u32, fill: &[u8]) -> String {
    use base64::Engine;
    let chunk = |kind: &[u8], body: &[u8]| [&(body.len() as u32).to_be_bytes()[..], kind, body, b"crc."].concat();
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
    let bytes = [&b"\x89PNG\r\n\x1a\n"[..], &chunk(b"IHDR", &head), &chunk(b"tEXt", b"zz-camera"), &chunk(b"IDAT", fill), &chunk(b"IEND", b"")].concat();
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}
fn pixels(data_url: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(data_url.split_once(',').unwrap().1).unwrap()
}
fn holds(data_url: &str, what: &[u8]) -> bool {
    pixels(data_url).windows(what.len()).any(|w| w == what)
}

#[test]
fn a_cut_logo_goes_out_without_its_hidden_parts() {
    use geeknet_core::logoplace::{Crop, LogoCuts};
    let (s, c, p, _) = setup();
    s.set_client_logo(c, Some(&png(400, 200, b"zz-whole-picture"))).unwrap();
    let place = LogoPlacement { crop: Crop { x: 0.0, y: 0.0, w: 0.5, h: 1.0 }, width: 20.0, x: 20.0, ..LogoPlacement::auto((400, 200)) };
    s.save_logo_places(c, &LogoPair { business: None, client: Some(place) }, "owner").unwrap();
    // without the cut picture there is no report, but the hours can be checked
    assert!(s.build_snapshot(&req(c, p)).is_err() && s.preview_report(&req(c, p), "summary").is_err() && s.issue_report(&req(c, p), "owner", None).is_err());
    assert_eq!(s.check_new_report(&req(c, p)).unwrap().state, "match");
    assert!(s.build_snapshot(&ReportRequest { include_client_logo: false, ..req(c, p) }).is_ok());
    let r = ReportRequest { logo_cuts: LogoCuts { business: None, client: Some(png(200, 200, b"zz-seen")) }, ..req(c, p) };
    s.issue_report(&r, "owner", None).unwrap();
    // a corrected version uses the same pictures, also after the logo was replaced
    s.set_client_logo(c, Some(&png(300, 300, b"zz-another"))).unwrap();
    let id = s.list_reports(Some(c)).unwrap()[0].id;
    s.reissue_report(id, "owner", Default::default()).unwrap();
    let rows = s.list_reports(Some(c)).unwrap();
    assert_eq!(rows.len(), 4);
    let pictures = regex::Regex::new("data:image/png;base64,[A-Za-z0-9+/=]+").unwrap();
    for row in rows {
        let snap = s.report_snapshot(row.id).unwrap();
        let logo = snap.client_logo.as_deref().unwrap();
        assert!(holds(logo, b"zz-seen") && !holds(logo, b"zz-camera"));
        assert_eq!(snap.logo_places.client.unwrap().crop, Crop::default());
        let all = serde_json::to_string(&snap).unwrap() + &s.report_html(row.id).unwrap().0;
        let found: Vec<_> = pictures.find_iter(&all).map(|m| m.as_str()).collect();
        assert_eq!(found.len(), 4, "two logos, in the snapshot and in the html");
        assert!(found.iter().all(|d| !holds(d, b"zz-whole") && !holds(d, b"zz-camera") && !holds(d, b"zz-another")));
    }
    assert!(holds(&s.report_logos(c).unwrap().client.unwrap().data_url, b"zz-another"), "the picture he uploaded stays for the editor");
}

#[test]
fn one_preview_gives_the_document_and_everything_to_look_at() {
    let (s, c, p, _) = setup();
    let full = s.preview_report(&req(c, p), "full").unwrap();
    assert!(full.html.contains("טיוטה") && full.html.contains("1,012.50 $") && full.html.contains("@font-face"));
    assert_eq!((full.hours.unwrap().state.as_str(), full.customer.total.as_deref()), ("match", Some("2500")));
    let customer = s.preview_report(&req(c, p), "summary").unwrap();
    assert_eq!(customer.html, with_fonts(&render_html(&Snapshot { number: "טיוטה".into(), ..s.build_snapshot(&req(c, p)).unwrap() }, "summary")));
    assert_eq!(customer.customer, full.customer);
    // a draft has no version, and a sum that waits for a decision says so
    assert!(!full.html.contains("גרסה 0") && !customer.html.contains("גרסה 0") && !full.html.contains("ממתינות להחלטת חיוב"));
    let mut snap = s.build_snapshot(&req(c, p)).unwrap();
    snap.totals.overage_undecided_minutes = 90;
    assert!(render_html(&snap, "full").contains("לא כולל <bdi dir=\"ltr\">1:30</bdi> שעות שממתינות להחלטת חיוב"));
}
