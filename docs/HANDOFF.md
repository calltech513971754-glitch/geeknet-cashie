# Handoff — 2026-12-15 (web counting, branch `claude/web-counting-fixes`)

Owner's PC, read-only check of `%APPDATA%\net.geeknet.cashier\cashier.sqlite` (0.1.21 installed):
- Claude Code CLI: 457 requests with tokens (Opus/Sonnet/Haiku 5.5), last 2026-12-14 15:10 UTC; plan windows: 38 snapshots.
- Grok Build desktop: 2 requests, tokens unknown (the app stores 0). Grok Bot desktop 1.11.1 installed but signed out, no usage.
- Web (extension): native host contacted twice from chatgpt.com, result "ok", but **0 web rows**: page reports with no model
  label are answered ok/not ingested. Fixed here (status honesty + send selectors + no cookie-banner counts).
- Codex, Gemini CLI, Grok CLI, API gateway: no data (no requests in the DB).
Live selector check (built-in browser, signed out): send buttons OK on ChatGPT, Gemini (he), Grok; model label found only on
Gemini. Signed-in pages and claude.ai still unverified.
Next: owner reloads the extension (0.2.2) after the update, sends one message on each site, checks Settings → חיבור כלים.

# Handoff — 2026-12-14 (business layer, schema v7)

Branch `claude/project-thread-zvtotw` (from `main` 5c046b1 = 0.1.16). Owner gave standing approval for merges/releases.

## What this branch adds
Master prompt sections 1–22: subscriptions with per-subscription ON/OFF (`core/subs.rs`, gateway key-hash gate, Claude Code
`UserPromptSubmit`/`PreToolUse` http gate at `/hooks/claude/gate`), conversation names (`conversations` table, first-prompt
titles from the gate hook), clients/projects/work items/time/hour bank/billing decisions (`core/biz.rs`), daily series and
project timeline in Asia/Jerusalem (`core/timeline.rs`), Bank of Israel USD/ILS (`core/fx.rs`), branding (`core/brand.rs`),
client reports + PDF via system Edge/Chrome (`core/report.rs`, `src-tauri/pdf.rs`), background loop guard with stored
deadlines (`core/guard.rs`, `src-tauri/biz_cmds.rs::spawn_background`), UI pages Conversations / Clients / Charts /
Subscriptions / Connection check, Settings tabs Appearance / Reports & rate / Loop guard. Docs: `BUSINESS_GUIDE_HE.md`,
`CONTROL_AND_LIMITS_HE.md`, `INSTALL_UPGRADE_BACKUP_HE.md`, QA in `QA_REPORT.md` (3 rounds).

## Owner actions after updating
1. Accounts → מנויים ושליטה: add a subscription per provider account; link identities from "ממתין לשיוך".
2. Settings → חיבור כלים → Claude Code → "הגדר" once more (adds the ON/OFF hook), restart Claude Code.
3. Settings → דוחות ושער דולר: business details + logo; press "משוך עכשיו" to check the Bank of Israel rate.
4. Accounts → בדיקת חיבורים: see exactly why Grok/Gemini web are not counted (usually: extension not loaded in the Chrome
   profile actually used).

## Open / next
- Verify on Windows: Edge PDF printing, BOI live fetch, Claude Code honouring the gate hook, upgrade 0.1.16 → this.
- Roles: single owner (`actor_roles` setting); multi-user UI not built.
- Antigravity, Codex bonus reset, several Claude accounts on one PC (stage 3) still need the customer's PC.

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

## 2026-12-13: other providers (Codex, Gemini, Antigravity, Grok)
Built (fixture-tested only, not yet seen with a real account): `crates/collector/src/codex_logs.rs` (Codex session files:
tokens + plan quota, no setup), `gemini_settings.rs` + `gemini_observation` (Gemini CLI OTLP), `tool_status` command and badges.

Research by the owner's PC session (docs read, nothing executed unless stated). Build only the documented, local routes:
- Claude per-model weekly %: send `/usage` (`claude -p /usage --output-format stream-json --verbose --no-session-persistence`);
  the assistant message carries `usage_report.rate_limits.limits[]` (`kind` session | weekly_all | weekly_scoped, `percent`,
  `resets_at`, `scope.model.display_name`). Experimental per Anthropic (code.claude.com/docs/en/agent-sdk/typescript#sdkusagereport).
  Real run on the owner's PC: exit 1, "Not logged in" (Claude Code bundled with the desktop app has no login of its own, and
  `claude` is not on PATH). Check `is_error` and presence of `usage_report`, not `subtype`. Needs a "log in to Claude Code" state.
  Two subscriptions on one PC: one `CLAUDE_CONFIG_DIR` per account (official).
- Codex bonus reset / authoritative limits: `codex app-server` JSON-RPC `account/rateLimits/read` (`rateLimitResetCredits`).
  NEVER call `account/rateLimitResetCredit/consume`. Old rollouts may be `.jsonl.zst` (not read yet). WSL has its own home.
- Antigravity: `agy usage --json` (CLI 1.5.22+) or its statusLine JSON (`quota.<bucket>.remaining_fraction`, `reset_time`) in
  `~/.gemini/antigravity-cli/settings.json`. Field names of `agy usage --json` undocumented: capture a real sample first.
- Grok Build tokens: OTel (`GROK_EXTERNAL_OTEL=1` + standard OTEL_* env). Weekly %: no documented machine source; link to
  grok.com usage page instead.
- Do NOT use (private endpoints / stored credentials): api.anthropic.com/api/oauth/usage, chatgpt.com/backend-api/wham/usage,
  Antigravity language server / cloudcode-pa, cursor.com or cli-chat-proxy.grok.com billing endpoints.
- Unverified risk: if Codex copies earlier `token_count` lines into a new rollout file when a session is forked or resumed, those
  tokens would count twice (`session:total` ids differ). Check with a real forked session.
- Built 2026-12-13: Claude `/usage` runner (`apps/desktop/src-tauri/src/claude_usage.rs`, parser in `crates/core/src/plan.rs`
  `parse_usage_run`). Still open from the research list: Codex bonus reset (app-server), Antigravity, Grok Build OTel, several
  Claude accounts per PC, `--strict-mcp-config` to speed the 12 s run (untested).

## 2026-12-13 (later): Grok Build
- The "Grok Build" desktop app on the owner's PC is Cursor-based (installs to `%LOCALAPPDATA%\Programs\cursor`, data in
  `%APPDATA%\Cursor`), no `~/.grok`, no OTEL. `crates/collector/src/grok_desktop.rs` reads `state.vscdb` read-only
  (`cursorDiskKV`, keys `bubbleId:<conversation>:<message>`; type 1 = user message). Tokens there are 0 on the free plan.
  `composerData.contextTokensUsed` is context size, not usage: do not sum it.
- The real xai-org Grok Build CLI has a documented external OTEL stream (protobuf only, headers only via env): handled by
  `/grok/<derived key>/v1/logs` + `grok_settings.rs`. Unverified against the real CLI.
- No documented source for Grok subscription quota. Do not use cursor.com / grok.com billing endpoints.
- Extension is per Chrome profile; 0.2.1 injects into open tabs. Selectors still unverified on live sites.
