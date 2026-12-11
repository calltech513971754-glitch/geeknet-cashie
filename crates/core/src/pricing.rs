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
    /// Long-context tier: this entry applies when the request's prompt has at least this many
    /// tokens (0 = base tier). The highest matching tier wins.
    #[serde(default)]
    pub min_prompt_tokens: u64,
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

/// Choose the entry for this model effective on `at`: exact match beats prefix match, longer
/// prefix beats shorter, newest effective date wins, then the highest long-context tier that the
/// prompt size reaches.
pub fn select<'a>(catalog: &'a [PriceEntry], provider: &str, model: &str, at: NaiveDate, prompt_tokens: u64) -> Option<&'a PriceEntry> {
    catalog
        .iter()
        .filter(|e| e.matches(provider, model) && e.effective_from <= at && e.min_prompt_tokens <= prompt_tokens)
        .max_by_key(|e| (!e.model_pattern.ends_with('*'), e.model_pattern.len(), e.effective_from, e.min_prompt_tokens))
}

pub fn estimate(catalog: &[PriceEntry], provider: &str, model: Option<&str>, at: NaiveDate, usage: &NormalizedUsage) -> Result<CostEstimate, NoEstimate> {
    if usage.is_empty() {
        return Err(NoEstimate::NoUsage);
    }
    let model = model.ok_or(NoEstimate::NoModel)?;
    let p = select(catalog, provider, model, at, usage.input_total.unwrap_or(0)).ok_or(NoEstimate::NoPrice)?;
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
            min_prompt_tokens: 0,
        }
    }

    #[test]
    fn picks_price_by_request_date_and_exactness() {
        let cat = vec![entry("gpt-x*", "2026-01-01", dec!(1)), entry("gpt-x", "2026-01-01", dec!(2)), entry("gpt-x", "2026-06-01", dec!(3))];
        let d = |s: &str| s.parse::<NaiveDate>().unwrap();
        assert_eq!(select(&cat, "openai", "gpt-x", d("2026-03-01"), 0).unwrap().input_per_mtok, Some(dec!(2)));
        assert_eq!(select(&cat, "openai", "gpt-x", d("2026-07-01"), 0).unwrap().input_per_mtok, Some(dec!(3)));
        assert_eq!(select(&cat, "openai", "gpt-x-mini", d("2026-07-01"), 0).unwrap().input_per_mtok, Some(dec!(1)));
        assert!(select(&cat, "openai", "gpt-x", d("2025-01-01"), 0).is_none());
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
    fn long_context_tier_applies_only_above_threshold() {
        let mut hi = entry("gpt-x", "2026-01-01", dec!(4));
        hi.min_prompt_tokens = 272_001;
        let cat = vec![entry("gpt-x", "2026-01-01", dec!(2)), hi];
        let d: NaiveDate = "2026-02-01".parse().unwrap();
        assert_eq!(select(&cat, "openai", "gpt-x", d, 272_000).unwrap().input_per_mtok, Some(dec!(2)));
        assert_eq!(select(&cat, "openai", "gpt-x", d, 300_000).unwrap().input_per_mtok, Some(dec!(4)));
    }

    #[test]
    fn seed_catalog_is_well_formed() {
        let seed = crate::price_seed::seed();
        assert!(seed.len() > 40);
        for e in &seed {
            assert!(!e.manual && e.source.starts_with("https://"), "{e:?}");
            assert!(e.input_per_mtok.is_some() && e.output_per_mtok.is_some(), "{e:?}");
        }
        let d: NaiveDate = "2026-12-12".parse().unwrap();
        // Claude Code reports ids like claude-sonnet-5-5-20261001 / claude-haiku-5-5
        assert_eq!(select(&seed, "anthropic", "claude-sonnet-5-5", d, 10).unwrap().output_per_mtok, Some(dec!(10)));
        assert_eq!(select(&seed, "anthropic", "claude-opus-4-1-20250805", d, 10).unwrap().output_per_mtok, Some(dec!(75)));
        assert_eq!(select(&seed, "anthropic", "claude-opus-4-20250514", d, 10).unwrap().output_per_mtok, Some(dec!(75)));
        assert_eq!(select(&seed, "anthropic", "claude-opus-4-5-20251101", d, 10).unwrap().output_per_mtok, Some(dec!(25)));
        assert_eq!(select(&seed, "anthropic", "claude-haiku-5-5", d, 150_000).unwrap().input_per_mtok, Some(dec!(0.5)));
        assert_eq!(select(&seed, "openai", "gpt-4o-mini-2024-07-18", d, 10).unwrap().output_per_mtok, Some(dec!(0.60)));
        assert_eq!(select(&seed, "openai", "gpt-4o-2024-08-06", d, 10).unwrap().output_per_mtok, Some(dec!(10)));
        assert_eq!(select(&seed, "google", "gemini-2.5-pro", d, 250_000).unwrap().output_per_mtok, Some(dec!(15)));
        assert_eq!(select(&seed, "xai", "grok-4.7", d, 200_000).unwrap().input_per_mtok, Some(dec!(4)));
        // before the checked date there is no price (we do not back-date)
        assert!(select(&seed, "xai", "grok-4.7", "2026-01-01".parse().unwrap(), 0).is_none());
    }

    #[test]
    fn missing_price_component_is_not_zero() {
        let cat = vec![entry("gpt-x", "2026-01-01", dec!(2))];
        let u = NormalizedUsage { input_total: Some(10), cache_read: None, cache_write: Some(5), output_total: Some(1), reasoning: None };
        assert_eq!(estimate(&cat, "openai", Some("gpt-x"), "2026-02-01".parse().unwrap(), &u), Err(NoEstimate::MissingComponent("cache_write")));
        assert_eq!(estimate(&cat, "openai", Some("other"), "2026-02-01".parse().unwrap(), &u), Err(NoEstimate::NoPrice));
    }
}
