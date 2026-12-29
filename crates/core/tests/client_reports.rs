//! Client reports must add up: worked = deducted + overage + non-billable + not covered by a bank,
//! a billing decision is used once over all months, and the bank table follows the work date.
use geeknet_core::biz::{Contract, WorkItem};
use geeknet_core::report::{render_html, ReportRequest, Snapshot};
use geeknet_core::store::Store;
use rusqlite::Connection;
use serde_json::Value;

struct Db {
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
    s: Store,
    client: i64,
    project: i64,
}

fn db() -> Db {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.sqlite");
    let s = Store::open(&path).unwrap();
    let client = s.add_client("C", "client", None, None).unwrap();
    let project = s.add_project(client, "P", "retainer").unwrap();
    Db { _dir: dir, path, s, client, project }
}

impl Db {
    fn bank(&self, project: Option<i64>, minutes: i64, rate: Option<&str>, currency: &str) -> i64 {
        self.bank_from(project, minutes, rate, currency, "2026-01-01")
    }
    fn bank_from(&self, project: Option<i64>, minutes: i64, rate: Option<&str>, currency: &str, start: &str) -> i64 {
        let c = Contract {
            client_id: self.client,
            project_id: project,
            name: format!("bank {start} {project:?}"),
            period_start: start.into(),
            hourly_rate: rate.map(Into::into),
            rate_currency: rate.map(|_| currency.into()),
            ..Default::default()
        };
        self.s.add_contract(&c, minutes, "owner").unwrap()
    }
    fn item(&self, project: i64) -> i64 {
        let w = WorkItem { project_id: project, kind: "change".into(), title: "x".into(), weight: "1".into(), received_at: Some("2026-01-01".into()), ..Default::default() };
        self.s.add_work_item(&w, "owner").unwrap()
    }
    fn approve(&mut self, project: i64, item: Option<i64>, day: &str, minutes: i64) -> i64 {
        let e = self.s.add_manual_time(project, item, "owner", day, minutes, None).unwrap();
        self.s.approve_time_entry(e, "owner").unwrap();
        e
    }
    fn report(&self, project: Option<i64>, from: &str, to: &str) -> Snapshot {
        let r = ReportRequest { client_id: self.client, project_id: project, period_start: from.into(), period_end: to.into(), ai_exposure: "none".into(), ..Default::default() };
        self.s.build_snapshot(&r).unwrap()
    }
    fn month(&self, project: Option<i64>, m: u32) -> Snapshot {
        let last = if [1, 3, 5, 7, 8, 10, 12].contains(&m) { 31 } else { 30 };
        self.report(project, &format!("2026-{m:02}-01"), &format!("2026-{m:02}-{last}"))
    }
    fn sql(&self, q: &str) {
        Connection::open(&self.path).unwrap().execute(q, []).unwrap();
    }
}

/// Read a total by name (new fields are read through JSON, as the snapshot is stored).
fn total(s: &Snapshot, k: &str) -> i64 {
    let v: Value = serde_json::to_value(&s.totals).unwrap();
    v[k].as_i64().unwrap_or_else(|| panic!("no total '{k}' in {v}"))
}

fn assert_adds_up(s: &Snapshot) {
    let sum = |ks: &[&str]| ks.iter().map(|k| total(s, k)).sum::<i64>();
    assert_eq!(total(s, "worked_minutes"), sum(&["deducted_minutes", "overage_minutes", "non_billable_minutes", "uncovered_minutes"]), "{:?}", s.totals);
    assert_eq!(total(s, "overage_minutes"), sum(&["overage_billed_minutes", "overage_waived_minutes", "overage_undecided_minutes"]), "{:?}", s.totals);
    assert_eq!(s.items.iter().map(|i| i.worked_minutes).sum::<i64>(), s.totals.worked_minutes, "lines add up to the total");
}

/// (billed, waived, undecided) of a month
fn split(d: &Db, m: u32) -> (i64, i64, i64) {
    let s = d.month(Some(d.project), m);
    (s.totals.overage_billed_minutes, s.totals.overage_waived_minutes, s.totals.overage_undecided_minutes)
}

// ------------------------------------------------------------------ H2

