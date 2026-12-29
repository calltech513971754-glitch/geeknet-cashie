//! Check before a client's report goes out: are the hours in it the hours the owner approved?
//!
//! The approved side is read again from the time entries, on its own query, and never from the
//! report. A report that was already issued is a stored picture, so it can fall behind when hours
//! are approved, corrected or cancelled after it. A report without the list of its entries
//! (issued before the list was kept) is compared by its total only, and says so.

use crate::report::{ReportRequest, Snapshot};
use crate::store::{Result, Store};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

/// One time entry that makes the two sides differ.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CheckEntry {
    pub id: i64,
    pub work_date: String,
    pub project: String,
    pub description: Option<String>,
    pub minutes: Option<i64>,
    /// State of the entry today: approved, superseded (corrected), void, draft.
    pub state: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct HoursCheck {
    /// match | differ | unknown
    pub state: String,
    /// None = an approved entry has no known duration.
    pub approved_minutes: Option<i64>,
    pub report_minutes: i64,
    /// Report minus approved.
    pub difference_minutes: Option<i64>,
    /// Approved entries that are not in the report. None = the report kept no list of its entries.
    pub missing: Option<Vec<CheckEntry>>,
    /// Entries in the report that are not approved today. None = as above.
    pub extra: Option<Vec<CheckEntry>>,
    /// Hours of the same period that still wait for approval (the report shows them apart).
    pub pending_minutes: i64,
    /// A later version of the same report number, when there is one.
    pub newer_version: Option<i64>,
}

impl Store {
    /// The check for a report that is about to be issued now.
    pub fn check_new_report(&self, req: &ReportRequest) -> Result<HoursCheck> {
        self.compare_hours(&self.snapshot_of_hours(req)?)
    }

    /// The check for a report that was already issued, against the hours approved today.
    pub fn check_issued_report(&self, id: i64) -> Result<HoursCheck> {
        let snap = self.report_snapshot(id)?;
        let mut check = self.compare_hours(&snap)?;
        check.newer_version = self
            .conn
            .query_row("SELECT MAX(version) FROM reports WHERE number=?1 AND version>?2", params![snap.number, snap.version], |r| r.get(0))
            .optional()?
            .flatten();
        Ok(check)
    }

    /// Issue the same report again with today's hours: a new version of the same number.
    /// `cuts` = the logos cut as they stand in the settings, for a report from before the pictures were kept in it.
    pub fn reissue_report(&self, id: i64, actor: &str, cuts: crate::logoplace::LogoCuts) -> Result<(String, i64)> {
        let snap = self.report_snapshot(id)?;
        // the customer's row keeps no internal choices and no note: they come from the internal row of the same version
        let internal: Option<i64> = self
            .conn
            .query_row("SELECT id FROM reports WHERE number=?1 AND version=?2 AND kind='full'", params![snap.number, snap.version], |r| r.get(0))
            .optional()?;
        let last = match internal {
            Some(i) if i != id => self.report_snapshot(i)?,
            _ => snap,
        };
        let (mut request, number) = (last.request.clone(), last.number.clone());
        request.logo_cuts = cuts;
        // the pictures stay as they were: a logo that was cut can't be cut again here
        self.issue_with_logos(&request, actor, Some(&number), Some(last).filter(|l| l.logos_plain))
    }

