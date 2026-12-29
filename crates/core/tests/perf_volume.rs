//! Speed with the volume of a year of work: ~200,000 requests, 5,000 conversations, 60 hour banks.
//! Not part of the normal run (it builds a file of a few hundred MB). By hand:
//! `cargo test -p geeknet-core --release --test perf_volume -- --ignored --nocapture`
//! PERF_DB=<path> keeps the file and uses it again.
use chrono::{Duration, SecondsFormat, Utc};
use geeknet_core::biz::Contract;
use geeknet_core::projectsum::ProjectScope;
use geeknet_core::report::ReportRequest;
use geeknet_core::restore;
use geeknet_core::signin::{SavedReset, SavedResets, SignIn};
use geeknet_core::store::{Filter, Store};
use geeknet_core::subs::ConversationQuery;
use rusqlite::{params, Connection};
use std::path::{Path, PathBuf};
use std::time::Instant;

const REQUESTS: i64 = 200_000;
/// `PERF_SESSIONS=20000` builds more conversations over the same requests.
fn sessions() -> i64 {
    std::env::var("PERF_SESSIONS").ok().and_then(|v| v.parse().ok()).unwrap_or(5_000)
}

/// Requests over 180 days, more of them in the last month; four makers, six accounts.
fn build(path: &Path) {
    let all = sessions();
    let mut s = Store::open(path).unwrap();
    s.seed_prices().unwrap();
    let now = Utc::now();
    let at = |mins: i64| (now - Duration::minutes(mins)).to_rfc3339();
    let mut c = Connection::open(path).unwrap();
    let tx = c.transaction().unwrap();
    let accounts = [("anthropic", "acc-a1"), ("anthropic", "acc-a2"), ("anthropic", "acc-a3"), ("openai", "acc-o1"), ("openai", "acc-o2"), ("google", "acc-g1"), ("xai", "")];
    let models = ["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5"];
    {
        let mut rq = tx
            .prepare("INSERT INTO requests(id,provider,provider_request_id,channel,machine,account_id,project,session_id,model_reported,status,input_total,cache_read,cache_write,output_total,cost_amount,cost_currency,cost_state,cost_source,match_certainty,first_seen_at,last_seen_at) VALUES(?1,?2,?3,?4,'WIN11',?5,?6,?7,?8,'ok',?9,?10,0,?11,?12,'USD','estimate','price_catalog','exact',?13,?13)")
            .unwrap();
        let mut ob = tx.prepare("INSERT INTO observations(source,source_event_id,request_id,payload,received_at) VALUES('claude_transcript',?1,?2,?3,?4)").unwrap();
        let payload = format!("{{\"usage\":{{\"input_total\":1000}},\"pad\":\"{}\"}}", "x".repeat(600));
        for i in 0..REQUESTS {
            let sess = i * all / REQUESTS; // requests of one conversation are close in time
            let (p, acc) = accounts[(sess % 7) as usize];
            // the last 40% of the rows fall in the last 30 days
            let back = if i > REQUESTS * 6 / 10 { (REQUESTS - i) * 43_200 / (REQUESTS * 4 / 10) } else { 43_200 + (REQUESTS * 6 / 10 - i) * 216_000 / (REQUESTS * 6 / 10) };
            let t = at(back);
            let known = i % 23 != 0;
            rq.execute(params![
                format!("req-{i:08}"), p, format!("msg_{i:020}"), if i % 11 == 0 { "api" } else { "cli" }, Some(acc).filter(|a| !a.is_empty()), format!("project-{}", sess % 40), format!("sess-{sess:06}"),
                models[(i % 3) as usize], known.then_some(1000 + i % 90_000), known.then_some(500i64), known.then_some(i % 4000), known.then(|| format!("0.{:04}", i % 9999)), t
            ])
            .unwrap();
            ob.execute(params![format!("ev-{i}"), format!("req-{i:08}"), payload, t]).unwrap();
        }
        // four of five conversations reported their quota, each with a few readings of two windows
        let mut sn = tx.prepare("INSERT INTO plan_limit_snapshots(provider,session_id,window,used_percentage,resets_at,observed_at,source) VALUES(?1,?2,?3,?4,?5,?6,'claude_statusline')").unwrap();
        let mut me = tx.prepare("INSERT INTO session_meta(session_id,session_name,model,source,first_seen_at,last_seen_at) VALUES(?1,?2,'m','claude_statusline',?3,?3)").unwrap();
        for sess in 0..all {
            let (p, _) = accounts[(sess % 7) as usize];
            let t = at((all - sess) * 250_000 / all);
            me.execute(params![format!("sess-{sess:06}"), format!("Conversation {sess}"), t]).unwrap();
            if sess % 5 != 0 {
                for k in 0..4 {
                    for w in ["five_hour", "seven_day"] {
                        sn.execute(params![p, format!("sess-{sess:06}"), w, (k * 10) as f64, (now + Duration::hours(3)).to_rfc3339(), at((all - sess) * 250_000 / all + 10 - k)]).unwrap();
                    }
                }
            }
        }
        for (_, a) in accounts.iter().filter(|a| !a.1.is_empty()) {
            tx.execute("INSERT INTO account_labels(account_id,email,last_seen_at) VALUES(?1,?2,?3)", params![a, format!("{a}@example.com"), at(1)]).unwrap();
        }
    }
    tx.commit().unwrap();
    drop(c);
    // 30 clients, 60 banks, 3,000 approved time entries
    for cl in 0..30 {
        let id = s.add_client(&format!("Client {cl}"), "client", None, None).unwrap();
        let p = s.add_project(id, "Project", "retainer").unwrap();
        for b in 0..2 {
            s.add_contract(&Contract { client_id: id, name: format!("Bank {b}"), period_start: format!("2026-0{}-01", 1 + b), alert_percent: Some(80), ..Default::default() }, 12_000, "owner").unwrap();
        }
        for e in 0..100 {
            let t = s.add_manual_time(p, None, "owner", &format!("2026-{:02}-{:02}", 2 + e / 28 % 11, 1 + e % 28), 60 + cl * 2, Some("work")).unwrap();
            s.approve_time_entry(t, "owner").unwrap();
        }
    }
    let who = |p: &str, a: &str| SignIn { provider: p.into(), account_id: Some(a.into()), email: Some(format!("{a}@example.com")), plan: Some("max".into()), seen_at: Utc::now(), resets: Some(SavedResets { available: 1, items: vec![SavedReset { id: "c".into(), expires_at: None }] }), month_tokens: None };
    s.set_sign_ins("anthropic", &[who("anthropic", "acc-a1")]).unwrap();
    s.set_sign_ins("openai", &[who("openai", "acc-o1")]).unwrap();
    s.sync_conversations().unwrap();
}