#[test]
fn time_without_a_work_item_is_in_the_report() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 120, Some("250"), "ILS");
    d.approve(p, None, "2026-12-10", 300);
    let draft = d.s.add_manual_time(p, None, "owner", "2026-12-11", 30, None).unwrap();
    let r = d.month(Some(p), 12);
    let t = &r.totals;
    assert_eq!((t.worked_minutes, t.deducted_minutes, t.overage_minutes, t.pending_minutes), (300, 120, 180, 30));
    assert_eq!(t.overage_undecided_minutes, 180, "nobody decided on it: visible as undecided");
    assert_eq!(r.bank.as_ref().unwrap().used_minutes, 120);
    assert_adds_up(&r);
    // the customer reads it in his own words
    for (kind, line) in [("summary", "עבודה כללית בפרויקט"), ("full", "עבודה ללא משימה")] {
        assert!(render_html(&r, kind).contains(line), "{kind}");
    }
    assert!(render_html(&r, "full").contains("ממתין להחלטה"));
    d.s.void_time_entry(draft, "owner").unwrap();
    // a client-wide report has one such line per project, with the project's name
    let p2 = d.s.add_project(d.client, "Second <site>", "retainer").unwrap();
    d.approve(p2, None, "2026-12-12", 60);
    let all = d.month(None, 12);
    assert_eq!(all.totals.worked_minutes, 360);
    assert_eq!(all.items.len(), 2);
    assert_adds_up(&all);
    let html = render_html(&all, "full");
    assert!(html.contains("Second &lt;site&gt;") && !html.contains("<site>"), "escaped");
    // no work without a task: no empty line
    assert!(d.month(Some(p), 9).items.is_empty());
}

#[test]
fn hours_of_an_item_requested_after_the_period_are_not_lost() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 600, None, "ILS");
    let w = d.item(p);
    d.sql("UPDATE work_items SET received_at='2026-12-20'");
    d.approve(p, Some(w), "2026-11-10", 60);
    let nov = d.month(Some(p), 11);
    assert_eq!((nov.totals.worked_minutes, nov.totals.deducted_minutes), (60, 60));
    assert_adds_up(&nov);
    assert!(d.month(Some(p), 10).items.is_empty(), "without hours it is still not listed");
}

// ------------------------------------------------------------------ H3

#[test]
fn a_billing_decision_is_used_once_over_all_months() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 0, Some("250"), "ILS");
    let w = d.item(p);
    d.approve(p, Some(w), "2026-10-05", 60);
    d.s.decide_billing(w, "overage_billed", 60, 0, "none", "owner", None).unwrap();
    d.approve(p, Some(w), "2026-11-05", 60);
    assert_eq!(split(&d, 10), (60, 0, 0));
    assert_eq!(split(&d, 11), (0, 0, 60), "no decision was made for November");
    assert_eq!(d.month(Some(p), 11).totals.final_amount.as_deref(), Some("0"));
    let html = render_html(&d.month(Some(p), 11), "full");
    assert!(!html.contains("חריגה לחיוב"), "October's decision is not shown as November's");
    // bill 60 and waive 60 of the 120
    d.s.decide_billing(w, "partial", 60, 60, "none", "owner", Some("gesture")).unwrap();
    assert_eq!((split(&d, 10), split(&d, 11)), ((60, 0, 0), (0, 60, 0)));
    let year = d.report(Some(p), "2026-01-01", "2026-12-31");
    assert_eq!((year.totals.overage_billed_minutes, year.totals.overage_waived_minutes), (60, 60));
    assert_eq!(year.totals.final_amount.as_deref(), Some("250"));
    for m in 9..=12 {
        assert_adds_up(&d.month(Some(p), m));
    }
}

#[test]
fn a_decision_splits_inside_an_entry_and_the_rest_stays_undecided() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 0, Some("60"), "ILS");
    let w = d.item(p);
    // approved out of order: the work date decides, not the approval order
    d.approve(p, Some(w), "2026-11-05", 100);
    d.approve(p, Some(w), "2026-10-05", 50);
    d.s.decide_billing(w, "partial", 70, 40, "none", "owner", Some("gesture")).unwrap();
    assert_eq!(split(&d, 10), (50, 0, 0));
    assert_eq!(split(&d, 11), (20, 40, 40));
}

#[test]
fn late_work_and_a_revised_decision_do_not_move_what_was_already_reported() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 0, Some("250"), "ILS");
    let w = d.item(p);
    d.approve(p, Some(w), "2026-10-05", 60);
    d.s.decide_billing(w, "overage_waived", 0, 60, "none", "owner", Some("gesture")).unwrap();
    // forgotten September work, approved after the decision: October keeps its waiver
    d.approve(p, Some(w), "2026-09-05", 60);
    assert_eq!((split(&d, 9), split(&d, 10)), ((0, 0, 60), (0, 60, 0)));
    // the new decision covers both; October was reported as waived, so September is the billed one
    d.approve(p, Some(w), "2026-11-05", 60);
    d.s.decide_billing(w, "partial", 60, 60, "none", "owner", Some("gesture")).unwrap();
    assert_eq!((split(&d, 9), split(&d, 10), split(&d, 11)), ((60, 0, 0), (0, 60, 0), (0, 0, 60)));
}

