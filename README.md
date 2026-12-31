# GeekNet_Cashier

Local desktop app (Windows 11 first; shared base for macOS and Linux) that monitors AI tool
activity, token usage and spend across **Claude / Anthropic, ChatGPT / OpenAI, Gemini / Google and Grok / xAI**,
and stops activity **that it started itself**.

Status: **early foundation (v0.1.0, unsigned, not yet installed on a real Windows 11 PC).**
See `docs/CAPABILITIES.md` for exactly what is implemented and how it was tested, and `docs/QA_REPORT.md` for real results.

## What works today
- Claude Code usage via its official OpenTelemetry export to a local, token-protected collector on `127.0.0.1:47821`
  (one-click, backed-up merge into `~/.claude/settings.json`, or automatic for tools launched from the app).
- Per-provider usage normalization (cache and reasoning tokens are never double counted), idempotent ingest,
  cross-source de-duplication by provider request id, dated price catalog with `rust_decimal` money, unknown ≠ 0.
- Accounts per provider (several per tab), API keys stored only in the OS credential store, free connection checks.
- Budgets (day/month, 50/80/100% thresholds, optional hard block with atomic reservation for managed requests).
- Deterministic anomaly rules (retry storms, repeated requests, low cache on big context, rate spikes).
- Managed launcher: start a tool, stop exactly its process tree (Windows Job Object / Unix process group); kill switch.
- Hebrew RTL UI matching the approved mockup, English LTR, Arabic prepared. Tray icon. Demo mode in a separate DB.
- Chrome MV3 extension + native messaging host: reads only the *visible model name* on allowlisted sites, and the quota numbers on the owner's own Grok and Claude usage pages.
- CSV export with formula-injection protection, backups, retention purge, audit log.

## Not done yet (honest list)
API traffic gateway for OpenAI/Gemini/xAI/Anthropic API calls, provider billing import, multi-PC pairing,
WSL/Docker control (detection only), signed installer and auto-update, PDF export, real-machine Windows test.

## Run / build
```bash
# prerequisites: Rust stable, Node 22; on Linux: libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev
cd apps/desktop && npm ci
npx tauri dev                      # run the app
npx tauri build --bundles nsis,msi # Windows installer (unsigned)
```
Tests:
```bash
cargo test --workspace --release          # Rust: core, collector, launcher, desktop
cd apps/desktop && npx tsc -p tsconfig.json && npx vitest run
cargo clippy --workspace --all-targets -- -D warnings
```
CI (`.github/workflows/ci.yml`) runs all tests on Windows, Ubuntu and macOS and builds an unsigned Windows installer artifact.

## Layout
```
crates/core        domain model, normalization, SQLite store + migrations, pricing, budgets, anomalies, redaction, CSV
crates/collector   loopback OTLP/HTTP JSON receiver, Claude Code settings merge, Chrome native messaging host
crates/launcher    managed process tree (Job Objects / process groups)
apps/desktop       Tauri 2 host (src-tauri) + React/TypeScript UI
extension          Chrome MV3 extension
docs               spec (Hebrew), architecture, ADRs, capabilities, security, QA, release, sources, handoff
```
Repository visibility: **public**. Never commit keys, user data or private assets.
