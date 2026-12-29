//! Alerts about a client's hour bank: little is left, or nothing is left.
//!
//! They live in the app's own alerts list. Each level is raised once for a bank, also over
//! restarts: the row in the list is the memory, whether it was marked as handled or not. Buying
//! more hours (an addition, a positive adjustment) starts the count again; the reversal of a
//! corrected entry does not. A renewed, ended or archived bank closes its open alerts.

use crate::biz::{BankBalance, Contract};
use crate::store::{now, Result, Store};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

/// Used part of the bank, in percent, from which "little is left" is raised.
pub const DEFAULT_USED_PERCENT: i64 = 80;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BankAlert {
    pub contract_id: i64,
    pub level: String,
    pub title: String,
    pub text: String,
}

/// The level of a bank that has `total` bought minutes, `total` > 0.
pub(crate) fn level(balance: i64, total: i64, used_percent: Option<i64>) -> Option<&'static str> {
    if balance <= 0 {
        Some("empty")
    } else if (total - balance) * 100 >= used_percent.unwrap_or(DEFAULT_USED_PERCENT) * total {
        Some("low")
    } else {
        None
    }
}

/// The client works on this bank on `day`: not archived, not ended, and no newer bank with the
/// same scope took over (the approval charges the newest one, see `Store::contract_for`).
pub(crate) fn in_use(c: &Contract, all: &[Contract], day: &str) -> bool {
    !c.archived
        && c.period_end.as_deref().is_none_or(|e| e >= day)
        && !all.iter().any(|n| {
            !n.archived && n.client_id == c.client_id && n.project_id == c.project_id && n.period_start > c.period_start && n.period_start.as_str() <= day
        })
}

/// Minutes as "h:mm".
fn hm(m: i64) -> String {
    format!("{}{}:{:02}", if m < 0 { "-" } else { "" }, m.abs() / 60, m.abs() % 60)
}

fn texts(level: &str, client: &str, c: &Contract, b: &BankBalance) -> (String, String) {
    let total = hm(b.purchased_minutes + b.added_minutes);
    if level == "empty" {
        let over = if b.overage_minutes > 0 { format!(" מעבר לבנק נרשמו {} שעות.", hm(b.overage_minutes)) } else { String::new() };
        (format!("בנק השעות של {client} נגמר"), format!("{}: כל {total} השעות נוצלו.{over}", c.name))
    } else {
        let left = hm(b.balance_minutes);
        let pct = b.left_percent.unwrap_or(0);
        (format!("בנק השעות של {client} עומד להיגמר"), format!("{}: נותרו {left} מתוך {total} שעות ({pct}%).", c.name))
    }
}

