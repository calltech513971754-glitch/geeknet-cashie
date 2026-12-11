//! Dated, editable price catalog and API cost estimation (spec §10).
//! A missing price stays missing: we never invent a number.

use crate::usage::NormalizedUsage;
use chrono::NaiveDate;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PriceEntry {
    pub provider: String,
    /// Exact model id, or a prefix ending in `*` (e.g. `claude-sonnet-*`).
    pub model_pattern: String,
    pub effective_from: NaiveDate,
    pub currency: String,
    /// Prices per one million tokens.
    pub input_per_mtok: Option<Decimal>,
    pub cache_read_per_mtok: Option<Decimal>,
    pub cache_write_per_mtok: Option<Decimal>,
    pub output_per_mtok: Option<Decimal>,
    pub source: String,
    pub manual: bool,
}

impl PriceEntry {
    pub fn matches(&self, provider: &str, model: &str) -> bool {
        if self.provider != provider {
            return false;
        }
        match self.model_pattern.strip_suffix('*') {
            Some(prefix) => model.starts_with(prefix),
            None => self.model_pattern == model,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CostEstimate {
    pub amount: Decimal,
    pub currency: String,
    pub price_source: String,
    pub price_effective_from: NaiveDate,
    pub manual_price: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum NoEstimate {
    NoUsage,
    NoModel,
    NoPrice,
    /// Usage has a component (e.g. cache writes) the catalog entry has no price for.
    MissingComponent(&'static str),
}

/// Choose the newest entry effective on `at` for this model. Exact match beats prefix match.
pub fn select<'a>(catalog: &'a [PriceEntry], provider: &str, model: &str, at: NaiveDate) -> Option<&'a PriceEntry> {
    catalog
        .iter()
        .filter(|e| e.matches(provider, model) && e.effective_from <= at)
        .max_by_key(|e| (!e.model_pattern.ends_with('*'), e.model_pattern.len(), e.effective_from))
}

pub fn estimate(catalog: &[PriceEntry], provider: &str, model: Option<&str>, at: NaiveDate, usage: &NormalizedUsage) -> Result<CostEstimate, NoEstimate> {
    if usage.is_empty() {
        return Err(NoEstimate::NoUsage);
    }
    let model = model.ok_or(NoEstimate::NoModel)?;
    let p = select(catalog, provider, model, at).ok_or(NoEstimate::NoPrice)?;
    let m = Decimal::from(1_000_000u64);
    let mut total = Decimal::ZERO;
    let part = |tokens: Option<u64>, price: Option<Decimal>, name: &'static str| -> Result<Decimal, NoEstimate> {
        match tokens {
            None | Some(0) => Ok(Decimal::ZERO),
            Some(t) => Ok(Decimal::from(t) * price.ok_or(NoEstimate::MissingComponent(name))? / m),
        }
    };
    total += part(usage.input_uncached(), p.input_per_mtok, "input")?;
    total += part(usage.cache_read, p.cache_read_per_mtok, "cache_read")?;
    total += part(usage.cache_write, p.cache_write_per_mtok, "cache_write")?;
    // Reasoning is a subset of output_total and billed as output: do not add it again.
    total += part(usage.output_total, p.output_per_mtok, "output")?;
    Ok(CostEstimate {
        amount: total.round_dp(6),
        currency: p.currency.clone(),
        price_source: p.source.clone(),
        price_effective_from: p.effective_from,
        manual_price: p.manual,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn entry(pattern: &str, from: &str, inp: Decimal) -> PriceEntry {
        PriceEntry {
            provider: "openai".into(),
            model_pattern: pattern.into(),
            effective_from: from.parse().unwrap(),
            currency: "USD".into(),
            input_per_mtok: Some(inp),
            cache_read_per_mtok: Some(dec!(0.5)),
            cache_write_per_mtok: None,
            output_per_mtok: Some(dec!(10)),
            source: "test fixture".into(),
            manual: true,
        }
    }

    #[test]
    fn picks_price_by_request_date_and_exactness() {
        let cat = vec![entry("gpt-x*", "2026-01-01", dec!(1)), entry("gpt-x", "2026-01-01", dec!(2)), entry("gpt-x", "2026-06-01", dec!(3))];
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert_eq!(select(&cat, "openai", "gpt-x", d("2026-03-01")).unwrap().input_per_mtok, Some(dec!(2)));
        assert_eq!(select(&cat, "openai", "gpt-x", d("2026-07-01")).unwrap().input_per_mtok, Some(dec!(3)));
        assert_eq!(select(&cat, "openai", "gpt-x-mini", d("2026-07-01")).unwrap().input_per_mtok, Some(dec!(1)));
        assert!(select(&cat, "openai", "gpt-x", d("2025-01-01")).is_none());
    }

    #[test]
    fn estimate_uses_decimal_and_does_not_double_count_cache_or_reasoning() {
        let cat = vec![entry("gpt-x", "2026-01-01", dec!(2))];
        let u = NormalizedUsage { input_total: Some(1_000_000), cache_read: Some(500_000), cache_write: None, output_total: Some(100_000), reasoning: Some(90_000) };
        let e = estimate(&cat, "openai", Some("gpt-x"), "2026-02-01".parse().unwrap(), &u).unwrap();
        // 0.5M*2 + 0.5M*0.5 + 0.1M*10 = 1 + 0.25 + 1 = 2.25
        assert_eq!(e.amount, dec!(2.25));
    }

    #[test]
    fn missing_price_component_is_not_zero() {
        let cat = vec![entry("gpt-x", "2026-01-01", dec!(2))];
        let u = NormalizedUsage { input_total: Some(10), cache_read: None, cache_write: Some(5), output_total: Some(1), reasoning: None };
        assert_eq!(estimate(&cat, "openai", Some("gpt-x"), "2026-02-01".parse().unwrap(), &u), Err(NoEstimate::MissingComponent("cache_write")));
        assert_eq!(estimate(&cat, "openai", Some("other"), "2026-02-01".parse().unwrap(), &u), Err(NoEstimate::NoPrice));
    }
}
