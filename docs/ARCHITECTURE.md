# Architecture

```
 Claude Code ──OTLP http/json + Bearer──┐
 Chrome ext ──native messaging──> native host ──HTTP + Bearer──┐
                                                               v
                       ┌──────────── collector (axum, 127.0.0.1:47821) ─────────────┐
                       │ auth (constant-time) · rejects Origin · 4 MiB body cap      │
                       │ bounded queue (10k) → 503 when full (exporters retry)       │
                       └────────────────────────────┬───────────────────────────────┘
                                                    v single writer thread
                                      SQLite (WAL) cashier.sqlite  ── demo.sqlite (separate)
                                                    ^
 React UI ──Tauri IPC (typed commands only)──> Tauri host ── keyring (keys, collector token)
                                                    │
                                                    └── launcher: ManagedProcess (Job Object / process group)
```

Components (spec §4):
- **Desktop UI** `apps/desktop/src` — React + TypeScript, RTL Hebrew default. Talks only through typed Tauri commands (`api.ts`).
  In a plain browser it uses a labelled demo backend (`preview.ts`) for screenshots/UI tests.
- **Local collector** `crates/collector` — OTLP/HTTP JSON logs (Claude Code `api_request`/`api_error` events), `/ingest/observation`
  for the native host, `/health`. Metrics are accepted as liveness only and never added to totals (they duplicate events).
- **Managed launcher** `crates/launcher` — owns the process tree it starts; stop = polite → bounded wait → forced tree termination.
- **Provider adapters** — normalization in `crates/core/src/usage.rs`; connection checks in `apps/desktop/src-tauri/src/providers.rs`.
- **Browser extension** `extension/` — allowlisted hosts, updatable selectors, health reporting; native messaging (no secret in bundle).
- **Controlled API gateway** — not implemented yet (planned; only for tools with a documented base-URL override).
- **Device connector** — not implemented yet (planned: authenticated pairing, encrypted, no public port).

Data model (spec §5): `observations` (raw per-source, unique `(source, source_event_id)`), `requests` (canonical, unique
`(provider, provider_request_id)`), `billing_records` (aggregates, reconciliation only). Usage merges field-wise max (never sum)
across observations of the same request. Requests without provider/correlation id are never merged (`match_certainty = unmatched`).

Money: `rust_decimal` strings end-to-end; currency kept per row; budgets ignore rows in another currency (counted as "without cost").
Run states: running, stop_requested, cancelled_locally, cancellation_confirmed, completed, failed, unknown — transitions validated;
after restart, previously running rows become `unknown` and are never restarted.
