# Progress

| Step (spec §14) | State |
|---|---|
| 1. Survey, requirements, ADR, capability map, test plan | done |
| 2. Windows base: UI, collector, SQLite, tray, permissions, launcher, audit | done in code; Windows verified only via CI (see QA_REPORT) |
| 3. Connections & adapters for 4 providers; health checks | connection checks + normalization done; per-provider API traffic collection **not done** (needs gateway) |
| 4. Chrome extension + local comms; native, WSL, Docker | extension + native host done (unverified on live sites); WSL/Docker detection only |
| 5. Normalization, dedup, costs, budgets, stop, alerts | done (price catalog empty by design) |
| 6. Full UI per mockup, reports, export, privacy, backups | done except PDF export and charts over time |
| 7. CI, installer, signed update flow | CI + unsigned installer done; signing/updater blocked on keys |
| 8. QA rounds, fixes, docs, handoff | round A done locally; B/C depend on Windows CI |

- 2026-12-11 v0.1.1: price catalog, Windows launcher fix, real-time banner, project auto-detect hook, budget hints.
- 2026-12-11 v0.1.2: API gateway with pre-send budgets, billing import + reconciliation, signed-update pipeline (needs key), Docker/WSL managed runs.
- 2026-12-14 business layer (schema v7): subscriptions + ON/OFF, conversation names, clients/projects/work items, hours and hour
  bank, USD/ILS, daily charts, client reports (PDF), background loop guard, appearance, connection check. See CHANGELOG.