#[test]
fn a_corrected_entry_keeps_the_decision_that_covered_it() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 0, Some("250"), "ILS");
    let w = d.item(p);
    let e = d.approve(p, Some(w), "2026-10-05", 60);
    d.s.decide_billing(w, "overage_billed", 60, 0, "none", "owner", None).unwrap();
    d.approve(p, Some(w), "2026-11-05", 60);
    let n = d.s.correct_time_entry(e, 45, "typo", "owner").unwrap();
    d.s.approve_time_entry(n, "owner").unwrap();
    assert_eq!((split(&d, 10), split(&d, 11)), ((45, 0, 0), (0, 0, 60)), "never spills onto work nobody decided about");
    let n2 = d.s.correct_time_entry(n, 90, "typo", "owner").unwrap();
    d.s.approve_time_entry(n2, "owner").unwrap();
    assert_eq!((split(&d, 10), split(&d, 11)), ((60, 0, 30), (0, 0, 60)));
}

// ------------------------------------------------------------------ M8

#[test]
fn bank_table_follows_the_work_date_like_the_hours() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 600, None, "ILS");
    let w = d.item(p);
    d.approve(p, Some(w), "2026-10-31", 120); // approved today, long after October
    d.sql("UPDATE bank_ledger SET at='2026-12-02T10:00:00+00:00' WHERE kind='deduction'");
    let bank = |m| {
        let s = d.month(Some(p), m);
        let b = s.bank.unwrap();
        assert_eq!(b.used_minutes, s.totals.deducted_minutes, "month {m}");
        assert_eq!(b.closing_minutes, b.opening_minutes + b.added_minutes - b.used_minutes + b.adjusted_minutes, "month {m}");
        (b.opening_minutes, b.used_minutes, b.closing_minutes)
    };
    assert_eq!(bank(10), (600, 120, 480));
    assert_eq!(bank(11), (480, 0, 480));
    assert_eq!(bank(12), (480, 0, 480));
}

#[test]
fn bank_additions_use_the_day_in_the_report_timezone() {
    let d = db();
    let p = d.project;
    let k = d.bank(None, 600, None, "ILS");
    d.s.bank_entry(k, "addition", 60, "more hours", "owner").unwrap();
    // 1 November 01:30 in Israel
    d.sql("UPDATE bank_ledger SET at='2026-10-31T23:30:00+00:00' WHERE kind='addition'");
    let added = |m| d.month(Some(p), m).bank.unwrap().added_minutes;
    assert_eq!((added(10), added(11)), (0, 60));
    // the opening hours belong to the first day of the bank, not to the day it was typed in
    let jan = d.month(Some(p), 1).bank.unwrap();
    assert_eq!((jan.opening_minutes, jan.added_minutes, jan.closing_minutes), (0, 600, 600));
}

#[test]
fn a_correction_does_not_count_the_old_deduction() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 600, None, "ILS");
    let e = d.approve(p, None, "2026-10-05", 120);
    let n = d.s.correct_time_entry(e, 90, "typo", "owner").unwrap();
    d.s.approve_time_entry(n, "owner").unwrap();
    let r = d.month(Some(p), 10);
    let b = r.bank.as_ref().unwrap();
    assert_eq!((r.totals.deducted_minutes, b.used_minutes, b.adjusted_minutes, b.closing_minutes), (90, 90, 0, 510));
    assert_adds_up(&r);
}

// ------------------------------------------------------------------ M9

#[test]
fn client_report_uses_the_bank_and_rate_of_each_project() {
    let mut d = db();
    let p = d.project;
    d.bank(Some(p), 0, Some("250"), "ILS");
    let w = d.item(p);
    d.approve(p, Some(w), "2026-12-10", 120);
    d.s.decide_billing(w, "overage_billed", 120, 0, "none", "owner", None).unwrap();
    assert_eq!(d.month(Some(p), 12).totals.final_amount.as_deref(), Some("500"));
    let all = d.month(None, 12);
    assert_eq!(all.totals.final_amount.as_deref(), Some("500"));
    assert!(all.bank.is_some());
    // a second project with its own bank and rate
    let p2 = d.s.add_project(d.client, "P2", "retainer").unwrap();
    d.bank(Some(p2), 30, Some("100"), "ILS");
    let w2 = d.item(p2);
    d.approve(p2, Some(w2), "2026-12-11", 90);
    d.s.decide_billing(w2, "partial", 30, 30, "none", "owner", Some("gesture")).unwrap();
    let all = d.month(None, 12);
    assert_eq!((all.totals.amount_before_waiver.as_deref(), all.totals.waived_amount.as_deref(), all.totals.final_amount.as_deref()), (Some("600"), Some("50"), Some("550")));
    assert_adds_up(&all);
    let v = serde_json::to_value(&all).unwrap();
    let used: i64 = v["banks"].as_array().unwrap().iter().map(|b| b["used_minutes"].as_i64().unwrap()).sum();
    assert_eq!((v["banks"].as_array().unwrap().len(), used), (2, all.totals.deducted_minutes));
    assert_eq!(render_html(&all, "full").matches("<h2>בנק שעות").count(), 2);
}

