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

## Business layer (master prompt §1–22) — requirement → test
| Requirement | Implementation | Test | Kind |
|---|---|---|---|
| §3 conversation names, priority, rename, never merged | `core/subs.rs` resolve_title, sync_conversations | `titles_follow_priority_and_rename_keeps_usage`, `first_message_titles_are_redacted_and_short`, `first_prompt_names_an_unnamed_conversation_redacted_and_only_once`, UI `conversations` | unit + integration + UI |
| §4 several subscriptions, proven attribution, pending | `subs.rs` links, subscription_for_account | `three_subscriptions_same_provider_are_separate_and_off_is_per_subscription`, `switching_accounts_does_not_rewrite_history`, UI `unattributed activity waits` | unit + UI |
| §6 no double counting | ingest dedup by (source, id) | `tests/store.rs` duplicate/replay/cross-source tests | integration |
| §7 ON/OFF per subscription | gateway key hash, Claude gate hook, managed runs | `subscription_off_blocks_only_its_own_key_before_sending`, `claude_gate_hook_blocks_prompts_of_an_off_subscription_only`, `all_claude_subscriptions_off_blocks_unknown_sessions`, `api_keys_identify_their_connection_by_hash_only`, UI power test | integration + UI |
| §8 verified stop | launcher + run stop info | launcher tests (Linux, Windows CI Job Object) | integration |
| §9 60 s alert, atomic decision | `guard.rs` + background loop | `no_answer_in_60_seconds_stops…`, `continue_before_deadline_wins…`, `race_between_continue_and_timeout_has_one_winner` (×3), `monitor_mode_never_stops…`, UI loop guard tests | unit + UI |
| §10–11 clients/projects/items, statuses, timeline, progress | `biz.rs`, `timeline.rs` | `status_flow_keeps_completion_delivery_and_client_approval_apart`, `progress_comes_from_items_not_tokens`, `clients_projects_and_mappings` | unit |
| §12 daily charts, Jerusalem days, missing ≠ 0 | `timeline.rs` daily_series | `jerusalem_days_dst_midnight_late_events_and_missing_values`, `project_filter_ai_time_and_human_time`, `ten_thousand_events_stay_fast`, UI charts | unit + UI |
| §13–14 hours, bank, overage, waiver | `biz.rs` | `bank_10h_with_13h_worked_keeps_all_hours_and_overage_waiver`, `corrections_leave_a_trace_and_do_not_double_deduct`, `timer_start_pause_stop_and_client_separation`, `bank_without_rate_has_no_amounts…`, UI waiver error | unit + UI |
| §15 USD/ILS | `fx.rs` | `parses_boi_csv_by_column_name_and_skips_bad_rows`, `direction_rounding_and_days_without_publication`, `manual_rates_are_marked_validated_and_lose_to_official` | unit (fixture) |
| §16 branding | `brand.rs` | `logo_validation_rejects_bad_files`, `branding_defaults_to_geeknet_and_validates` | unit |
| §17 reports + PDF | `report.rs`, `src-tauri/pdf.rs` | `both_reports_agree…`, `issued_reports_do_not_change…`, `internal_cost_hidden_by_default…`, `long_and_empty_reports_render`, pdf tests (real Chromium) | unit + integration |
| §2 no page scrolling, themes, fonts | CSS + `appearance.ts` | Playwright sweep 1024×680 / 1366×768 / 1920×1080 over every screen and sub-tab, UI `appearance` tests | e2e (browser preview) |
| §18 provider status | `capabilities.ts`, connection check | UI + manual review | review |