fn day_of(days_ago: i64) -> String {
    (Utc::now() - Duration::days(days_ago)).format("%Y-%m-%d").to_string()
}

/// Warm once, then five runs: the middle and the worst, in ms.
fn time<T>(name: &str, mut f: impl FnMut() -> T) -> f64 {
    f();
    let mut v: Vec<f64> = (0..5).map(|_| { let t = Instant::now(); std::hint::black_box(f()); t.elapsed().as_secs_f64() * 1000.0 }).collect();
    v.sort_by(f64::total_cmp);
    println!("{name:<46} median {:>9.1} ms   worst {:>9.1} ms", v[2], v[4]);
    v[2]
}

fn plan(c: &Connection, name: &str, sql: &str) {
    let mut st = c.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let n = st.parameter_count();
    let rows: Vec<String> = st.query_map(rusqlite::params_from_iter((0..n).map(|_| "x")), |r| r.get::<_, String>(3)).unwrap().map(Result::unwrap).collect();
    println!("PLAN {name}: {}", rows.join(" | "));
}

#[test]
#[ignore = "builds a database of a few hundred MB; run by hand"]
fn a_year_of_work() {
    let tmp = tempfile::tempdir().unwrap();
    let path = std::env::var_os("PERF_DB").map(PathBuf::from).unwrap_or_else(|| tmp.path().join("cashier.sqlite"));
    if !path.exists() {
        let t = Instant::now();
        build(&path);
        println!("built in {:.1} s", t.elapsed().as_secs_f64());
    }
    println!("file {:.0} MB", std::fs::metadata(&path).unwrap().len() as f64 / 1e6);
    let s = Store::open(&path).unwrap();
    let now = Utc::now();
    time("plan_usage", || s.plan_usage(now).unwrap());
    // what the main screen reads again on every "data changed" (at most once a second) and every 30 s, beside plan_usage
    let newest = Filter { limit: Some(200), per_session: Some(10), ..Default::default() };
    time("list_requests (main screen, existing)", || s.list_requests(&newest).unwrap());
    time("list_conversations (500, existing)", || s.list_conversations(&ConversationQuery { limit: Some(500), ..Default::default() }).unwrap());
    time("offers_state", || s.offers_state(now).unwrap());
    // the filters of the conversations list and the project summary: half of the 40 folders are mapped
    let own = s.add_client("Own", "internal", None, None).unwrap();
    let projects: Vec<i64> = (0..20).map(|i| s.add_project(own, &format!("P{i}"), "internal").unwrap()).collect();
    for (i, p) in projects.iter().enumerate() {
        s.map_project(*p, "folder", &format!("project-{i}"), "owner").unwrap();
    }
    let page = |q: ConversationQuery| s.list_conversations(&ConversationQuery { limit: Some(25), ..q }).unwrap().1;
    time("list_conversations, first after a change", || { s.set_setting("perf", "1").unwrap(); page(Default::default()) });
    time("list_conversations, no filter", || page(Default::default()));
    println!("  {} of the project", page(ConversationQuery { project_ids: projects[..3].to_vec(), ..Default::default() }));
    time("list_conversations, 3 projects", || page(ConversationQuery { project_ids: projects[..3].to_vec(), ..Default::default() }));
    // with many choices by hand
    let far = s.list_conversations(&ConversationQuery { project_ids: vec![0], limit: Some(500), ..Default::default() }).unwrap().0;
    s.choose_project_conversations(&projects[..1], &far.into_iter().map(|c| c.id).collect::<Vec<_>>(), true, "owner").unwrap();
    time("list_conversations, 3 projects, 500 by hand", || page(ConversationQuery { project_ids: projects[..3].to_vec(), ..Default::default() }));
    time("list_requests, 3 projects, 500 by hand", || s.list_requests(&Filter { project_ids: projects[..3].to_vec(), ..newest.clone() }).unwrap());
    s.save_project_rules(projects[0], &Default::default(), "owner").unwrap();
    time("list_conversations, account + dates", || page(ConversationQuery { accounts: vec!["a@b.c".into(), "".into()], from: Some(day_of(20)), to: Some(day_of(10)), ..Default::default() }));
    time("list_conversations, search", || page(ConversationQuery { q: Some("conversation 19".into()), ..Default::default() }));
    time("conversation_filters", || s.conversation_filters().unwrap());
    time("list_requests, 3 projects", || s.list_requests(&Filter { project_ids: projects[..3].to_vec(), ..newest.clone() }).unwrap());
    let scope = ProjectScope { project_ids: projects[..3].to_vec(), ..Default::default() };
    time("project_costs, 3 projects, everything", || s.project_costs(&scope).unwrap());
    let ids: Vec<String> = s.list_conversations(&ConversationQuery { limit: Some(200), ..Default::default() }).unwrap().0.into_iter().map(|c| c.id).collect();
    assert_eq!(ids.len(), 200);
    time("list_conversations (page of 200)", || s.list_conversations(&ConversationQuery { limit: Some(200), ..Default::default() }).unwrap());
    time("conversation_sum (200)", || s.conversation_sum(&ids).unwrap());
    for x in s.saved_sums().unwrap() {
        s.delete_sum(&x.id).unwrap();
    }
    time("save_sum (200)", || { let x = s.save_sum(None, "x", &ids).unwrap(); s.delete_sum(&x.id).unwrap() });
    for i in 0..100 {
        s.save_sum(None, &format!("sum {i}"), &ids).unwrap();
    }
    time("saved_sums (100 of 200)", || s.saved_sums().unwrap());
    time("save_sum over 99 others", || { let l = s.saved_sums().unwrap(); s.save_sum(Some(&l[0].id), "y", &ids).unwrap() });
    time("scan_bank_alerts (60 banks, 3000 entries)", || s.scan_bank_alerts().unwrap());
    time("sync_conversations (existing, same tick)", || s.sync_conversations().unwrap());
    let req = ReportRequest { client_id: 1, project_id: None, period_start: "2026-01-01".into(), period_end: "2026-12-31".into(), ai_exposure: "none".into(), ..Default::default() };
    time("check_new_report (a year, 100 entries)", || s.check_new_report(&req).unwrap());
    let day = (now - Duration::hours(24)).to_rfc3339_opts(SecondsFormat::Secs, false);
    time("summary of a day (existing)", || s.summary(&day).unwrap());
    let c = Connection::open(&path).unwrap();
    plan(&c, "account since", "SELECT SUM(input_total) FROM requests WHERE demo=0 AND account_id=?1 AND first_seen_at>=?2");
    plan(&c, "account_sum", "SELECT cost_amount FROM requests WHERE status IS NOT 'observed' AND demo=0 AND first_seen_at>=?1 AND account_id=?2");
    plan(&c, "conversation_sum", "SELECT cost_amount FROM requests WHERE status IS NOT 'observed' AND session_id=?1 AND provider IS ?2");
    plan(&c, "bank alert row", "SELECT id, evidence FROM alerts WHERE rule=?1 LIMIT 1");
    plan(&c, "bank purchases", "SELECT COALESCE(MAX(id),0) FROM bank_ledger WHERE contract_id=?1 AND time_entry_id IS NULL AND minutes>0");
    plan(&c, "provider used", "SELECT EXISTS(SELECT 1 FROM requests WHERE provider=?1 AND demo=0 AND first_seen_at>=?2) OR EXISTS(SELECT 1 FROM plan_limit_snapshots WHERE provider=?1 AND observed_at>=?2)");
}

