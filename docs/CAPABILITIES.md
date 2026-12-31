# Capability matrix (by evidence, not intent) — v0.1.1, 2026-12-11

Legend: **T** implemented and tested in a real run · **F** tested against fixtures/mocks only (no live provider) ·
**U** implemented, not verified in this environment · **P** planned, not implemented · **N** not exposed by provider / unsupported.
Source of truth for the UI: `apps/desktop/src/capabilities.ts`.

| Provider / channel | Measure | Actual model | Cost | Subscription | History | Destination | Stop | Hard budget |
|---|---|---|---|---|---|---|---|---|
| Claude Code (CLI) | T (owner's PC 2026-12-14) | T | T (Claude Code's own estimate) | T (Pro/Max/Ultra: % used + reset time of 5-hour / weekly / per-model windows, seen on the owner's PC) | N (from setup on) | P | U on Windows / T on Linux (managed launch only) | N |
| Anthropic API (via local gateway) | F (mock upstream, JSON + SSE) | F | U (dated catalog estimate) | N | P | F (fixed host allowlist) | P (kill switch blocks new requests) | F |
| claude.ai (Chrome) | F (messages sent = requests, tokens unknown; extension → app's own exe as native host → collector tested; selectors unverified on live sites) | U | N | N | N | N | P | N |
| OpenAI Codex CLI / VS Code / app (local session files `~/.codex/sessions`, read-only; optional OTLP) | F (fixture `token_count` / `codex.sse_event`) | F | U (catalog estimate) | F (plan % + reset from `rate_limits`) | F (last 8 days of session files) | P | U (managed launch only) | N |
| Gemini CLI (OTLP `gemini_cli.api_response`) | F | F | U (catalog estimate) | N | N (from setup on) | P | U | N |
| Gemini · Antigravity CLI (documented statusLine payload: `quota` buckets, `conversation_title`, `context_window` totals) | F | F | N | F (quota % + reset per bucket) | N (from setup on) | N | N | N |
| OpenAI API (via local gateway) | F (Chat stream: only with include_usage) | F | U | N | P | F | P | F |
| ChatGPT (Chrome) | F (messages sent = requests, tokens unknown; extension → app's own exe as native host → collector tested; selectors unverified on live sites) | U ("Auto" → actual unknown) | N | N | N | N | P | N |
| Gemini API (via local gateway) | F | F | U | N | P | F | P | F |
| Gemini (Chrome) | F (messages sent = requests, tokens unknown; extension → app's own exe as native host → collector tested; selectors unverified on live sites) | U | N | N | N | N | P | N |
| xAI API (via local gateway) | F | F | U | N | P | F | P | F |
| Grok Build desktop app (local state file, read-only) | U (sent messages = requests; tokens unknown because the app stores 0; format undocumented, seen on one conversation) | U | N | N | U (last 8 days on first read) | N | N | N |
| Grok Build desktop app, new chats (`~/.grok/agent-host-daemon/daemon.log` DEBUG "Setting token details" lines, read-only; title from `sessions/<id>/meta.json`) | T on owner's PC (per-call input/output/cache tokens, model; undocumented log line, one app version; classifier calls carry no counts) | T | N | N | U (whole log on first read) | N | N | N |
| Grok Build CLI (OTLP protobuf `grok_code.api_request`) | F | F | N | N | N (from setup on) | N | U | N |
| Grok (Chrome) | F (messages sent = requests, tokens unknown; extension → app's own exe as native host → collector tested; selectors unverified on live sites) | U | N | N | N | N | P | N |

Connection checks (no model call, no token charge): Anthropic `GET /v1/models`, OpenAI `GET /v1/models`, Gemini `GET v1beta/models`,
xAI `GET /v1/api-key`; admin scopes: Anthropic usage report, OpenAI `/v1/organization/costs`. Status: **U** (code + unit test of status
mapping; never run against live providers in this environment — no keys were provided).

Other:
- Browser extension (v0.2.1, Windows Chrome/Edge): shipped inside the app; Settings → חיבור כלים → "אתרי AI בדפדפן" writes it to
  `%LOCALAPPDATA%\GeekNet_Cashier\browser-extension`, registers the app exe as native messaging host (HKCU only, fixed extension ID from
  the manifest `key`). The user loads the folder once (Developer mode → Load unpacked). Counts each sent message (Enter / send button),
  never the text. Not covered: Gemini in Chrome's side panel, desktop and phone apps.
- Subscription windows (v0.1.4): Claude Code passes `rate_limits.five_hour/seven_day` (`used_percentage`, `resets_at`) and
  `session_name` to its status line command. Our status line script relays that JSON to the loopback collector; only the plan
  windows, conversation name, model id and version are kept. Several subscriptions are told apart by the `user.account_uuid` /
  `user.email` that the same session's telemetry carries. Anthropic does not publish the plan size in tokens, so the app shows
  the reported percent and, separately, the tokens it counted itself inside the window. Codex: plan percent and reset time are read from the
  `rate_limits` block Codex writes into its own session files (fixture-tested). Gemini · Antigravity: Antigravity CLI status line (fixture-tested; Google forbids third-party calls to Antigravity endpoints, so the IDE is not covered). ChatGPT web/app, Gemini app/site, Grok Bot: no permitted source
  for subscription quota → **N**.
- Claude plan name: Claude Code's `auth status`; it says "max" for Ultra too, so Ultra is recognised by having no five-hour limit in `/usage` (fixture-tested; an unverified Ultra account is shown as Max).
- Claude weekly percent per model (e.g. Fable): Claude Code's own `/usage` command (`claude -p /usage --output-format stream-json`),
  every 10 minutes and on demand. Parser tested against the real output of Claude Code 2.1.345 on a Max plan (owner's PC,
  2026-12-13: zero cost, zero turns). The runner inside the app is **U** on Windows until seen in an installed build. Started
  without a shell; stops itself if a run ever shows a model turn or cost. Needs Claude Code logged in (`claude auth login`).
  One account per PC for now (several `CLAUDE_CONFIG_DIR`s: planned). claude.ai web chat / Claude desktop chat: not visible (no status line there).
- Docker managed run (**T** on Linux with a real Docker daemon: outsider container survived, see qa-evidence/logs/docker_stop_linux.txt; **U** on Windows Docker Desktop): container started with `--label geeknet.managed=<run_id>` and a unique
  name; stop = `docker stop` of the ids carrying exactly that label. Argument builder unit-tested (**F**).
- WSL managed run (**F** for the shell logic under plain `sh` on Linux; **U** on real WSL): command runs via `setsid`, pgid recorded in
  `/tmp/geeknet-<run_id>.pgid`; stop = TERM then KILL to that process group only. No `wsl --shutdown`/`--terminate`, no Docker-wide stop.
- Telemetry from inside Docker/WSL is not wired (their loopback is not the host's).
- Windows Job Object stop: compiled for Windows; Windows CI test `job_object_stops_child_and_grandchild_only` — see QA_REPORT for result.
  Known gap: a child that spawns descendants before `AssignProcessToJobObject` runs could leave them outside the job.
- Graceful stop on Windows (CTRL_BREAK) is best effort; GUI host may not share a console → bounded wait then forced job termination.
- Browser Stop: content script clicks the site's own Stop button in that tab only (**U**); closing a tab is not proof of cancellation.
- Stop ≠ billing stopped: UI and audit say "stopped locally; no provider confirmation".
- Price catalog ships with official prices checked 2026-12-11 (source URL per row, long-context tiers); user edits win. Claude Code rows use Claude Code's own cost estimate.
- Local API gateway (127.0.0.1:47822) is opt-in per client via documented base-URL overrides. Client keys pass through and are never stored.
  Hard budgets: all applicable hard budgets are reserved atomically before sending; unknown price + hard budget in scope = refused (not guessed).
- Billing import (**F**, never run against a live admin key here): Anthropic analytics cost API (docs-checked), OpenAI organization
  costs API (shape from prior knowledge, **re-verify**). Gemini and xAI have no official cost API → **N**. Shown side by side with
  per-request estimates, never summed.
- Projects: Claude Code `SessionStart` http hook gives the session's working folder → project = repo/folder name only (**F**).


## Business layer (2026-12-14)
| Capability | Status | Evidence / limit |
|---|---|---|
| Several subscriptions per provider, proven attribution, "ממתין לשיוך" | fixture-tested | `subs.rs` tests, UI tests |
| ON/OFF: managed runs | tested (Linux), Windows via CI | launcher tests |
| ON/OFF: local API gateway (key hash) | fixture-tested | gateway test against a mock provider |
| ON/OFF: Claude Code hook | fixture-tested | against our collector only; if the app is closed Claude Code continues |
| ON/OFF: claude.ai, ChatGPT, Gemini, Grok web; desktop chat apps; IDE extensions | unsupported (monitor only) | no official control |
| Per-conversation stop now / pause / resume (Claude Code CLI and the desktop app's Code tab) | fixture-tested (2026-12-17) | gate hook answers `continue:false` + deny (documented at code.claude.com/docs/en/hooks); `session_ctl.rs`, `server.rs` gate test. Takes effect at Claude's next tool call or prompt, not mid-text. Needs the app running and the gate hook installed |
| Hand-off to a new session | fixture-tested (2026-12-17); Windows window launch unverified | note built from the session file locally (no model, redacted), old session blocked by the gate, new `claude` window opened in the same folder via `cmd start`; prompt also copied to the clipboard |
| "Clear old" (close a session for good without a new one) and hand-off to another agent (Claude Code on Sonnet/Opus via `--model`, or Codex CLI) | fixture-tested (2026-12-17); Windows launch unverified | same note and gate as hand-off; Codex must be on PATH |
| Fable alert (on screen + sound, main window and mini panel) | fixture-tested (2026-12-17) | a request on a `*fable*` model in the last 10 minutes, grouped per conversation, shows subscription + conversation + controls; chime + speech once per conversation, mute switch. Only conversations the app counts (Claude Code; claude.ai only with the browser extension, and there without control) |
| Fable reminder in the timer pop-up (one soft chime + gently pulsing banner, marked row; pop-up brought up by the background loop) | fixture-tested (2026-12-21) | once per newly active Fable conversation (same 10-minute rule; re-read old events keep their time since PR 48). Settings → "צליל במחשב הזה" switch turns it off; "נא לא להפריע" mutes only the sound |
| Fable reminder for a chat in the Claude desktop app window | PC-tested on the client's PC (2026-12-22: detection and pop-up only; the 5-minute repeat not observed) | `claude_app_window.rs`: the chat leaves no local record, so the only sign is the model picker of the Claude window, read through Windows UI Automation (names of button-like controls only, never message text; nothing stored, nothing sent). Counts as active for 10 minutes after the Claude window was in front with Fable in the picker and keyboard/mouse input within 2 minutes. No tokens, no conversation name, not proof that a request ran. Settings → "בדוק זיהוי באפליקציית Claude" shows what Windows returned. Owner asked for it (decision card, 2026-12-22) |
| "פתח שיחה" on the Fable reminder | PC-tested for the Claude app window (2026-12-22, client's PC); recorded conversations fixture-tested | recorded conversation: same jump as everywhere else (`open_conversation`). Claude app chat: brings the Claude window where Fable was last seen to the front (`claude_app_focus`); Windows may refuse to change the front window, and there is no link to the chat itself |
| Timer pop-up: choosing a project assigns at once; rename the conversation (pencil) | rename PC-tested (2026-12-22, client's PC); assign on choice browser-tested with sample data, **PC unverified** | rename = the same manual name used in Conversations (`rename_session`); it does not rename inside the provider's app |
| Two measuring channels per conversation: billable / measured without billing | PC-tested switch and hours table (2026-12-23, client's PC); approval without charging the bank is unit-tested only | schema v9, `billable` on timers and time entries. Unbilled time is recorded in the project's hours; approving it never charges the hour bank. The choice carries over to the conversation's next segments; a draft entry can be moved between channels on the hours screen. Client reports show it on its own line, "עבודה בלי חיוב" (fixture-tested 2026-12-25) |
| Switch model from the timer pop-up (Sonnet / Opus / Codex) | fixture-tested (2026-12-21) | Claude Code rows only: reuses the hand-off (summary note, old conversation closed by the gate, new window with `--model`). A running conversation's model cannot be changed from outside; claude.ai, ChatGPT/Codex, Grok, Gemini have no outside switch. Another Claude account is not offered (needs its own sign-in folder) |
| Per-conversation stop for claude.ai / desktop chat window, Codex, ChatGPT, Grok | unsupported | no official outside control; the UI says "אין שליטה" with the reason |
| Conversation names (manual / tool / first prompt / fallback) | fixture-tested | first prompt only from Claude Code hook |
| Clients, projects, work items, 15 statuses, timeline | fixture-tested | `biz.rs`, `timeline.rs` |
| Hours, timer, hour bank, overage, waiver, corrections | fixture-tested | 10 h bank / 13 h worked case |
| Automatic timer per AI conversation + pop-up, parallel conversations | fixture-tested, **PC unverified** | `convtimer.rs` tests + hook test; starts on Claude Code SessionStart/prompt hooks or live telemetry with a session id (Claude Code, Codex, Grok Build, gateway); ends after idle minutes (default 15) or by hand; measured = first signal → last activity; claude.ai / ChatGPT web chats without a session id are not timed |
| USD→ILS Bank of Israel | fixture-tested, **live unverified** | sandbox could not reach edge.boi.org.il |
| Daily charts (tokens, USD, ILS, human hours, AI time) | fixture-tested | Asia/Jerusalem days, missing ≠ 0 |
| Client report totals: time without a task, one decision over all months, bank by work date, rate per bank | fixture-tested (2026-12-25), **PC unverified** | `crates/core/tests/client_reports.rs`. "שייך למשימה" uses a new host command, `set_time_entry_item`, that was not compiled on Linux |
| Client reports: internal and customer's version, PDF | html tested; the new pages were **not seen printed yet** | `report.rs`, `reporthtml.rs`, `crates/core/tests/report_versions.rs`. The Windows CI prints both with Edge and keeps them as the artifact `sample-reports`. `docs/samples` shows the older layout |
| Logos of a report: place, size, crop, turn, zoom | unit + UI tested; not seen in a real window | `logoplace.rs`, `LogoEditor.tsx`, one list of cases for both. A report holds only the part that is seen (`logoCut.ts`); the cutting itself is tested with a stand-in canvas |
| Approve a printed file and share it (WhatsApp by clipboard, mail draft) | rules and draft tested; clipboard, WhatsApp and mail programs on Windows **unverified** | `reportshare.rs`, `report_cmds.rs`, `ReportShare.tsx`. The app itself sends nothing. Whether the new Outlook opens the draft for editing is not known. What is opened and handed over is a private copy of the checked bytes, removed after a day |
| Loop guard 60 s in the background | fixture-tested | atomic race test |
| Appearance (font, size, density, themes) | tested in browser preview | screenshots |
| Connection check per provider | tested in browser preview | real checks run in the app |
| News and offers: tab, pop-up until answered, answers kept, off switch | tested in the real app on Linux (Xvfb, 2026-12-25), **Windows unverified** | `offers.rs`, `offers_cmds.rs`, `OfferPopup.tsx`. Bringing the window up from the tray and the chime are not tried on a real PC |
| News and offers: list from the web every 30 min | fixture-tested (local server), **live unverified** | without the web, the list that ships with the app is shown |
| Fault report to the private inbox (text, picture with covered parts, number) | unit + UI tested, inbox tested; screenshot capture unverified on Windows | `bug_report.rs`, `BugReport.tsx`, `cloud/reports/` |
| Account, quotas, month and saved resets from Codex itself | tested against a stand-in and a signed-out Codex; signed-in account unverified | `codex_account.rs` |
| Use of a saved Codex reset | tested against a stand-in; a real reset unverified | `codex_account.rs`, `ResetDialog.tsx` |
| Several Claude Code accounts at once, adding one, signing out of an added one | tested in the real app on Linux with a stand-in for Claude Code (three accounts, 2026-12-29); real sign-in and the Windows console **unverified** | `accounts.rs`, `claude_dirs.rs`, `claude_usage.rs`, `ClaudeAccounts.tsx` |
| Notice of a disconnected account with "connect again" | Claude Code: tested as above. Codex: unit-tested. Antigravity: only when another account takes the place (it never says "signed out"). Grok: unsupported, it gives no sign | `accountwatch.rs`, `LostAccounts.tsx` |
| Reset of Claude quotas from the app | unsupported by Anthropic for other programs: the button opens their page | `AccountLine.tsx` |
| Reset of Google / Grok quotas from the app | unsupported by the makers | `AccountLine.tsx` |
| Sum of several chats | tested | `convsum.rs`, `ConvSum.tsx` |
| Project summary from every account and tool, with changes by hand, copy and CSV | unit + UI tested; not seen in a real window, CSV file unverified on Windows | `projectsum.rs`, `ProjectSummary.tsx` |
| Filter of chats by projects, tools, accounts and days; project filter of the live activity | unit + UI tested; not seen in a real window | `subs.rs::list_conversations`, `ConvFilter.tsx`, `ProjectFilterButton.tsx` |
| Hours of a client report against approved hours | tested | `hourscheck.rs`, `ReportHours.tsx` |
| Alert at 20% of an hours bank | tested; Windows notification unverified | `bankalert.rs`, `BankNotice.tsx` |
| Restore a backup from the app | tested on Linux with real files; unverified on Windows | `restore.rs`, `BackupRestore.tsx` |
| Grok Bot | unsupported | cloud agents, not on Free/Plus, usage only in Grok Bot settings / grok.com dashboard |
| Double-click or right-click → "פתיחת השיחה המקורית" on a conversation name (Home activity, Conversations, timer pop-up) → open that conversation's window | PC-tested on Home (2026-12-21: Codex app thread, chatgpt.com chat); Conversations screen + timer pop-up fixture-tested | link built in Rust (`Store::conversation_open_link` → `subs::conversation_link`): claude.ai / chatgpt.com / grok.com / gemini.google.com browser chats (with the extension), Claude Code in VS Code (`vscode://anthropic.claude-code/open?session=`), Codex (`codex://threads/`), ChatGPT app chat mode (`chatgpt.com/c/`). When there is no link to the conversation itself the provider's app or site opens instead, and the app says so (fixture-tested 2026-12-21, PC unverified): Claude Code sessions inside the Claude desktop app → first the documented `claude --desktop --resume <session id>` (Claude Code ≥ 2.1.285), run in its own minimised console because Claude Code refuses `--desktop` with redirected output; counts as opened when it exits with 0 (PC 2026-12-21, Claude Code 2.1.353: exit 0 and "השיחה נפתחת…" for a finished session; that the Claude window really shows that session was **not seen**, the Claude app is hidden from the test tool; sessions still running in the app unverified), otherwise the reason is shown and then `claude://code/new` (documented; opens a new-session view, the session is picked by hand; owner saw this on his PC 2026-12-21), browser rows without an id → claude.ai / chatgpt.com / gemini.google.com / grok.com. Nothing to open, with a stated reason: terminal sessions (Claude Code CLI, Gemini / Antigravity CLI, Grok Build) |
| Grok Bot | fixture (quota only) | cloud agents, not on Free/Plus; weekly % + reset read from the app's own local cache file `weekly-usage.cache` (format undocumented, one real sample, 2026-12-21); no message or token counts |
| Claude Duet credit | fixture-tested with the texts of the real page (2026-12-31); the extension on the live page is **unverified** | A weekly dollar credit, used before the plan's limits, until 2027-01-08 (support.claude.com 18709048). Read by the browser extension (0.2.7) from the visible text of claude.ai "Settings > Usage", English interface only; stored only when the week on the page fits exactly one known Claude account. `claudepage.rs`, `AgentQuota.tsx`. After the credit Duet uses the plan's limits and its share is unknown |
| ChatGPT Dot quota | **unsupported**, shown as unknown | OpenAI: a separate allowance (daily on Plus) with no published size and no documented way to read it; tasks it starts in Work / Codex count in the shared allowance (help.openai.com 20001530, 20001625, read 2026-12-31). Whether such a task can be told apart in `~/.codex/sessions` is unknown: no sample seen |
