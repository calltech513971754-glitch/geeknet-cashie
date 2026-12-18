# CLAUDE.md — standing instructions for GeekNet_Cashier

- Product name is **GeekNet_Cashier** (English only). The repo is `geeknet-cashie` — do not rename it.
- Full requirements: `docs/PRODUCT_SPEC_HE.md` (Hebrew master spec). Current state: `docs/HANDOFF.md`, `docs/PROGRESS.md`.
- Work autonomously on a feature branch; small explained commits; never force-push; never merge to `main` or publish a release without the owner's OK.
- Honesty rules: mark every capability as tested / fixture-tested / unverified / planned / unsupported (`docs/CAPABILITIES.md`,
  `apps/desktop/src/capabilities.ts`). Unknown values are `null`/"לא ידוע", never 0. Never show an account as connected without a real check.
- Never add: TLS interception, cookie/session copying, scraping private APIs, killing processes by name, broad host permissions,
  open CORS, unauthenticated stop endpoints, secrets in code/logs/exports/extension bundle.
  One owner-approved exception (decision card, 2026-12-18): reading Gemini · Antigravity's quota from the Antigravity app's own
  local server on 127.0.0.1 (`antigravity_local.rs`): opt-in switch, off by default, read-only, token never stored or logged.
- Secrets live only in the OS credential store (keyring). Redact with `geeknet_core::redact` before logging/exporting.
- Tests before claiming done: `cargo test --workspace --release`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cd apps/desktop && npx tsc -p tsconfig.json && npx vitest run`. Paid live provider tests are off by default.
- QA follows three rounds (see `docs/QA_PLAN.md`); record real results in `docs/QA_REPORT.md` ("not run" ≠ "passed").
- Before context runs out, update `docs/HANDOFF.md`.