    pub(crate) fn compare_hours(&self, snap: &Snapshot) -> Result<HoursCheck> {
        let r = &snap.request;
        let mut st = self.conn.prepare(
            "SELECT t.id, t.work_date, p.name, t.description, t.minutes, t.state FROM time_entries t JOIN biz_projects p ON p.id=t.project_id
              WHERE p.client_id=?1 AND (?2 IS NULL OR p.id=?2) AND t.work_date>=?3 AND t.work_date<=?4 AND t.state IN ('approved','draft') ORDER BY t.work_date, t.id",
        )?;
        let now: Vec<CheckEntry> = st.query_map(params![r.client_id, r.project_id, r.period_start, r.period_end], row_entry)?.collect::<std::result::Result<_, _>>()?;
        let (approved, drafts): (Vec<_>, Vec<_>) = now.into_iter().partition(|e| e.state == "approved");
        let approved_minutes: Option<i64> = approved.iter().map(|e| e.minutes).sum();
        let report_minutes = snap.totals.worked_minutes;

        let lists = match &snap.entry_ids {
            None => None,
            Some(ids) => {
                let missing: Vec<CheckEntry> = approved.iter().filter(|e| !ids.contains(&e.id)).cloned().collect();
                let mut extra = vec![];
                for id in ids.iter().filter(|id| !approved.iter().any(|e| e.id == **id)) {
                    let e = self
                        .conn
                        .query_row(
                            "SELECT t.id, t.work_date, p.name, t.description, t.minutes, t.state FROM time_entries t JOIN biz_projects p ON p.id=t.project_id WHERE t.id=?1",
                            [id],
                            row_entry,
                        )
                        .optional()?;
                    extra.push(e.unwrap_or_else(|| CheckEntry { id: *id, work_date: String::new(), project: String::new(), description: None, minutes: None, state: "unknown".into() }));
                }
                Some((missing, extra))
            }
        };
        let same_entries = lists.as_ref().is_none_or(|(m, x)| m.is_empty() && x.is_empty());
        let state = match approved_minutes {
            None => "unknown",
            Some(a) if a == report_minutes && same_entries => "match",
            Some(_) => "differ",
        };
        let (missing, extra) = lists.unzip();
        Ok(HoursCheck {
            state: state.into(),
            approved_minutes,
            report_minutes,
            difference_minutes: approved_minutes.map(|a| report_minutes - a),
            missing,
            extra,
            pending_minutes: drafts.iter().filter_map(|e| e.minutes).sum(),
            newer_version: None,
        })
    }
}

