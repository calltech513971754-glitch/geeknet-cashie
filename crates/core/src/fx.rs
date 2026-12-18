//! USD → ILS conversion (master prompt §15).
//!
//! - Rates are stored per publication date with their source (Bank of Israel representative rate,
//!   or a manual rate the user entered, marked as such). Stored rates are never rewritten.
//! - For a day without publication the last earlier rate is used *with its own date*.
//! - Zero, negative or malformed rates are rejected. No valid rate → conversion unavailable (None).
//! - Exact decimal arithmetic; rounding happens only for display (2 places, banker's rounding is
//!   NOT used: half away from zero, the usual commercial rule) and is the same in every report.

use crate::store::{now, Result, Store, StoreError};
use chrono::NaiveDate;
use rusqlite::{params, OptionalExtension};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Serialize};

pub const BOI_SOURCE_URL: &str =
    "https://edge.boi.org.il/FusionEdgeServer/sdmx/v2/data/dataflow/BOI.STATISTICS/EXR/1.0/RER_USD_ILS?format=csv&lastNObservations=30";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FxRate {
    pub rate_date: String,
    pub rate: String,
    pub source: String,
    pub fetched_at: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Converted {
    pub usd: String,
    pub ils: String,
    pub ils_display: String,
    pub rate: String,
    pub rate_date: String,
    pub rate_source: String,
    /// true when the rate's date is earlier than the activity date (no publication that day)
    pub carried_forward: bool,
}

pub fn parse_rate(s: &str) -> Result<Decimal> {
    let d = Decimal::from_str_exact(s.trim()).map_err(|_| StoreError::Invalid(format!("bad rate {s}")))?;
    if d <= Decimal::ZERO || d > Decimal::from(100) {
        return Err(StoreError::Invalid(format!("rate {s} is not plausible")));
    }
    Ok(d)
}

pub fn round_money(d: Decimal) -> Decimal {
    d.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

/// ILS = USD × (ILS per 1 USD). Exact; rounding only in `ils_display`.
pub fn usd_to_ils(usd: Decimal, rate: Decimal) -> (Decimal, Decimal) {
    let exact = usd * rate;
    (exact, round_money(exact))
}

/// Parse the Bank of Israel SDMX CSV. Columns are looked up by name (TIME_PERIOD, OBS_VALUE),
/// so their order does not matter. Bad rows are skipped, never turned into zero.
pub fn parse_boi_csv(csv: &str) -> Vec<(String, Decimal)> {
    let mut lines = csv.lines().filter(|l| !l.trim().is_empty());
    let Some(head) = lines.next() else { return vec![] };
    let cols: Vec<String> = head.split(',').map(|c| c.trim().trim_matches('"').trim_start_matches('\u{feff}').to_uppercase()).collect();
    let (Some(ti), Some(vi)) = (cols.iter().position(|c| c == "TIME_PERIOD"), cols.iter().position(|c| c == "OBS_VALUE")) else {
        return vec![];
    };
    let mut out = vec![];
    for l in lines {
        let f: Vec<&str> = l.split(',').map(|c| c.trim().trim_matches('"')).collect();
        let (Some(t), Some(v)) = (f.get(ti), f.get(vi)) else { continue };
        if NaiveDate::parse_from_str(t, "%Y-%m-%d").is_err() {
            continue;
        }
        if let Ok(d) = parse_rate(v) {
            out.push((t.to_string(), d));
        }
    }
    out
}

impl Store {
    /// Store official rates (idempotent; an existing date is never overwritten).
    pub fn store_official_rates(&self, rows: &[(String, Decimal)]) -> Result<usize> {
        let ts = now();
        let mut n = 0;
        for (d, r) in rows {
            n += self.conn.execute(
                "INSERT OR IGNORE INTO fx_rates(base,quote,rate_date,rate,source,fetched_at) VALUES('USD','ILS',?1,?2,'boi',?3)",
                params![d, r.to_string(), ts],
            )?;
        }
        if n > 0 {
            self.audit("system", "fx_fetch", "USD/ILS", "ok", Some(&format!("{n} new")))?;
        }
        self.set_setting("fx_last_fetch", &ts)?;
        Ok(n)
    }

    pub fn set_manual_rate(&self, date: &str, rate: &str, note: &str, actor: &str) -> Result<()> {
        NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| StoreError::Invalid("bad date".into()))?;
        let r = parse_rate(rate)?;
        let note = note.trim();
        if note.is_empty() {
            return Err(StoreError::Invalid("a manual rate needs a note (where it came from)".into()));
        }
        let exists: Option<i64> = self
            .conn
            .query_row("SELECT id FROM fx_rates WHERE base='USD' AND quote='ILS' AND rate_date=?1 AND source='manual'", [date], |r| r.get(0))
            .optional()?;
        if exists.is_some() {
            return Err(StoreError::Invalid("a manual rate for this date exists; stored rates are not rewritten".into()));
        }
        self.conn.execute(
            "INSERT INTO fx_rates(base,quote,rate_date,rate,source,fetched_at,actor,note) VALUES('USD','ILS',?1,?2,'manual',?3,?4,?5)",
            params![date, r.to_string(), now(), actor, note],
        )?;
        self.audit(actor, "fx_manual_rate", date, "ok", Some(&format!("{r} ({note})")))
    }

    /// Rate to use for an activity day: the official rate published that day or the last one
    /// before it; a manual rate is used only when no official rate exists for that date.
    pub fn rate_for(&self, day: &str) -> Result<Option<FxRate>> {
        Ok(self
            .conn
            .query_row(
                "SELECT rate_date,rate,source,fetched_at,note FROM fx_rates WHERE base='USD' AND quote='ILS' AND rate_date<=?1
                  ORDER BY rate_date DESC, CASE source WHEN 'boi' THEN 0 ELSE 1 END LIMIT 1",
                [day],
                |r| Ok(FxRate { rate_date: r.get(0)?, rate: r.get(1)?, source: r.get(2)?, fetched_at: r.get(3)?, note: r.get(4)? }),
            )
            .optional()?)
    }

    pub fn latest_rate(&self) -> Result<Option<FxRate>> {
        self.rate_for("9999-12-31")
    }

    pub fn list_rates(&self, limit: u32) -> Result<Vec<FxRate>> {
        let mut st = self.conn.prepare("SELECT rate_date,rate,source,fetched_at,note FROM fx_rates WHERE base='USD' AND quote='ILS' ORDER BY rate_date DESC, source LIMIT ?1")?;
        let rows = st.query_map([limit], |r| Ok(FxRate { rate_date: r.get(0)?, rate: r.get(1)?, source: r.get(2)?, fetched_at: r.get(3)?, note: r.get(4)? }))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Convert an amount for an activity day. None when no valid rate exists (never 0).
    pub fn convert_usd(&self, usd: &str, day: &str) -> Result<Option<Converted>> {
        let Ok(u) = Decimal::from_str_exact(usd.trim()) else { return Ok(None) };
        let Some(r) = self.rate_for(day)? else { return Ok(None) };
        let rate = parse_rate(&r.rate)?;
        let (exact, disp) = usd_to_ils(u, rate);
        Ok(Some(Converted {
            usd: u.to_string(),
            ils: exact.to_string(),
            ils_display: disp.to_string(),
            rate: rate.to_string(),
            carried_forward: r.rate_date.as_str() < day,
            rate_date: r.rate_date,
            rate_source: r.source,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    const CSV: &str = "SERIES_CODE,FREQ,BASE_CURRENCY,COUNTER_CURRENCY,UNIT_MEASURE,DATA_TYPE,DATA_SOURCE,TIME_COLLECT,CONF_STATUS,PUB_WEBSITE,UNIT_MULT,COMMENTS,TIME_PERIOD,OBS_VALUE,RELEASE_STATUS
RER_USD_ILS,D,USD,ILS,ILS,OF00,BOI_MARKETS,,F,,0,,2026-12-10,3.612,
RER_USD_ILS,D,USD,ILS,ILS,OF00,BOI_MARKETS,,F,,0,,2026-12-11,3.598,
RER_USD_ILS,D,USD,ILS,ILS,OF00,BOI_MARKETS,,F,,0,,2026-12-12,0,
RER_USD_ILS,D,USD,ILS,ILS,OF00,BOI_MARKETS,,F,,0,,bad-date,3.5,
";

    #[test]
    fn parses_boi_csv_by_column_name_and_skips_bad_rows() {
        let rows = parse_boi_csv(CSV);
        assert_eq!(rows, vec![("2026-12-10".into(), dec!(3.612)), ("2026-12-11".into(), dec!(3.598))]);
        assert!(parse_boi_csv("a,b\n1,2").is_empty());
        assert!(parse_boi_csv("").is_empty());
    }

    #[test]
    fn direction_rounding_and_days_without_publication() {
        let s = Store::open_in_memory().unwrap();
        assert_eq!(s.convert_usd("10", "2026-12-11").unwrap(), None, "no rate → unavailable, not zero");
        s.store_official_rates(&parse_boi_csv(CSV)).unwrap();
        // direction: 10 USD × 3.598 ILS/USD = 35.98 ILS (not 10 / 3.598)
        let c = s.convert_usd("10", "2026-12-11").unwrap().unwrap();
        assert_eq!((c.ils.as_str(), c.ils_display.as_str(), c.carried_forward), ("35.980", "35.98", false));
        // Saturday: last published rate, with its own date, marked as carried forward
        let sat = s.convert_usd("1", "2026-12-12").unwrap().unwrap();
        assert_eq!((sat.rate_date.as_str(), sat.carried_forward), ("2026-12-11", true));
        // rounding half away from zero, internal precision kept
        let (exact, disp) = usd_to_ils(dec!(0.125), dec!(3.0));
        assert_eq!((exact, disp), (dec!(0.375), dec!(0.38)));
        // re-fetch does not rewrite history
        s.store_official_rates(&[("2026-12-11".into(), dec!(3.7))]).unwrap();
        assert_eq!(s.rate_for("2026-12-11").unwrap().unwrap().rate, "3.598");
        // before the first known rate → unavailable
        assert_eq!(s.convert_usd("1", "2026-01-01").unwrap(), None);
    }

    #[test]
    fn manual_rates_are_marked_validated_and_lose_to_official() {
        let s = Store::open_in_memory().unwrap();
        assert!(s.set_manual_rate("2026-12-13", "0", "x", "owner").is_err());
        assert!(s.set_manual_rate("2026-12-13", "-3", "x", "owner").is_err());
        assert!(s.set_manual_rate("2026-12-13", "abc", "x", "owner").is_err());
        assert!(s.set_manual_rate("2026-12-13", "3.6", "", "owner").is_err());
        s.set_manual_rate("2026-12-13", "3.6", "bank statement", "owner").unwrap();
        assert!(s.set_manual_rate("2026-12-13", "3.7", "again", "owner").is_err());
        let r = s.rate_for("2026-12-14").unwrap().unwrap();
        assert_eq!((r.source.as_str(), r.rate.as_str()), ("manual", "3.6"));
        s.store_official_rates(&[("2026-12-13".into(), dec!(3.55))]).unwrap();
        assert_eq!(s.rate_for("2026-12-13").unwrap().unwrap().source, "boi");
    }
}
