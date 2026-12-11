//! Import provider-reported daily costs with an admin-scoped key, for reconciliation only
//! (never added to per-request totals).
//!
//! * Anthropic: `GET /v1/organizations/analytics/cost` (beta header `analytics-usage-cost-2026-08-24`),
//!   `time_bucket_width=1d`, amounts in fractional **cents** → divided by 100. Checked in the official
//!   docs on 2026-12-11. Range ≤ 31 days, not before 2026-01-01.
//! * OpenAI: `GET /v1/organization/costs` with `bucket_width=1d`, `amount.value` in dollars.
//!   Shape from prior knowledge (docs host not reachable from the build environment) — **unverified**.

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use serde_json::Value;
use std::str::FromStr;

pub const ANTHROPIC_SOURCE: &str = "anthropic_analytics_cost";
pub const OPENAI_SOURCE: &str = "openai_organization_costs";
const MAX_PAGES: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct DayCost {
    pub start: String,
    pub end: String,
    pub amount: Decimal,
    pub currency: String,
}

fn day_start(d: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(&d.and_hms_opt(0, 0, 0).unwrap())
}

/// Days to import: `days` back from today (inclusive), clamped to provider limits.
pub fn range(today: NaiveDate, days: u32, provider: &str) -> (NaiveDate, NaiveDate) {
    let days = days.clamp(1, 31) as i64;
    let mut start = today - Duration::days(days - 1);
    if provider == "anthropic" {
        start = start.max(NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
    }
    (start, today + Duration::days(1))
}

pub fn anthropic_url(start: NaiveDate, end: NaiveDate, page: Option<&str>) -> String {
    let mut u = format!(
        "https://api.anthropic.com/v1/organizations/analytics/cost?starting_at={}&ending_at={}&time_bucket_width=1d&order_by=time&order=asc&limit=31",
        day_start(start).format("%Y-%m-%dT%H:%M:%SZ"),
        day_start(end).format("%Y-%m-%dT%H:%M:%SZ")
    );
    if let Some(p) = page {
        u.push_str("&page=");
        u.push_str(&urlencode(p));
    }
    u
}

pub fn openai_url(start: NaiveDate, end: NaiveDate, page: Option<&str>) -> String {
    let mut u = format!("https://api.openai.com/v1/organization/costs?start_time={}&end_time={}&bucket_width=1d&limit=31", day_start(start).timestamp(), day_start(end).timestamp());
    if let Some(p) = page {
        u.push_str("&page=");
        u.push_str(&urlencode(p));
    }
    u
}

fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn next_page(v: &Value) -> Option<String> {
    if v.get("has_more").and_then(|h| h.as_bool()) == Some(true) {
        v.get("next_page").and_then(|p| p.as_str()).map(String::from)
    } else {
        None
    }
}

pub fn parse_anthropic(v: &Value) -> Result<(Vec<DayCost>, Option<String>), String> {
    let data = v.get("data").and_then(|d| d.as_array()).ok_or("תשובה לא צפויה מ־Anthropic (אין data)")?;
    let mut out: Vec<DayCost> = vec![];
    for row in data {
        let (Some(s), Some(e)) = (row.get("starting_at").and_then(|x| x.as_str()), row.get("ending_at").and_then(|x| x.as_str())) else { continue };
        let cents = row.pointer("/cost/amount").and_then(|a| a.as_str()).and_then(|a| Decimal::from_str(a).ok());
        let Some(cents) = cents else { continue };
        let cur = row.pointer("/cost/currency").and_then(|c| c.as_str()).unwrap_or("USD").to_uppercase();
        let amount = (cents / Decimal::from(100)).normalize();
        match out.iter_mut().find(|d| d.start == s && d.end == e && d.currency == cur) {
            Some(d) => d.amount += amount,
            None => out.push(DayCost { start: s.into(), end: e.into(), amount, currency: cur }),
        }
    }
    Ok((out, next_page(v)))
}

pub fn parse_openai(v: &Value) -> Result<(Vec<DayCost>, Option<String>), String> {
    let data = v.get("data").and_then(|d| d.as_array()).ok_or("תשובה לא צפויה מ־OpenAI (אין data)")?;
    let mut out = vec![];
    for b in data {
        let (Some(st), Some(et)) = (b.get("start_time").and_then(|x| x.as_i64()), b.get("end_time").and_then(|x| x.as_i64())) else { continue };
        let results = b.get("results").and_then(|r| r.as_array()).cloned().unwrap_or_default();
        let mut by_cur: Vec<(String, Decimal)> = vec![];
        for r in results {
            let val = r.pointer("/amount/value").and_then(|x| match x {
                Value::Number(n) => Decimal::from_str(&n.to_string()).ok(),
                Value::String(s) => Decimal::from_str(s).ok(),
                _ => None,
            });
            let Some(val) = val else { continue };
            let cur = r.pointer("/amount/currency").and_then(|c| c.as_str()).unwrap_or("usd").to_uppercase();
            match by_cur.iter_mut().find(|(c, _)| *c == cur) {
                Some((_, a)) => *a += val,
                None => by_cur.push((cur, val)),
            }
        }
        let ts = |t: i64| Utc.timestamp_opt(t, 0).single().map(|d| d.to_rfc3339());
        let (Some(s), Some(e)) = (ts(st), ts(et)) else { continue };
        if by_cur.is_empty() {
            // an empty bucket is a reported zero, not unknown
            out.push(DayCost { start: s.clone(), end: e.clone(), amount: Decimal::ZERO, currency: "USD".into() });
        }
        for (cur, a) in by_cur {
            out.push(DayCost { start: s.clone(), end: e.clone(), amount: a.normalize(), currency: cur });
        }
    }
    Ok((out, next_page(v)))
}

pub fn http_error_he(status: u16) -> String {
    match status {
        401 => "המפתח נדחה (401). נדרש מפתח Admin תקין".into(),
        403 => "למפתח אין הרשאה לקרוא עלויות ארגון (403). נדרש מפתח Admin / read:analytics".into(),
        404 => "הנקודה לא זמינה לחשבון זה (404)".into(),
        410 => "הדוח התעדכן באמצע הקריאה (410). נסה שוב".into(),
        429 => "מגבלת קצב (429). נסה שוב בעוד כמה דקות".into(),
        s => format!("תשובה לא צפויה מהספק: HTTP {s}"),
    }
}

/// Fetch all pages. Returns the daily totals and the source label to store them under.
pub async fn fetch(provider: &str, key: &str, days: u32) -> Result<(Vec<DayCost>, &'static str), String> {
    let (start, end) = range(Utc::now().date_naive(), days, provider);
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().map_err(|e| e.to_string())?;
    let mut page: Option<String> = None;
    let mut all = vec![];
    for _ in 0..MAX_PAGES {
        let (req, source) = match provider {
            "anthropic" => (
                client
                    .get(anthropic_url(start, end, page.as_deref()))
                    .header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01")
                    .header("anthropic-beta", "analytics-usage-cost-2026-08-24"),
                ANTHROPIC_SOURCE,
            ),
            "openai" => (client.get(openai_url(start, end, page.as_deref())).bearer_auth(key), OPENAI_SOURCE),
            _ => return Err("ייבוא חיוב זמין כרגע רק ל־Anthropic ול־OpenAI (לספקים האחרים אין API רשמי לעלויות)".into()),
        };
        let r = req.send().await.map_err(|e| format!("אין חיבור לספק: {}", geeknet_core::redact::redact(&e.to_string())))?;
        let status = r.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(http_error_he(status));
        }
        let v: Value = r.json().await.map_err(|e| format!("תשובה לא קריאה: {e}"))?;
        let (rows, next) = if provider == "anthropic" { parse_anthropic(&v)? } else { parse_openai(&v)? };
        all.extend(rows);
        match next {
            Some(n) => page = Some(n),
            None => return Ok((all, source)),
        }
    }
    Err("יותר מדי עמודים בתשובה; הקטן את הטווח".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn anthropic_amount_is_cents() {
        let v = json!({"data": [
            {"cost": {"amount": "41280.000000", "currency": "USD"}, "starting_at": "2026-12-01T00:00:00Z", "ending_at": "2026-12-02T00:00:00Z", "group": {}},
            {"cost": {"amount": "20", "currency": "USD"}, "starting_at": "2026-12-01T00:00:00Z", "ending_at": "2026-12-02T00:00:00Z", "group": {}}
        ], "has_more": true, "next_page": "abc"});
        let (rows, next) = parse_anthropic(&v).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].amount, Decimal::from(413));
        assert_eq!(next.as_deref(), Some("abc"));
    }

    #[test]
    fn openai_sums_line_items_per_bucket_and_empty_bucket_is_zero() {
        let v = json!({"data": [
            {"start_time": 1765497600, "end_time": 1765584000, "results": [{"amount": {"value": 0.5, "currency": "usd"}}, {"amount": {"value": 0.25, "currency": "usd"}}]},
            {"start_time": 1765584000, "end_time": 1765670400, "results": []}
        ], "has_more": false, "next_page": null});
        let (rows, next) = parse_openai(&v).unwrap();
        assert_eq!(rows[0].amount.to_string(), "0.75");
        assert_eq!(rows[0].currency, "USD");
        assert_eq!(rows[1].amount, Decimal::ZERO);
        assert!(next.is_none());
    }

    #[test]
    fn ranges_are_clamped() {
        let t = NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
        assert_eq!(range(t, 400, "openai").0, NaiveDate::from_ymd_opt(2026, 11, 11).unwrap());
        assert_eq!(range(NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(), 30, "anthropic").0, NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        assert!(anthropic_url(t, t, Some("a b")).ends_with("&page=a%20b"));
    }

    #[test]
    fn unexpected_shape_is_an_error_not_zero() {
        assert!(parse_anthropic(&json!({"error": "x"})).is_err());
        assert!(parse_openai(&json!([])).is_err());
    }
}