fn row_entry(r: &rusqlite::Row) -> rusqlite::Result<CheckEntry> {
    Ok(CheckEntry { id: r.get(0)?, work_date: r.get(1)?, project: r.get(2)?, description: r.get(3)?, minutes: r.get(4)?, state: r.get(5)? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::biz::{tests::seed, WorkItem};

    fn req(c: i64, p: Option<i64>) -> ReportRequest {
        ReportRequest { client_id: c, project_id: p, period_start: "2026-12-01".into(), period_end: "2026-12-31".into(), ai_exposure: "none".into(), ..Default::default() }
    }
    fn approve(s: &mut Store, p: i64, item: Option<i64>, day: &str, minutes: i64) -> i64 {
        let e = s.add_manual_time(p, item, "owner", day, minutes, Some("work")).unwrap();
        s.approve_time_entry(e, "owner").unwrap();
        e
    }
    fn issue(s: &Store, c: i64) -> i64 {
        s.issue_report(&req(c, None), "owner", None).unwrap();
        s.list_reports(Some(c)).unwrap()[0].id
    }
    fn ids(v: &Option<Vec<CheckEntry>>) -> Vec<i64> {
        v.as_ref().unwrap().iter().map(|e| e.id).collect()
    }

    #[test]
    fn a_new_report_holds_every_approved_hour_and_names_the_waiting_ones() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let item = s.add_work_item(&WorkItem { project_id: p, kind: "change".into(), title: "x".into(), weight: "1".into(), ..Default::default() }, "owner").unwrap();
        approve(&mut s, p, Some(item), "2026-12-02", 90);
        approve(&mut s, p, None, "2026-12-03", 30);
        approve(&mut s, p, None, "2026-11-30", 500); // another month
        s.add_manual_time(p, None, "owner", "2026-12-04", 45, None).unwrap();
        for r in [req(c, None), req(c, Some(p))] {
            let k = s.check_new_report(&r).unwrap();
            assert_eq!((k.state.as_str(), k.approved_minutes, k.report_minutes, k.difference_minutes), ("match", Some(120), 120, Some(0)));
            assert_eq!((ids(&k.missing).len(), ids(&k.extra).len(), k.pending_minutes), (0, 0, 45));
        }
    }

    #[test]
    fn an_empty_period_matches_with_zero_hours() {
        let s = Store::open_in_memory().unwrap();
        let (c, _) = seed(&s);
        let k = s.check_new_report(&req(c, None)).unwrap();
        assert_eq!((k.state.as_str(), k.approved_minutes, k.report_minutes), ("match", Some(0), 0));
    }

    #[test]
    fn hours_approved_or_corrected_after_the_report_are_named_and_a_new_version_fixes_it() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let first = approve(&mut s, p, None, "2026-12-02", 120);
        let r = issue(&s, c);
        assert_eq!(s.check_issued_report(r).unwrap().state, "match");

        let late = approve(&mut s, p, None, "2026-12-05", 60);
        let k = s.check_issued_report(r).unwrap();
        assert_eq!((k.state.as_str(), k.approved_minutes, k.report_minutes, k.difference_minutes), ("differ", Some(180), 120, Some(-60)));
        assert_eq!((ids(&k.missing), ids(&k.extra)), (vec![late], vec![]));

        // 2:00 corrected to 1:00: the total equals the report again, the entries do not
        let fixed = s.correct_time_entry(first, 60, "typo", "owner").unwrap();
        s.approve_time_entry(fixed, "owner").unwrap();
        let k = s.check_issued_report(r).unwrap();
        assert_eq!((k.state.as_str(), k.difference_minutes), ("differ", Some(0)));
        assert_eq!((ids(&k.missing), ids(&k.extra)), (vec![fixed, late], vec![first]));
        assert_eq!(k.extra.unwrap()[0].state, "superseded");

        let (number, version) = s.reissue_report(r, "owner", Default::default()).unwrap();
        assert_eq!(version, 2);
        let rows = s.list_reports(Some(c)).unwrap();
        assert!(rows.iter().all(|x| x.number == number));
        assert_eq!(s.check_issued_report(rows[0].id).unwrap().state, "match");
        assert_eq!(s.check_issued_report(r).unwrap().newer_version, Some(2), "the old version points at the new one");
    }

    #[test]
    fn a_report_from_before_can_be_corrected_after_its_logo_was_cut() {
        use crate::logoplace::{Crop, LogoCuts, LogoPair, LogoPlacement};
        use base64::Engine;
        let png = |w: u32, h: u32| {
            let chunk = |kind: &[u8], body: &[u8]| [&(body.len() as u32).to_be_bytes()[..], kind, body, b"crc."].concat();
            let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat();
            let b = [&b"\x89PNG\r\n\x1a\n"[..], &chunk(b"IHDR", &head), &chunk(b"IDAT", b"x"), &chunk(b"IEND", b"")].concat();
            format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))
        };
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        approve(&mut s, p, None, "2026-12-02", 120);
        let r = issue(&s, c);
        s.conn.execute("UPDATE reports SET snapshot=json_remove(snapshot,'$.logos_plain')", []).unwrap();
        s.conn.execute("UPDATE reports SET snapshot=json_set(snapshot,'$.request.include_client_logo',json('true'))", []).unwrap();
        s.set_client_logo(c, Some(&png(400, 200))).unwrap();
        let cut = LogoPlacement { crop: Crop { x: 0.0, y: 0.0, w: 0.5, h: 1.0 }, ..LogoPlacement::auto((400, 200)) };
        s.save_logo_places(c, &LogoPair { business: None, client: Some(cut) }, "owner").unwrap();
        assert!(s.reissue_report(r, "owner", LogoCuts::default()).is_err());
        assert_eq!(s.reissue_report(r, "owner", LogoCuts { business: None, client: Some(png(200, 200)) }).unwrap().1, 2);
    }

    #[test]
    fn a_report_without_the_list_is_compared_by_total_and_says_the_entries_are_unknown() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        approve(&mut s, p, None, "2026-12-02", 120);
        let r = issue(&s, c);
        s.conn.execute("UPDATE reports SET snapshot=json_remove(snapshot,'$.entry_ids')", []).unwrap();
        let k = s.check_issued_report(r).unwrap();
        assert_eq!((k.state.as_str(), k.missing, k.extra), ("match", None, None));
        approve(&mut s, p, None, "2026-12-03", 10);
        let k = s.check_issued_report(r).unwrap();
        assert_eq!((k.state.as_str(), k.difference_minutes, k.missing), ("differ", Some(-10), None));
    }

    #[test]
    fn an_approved_entry_without_a_duration_is_unknown_not_zero() {
        let mut s = Store::open_in_memory().unwrap();
        let (c, p) = seed(&s);
        let e = approve(&mut s, p, None, "2026-12-02", 120);
        s.conn.execute("UPDATE time_entries SET minutes=NULL WHERE id=?1", [e]).unwrap();
        let k = s.check_new_report(&req(c, None)).unwrap();
        assert_eq!((k.state.as_str(), k.approved_minutes, k.difference_minutes), ("unknown", None, None));
    }
}
