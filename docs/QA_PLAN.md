# QA plan

Three rounds (spec §15): A first verification; B re-run failures + relevant regression; C final acceptance on a fixed commit incl.
Windows installer smoke. Paid live provider calls are off by default. Fixtures/mocks for normal tests.

| Area | Test(s) | Where |
|---|---|---|
| Usage normalization | per-provider subset/separate semantics, unknown ≠ 0 | `crates/core/src/usage.rs` |
| Streaming | cumulative frames → one request, max not sum | `tests/store.rs::streaming_cumulative_frames_count_once` |
| Ingestion | duplicate, replay, cross-source merge, counter reset | `tests/store.rs`, `collector/tests/server.rs` |
| Reconciliation | billing vs requests compared not summed; duplicate import ignored | `tests/store.rs::reconciliation_compares_not_adds` |
| Models | requested/reported/displayed separate; Auto unknown | `ui.test.tsx`, `RequestDetails` |
| Accounts | start unverified, invalid status rejected, details redacted, no fake check for subscriptions | `tests/store.rs`, `providers.rs` |
| Pricing | date selection, exact vs prefix, missing component | `pricing.rs` |
| Budget | 16 concurrent reservations vs 10 limit → exactly 10 | `tests/store.rs::concurrent_reservations_cannot_overspend` |
| Stop | graceful, forced, descendants, outsider survives, already exited; Windows Job Object | `crates/launcher` (+ Windows CI) |
| Security | no token / wrong token / foreign Origin rejected; auth before parse; loopback bind | `collector/tests/server.rs` |
| Privacy | redaction of keys/headers/URLs/cookies; CSV formula injection; prompts ignored | `redact.rs`, `export.rs`, `otlp.rs` |
| Resilience | restart → runs unknown, never restarted; backup/restore; downgrade guard; integrity check | `tests/store.rs` |
| Extension/native | framing, allowlist, selector failure not ingested, app down reported | `collector/src/native.rs` |
| UI | RTL, LTR switch, demo labelling, detail view doesn't add rows, disabled buttons have reasons; screenshots 1920/1366/125% | `ui.test.tsx`, `qa-evidence/screens` |
| Load | 10,000 requests ingest + paginated query + summary | `tests/store.rs::ten_thousand_records_query_fast` |
| Desktop E2E | real app under Xvfb: launch + stop managed run via UI; collector 401/403 | manual run, screenshots |
| Windows | CI: tests + installer build + app start + collector 401 | `.github/workflows/ci.yml` |
Not covered yet: real Windows 11 PC install/upgrade, tray interaction test, DPI 150% on Windows, screen reader pass, live provider checks,
update flow (not implemented), CPU/RAM soak.
