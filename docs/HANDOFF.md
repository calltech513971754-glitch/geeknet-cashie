# Handoff — 2026-12-31 (Ultra, not Max)

- `claude_usage.rs::plan_by_limits`: "max" + a weekly limit + no five-hour limit in the same `/usage` answer = "ultra". A check that did
  not read the limits keeps the "ultra" found before (`save_claude_sign_ins`). An Ultra account Anthropic has not verified yet still
  has a five-hour limit and is shown as Max until it is verified.

# Handoff — 2026-12-31 (Duet's own row)

- `extension/src/content.js::claudeUsage` → native kind `browser_claude_usage` → `/ingest/claude_usage` → `claudepage.rs`, which finds the
  account by the week shown on the page (reset within 5 minutes, percentage within 10 points, exactly one account). Windows
  `seven_day:Duet` and `one_day:Duet`; `PlanUsage.tsx::withDuet` shows the first as a row and drops readings whose week has passed.
- The credit ends 2027-01-08 (`DUET_CREDIT_END`); after that the card says again that Duet is inside the plan's percentages.
- Open: the extension on the live page (the owner has to reload it once in chrome://extensions).

# Handoff — 2026-12-31 (Duet and Dot)

- `AgentQuota.tsx`: one line on each Claude (Duet) and ChatGPT (Dot) card. No number: Duet is inside Claude's percentages, Dot's own
  allowance can't be read. `PlanUsage.tsx::fitWithAgents` keeps the layout as it was. If Codex ever reports a limit named "dot", it gets
  a normal row and the line goes away.
- Open: a real card on Windows; a session file of a task that Dot started (`thread_source` in `session_meta` may name it).

# Handoff — 2026-12-29 (several accounts, disconnected accounts)

- `claude_dirs.rs` finds the folders (the owner's own settings only, no other computer's paths). `claude_usage_run` asks every folder
  in one round; the usual folder is always asked without `CLAUDE_CONFIG_DIR`. `plan.rs::plan_usage` keeps accounts without an id apart by e-mail.
- `accountwatch.rs`: `watch_accounts(provider, answers, whole)`. "Signed out" is asked twice before it counts, a missing folder counts
  after two rounds, no answer changes nothing. `settings`: `account_watch`, `account_watch_ignored`.
- `accounts.rs`: signs in with the tool's own program in a console window; added accounts live in `<data>/claude-accounts/account-*`
  (`settings`: `claude_added_dirs`), are signed out by Claude Code itself, and only a folder made a moment ago is ever deleted.
- Open: a real sign-in, `claude.cmd` and the console on Windows.

# Handoff — 2026-12-29 (reports after QA)

- A report reads the requests once (`Store::report_ai`). 200,000 requests, 20,000 conversations, 20 projects and 100 tasks: 0.16 s
  (was 37 s on the same data). `cargo test -p geeknet-core --release --test perf_volume a_report -- --ignored --nocapture` with `PERF_SESSIONS=20000`.
- `preview_report` answers with the document, the hours check and the notes together. The slow commands run on their own thread and
  database connection (`report_cmds::in_background`), so the window does not wait.
- Logos: the uploaded picture stays in the settings. `logoCut.ts` draws the seen part when a report is made, and
  `LogoPlacement::for_report` refuses a cut logo without it. `brand::plain_picture` drops everything that is not the picture.
  A corrected version uses the pictures of the version before it.
- Open and share use a private copy of the checked bytes (`<data>/report-copies`). Copies and mail drafts go after a day, on the next
  use of the reports screen.
- A report covers up to 400 days. The number is a choice now, not a limit of the counting (`timeline::MAX_DAYS`).
- Open: the pages with the new content policy were not printed or shown in a real browser here; Windows CI prints samples.

# Handoff — 2026-12-29 (project summary, filters)

- `crates/core/src/projectsum.rs`: which requests belong to a project = the conversation's project, else its mapped folder, then the
  owner's changes (`settings`: `project_rules:<id>`). `choose_project_conversations` keeps only choices that differ from the automatic
  one. What to show: `settings` `project_view`. A conversation taken out is listed with its numbers, which are in no total.
- `subs.rs::list_conversations` reads in two steps (which fit, then the shown page) and `sync_conversations` does nothing when no
  connection wrote since the last time. 20,000 conversations over 200,000 requests: 15 ms, 255 ms right after a change (was 590).
  `PERF_SESSIONS=20000 cargo test -p geeknet-core --release --test perf_volume a_year -- --ignored --nocapture`.
- `projectsum.rs::Belongs` is the one rule of what a project counts: by (maker, session), with the changes by hand. The summary, the
  reports (tool table, tasks, models, AI time), the daily series, the list filter and the activity table all use it. The list shows
  on the row what was added or taken out by hand; "no project" lists what no project counts.
- Assigning a conversation (one, several, or from a timer) ends the choices by hand that would contradict it (`forget_choices`).
- `projectSum.ts` builds the words, the text and the CSV table; `export_project_csv` protects and writes it. `project.css` loads after `styles.css`.
- Open: not seen in a real window (1093x560, 760, 360 px), NVDA, the CSV in a real Excel.

# Handoff — 2026-12-29 (accounts, resets, reports inbox, sums)

- `crates/core/src/signin.rs`: which account each tool is signed in to here (`settings`: `sign_in:<provider>`, `sign_in_at:<provider>`;
  an answer older than 3 days says nothing). `plan.rs::mark_signed_in` ties cards to it; `offers.rs::concerns` decides what pops up.
  "Nobody is signed in" from Claude Code proves nothing about the Claude desktop app, so use in the last 7 days counts as "not known".
- `apps/desktop/src-tauri/src/codex_account.rs`: talks to `codex app-server` (documented by OpenAI). Reads every 10 minutes
  (switch in the card's info window). `codex_use_reset` runs only from the confirm button, checks the account again and repeats
  the same key when no answer came, so one reset is never used twice. NOT tried with a signed-in Codex or a real reset.
- `cloud/reports/`: the inbox of fault reports (Cloudflare Worker + KV). The address only takes reports. They are read inside the account.
- `crates/core/src/convsum.rs`: sums. API = the app's own gateway or a cost the provider billed; everything else is an estimate.
- `restore.rs` + `restore_cmds.rs`: staged copy, swap before the database opens, today's files put back on any failure. Not tried on Windows.
- `release.yml`: job `windows` builds, job `sign` signs and publishes; `.github/scripts/check-update.mjs` does the updater's checks.
- Open: real Windows (125%, 150%, notifications, restore), real plan words of Google and Grok, a person who reads Arabic, NVDA.
- Next ideas: an index on `requests(account_id, first_seen_at)` (main screen query 0.5 s at 200k requests), cleanup of old backups,
  look choices in the database, translation of the remaining screens.

# Handoff — 2026-12-29 (GeekNet look, bars, accessibility, languages of the frame)

`tokens.css` holds the GeekNet colours of the four themes and the two accessibility palettes; `styles.css` uses names only
(a test fails on a colour written in a screen, on text under 12 px and on a pair under 4.5 / 3). Choices live in
`appearance.ts` (localStorage `appearance`, v2, older choices are converted) and `bars.ts` (localStorage `bars`); neither is
part of the database backup. Layouts follow classes on `<html>` (`w-narrow`, `w-tablet`, `w-phone`, `h-short`, `h-shorter`),
because media queries don't know the display size; heights that JavaScript counts are in rem and `useSize` answers in
units of 100%. Every window (dialog) uses `useDialog` from `components/common.tsx`.
All texts of the frame are in `i18n.ts` as [Hebrew, Arabic, English]. Pages marked `hebrewOnly` in `screens.ts` are not
translated yet. Open: a person who reads Arabic, NVDA, real Windows at 125% and 150%, screenshots in the guide.

# Handoff — 2026-12-25 (news and offers)

New tab "חדשות ומבצעים" and a pop-up per offer. `crates/core/src/offers.rs` holds the list format, its validation, the answers
(`settings`: `offers_feed`, `offers_answers`, `offers_announced`, `offers_popup`; no migration) and the address of the public
list. `crates/core/offers.json` is the list that ships with the app and the example of the format. The app reads the list
25 s after the start and every 30 minutes (`offers_cmds.rs`); a file with an older `updated_at` is ignored, so every change of
the list must carry a newer time. An offer keeps its `id` for good: a new id pops up again.
`kind: "news"` shows in the tab only. `confirmed: true` only when the maker's own page was read.
Without a published hour: `ends_exact: false` and `ends_at` = the end of that day in Israel.
Open: the public address is live only after the owner's OK; tray, focus and chime on a real Windows PC.

# Handoff — 2026-12-17 (automatic conversation timers, schema v8)

Hour bank: every AI conversation gets its own timer the moment the app first sees it live (`crates/core/src/convtimer.rs`,
table `conversation_timers`, migration v8). Signals: Claude Code SessionStart hook and prompt/tool gate hook, and any live
observation with a session id (`collector/src/lib.rs::conv_timer_touch`); replayed activity older than 10 min starts nothing.
The background loop (`biz_cmds.rs::spawn_background`) ends idle timers (setting `conv_timer_idle_min`, default 15) and opens
the always-on-top pop-up `#timers` (`lib.rs::show_timers`, does not take focus) for new timers and ended unassigned ones.
Assigning a project (pop-up or Clients → שעות ובנק שעות) works while running or after the end; ended + assigned → one
draft time entry (approval → bank as before). "לא לחיוב" closes without an entry; <30 s unassigned timers are dropped.
Open: not yet run on the owner's PC (pop-up position/focus on Windows, real Claude Code/Codex/Grok sessions in parallel).

# Handoff — 2026-12-17 (v0.1.23, Grok Build tokens)

Grok Build desktop app is counted with real tokens, model, chat name and cost: `crates/collector/src/grok_daemon_log.rs`
reads `~/.grok/agent-host-daemon/daemon.log` (DEBUG "Setting token details" lines, tied to the chat by the turn and
`RunInference invocation=` lines before them; title from `sessions/<id>/meta.json`). PR 15 merged, v0.1.23 released and
verified on the owner's PC (exact match, see `docs/QA_REPORT.md`). `cargo run -p geeknet-collector --example grok_log_check`
prints totals per chat from a log for a manual comparison.

Open: undocumented log line, one app version seen (Cursor 3.34.14); classifier calls carry no counts; parallel chats and
log rotation never observed. Old chats in the Cursor state file stay without tokens. Codex is read when the owner first
uses it (no `~/.codex` yet). ChatGPT web: messages only, no local token source.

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
