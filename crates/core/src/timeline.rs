//! Daily series for charts and the per-project daily timeline (master prompt §11, §12).
//!
//! - Days are local days in the report time zone (default Asia/Jerusalem, DST-aware); events are
//!   stored in UTC and grouped by their own event time, so a late event lands on its real day.
//! - A missing value is `None`, never 0; a day with some unknown values is marked `partial`.
//! - Charts read the same rows as everything else: reading never counts anything again.
//! - AI time: cumulative (sum of run durations) and wall-clock (union of overlapping intervals).

use crate::biz::local_date;
use crate::store::{Result, Store};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SeriesFilter {
    pub from: String,
    pub to: String,
    pub provider: Option<String>,
    pub subscription_id: Option<String>,
    pub model: Option<String>,
    pub client_id: Option<i64>,
    pub project_id: Option<i64>,
    pub work_item_id: Option<i64>,
    pub channel: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct DayPoint {
    pub day: String,
    pub requests: i64,
    pub has_activity: bool,
    pub partial: bool,
    pub input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub cache_read_tokens: Option<i64>,
    pub cache_write_tokens: Option<i64>,
    pub reasoning_tokens: Option<i64>,
    pub requests_without_tokens: i64,
    pub cost_usd: Option<String>,
    pub requests_without_cost: i64,
    pub cost_ils: Option<String>,
    pub requests_without_rate: i64,
    pub human_minutes_approved: i64,
    pub human_minutes_pending: i64,
    pub ai_cumulative_secs: Option<i64>,
    pub ai_wall_secs: Option<i64>,
    pub requests_without_duration: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Series {
    pub tz: String,
    pub days: Vec<DayPoint>,
    pub totals: DayPoint,
}

struct Attr {
    conv_project: HashMap<String, i64>,
    conv_item: HashMap<String, i64>,
    folder_project: HashMap<String, i64>,
    project_client: HashMap<i64, i64>,
    sub_cache: HashMap<Option<String>, Option<String>>,
}

impl Store {
    fn attr(&self) -> Result<Attr> {
        let mut a = Attr { conv_project: HashMap::new(), conv_item: HashMap::new(), folder_project: HashMap::new(), project_client: HashMap::new(), sub_cache: HashMap::new() };
        let mut st = self.conn.prepare("SELECT source_session_id, project_id, work_item_id FROM conversations")?;
        for r in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?, r.get::<_, Option<i64>>(2)?)))? {
            let (s, p, w) = r?;
            if let Some(p) = p {
                a.conv_project.insert(s.clone(), p);
            }
            if let Some(w) = w {
                a.conv_item.insert(s, w);
            }
        }
        let mut st = self.conn.prepare("SELECT match_value, project_id FROM project_mappings WHERE match_kind='folder'")?;
        for r in st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
            let (f, p) = r?;
            a.folder_project.insert(f, p);
        }
        let mut st = self.conn.prepare("SELECT id, client_id FROM biz_projects")?;
        for r in st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))? {
            let (p, c) = r?;
            a.project_client.insert(p, c);
        }
        Ok(a)
    }

    /// Daily series over [from, to] (local dates, inclusive).
    pub fn daily_series(&self, f: &SeriesFilter) -> Result<Series> {
        self.sync_conversations()?;
        let tz = self.report_tz()?;
        let from = NaiveDate::parse_from_str(&f.from, "%Y-%m-%d").map_err(|_| crate::store::StoreError::Invalid("bad from".into()))?;
        let to = NaiveDate::parse_from_str(&f.to, "%Y-%m-%d").map_err(|_| crate::store::StoreError::Invalid("bad to".into()))?;
        if to < from || (to - from).num_days() > 400 {
            return Err(crate::store::StoreError::Invalid("range must be 1–400 days".into()));
        }
        let mut attr = self.attr()?;
        // widen the UTC window by a day on each side; exact local-day filtering below
        let lo = (from - chrono::Days::new(1)).to_string();
        let hi = (to + chrono::Days::new(2)).to_string();
        let mut st = self.conn.prepare(
            "SELECT COALESCE(started_at, first_seen_at), ended_at, latency_ms, provider, account_id, COALESCE(model_reported, model_requested, model_displayed), channel,
                    session_id, project, input_total, output_total, cache_read, cache_write, reasoning, cost_amount, cost_currency
               FROM requests WHERE demo=0 AND COALESCE(started_at, first_seen_at) >= ?1 AND COALESCE(started_at, first_seen_at) < ?2",
        )?;
        #[allow(clippy::type_complexity)]
        let rows: Vec<(String, Option<String>, Option<i64>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<i64>, Option<i64>, Option<i64>, Option<i64>, Option<i64>, Option<String>, Option<String>)> = st
            .query_map([&lo, &hi], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut days: BTreeMap<NaiveDate, DayPoint> = BTreeMap::new();
        let mut d = from;
        while d <= to {
            days.insert(d, DayPoint { day: d.to_string(), ..Default::default() });
            d = d.succ_opt().unwrap();
        }
        let mut intervals: HashMap<NaiveDate, Vec<(i64, i64)>> = HashMap::new();
        let mut cost_usd: HashMap<NaiveDate, Decimal> = HashMap::new();
        let mut cost_ils: HashMap<NaiveDate, Decimal> = HashMap::new();
        let mut rate_cache: HashMap<NaiveDate, Option<Decimal>> = HashMap::new();
        let add = |o: &mut Option<i64>, v: Option<i64>| {
            if let Some(v) = v {
                *o = Some(o.unwrap_or(0) + v)
            }
        };
        for (start, end, lat, provider, account, model, channel, session, folder, inp, out, cr, cw, rs, cost, cur) in rows {
            let Some(day) = local_date(&start, tz) else { continue };
            if day < from || day > to {
                continue;
            }
            if f.provider.is_some() && f.provider != provider {
                continue;
            }
            if f.model.is_some() && f.model != model {
                continue;
            }
            if f.channel.is_some() && f.channel != channel {
                continue;
            }
            if let Some(want) = &f.subscription_id {
                let key = account.clone().or_else(|| provider.as_ref().map(|p| format!("provider:{p}")));
                let owner = match attr.sub_cache.get(&key) {
                    Some(v) => v.clone(),
                    None => {
                        let v = self.subscription_for(provider.as_deref(), account.as_deref())?;
                        attr.sub_cache.insert(key, v.clone());
                        v
                    }
                };
                if owner.as_ref() != Some(want) {
                    continue;
                }
            }
            if f.project_id.is_some() || f.client_id.is_some() || f.work_item_id.is_some() {
                let proj = session
                    .as_ref()
                    .and_then(|s| attr.conv_project.get(s).copied())
                    .or_else(|| folder.as_ref().and_then(|fo| attr.folder_project.get(fo).copied()));
                if f.project_id.is_some() && f.project_id != proj {
                    continue;
                }
                if f.client_id.is_some() && f.client_id != proj.and_then(|p| attr.project_client.get(&p).copied()) {
                    continue;
                }
                if f.work_item_id.is_some() && f.work_item_id != session.as_ref().and_then(|s| attr.conv_item.get(s).copied()) {
                    continue;
                }
            }
            let p = days.get_mut(&day).unwrap();
            p.requests += 1;
            p.has_activity = true;
            if inp.is_some() && out.is_some() {
                add(&mut p.input_tokens, inp);
                add(&mut p.output_tokens, out);
            } else {
                p.requests_without_tokens += 1;
            }
            add(&mut p.cache_read_tokens, cr);
            add(&mut p.cache_write_tokens, cw);
            add(&mut p.reasoning_tokens, rs);
            match (cost.as_deref().and_then(|c| Decimal::from_str_exact(c).ok()), cur.as_deref()) {
                (Some(c), Some("USD")) => {
                    *cost_usd.entry(day).or_default() += c;
                    let rate = match rate_cache.get(&day) {
                        Some(r) => *r,
                        None => {
                            let r = self.rate_for(&day.to_string())?.and_then(|r| Decimal::from_str_exact(&r.rate).ok());
                            rate_cache.insert(day, r);
                            r
                        }
                    };
                    match rate {
                        Some(r) => *cost_ils.entry(day).or_default() += c * r,
                        None => p.requests_without_rate += 1,
                    }
                }
                _ => p.requests_without_cost += 1,
            }
            let s = DateTime::parse_from_rfc3339(&start).ok().map(|d| d.with_timezone(&Utc).timestamp_millis());
            let e = end.as_deref().and_then(|e| DateTime::parse_from_rfc3339(e).ok()).map(|d| d.with_timezone(&Utc).timestamp_millis());
            match (s, e, lat) {
                (Some(s), Some(e), _) if e >= s => intervals.entry(day).or_default().push((s, e)),
                (Some(s), _, Some(l)) if l >= 0 => intervals.entry(day).or_default().push((s, s + l)),
                _ => p.requests_without_duration += 1,
            }
        }
        // human time
        let mut st = self.conn.prepare(
            "SELECT t.work_date, t.state, t.minutes, t.project_id, t.work_item_id, p.client_id FROM time_entries t JOIN biz_projects p ON p.id=t.project_id
              WHERE t.state IN ('approved','draft') AND t.work_date>=?1 AND t.work_date<=?2",
        )?;
        let te: Vec<(String, String, Option<i64>, i64, Option<i64>, i64)> =
            st.query_map([&f.from, &f.to], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?.collect::<std::result::Result<_, _>>()?;
        let human_filtered = f.provider.is_none() && f.subscription_id.is_none() && f.model.is_none() && f.channel.is_none();
        if human_filtered {
            for (wd, state, mins, proj, item, client) in te {
                if f.project_id.is_some_and(|x| x != proj) || f.client_id.is_some_and(|x| x != client) || (f.work_item_id.is_some() && f.work_item_id != item) {
                    continue;
                }
                let Ok(day) = NaiveDate::parse_from_str(&wd, "%Y-%m-%d") else { continue };
                if let Some(p) = days.get_mut(&day) {
                    let m = mins.unwrap_or(0);
                    if state == "approved" {
                        p.human_minutes_approved += m;
                    } else {
                        p.human_minutes_pending += m;
                    }
                }
            }
        }
        let mut totals = DayPoint { day: "total".into(), ..Default::default() };
        let mut tot_usd: Option<Decimal> = None;
        let mut tot_ils: Option<Decimal> = None;
        let mut all_iv: Vec<(i64, i64)> = vec![];
        for (day, p) in days.iter_mut() {
            if let Some(c) = cost_usd.get(day) {
                p.cost_usd = Some(c.round_dp(6).normalize().to_string());
                tot_usd = Some(tot_usd.unwrap_or_default() + c);
            }
            if let Some(c) = cost_ils.get(day) {
                p.cost_ils = Some(c.round_dp(6).normalize().to_string());
                tot_ils = Some(tot_ils.unwrap_or_default() + c);
            }
            if let Some(iv) = intervals.get(day) {
                p.ai_cumulative_secs = Some(iv.iter().map(|(s, e)| e - s).sum::<i64>() / 1000);
                p.ai_wall_secs = Some(union_ms(iv) / 1000);
                all_iv.extend(iv);
            }
            p.partial = p.requests_without_tokens > 0 || p.requests_without_cost > 0 || p.requests_without_duration > 0 || p.requests_without_rate > 0;
            totals.requests += p.requests;
            totals.has_activity |= p.has_activity;
            totals.partial |= p.partial;
            for (t, v) in [
                (&mut totals.input_tokens, p.input_tokens),
                (&mut totals.output_tokens, p.output_tokens),
                (&mut totals.cache_read_tokens, p.cache_read_tokens),
                (&mut totals.cache_write_tokens, p.cache_write_tokens),
                (&mut totals.reasoning_tokens, p.reasoning_tokens),
                (&mut totals.ai_cumulative_secs, p.ai_cumulative_secs),
            ] {
                if let Some(v) = v {
                    *t = Some(t.unwrap_or(0) + v);
                }
            }
            totals.requests_without_tokens += p.requests_without_tokens;
            totals.requests_without_cost += p.requests_without_cost;
            totals.requests_without_rate += p.requests_without_rate;
            totals.requests_without_duration += p.requests_without_duration;
            totals.human_minutes_approved += p.human_minutes_approved;
            totals.human_minutes_pending += p.human_minutes_pending;
        }
        totals.cost_usd = tot_usd.map(|d| d.round_dp(6).normalize().to_string());
        totals.cost_ils = tot_ils.map(|d| d.round_dp(6).normalize().to_string());
        totals.ai_wall_secs = (!all_iv.is_empty()).then_some(union_ms(&all_iv) / 1000);
        Ok(Series { tz: tz.name().to_string(), days: days.into_values().collect(), totals })
    }

    /// One project's daily timeline: work item events, notes, human time and AI activity per day.
    pub fn project_timeline(&self, project_id: i64, from: &str, to: &str) -> Result<Vec<serde_json::Value>> {
        let tz = self.report_tz()?;
        let mut by: BTreeMap<String, serde_json::Map<String, serde_json::Value>> = BTreeMap::new();
        let items = self.list_work_items(Some(project_id), None)?;
        let code = |id: i64| items.iter().find(|w| w.id == id).map(|w| (w.code.clone(), w.title.clone())).unwrap_or_default();
        for e in self.work_item_events(None, Some(project_id))? {
            let Some(day) = local_date(&e.at, tz).map(|d| d.to_string()) else { continue };
            if day.as_str() < from || day.as_str() > to {
                continue;
            }
            let (c, t) = code(e.work_item_id);
            let entry = by.entry(day).or_default();
            entry
                .entry("events")
                .or_insert_with(|| serde_json::json!([]))
                .as_array_mut()
                .unwrap()
                .push(serde_json::json!({ "code": c, "title": t, "event": e.event, "from": e.from_status, "to": e.to_status, "actor": e.actor, "note": e.note, "at": e.at }));
        }
        let mut st = self.conn.prepare("SELECT day, kind, text, actor FROM project_notes WHERE project_id=?1 AND day>=?2 AND day<=?3 ORDER BY id")?;
        for r in st.query_map(rusqlite::params![project_id, from, to], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?)))? {
            let (day, kind, text, actor) = r?;
            by.entry(day).or_default().entry("notes").or_insert_with(|| serde_json::json!([])).as_array_mut().unwrap().push(serde_json::json!({ "kind": kind, "text": text, "actor": actor }));
        }
        let series = self.daily_series(&SeriesFilter { from: from.into(), to: to.into(), project_id: Some(project_id), ..Default::default() })?;
        for p in series.days.into_iter().filter(|p| p.has_activity || p.human_minutes_approved > 0 || p.human_minutes_pending > 0) {
            let e = by.entry(p.day.clone()).or_default();
            e.insert("usage".into(), serde_json::to_value(&p)?);
        }
        Ok(by.into_iter().map(|(day, mut m)| {
            m.insert("day".into(), serde_json::Value::String(day));
            serde_json::Value::Object(m)
        }).collect())
    }
}