/// One report over the whole volume: half of the 40 folders belong to one client, with 100 tasks.
#[test]
#[ignore = "builds a database of a few hundred MB; run by hand"]
fn a_report_over_a_year_of_work() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("cashier.sqlite");
    match std::env::var_os("PERF_DB").map(PathBuf::from).filter(|p| p.exists()) {
        Some(p) => { Store::open(&p).unwrap().backup_to(&path).unwrap(); }
        None => build(&path),
    }
    let s = Store::open(&path).unwrap();
    let client = s.add_client("Own", "client", None, None).unwrap();
    let projects: Vec<i64> = (0..20).map(|i| s.add_project(client, &format!("P{i}"), "adhoc").unwrap()).collect();
    for (i, p) in projects.iter().enumerate() {
        s.map_project(*p, "folder", &format!("project-{i}"), "owner").unwrap();
    }
    let ids: Vec<String> = s.list_conversations(&ConversationQuery { limit: Some(500), ..Default::default() }).unwrap().0.into_iter().map(|c| c.id).collect();
    for (i, id) in ids.iter().enumerate() {
        let p = projects[i % projects.len()];
        let w = geeknet_core::biz::WorkItem { project_id: p, kind: "development".into(), title: format!("Task {i}"), weight: "1".into(), ..Default::default() };
        if i < 100 {
            let w = s.add_work_item(&w, "owner").unwrap();
            s.assign_conversation(id, Some(p), Some(w), "owner").unwrap();
        }
    }
    let req = ReportRequest { client_id: client, project_id: None, period_start: day_of(200), period_end: day_of(0), ai_exposure: "detailed".into(), show_internal_cost: true, ..Default::default() };
    let snap = s.build_snapshot(&req).unwrap();
    println!("tasks {}, requests {:?}", snap.items.len(), snap.ai.as_ref().and_then(|a| a.total.as_ref()).map(|t| t.sum.requests));
    time("build_snapshot, 20 projects, 100 tasks", || s.build_snapshot(&req).unwrap());
    time("check_new_report", || s.check_new_report(&req).unwrap());
    let one = ReportRequest { project_id: Some(projects[0]), ..req };
    time("build_snapshot, one project", || s.build_snapshot(&one).unwrap());
}

