//! Faults found in the review of 2026-12-25: prices, budgets, timers and export.
use geeknet_core::model::Observation;
use geeknet_core::store::{Budget, Filter, PreflightCtx, Store, StoreError};
use geeknet_core::usage::NormalizedUsage;
use rusqlite::Connection;
use rust_decimal::Decimal;
use std::str::FromStr;

fn obs(id: &str, provider: &str, model: &str, input: u64, output: u64) -> Observation {
    Observation {
        source: "test".into(),
        source_event_id: id.into(),
        provider: Some(provider.into()),
        provider_request_id: Some(id.into()),
        model_reported: Some(model.into()),
        usage: NormalizedUsage { input_total: Some(input), output_total: Some(output), ..Default::default() },
        event_time: Some("2026-12-24T10:00:00Z".into()),
        is_final: true,
        ..Default::default()
    }
}

fn budget(kind: &str, value: &str, limit: &str) -> Budget {
    Budget { id: 0, name: kind.into(), scope_kind: kind.into(), scope_value: Some(value.into()), period: "month".into(), limit_amount: limit.into(), currency: "USD".into(), thresholds: vec![100], hard_block: true }
}

fn cost_of(s: &Store, model: &str) -> Option<Decimal> {
    s.list_requests(&Filter { model: Some(model.into()), ..Default::default() }).unwrap()[0].cost_amount.as_deref().map(|c| Decimal::from_str(c).unwrap())
}

#[test]
fn a_newer_model_never_gets_the_price_of_an_older_one() {
    let mut s = Store::open_in_memory().unwrap();
    s.seed_prices().unwrap();
    let cases = [("claude-opus-5-6", Some("1.2")), ("claude-opus-5-6-20261201", Some("1.2")), ("claude-opus-5", Some("1.5")), ("claude-opus-5-20260701", Some("1.5")), ("claude-opus-5-5", Some("1.2")), ("claude-opus-5-9", None)];
    for (i, (model, want)) in cases.iter().enumerate() {
        s.ingest(&obs(&format!("r{i}"), "anthropic", model, 50_000, 50_000)).unwrap();
        assert_eq!(cost_of(&s, model), want.map(|w| Decimal::from_str(w).unwrap()), "{model}");
    }
    let mut cached = obs("c", "anthropic", "claude-sonnet-5-6", 1_000_000, 0);
    cached.usage.cache_read = Some(1_000_000);
    s.ingest(&cached).unwrap();
    assert_eq!(cost_of(&s, "claude-sonnet-5-6"), Some(Decimal::from_str("0.1").unwrap()));
}

/// An installed app already holds the old list and costs worked out from it.
#[test]
fn an_upgrade_corrects_costs_that_came_from_the_old_list() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("c.sqlite");
    let mut s = Store::open(&p).unwrap();
    let raw = Connection::open(&p).unwrap();
    for (pat, manual) in [("claude-opus-5*", 0), ("claude-sonnet-5*", 1)] {
        raw.execute(
            "INSERT INTO price_catalog(provider,model_pattern,effective_from,currency,input_per_mtok,cache_read_per_mtok,cache_write_per_mtok,output_per_mtok,source,manual,min_prompt_tokens)
             VALUES('anthropic',?1,'2026-12-11','USD','5','0.5','6.25','25','https://old',?2,0)",
            rusqlite::params![pat, manual],
        )
        .unwrap();
    }
    s.ingest(&obs("a", "anthropic", "claude-opus-5-6", 50_000, 50_000)).unwrap();
    let mut told = obs("b", "anthropic", "claude-opus-5-6-20261201", 50_000, 50_000);
    told.source_cost_usd = Some("9.99".into());
    s.ingest(&told).unwrap();
    assert_eq!(cost_of(&s, "claude-opus-5-6"), Some(Decimal::from_str("1.5").unwrap()));

    s.seed_prices().unwrap();
    assert_eq!(cost_of(&s, "claude-opus-5-6"), Some(Decimal::from_str("1.2").unwrap()));
    assert_eq!(cost_of(&s, "claude-opus-5-6-20261201"), Some(Decimal::from_str("9.99").unwrap()), "a cost the tool reported itself stays");
    let left: Vec<_> = s.price_catalog().unwrap().into_iter().filter(|e| e.source == "https://old").map(|e| e.model_pattern).collect();
    assert_eq!(left, ["claude-sonnet-5*"], "a price the owner entered by hand stays");
    assert_eq!(s.seed_prices().unwrap(), 0, "the next start changes nothing");
}

#[test]
fn a_model_budget_counts_requests_answered_with_a_dated_id() {
    let mut s = Store::open_in_memory().unwrap();
    s.seed_prices().unwrap();
    s.add_budget(&budget("model", "gpt-6-sol", "1")).unwrap();
    let mut o = obs("1", "openai", "gpt-6-sol-2026-11-01", 5_000_000, 0);
    o.model_requested = Some("gpt-6-sol".into());
    o.event_time = None;
    s.ingest(&o).unwrap();
    let ctx = PreflightCtx { provider: "openai".into(), model: Some("gpt-6-sol".into()), ..Default::default() };
    assert!(matches!(s.preflight(&ctx, "r", Some(Decimal::from_str("0.5").unwrap())), Err(StoreError::BudgetExceeded(_))));
}

#[test]
fn a_restart_releases_budget_held_by_requests_that_died() {
    let mut s = Store::open_in_memory().unwrap();
    let id = s.add_budget(&budget("provider", "anthropic", "10")).unwrap();
    s.reserve(id, "crashed", Decimal::from_str("9.9").unwrap()).unwrap();
    s.recover_after_restart().unwrap();
    assert_eq!(s.budget_status().unwrap()[0].reserved, "0");
}

#[test]
fn an_export_holds_every_request() {
    let mut s = Store::open_in_memory().unwrap();
    for i in 0..1500 {
        s.ingest(&obs(&format!("r{i}"), "anthropic", "claude-opus-5", 1, 1)).unwrap();
    }
    let all = s.list_all_requests(&Filter::default()).unwrap();
    let ids: std::collections::HashSet<_> = all.iter().map(|r| r.id.clone()).collect();
    assert_eq!((all.len(), ids.len()), (1500, 1500), "none is missing and none appears twice");
}