#[test]
fn a_new_bank_does_not_reprice_overage_of_the_old_one() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 0, Some("100"), "ILS");
    let w = d.item(p);
    d.approve(p, Some(w), "2026-12-01", 60);
    d.bank_from(None, 0, Some("300"), "ILS", "2026-12-10");
    d.approve(p, Some(w), "2026-12-15", 60);
    d.s.decide_billing(w, "overage_billed", 120, 0, "none", "owner", None).unwrap();
    assert_eq!(d.month(Some(p), 12).totals.final_amount.as_deref(), Some("400"));
}

#[test]
fn different_currencies_and_missing_rates_are_said_not_summed() {
    let mut d = db();
    let p = d.project;
    d.bank(Some(p), 0, Some("250"), "ILS");
    let p2 = d.s.add_project(d.client, "P2", "retainer").unwrap();
    let k2 = d.bank(Some(p2), 0, Some("80"), "USD");
    for (pr, day) in [(p, "2026-12-10"), (p2, "2026-12-11")] {
        let w = d.item(pr);
        d.approve(pr, Some(w), day, 60);
        d.s.decide_billing(w, "overage_billed", 60, 0, "none", "owner", None).unwrap();
    }
    let all = d.month(None, 12);
    assert_eq!(all.totals.final_amount, None, "shekels and dollars are not added");
    assert!(render_html(&all, "full").contains("80.00 $"));
    assert!(!render_html(&all, "full").contains("לא הוגדר תעריף"));
    d.s.update_contract_rate(k2, None, None, "owner").unwrap();
    let all = d.month(None, 12);
    assert_eq!((all.totals.final_amount.as_deref(), total(&all, "unpriced_minutes")), (Some("250"), 60));
    assert!(render_html(&all, "full").contains("לא כולל"));
    assert!(!render_html(&all, "summary").contains("לתשלום"), "a sum that leaves hours out never reaches the customer");
}

// ------------------------------------------------------------------ M12

#[test]
fn time_without_billing_and_time_without_a_bank_have_their_own_line() {
    let mut d = db();
    let p = d.project;
    d.bank_from(None, 6000, Some("250"), "ILS", "2026-12-05");
    let w = d.item(p);
    let e = d.s.add_manual_time(p, Some(w), "owner", "2026-12-10", 120, None).unwrap();
    d.s.set_time_entry_billable(e, false, "owner").unwrap();
    d.s.approve_time_entry(e, "owner").unwrap();
    d.approve(p, Some(w), "2026-12-01", 45); // before the bank starts
    d.approve(p, Some(w), "2026-12-11", 60);
    let r = d.month(Some(p), 12);
    assert_eq!((r.totals.worked_minutes, r.totals.deducted_minutes, r.totals.overage_minutes), (225, 60, 0));
    assert_eq!((total(&r, "non_billable_minutes"), total(&r, "uncovered_minutes")), (120, 45));
    assert_adds_up(&r);
    let html = render_html(&r, "full");
    assert!(html.contains("בלי חיוב") && html.contains("לא מכוסות בבנק שעות"));
}

// ------------------------------------------------------------------ stored reports

#[test]
fn a_report_stored_by_an_older_version_still_opens() {
    let mut d = db();
    let p = d.project;
    d.bank(None, 600, None, "ILS");
    let w = d.item(p);
    d.approve(p, Some(w), "2026-12-10", 60);
    let mut v = serde_json::to_value(d.month(Some(p), 12)).unwrap();
    v.as_object_mut().unwrap().remove("banks");
    for k in ["non_billable_minutes", "uncovered_minutes", "unpriced_minutes", "mixed_currency"] {
        v["totals"].as_object_mut().unwrap().remove(k);
    }
    for k in ["no_task", "project", "undecided_minutes", "non_billable_minutes", "uncovered_minutes", "currency"] {
        v["items"][0].as_object_mut().unwrap().remove(k);
    }
    let old: Snapshot = serde_json::from_value(v).unwrap();
    assert_eq!(old.totals.worked_minutes, 60);
    assert!(render_html(&old, "full").contains("<h2>בנק שעות"));
}