/// The start of the app with a restore waiting: what the person waits for with no window on screen.
#[test]
#[ignore = "builds a database of a few hundred MB; run by hand"]
fn start_with_a_waiting_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let live = tmp.path().join("cashier.sqlite");
    match std::env::var_os("PERF_DB").map(PathBuf::from).filter(|p| p.exists()) {
        Some(p) => { Store::open(&p).unwrap().backup_to(&live).unwrap(); }
        None => build(&live),
    }
    std::fs::create_dir_all(tmp.path().join("backups")).unwrap();
    Store::open(&live).unwrap().backup_to(&tmp.path().join("backups/b.sqlite")).unwrap();
    let mb = std::fs::metadata(&live).unwrap().len() as f64 / 1e6;
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    for i in 0..3 {
        let t = Instant::now();
        restore::check_backup(tmp.path(), "b.sqlite").unwrap();
        let check = ms(t);
        let t = Instant::now();
        restore::stage(tmp.path(), "b.sqlite").unwrap();
        let stage = ms(t);
        let t = Instant::now();
        let r = restore::apply_pending(tmp.path(), std::time::Duration::from_secs(15)).unwrap();
        assert!(r.ok, "{r:?}");
        println!("restore {i}: {mb:.0} MB, check {check:.0} ms, stage {stage:.0} ms, start {:.0} ms", ms(t));
    }
    let used: u64 = std::fs::read_dir(tmp.path().join("backups")).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum();
    println!("backups folder after 3 restores: {:.0} MB", used as f64 / 1e6);
}
