# Handoff — 2026-12-11 (v0.1.3)

Branch: `feat/windows-foundation` (repo `calltech513971754-glitch/geeknet-cashie`, public). `main` is still empty; nothing merged, no release.

## State
Rust workspace (`crates/core`, `crates/collector`, `crates/launcher`, `apps/desktop/src-tauri`), React UI (`apps/desktop/src`),
Chrome extension (`extension/`), CI (`.github/workflows/ci.yml`), signed-release workflow (`.github/workflows/release.yml`), docs (`docs/`).

v0.1.1–0.1.2 added: dated official price catalog (schema v2), Claude Code project auto-detection via a `SessionStart` http hook
(schema v3), Windows PATH/PATHEXT launcher fix, home real-time banner, budget disabled reasons, local API gateway (127.0.0.1:47822)
with atomic multi-budget preflight, admin billing import + reconciliation, conditional signed updater, Docker/WSL managed runs.

v0.1.3 (branch `claude/project-thread-pj4wyf`, PR into `feat/windows-foundation`): owner's logo, "Main Cashier" label,
"Stop now" per agent (no grace), loop guard popup (siren/countdown/auto-stop/continue/DND), Codex CLI (GPT) token telemetry,
bilingual guide, pre-migration DB backup, automatic signed releases on push to `main` + in-app auto-install.

v0.1.4 work (branch `claude/project-thread-wpavpk`, PR into `main`, 2026-12-12): subscription windows (5-hour / weekly %
used and reset time) per Claude account, conversation names, per-request tokens/account/name in Live activity. Source: Claude Code
status line JSON relayed by `~/.claude/geeknet-statusline.ps1|.sh` to `POST /hooks/claude/statusline`; schema v4
(`session_meta`, `plan_limit_snapshots`, `account_labels`). Only works where the Claude Code CLI runs with a Pro/Max/Ultra
sign-in; not for claude.ai web / Claude desktop chat, not for Codex/Gemini/Grok (no official source). Merging to `main`
auto-publishes a release → needs the owner's OK.

## Owner's PC (RC read-only check, 2026-12-11)
v0.1.0 installed and running; `~/.claude/settings.json` already points Claude Code telemetry at the collector; **Claude Code CLI is
not installed** (only the Claude desktop app) — that is why no real-time data appears. Owner was told the official install command.

## Verified
See `docs/QA_REPORT.md` (round A local incl. real Docker daemon test; rounds B/C = CI).

## Blockers needing the owner
1. Install Claude Code CLI on the PC, then press "enable project detection" on Home (adds the hook) and restart Claude Code.
2. API / Admin keys for live checks and billing import (entered in the app only, never in chat).
3. Updater signing key (+ optional Authenticode cert) as GitHub Secrets/Variable (docs/RELEASE_AND_UPDATE.md). The cloud
   session cannot reach the Actions secrets API; it must be done from the owner's machine (gh) or the GitHub web UI.
   After that, every push to `main` auto-publishes a signed update.
4. (done) Original GeekNet logo received 2026-12-11: `apps/desktop/brand/geeknet-logo-original.png`; UI uses a trimmed transparent copy; app icon = the logo's connector mark on a white tile.
5. Merge to `main` / tag a release — only with the owner's OK.

## Next steps
Live verification of gateway against real providers (paid, off by default); OpenAI costs response shape re-verify; telemetry from
inside Docker/WSL; extension selectors on live sites; PDF export; pre-migration auto-backup; CPU/RAM soak on Windows.