/// Total length of the union of intervals (ms).
pub fn union_ms(iv: &[(i64, i64)]) -> i64 {
    let mut v: Vec<(i64, i64)> = iv.to_vec();
    v.sort();
    let mut total = 0;
    let mut cur: Option<(i64, i64)> = None;
    for (s, e) in v {
        match cur {
            Some((cs, ce)) if s <= ce => cur = Some((cs, ce.max(e))),
            Some((cs, ce)) => {
                total += ce - cs;
                cur = Some((s, e));
            }
            None => cur = Some((s, e)),
        }
    }
    if let Some((cs, ce)) = cur {
        total += ce - cs;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Observation;

    fn obs(id: &str, start: &str, end: Option<&str>, folder: Option<&str>, cost: Option<&str>, tokens: Option<u64>) -> Observation {
        Observation {
            source: "t".into(),
            source_event_id: id.into(),
            provider: Some("anthropic".into()),
            provider_request_id: Some(id.into()),
            session_id: Some(format!("s-{id}")),
            project: folder.map(Into::into),
            started_at: Some(start.into()),
            ended_at: end.map(Into::into),
            event_time: Some(start.into()),
            source_cost_usd: cost.map(Into::into),
            usage: crate::usage::NormalizedUsage { input_total: tokens, output_total: tokens.map(|_| 1), ..Default::default() },
            ..Default::default()
        }
    }

    #[test]
    fn union_of_overlaps() {
        assert_eq!(union_ms(&[(0, 3600), (0, 3600)]), 3600);
        assert_eq!(union_ms(&[(0, 10), (5, 20), (30, 40)]), 30);
        assert_eq!(union_ms(&[]), 0);
    }

    #[test]
    fn jerusalem_days_dst_midnight_late_events_and_missing_values() {
        let mut s = Store::open_in_memory().unwrap();
        // 21:30 UTC on 2026-12-13 is 23:30 in Jerusalem (winter, UTC+2) → 13th
        s.ingest(&obs("a", "2026-12-13T21:30:00Z", Some("2026-12-13T22:30:00Z"), Some("site"), Some("1.00"), Some(100))).unwrap();
        // 22:30 UTC is 00:30 local on the 14th
        s.ingest(&obs("b", "2026-12-13T22:30:00Z", Some("2026-12-13T23:30:00Z"), Some("site"), None, None)).unwrap();
        // summer: 2026-07-01 21:30 UTC = 00:30 local (UTC+3) → July 2nd
        s.ingest(&obs("c", "2026-07-01T21:30:00Z", None, None, None, Some(5))).unwrap();
        let sr = s.daily_series(&SeriesFilter { from: "2026-12-12".into(), to: "2026-12-14".into(), ..Default::default() }).unwrap();
        assert_eq!(sr.tz, "Asia/Jerusalem");
        let d12 = &sr.days[0];
        assert!(!d12.has_activity && d12.input_tokens.is_none() && d12.cost_usd.is_none(), "no data is not zero");
        let d13 = &sr.days[1];
        assert_eq!((d13.requests, d13.input_tokens, d13.cost_usd.as_deref()), (1, Some(100), Some("1")));
        assert_eq!(d13.cost_ils, None, "no rate stored → no ILS");
        assert_eq!(d13.requests_without_rate, 1);
        let d14 = &sr.days[2];
        assert!(d14.partial && d14.input_tokens.is_none() && d14.requests_without_tokens == 1);
        let summer = s.daily_series(&SeriesFilter { from: "2026-07-01".into(), to: "2026-07-02".into(), ..Default::default() }).unwrap();
        assert_eq!((summer.days[0].requests, summer.days[1].requests), (0, 1));
        // a late event (arrives now, happened on the 12th) updates the 12th
        s.ingest(&obs("late", "2026-12-12T10:00:00Z", None, None, Some("0.5"), Some(7))).unwrap();
        let sr2 = s.daily_series(&SeriesFilter { from: "2026-12-12".into(), to: "2026-12-14".into(), ..Default::default() }).unwrap();
        assert_eq!(sr2.days[0].requests, 1);
        // reading twice changes nothing
        let sr3 = s.daily_series(&SeriesFilter { from: "2026-12-12".into(), to: "2026-12-14".into(), ..Default::default() }).unwrap();
        assert_eq!(sr2.totals, sr3.totals);
        // ILS with a stored rate
        s.store_official_rates(&[("2026-12-11".into(), rust_decimal_macros::dec!(3.6))]).unwrap();
        let sr4 = s.daily_series(&SeriesFilter { from: "2026-12-13".into(), to: "2026-12-13".into(), ..Default::default() }).unwrap();
        assert_eq!(sr4.days[0].cost_ils.as_deref(), Some("3.6"));
    }

    #[test]
    fn project_filter_ai_time_and_human_time() {
        let mut s = Store::open_in_memory().unwrap();
        let c = s.add_client("C", "client", None, None).unwrap();
        let p = s.add_project(c, "P", "retainer").unwrap();
        s.map_project(p, "folder", "site", "owner").unwrap();
        // two parallel one-hour runs: 2h cumulative, 1h wall
        s.ingest(&obs("1", "2026-12-14T08:00:00Z", Some("2026-12-14T09:00:00Z"), Some("site"), None, Some(1))).unwrap();
        s.ingest(&obs("2", "2026-12-14T08:00:00Z", Some("2026-12-14T09:00:00Z"), Some("site"), None, Some(1))).unwrap();
        s.ingest(&obs("3", "2026-12-14T08:00:00Z", Some("2026-12-14T09:00:00Z"), Some("other"), None, Some(1))).unwrap();
        s.add_manual_time(p, None, "owner", "2026-12-14", 90, None).unwrap();
        let sr = s.daily_series(&SeriesFilter { from: "2026-12-14".into(), to: "2026-12-14".into(), project_id: Some(p), ..Default::default() }).unwrap();
        let d = &sr.days[0];
        assert_eq!(d.requests, 2);
        assert_eq!((d.ai_cumulative_secs, d.ai_wall_secs), (Some(7200), Some(3600)));
        assert_eq!((d.human_minutes_pending, d.human_minutes_approved), (90, 0));
        let w = crate::biz::tests::item(&s, p, "x", "fix");
        s.transition_work_item(w, "in_progress", "owner", None, None, None).unwrap();
        let tl = s.project_timeline(p, "2026-01-01", "2026-12-31").unwrap();
        assert!(tl.iter().any(|d| d.get("events").is_some()));
        assert!(tl.iter().any(|d| d.get("usage").is_some()));
    }

    #[test]
    fn ten_thousand_events_stay_fast() {
        let mut s = Store::open_in_memory().unwrap();
        let t0 = std::time::Instant::now();
        for i in 0..10_000 {
            let start = format!("2026-11-{:02}T{:02}:{:02}:00Z", 1 + (i % 30), (i / 60) % 24, i % 60);
            s.ingest(&obs(&format!("e{i}"), &start, None, Some("site"), Some("0.001"), Some(10))).unwrap();
        }
        let ingest = t0.elapsed();
        let t1 = std::time::Instant::now();
        let sr = s.daily_series(&SeriesFilter { from: "2026-11-01".into(), to: "2026-12-01".into(), ..Default::default() }).unwrap();
        let q = t1.elapsed();
        assert_eq!(sr.totals.requests, 10_000);
        assert!(q.as_secs_f64() < 5.0, "series took {q:?}");
        eprintln!("10k ingest {ingest:?}, series {q:?}");
    }
}