impl Store {
    /// Look at every hour bank and raise what is new. Returns only the alerts raised now.
    pub fn scan_bank_alerts(&self) -> Result<Vec<BankAlert>> {
        let clients = self.list_clients(true)?;
        let mut out = vec![];
        for c in self.list_contracts(None)? {
            let prefix = format!("bank_hours:{}:", c.id);
            let b = self.bank_balance(c.id, None)?;
            let client = clients.iter().find(|x| x.id == c.client_id && !x.archived);
            // the last time hours were bought: every purchase starts a new count
            let bought: i64 = self.conn.query_row(
                "SELECT COALESCE(MAX(id),0) FROM bank_ledger WHERE contract_id=?1 AND time_entry_id IS NULL AND minutes>0",
                [c.id],
                |r| r.get(0),
            )?;
            let round = format!("{prefix}{bought}:");
            // open alerts of an earlier round are no longer true
            self.close_bank_alerts(&prefix, if client.is_some() && !c.archived { Some(&round) } else { None })?;
            let (Some(client), Some(level)) = (client, b.level.as_deref()) else {
                if client.is_none() || !self.bank_in_use(&c)? {
                    self.close_bank_alerts(&prefix, None)?;
                }
                continue;
            };
            let rule = format!("{round}{level}");
            let (title, text) = texts(level, &client.name, &c, &b);
            let known: Option<(i64, String)> = self.conn.query_row("SELECT id, evidence FROM alerts WHERE rule=?1 LIMIT 1", [&rule], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
            if let Some((id, evidence)) = known {
                if evidence != text {
                    // the numbers of an open alert follow the bank; a handled one stays as it was
                    self.conn.execute("UPDATE alerts SET evidence=?2 WHERE id=?1 AND acknowledged=0", params![id, text])?;
                }
                continue;
            }
            if level == "low" && self.conn.query_row("SELECT COUNT(*) FROM alerts WHERE rule=?1", [format!("{round}empty")], |r| r.get::<_, i64>(0))? > 0 {
                continue; // it was already reported as used up; a correction gave a little back
            }
            // "used up" replaces an open "little is left" of the same bank
            self.close_bank_alerts(&prefix, None)?;
            self.conn.execute(
                "INSERT INTO alerts(rule,severity,title,evidence,window_secs,threshold,certainty,suggested_action,created_at) VALUES(?1,?2,?3,?4,NULL,?5,'reported',?6,?7)",
                params![
                    rule,
                    if level == "empty" { "critical" } else { "warning" },
                    title,
                    text,
                    if level == "empty" { "0:00".to_string() } else { format!("{}% ומטה", 100 - c.alert_percent.unwrap_or(DEFAULT_USED_PERCENT)) },
                    "לעדכן את הלקוח. טיוטת הודעה מוכנה נמצאת במסך לקוחות ופרויקטים, ליד בנק השעות.",
                    now(),
                ],
            )?;
            out.push(BankAlert { contract_id: c.id, level: level.into(), title, text });
        }
        Ok(out)
    }

    fn bank_in_use(&self, c: &Contract) -> Result<bool> {
        let day = Utc::now().with_timezone(&self.report_tz()?).date_naive().to_string();
        Ok(in_use(c, &self.list_contracts(Some(c.client_id))?, &day))
    }

    /// Mark open alerts whose rule starts with `prefix` as handled, except those that start with `keep`.
    fn close_bank_alerts(&self, prefix: &str, keep: Option<&str>) -> Result<()> {
        self.conn.execute(
            "UPDATE alerts SET acknowledged=1 WHERE acknowledged=0 AND substr(rule,1,length(?1))=?1 AND (?2 IS NULL OR substr(rule,1,length(?2))<>?2)",
            params![prefix, keep],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::tests::seed;

    fn bank(s: &Store, c: i64, name: &str, start: &str, end: Option<&str>, minutes: i64) -> i64 {
        s.add_contract(
            &Contract { client_id: c, name: name.into(), period_start: start.into(), period_end: end.map(Into::into), alert_percent: Some(80), ..Default::default() },
            minutes,
            "owner",
        )
        .unwrap()
    }
    fn work(s: &mut Store, p: i64, minutes: i64) -> i64 {
        let e = s.add_manual_time(p, None, "owner", "2026-02-02", minutes, None).unwrap();
        s.approve_time_entry(e, "owner").unwrap();
        e
    }
    fn levels(s: &Store) -> Vec<String> {
        s.scan_bank_alerts().unwrap().into_iter().map(|a| a.level).collect()
    }
    fn open(s: &Store) -> Vec<String> {
        s.list_alerts(false).unwrap().into_iter().map(|a| a.title).collect()
    }

    #[test]
    fn exactly_twenty_percent_left_is_reported_once_and_so_is_an_empty_bank_over_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.sqlite");
        let mut s = Store::open(&path).unwrap();
        let (c, p) = seed(&s);
        let b = bank(&s, c, "bank", "2026-01-01", None, 600);
        work(&mut s, p, 479);
        assert!(levels(&s).is_empty(), "20.2% left is not yet low");
        assert_eq!(s.bank_balance(b, None).unwrap().level, None);
        work(&mut s, p, 1);
        assert_eq!((s.bank_balance(b, None).unwrap().level.as_deref(), s.bank_balance(b, None).unwrap().left_percent), (Some("low"), Some(20)));
        let a = s.scan_bank_alerts().unwrap();
        assert_eq!((a.len(), a[0].level.as_str(), a[0].contract_id), (1, "low", b));
        assert!(a[0].text.contains("2:00") && a[0].text.contains("10:00") && a[0].text.contains("20%"), "{}", a[0].text);
        drop(s);

        let mut s = Store::open(&path).unwrap();
        assert!(levels(&s).is_empty(), "not again after a restart");
        // more work keeps the open alert's numbers right, without a new alert
        work(&mut s, p, 30);
        assert!(levels(&s).is_empty());
        assert!(s.list_alerts(false).unwrap()[0].evidence.contains("1:30"));
        s.ack_alert(s.list_alerts(false).unwrap()[0].id).unwrap();
        assert!(levels(&s).is_empty(), "handled stays handled");

        work(&mut s, p, 120);
        let a = s.scan_bank_alerts().unwrap();
        assert_eq!((a.len(), a[0].level.as_str()), (1, "empty"));
        assert!(a[0].text.contains("0:30"), "hours beyond the bank are named: {}", a[0].text);
        assert!(levels(&s).is_empty());
        assert_eq!(open(&s).len(), 1);
    }

    #[test]
    fn a_jump_to_zero_raises_only_the_empty_alert_and_a_correction_does_not_repeat_it() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        bank(&s, c, "bank", "2026-01-01", None, 600);
        let e = work(&mut s, p, 600);
        assert_eq!(levels(&s), ["empty"]);
        let fixed = s.correct_time_entry(e, 540, "typo", "owner").unwrap();
        assert!(levels(&s).is_empty(), "the reversal is not a purchase");
        s.approve_time_entry(fixed, "owner").unwrap();
        assert!(levels(&s).is_empty(), "1:00 left after 'used up' was reported");
    }

    #[test]
    fn buying_more_hours_closes_the_alert_and_starts_again() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let b = bank(&s, c, "bank", "2026-01-01", None, 600);
        work(&mut s, p, 600);
        assert_eq!(levels(&s), ["empty"]);
        s.bank_entry(b, "addition", 600, "more", "owner").unwrap();
        assert!(levels(&s).is_empty());
        assert!(open(&s).is_empty(), "an alert that is no longer true is closed");
        work(&mut s, p, 400);
        assert_eq!(levels(&s), ["low"]);
        work(&mut s, p, 200);
        assert_eq!(levels(&s), ["empty"]);
        assert_eq!(open(&s).len(), 1, "the 'low' alert gave its place");
    }

    #[test]
    fn a_newer_bank_replaces_the_old_one() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let old = bank(&s, c, "old", "2026-01-01", None, 60);
        work(&mut s, p, 60);
        assert_eq!(levels(&s), ["empty"]);
        let new = bank(&s, c, "new", "2026-03-01", None, 600);
        assert!(levels(&s).is_empty());
        assert!(open(&s).is_empty());
        assert_eq!((s.bank_balance(old, None).unwrap().level, s.bank_balance(new, None).unwrap().level), (None, None));
    }

    #[test]
    fn banks_that_ended_or_have_no_hours_raise_nothing() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        bank(&s, c, "ended", "2026-01-01", Some("2026-02-28"), 60);
        work(&mut s, p, 60);
        let c2 = s.add_client("ב", "client", None, None).unwrap();
        let none = bank(&s, c2, "no hours", "2026-01-01", None, 0);
        assert!(levels(&s).is_empty());
        let b = s.bank_balance(none, None).unwrap();
        assert_eq!((b.level, b.left_percent), (None, None), "no hours bought: unknown, not 0%");
    }
}
