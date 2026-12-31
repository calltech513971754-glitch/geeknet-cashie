# QA report — v0.1.0 (2026-12-11)

All runs use synthetic fixtures/mocks. **No live provider call was made** (no keys provided). "Not run" ≠ "passed".


## Several accounts, project summary, two report versions — 2026-12-29
| Check | Where | Result |
|---|---|---|
| Rust workspace tests, clippy, tsc, UI tests | Linux | passed |
| Three Claude accounts in one round, one signed out behind the app's back, "connect again", adding an account, adding one that is there already | real app on Linux (Xvfb), stand-in for Claude Code | passed |
| Separate QA pass: sums, by-hand choices, customer version, old reports, 20,000 conversations, 200,000 requests | throwaway tests | 2 blocking findings, fixed with tests; the rest fixed or listed under "Known" |
| Separate security and privacy pass | throwaway tests | 1 blocking finding, fixed with tests |
| Separate look pass at 1366x768, 1093x560, 760x700, 390x700, three languages | real app on Linux (Xvfb) | fixed: preview size, logo editor, narrow windows |
| Printed PDFs of both versions | Windows CI (Edge) | see the CI artifact of the release |
| WhatsApp, mail programs, clipboard, a real sign-in, notifications | Windows PC | **not run** |

## Round A — local first verification (commit 125d6c7, Linux container)
- OS: Ubuntu 24.04 (container, x86_64); rustc 1.97.0; Node 22.23.5; Chrome headless for screenshots.
- `cargo test --workspace --release` → 43 passed, 0 failed (core 17 unit + 12 integration, collector 7 + 2, launcher 3 Unix, desktop 2). Log: `qa-evidence/logs/roundA.txt`.
- `npx tsc` + `npx vitest run` → 5 passed. `cargo clippy --workspace --all-targets -D warnings` → clean.
- Load (mock): 10,000 requests ingested in 437 ms; page(100 @ offset 5000) + summary in 3 ms (release, in-memory SQLite).
- Failures found and fixed in this round:
  1. Billing re-import not de-duplicated when `account_id` is NULL (SQLite NULLs are distinct in UNIQUE) → expression index with `COALESCE`.
  2. `/ingest/observation` parsed JSON before auth (returned 422 instead of 401) → auth before parsing.
  3. Home page cards overlapped at 1366×768 (flex shrink) → content scrolls inside main area instead.
  4. Stop commands ran on the UI thread (UI froze during grace period) → async commands.
- Desktop E2E (real release binary under Xvfb 1920×1080, Linux): app starts; collector `/health` → 401 without token, 403 with foreign Origin;
  launched `sleep 300` as managed run via the Agents screen, stopped it via the UI → state "נעצר מקומית"; an unrelated `sleep 400` survived.
  Evidence: `qa-evidence/screens/linux-app-*.png`. Browser-preview screenshots: `home-1920x1080.png`, `home-1366x768.png`, `home-1920x1080-scale125.png`.

## Round B — CI after fixes (commit 63fc358, GitHub Actions run 48740103426)
- windows-latest (Windows Server 2025, image windows-2025-vs2026, rustc 1.100.1): all Rust + UI tests passed, **including
  `windows_tests::job_object_stops_child_and_grandchild_only`** (Job Object stopped child + grandchild; outsider process survived).
- ubuntu-24.04 and macos-latest: all tests passed; clippy clean on all three.

## Round C — release gates on commit 63fc358 (same run)
- Windows installer job: `tauri build --bundles nsis,msi` → `GeekNet_Cashier_0.1.0_x64-setup.exe` (4.36 MiB), `GeekNet_Cashier_0.1.0_x64_en-US.msi` (6.21 MiB), plus `geeknet-native-host.exe`. **Unsigned.**
- Windows smoke: built app started, stayed alive 15 s, collector answered `401` on 127.0.0.1:47821 without a token. (App binary run, not the installed copy.)
- Linux (deb, AppImage) and macOS (dmg) bundles built — **not tested on a real machine**.
- Artifacts: run 48740103426 → "GeekNet_Cashier-windows-unsigned-63fc358…" (expires 2026-12-25).

## v0.1.2 — Round A (local Linux container)
- `cargo test --workspace --release`: all passed (core 19+15, collector 13+4+1 gateway e2e, launcher 7+1 Docker, desktop 6);
  `cargo clippy --workspace --all-targets -D warnings` clean; `tsc` clean; vitest 6/6.
- Gateway e2e against a loopback mock provider: JSON + SSE usage metered (cumulative, not summed), client key reached upstream and
  was not stored, attribution header not forwarded, hard budget blocked before sending (mock saw no request), kill switch blocked.
- Real app under Xvfb: collector 401, hook 401, gateway 403 (Origin), 404 (unknown provider), 400 ('..'), 502 to api.anthropic.com
  (not reachable from this sandbox; no live call). Log: `qa-evidence/logs/roundA_0.1.2.txt`.
- Real Docker daemon: managed container stopped by label; outsider container survived (`qa-evidence/logs/docker_stop_linux.txt`).
- Not run: live provider calls, live admin billing import, real WSL, Windows Docker Desktop, update install (no signing key).

## v0.1.2 — Round B (CI, run 48795181739, commit 8cabfc6)
- windows-latest and ubuntu-24.04: all Rust + UI tests passed, clippy clean, incl. Windows Job Object test and gateway e2e.
- One earlier Windows run (48790060002) failed `job_object_stops_child_and_grandchild_only` because PowerShell took >10 s to
  start on the runner (test waited 10 s for the pid file). Wait raised to 60 s; product code unchanged; passed since.
- macos-latest: **not run** — GitHub had no macOS runner ("job was not acquired ... capacity"), cancelled by GitHub. Not a pass.

## v0.1.2 — Round C (same run)
- Windows: `GeekNet_Cashier_0.1.2_x64-setup.exe` (5.11 MiB) and `.msi` (7.54 MiB) built, **unsigned**; smoke: app started,
  collector answered 401 on 127.0.0.1:47821. Artifact id 16528102842 (14-day retention). Linux bundles built; macOS not built.
- Not run: install/upgrade over 0.1.0 on the owner's PC, live provider calls, live billing import, update install.

## v0.1.3 — Round A (local Linux container, 2026-12-11)
- `cargo test --workspace --release`: all passed (new: `kill_now_terminates_tree_without_grace`, `loop_detection_rules`,
  `maps_codex_completed_response_tokens`, `codex_settings::*` (3), `upgrade_backs_up_and_keeps_data`).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `npx tsc`, `npx vitest run`: 11 passed (new loop guard: continue / auto-stop after countdown / stop-now; guide HE/EN). `vite build` ok.
- Not run: Windows "Stop now" on a real PC, real Codex CLI export (fixture only), siren audio on Windows WebView2, release
  workflow (needs signing secrets + a push to `main`), real auto-update install over 0.1.x.
- Merge with feat/windows-foundation (logo/icons, token refresh) re-tested locally after conflict resolution: Rust tests, clippy,
  tsc, vitest all passed (2026-12-11 19:33 UTC).

## v0.1.3 — Round B (CI run 48871660547, commit aeade28)
- windows-latest: 70 Rust tests passed, 0 failed; ubuntu-24.04: 74 passed, 0 failed. UI tests, typecheck and clippy passed on both.
- macos-latest: **not run** — tests and bundle were cancelled, so the CI run as a whole is marked failed. Not a pass.

## v0.1.3 — Round C (signed release v0.1.3 on a real Windows 11 PC, build 26300, 2026-12-12)
Commit aeade28, release run 48871660586. UI checks re-run on the PC; Rust tests were not (no Rust toolchain there).
- UI on Windows: `tsc` clean, vitest 11/11, production build ok, `npm audit` 0 vulnerabilities.
- Install over an existing unsigned 0.1.3: completed by the owner; app starts. The database file was still in place afterwards;
  its contents were not compared before/after.
- Update signature: valid for the published setup.exe against `GEEKNET_UPDATER_PUBKEY`; a copy with one flipped bit is rejected.
  `latest.json` is publicly reachable (200) and carries the same signature. The installed exe embeds the public key and endpoint.
- Network: the app process listens on 127.0.0.1:47821 and 127.0.0.1:47822 only. Collector: no token 401, wrong token 401,
  foreign Origin 403, malformed body without token 401, hook without token 401. Gateway: foreign Origin 403, unknown provider 404.
- Idle, one 60 s sample: 0.016 s CPU, 46.7 MB working set (main process only, WebView2 processes not included). No crash or hang
  events for the app in the Windows Application log in the previous 48 h.
- Release gates: signed release run 48871660586 passed after stripping a BOM from the signing secret (two attempts of run
  48867934035 failed at signing: "Invalid symbol 239"). Release v0.1.3 published (not draft) with setup.exe, .sig, latest.json.
- Owner's PC after install: collector accepted=3, no ingest errors, accounts still present (owner screenshot of Settings).
- Authenticode: **not signed** (SmartScreen may warn).
- Setup SHA-256: `9101e7258a86a66b0c3e8f2c5579ec3e5448ff1525957d00b0601e506e03c960`.

## v0.1.4 (subscriptions, quotas, conversation names) — Round A (local Linux container, 2026-12-12)
- `cargo test --workspace --release`: 81 passed, 0 failed. New: `plan::tests` (2: only documented fields kept, cwd/paths
  dropped, bad values skipped not zeroed, ASCII status text), `plan_windows_per_subscription_with_names_and_reset` (two
  subscriptions, unresolved session, de-duplication, value hidden after reset, names on live rows),
  `statusline_reports_plan_windows_names_and_account_labels` (auth 401/403/400, e-mail label from telemetry, tokens inside the
  window, names switch off), `statusline_added_refreshed_and_never_steals_users_own`, `statusline_scripts_post_to_loopback_with_token`.
- **Real script run**: `statusline_relay_scripts_end_to_end` executed the generated `.sh` (sh + curl) and the generated `.ps1`
  under PowerShell 7.4.6 (`GEEKNET_PWSH`) against a real collector on 127.0.0.1: status text printed, Hebrew conversation
  name stored intact (UTF-8), and "app not running" printed when the collector is down.
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `npx tsc`: clean. `npx vitest run`: 14 passed (new
  `plans.test.tsx`: two subscriptions, % left, countdown, reset → "לא ידוע" not 0%, empty state).
- Browser preview screenshot (demo data, no console errors): Main Cashier with the new card and columns.
- Not run: Windows PowerShell 5.1 on a real Windows PC (only pwsh 7 on Linux), a real Claude Code session with a Pro/Max
  subscription (the owner's PC has no Claude Code CLI), Git Bash routing on Windows. Rounds B/C (CI) pending for this commit.

## Compact quota panel + hourly updates — Round A (2026-12-12)
- `npx tsc` clean; `npx vitest run` 16 passed (new: hourly update check with checking → last/next indicator; compact panel lists
  two subscriptions, others "unknown", stop disabled when nothing runs). `cargo clippy -p geeknet-cashier --all-targets -D warnings` clean.
- Browser-preview screenshot of `#mini` (demo data, no console errors). Not run: the real tray menu and always-on-top window on Windows.

## Per-model plan usage — Round A (2026-12-12)
- `cargo test --workspace --release`: all passed (new `plan_window_splits_tokens_by_model_per_subscription`: two subscriptions,
  unknown-token request counted as "without count", 80/20 share). Clippy clean. `tsc` clean, `vitest` 16 passed (per-model rows,
  unknown model label, compact panel model line). Browser-preview screenshot without console errors. Owner: Windows only from now on.

## Gemini / Grok websites (browser extension) — Round A (2026-12-13)
- `cargo test --workspace --release`: all passed. New: `sent_message_is_one_request_with_unknown_tokens`,
  `browser_message_reaches_collector_once_with_unknown_tokens` (real loopback collector; duplicate id counted once),
  `extension_id_matches_manifest_key`, `foreign_origin_is_refused`. Clippy clean.
- Real binary: `geeknet-cashier chrome-extension://<our id>/` answered a framed message and exited 0 without a window; a foreign
  extension id exited 2.
- `vitest` 26 passed; new `extension.test.ts` runs the real content script in jsdom on a fake grok.com page: one send = one report,
  Enter + click of the same send counted once, Shift+Enter and empty box ignored, message text never sent.
- Settings fits 1024x680 (scrollHeight = clientHeight). Not run: the real sites (selectors unverified), registry + Load unpacked on a real PC.

## Not run / open
Automatic update from one signed version to the next (needs a release after 0.1.3); uninstall and upgrade from an older version on a real
PC; "Stop now", loop guard popup and siren on a real PC; real Codex CLI export; tray menu interaction on Windows; DPI 150% on Windows;
keyboard-only and screen-reader pass; live connection checks; Chrome extension on live sites; CPU/RAM soak; disk-full and sleep/wake
tests; macOS.
No open blocking failure in the implemented scope.

## Codex session files, Gemini CLI, tool status — Round A (local Linux container, 2026-12-13)
- `cargo test --workspace --release`: all passed (collector 29 unit tests incl. 5 new `codex_logs`, 3 new `gemini_settings`, 1 new Gemini OTLP mapping).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `tsc`: clean. `vitest`: 20/20.
- Settings → Connect tools at 1024x680 and 1366x768 in the browser preview (Chromium): no scrolling in the main area.
- NOT run: any real Codex, Gemini CLI or Windows run. Codex file format and Gemini event fields come from the vendors' public
  source/docs (checked 2026-12-13) and are fixture-tested only. Rounds B/C (CI, real Windows PC) pending.
- Follow-up (same day): review by the PC session found two Codex quota display bugs (stale percent after restart with several
  sessions; weekly window dropped by a 5-hour-only report) and a stale-token risk. Fixed with tests
  `newest_report_wins_across_sessions_and_restarts` and the updated `reads_tokens_and_quota_and_nothing_private`.
  `cargo test --workspace --release`, clippy `-D warnings`: clean. PC session also measured 0 px overflow on all 5 Settings tabs
  at 1024x680, 1366x768, 1440x900 (Chrome, mocked backend, not WebView2).

## Claude per-model usage (`/usage`) — Round A (local Linux container, 2026-12-13)
- `cargo test --workspace --release`: 98 passed, 0 failed (new: `usage_command_gives_per_model_windows` with the real output
  captured on the owner's PC, `usage_report_joins_the_account_by_email_and_is_not_a_conversation`, fake-`claude` end-to-end,
  direct-spawn + timeout). clippy `-D warnings`: clean. `tsc`: clean. `vitest`: 22/22.
- Real-world evidence so far (PC session, Claude Code 2.1.345, Max): the command returns the report with zero cost / zero turns
  when started directly; started through Git Bash the prompt was rewritten and cost ~$0.058 once. The app never uses a shell.
- NOT run: the runner inside an installed Windows build (exe discovery, no console window, 10-minute timer). Round C pending.

## Screens without page scrolling — Round A (local, Chromium browser preview with demo data, 2026-12-13)
- All 11 screens measured at 1366x768 and 1024x680: the page area (`main`) has 0 px vertical overflow on every screen; only
  list frames (activity table, runs, alerts, quota panel with two demo subscriptions) scroll inside themselves.
- `tsc` clean, `vitest` 22/22. Rust unchanged since the last full run (98 passed).
- NOT run: WebView2 on Windows, real data volumes. Round C pending on the owner's PC.

### Update: paged Main Cashier (932c522 + follow-up)
- Main Cashier now pages quotas and activity instead of scrolling inside cards (Home side tabs and alert banner removed; newest alert is the note on the alerts figure).
- `tsc` clean, `vitest` 24/24. Rust unchanged since the last full run (98 passed).
- Browser preview, demo data: no page overflow on all 11 screens at 1366x768 and 1024x680. Inner list scrolling remains only at 1024x680 on Agents (runs table, running agents now listed first), Budgets (3 px) and Alerts (list).
- Main Cashier at 1024/1366/1920: time column not cut, stop buttons inside the card. The preview-only "browser preview" pill makes the header 1102 px wide; without it the page fits 1024.
- The PC session measured 5 window sizes with a mocked backend (normal data after the last CSS trim; banner/empty/long-list scenarios before it). Capability map measured for the default provider only.
- NOT run: WebView2 / the installed app.

## Grok Build (desktop app + CLI), extension fixes — Round A (local Linux container, 2026-12-13)
- `cargo test --workspace --release`: all passed (collector 38 unit + 8 server tests, incl. Grok protobuf route, config writer,
  desktop state reader). clippy `-D warnings`: clean. `tsc`: clean. `vitest`: 26/26.
- Grok Build desktop reader: fixture database only. Real format was inspected read-only on the owner's PC (one conversation,
  free plan, token counters 0). NOT run against the real file with this code.
- Grok Build CLI telemetry (OTLP protobuf): fixture only; hand-written protobuf decoder tested with generated bodies, NOT with
  bytes from the real CLI. Token split (reasoning separate, cache part of input) is an assumption from the xAI API.
- Extension 0.2.1 (start in already-open tabs): NOT run in a real browser. Owner's PC finding: native host registered and
  answering (33 ms, valid frames); extension loaded only in Chrome profile "Default" while "Profile 1" was last used.
- Settings → connection tab with the third card: no page overflow at 1366x768 and 1024x680 (browser preview, realistic card text).


# Business layer (schema v7) — 2026-12-14, branch `claude/project-thread-zvtotw`
Linux container (Ubuntu 24.04, rustc 1.97.0, Node 22). Fixtures and mocks only. **No live provider call, no paid call.**

## Round 1 — first verification (per module, while building)
- Core: new modules `subs`, `biz`, `brand`, `fx`, `timeline`, `guard`, `report` → all unit tests pass.
  Failures found and fixed: (1) time range check rejected the 10k test → range narrowed; (2) a local-date shift lost 25 events
  in the 10k test → range starts Dec 1; (3) a decision after the deadline returned "pending" → `guard_decide` now expires first
  and returns the real final state (race test run 3×, one winner each time); (4) negative minutes in the sample report; (5) full
  report columns cut in portrait → full report is A4 landscape with 8 columns; (6) Chromium refused to run as root without
  `--no-sandbox` → detected via `/proc/self/status`; (7) clippy `too_many_arguments` on `launch_managed`.
- Collector: gateway + server tests incl. `subscription_off_blocks_only_its_own_key_before_sending` and
  `claude_gate_hook_blocks_prompts_of_an_off_subscription_only` → pass.
- Real PDF: `cargo test -p geeknet-cashier` with headless Chromium prints a report → valid PDF (pages counted).
  Samples: `docs/samples/sample-report-{summary,full,empty}-SYNTHETIC.pdf` (3, 7 and 1 pages, checked visually).

## Round 2 — UI, layout and fixes
- `tsc` clean; vitest 35/35 (new: subscriptions power + pending, conversations rename, clients tabs, waiver error shown,
  charts table + unknown, appearance save/reset/clamp, loop guard with backend alerts ×4).
- Playwright sweep over every menu item and every sub-tab (browser preview, demo data) at 1366×768, 1024×680 and 1920×1080:
  measured document, main area and sidebar overflow. Problems found and fixed: subscription cards clipped (paging by rows ×
  columns), work-item and time lists collapsed to a narrow column, chart max label cut in RTL, header 78 px too wide at 1024 px,
  settings forms 75–232 px too tall at 680 px, sidebar 5 px too tall at 680 px. After fixes: **0 px overflow everywhere**.
  Dark theme checked on Home and Clients.
- Not run: Windows DPI 150%, screen reader pass, real Windows 11 PC.

## Round 3 — final regression on the fixed tree
- `cargo test --workspace --release` (with `GEEKNET_PDF_BROWSER` = bundled Chromium): **149 passed, 0 failed** (after the CI fixes below)
  (desktop 14, collector 40 + 2 gateway + 10 server, core 57 + 17 store, launcher 8 + 1 Docker).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean. `tsc`: clean. vitest: 35/35.
- Real desktop app (release build, Xvfb 1366×768, fresh profile): starts, database at schema 7, background loop heartbeat
  written every 2 s, collector `/health` and `/hooks/claude/gate` answer 401 without token. Bank of Israel fetch was refused by
  this sandbox's network → stored as `fx_last_error`, **no rate invented** (expected behaviour; the live rate is unverified).
- Upgrade: `upgrade_backs_up_and_keeps_data` (one schema behind → backup written first, data kept, no second backup).

## Security tests (this layer)
Gate hook without token → 401; foreign Origin refused (shared collector rule); OFF matched by key hash only
(`api_keys_identify_their_connection_by_hash_only`); first-prompt title never contains a key (`first_prompt_names_…`);
open-link allowlist (`open_urls_are_restricted`); logo validation; report HTML escaping + sandboxed preview; waiver without
role/reason refused; approval deducts once (unique index, `corrections_leave_a_trace_and_do_not_double_deduct`).

## Not verified (needs the owner's PC or live accounts)
Claude Code honouring the gate hook (documented behaviour, tested only against our server), Bank of Israel live response,
Edge PDF printing on Windows, Windows installer upgrade from 0.1.16 → this version, real Grok/Gemini sites with the extension
in the profile the owner browses with.

## CI on PR 6 (GitHub Actions) — failures found and fixed
- windows-latest: all tests passed on the first run.
- ubuntu-24.04: (1) real PDF test aborted by a signal: Ubuntu 24.04 blocks Chromium's sandbox for unprivileged users → on Linux
  one retry without Chromium's sandbox (Windows keeps it); (2) `table subscriptions already exists` when two connections opened a
  database at the same moment: both wrote the pre-migration backup into the same file name, and the migration step was not
  re-checked under the write lock → unique backup names, re-check under the lock, WAL mode verified per connection.
  New test `two_connections_opening_a_new_file_at_once_both_succeed` (4 threads × 20 files) reproduced it and now passes.
- macos-latest: `SQLITE_BUSY_SNAPSHOT` in the guard race test (deferred read-then-write transaction) → read-then-write
  transactions start `IMMEDIATE`. `wsl_script_runs_as_own_group_under_plain_sh` also fails on `main` (pre-existing, macOS only;
  the owner dropped macOS/Linux).

## 2026-12-14 — owner's PC check of 0.1.18 (Remote Control, read-only) and fixes
Evidence collected on (no file changed):
- App 0.1.18 running; collector 127.0.0.1:47821 answers 401 without a token; heartbeat fresh; DB schema 7.
- `~/.claude/settings.json` already had our env, SessionStart, UserPromptSubmit + PreToolUse gate hooks and status line.
- Claude Code 2.1.345 (bundled in the Claude Store app, not on PATH) → requests stored live (3 rows within a minute). **Passed.**
- Conversation names: all 6 conversations had no source title, all projects null, although Claude Code's session files carry
  `ai-title` / `custom-title` and `cwd`. **Failed → fixed** (transcript reader, unit test on the real line shapes).
- Browser extension: registered for Chrome + Edge, loaded only in Chrome profile "Default"; the owner also used profile
  "Joseph" today; zero browser rows. Cause not proven. **Fixed what we can:** card now shows per-profile load state and the
  last browser→app contact. Native host smoke test was not run (blocked by the PC session's permission check) — **not run**.
- Codex: Store app installed, no `~/.codex` → no usage to read (not a bug). Gemini CLI / Grok CLI: not installed.
- Subscriptions 0, budgets 0 → "—" on Home was "nothing set up", now worded as such.
Rule added: a fix is reported as working only after it is seen on the owner's PC after the release (QA round 3).

### 0.1.19 on the owner's PC (2026-12-14 14:00 local, read-only)
- Auto-update 0.1.18 → 0.1.19 by itself: **passed**. /health 401 without token, heartbeat fresh: **passed**.
- Project from session files: **passed** (407 of 411 requests now carry a project; 10 sessions mapped).
- Names from session files: **passed** for 7 sessions with real titles; **failed** for 2 that carry the desktop app's
  placeholder "Local session (from a project)" and 1 whose first-prompt title was a machine envelope → fixed in the next build.
- Browser extension: still no contact from the browser (`native-host-status.json` absent) — **not working yet**; the
  extension is loaded only in Chrome profile "Default". Needs the owner to load it in the profile he browses in.

### 0.1.23 on the owner's PC (2026-12-17 12:37 local, read-only) — Grok Build tokens
- Before release: parser fixture-tested only (line shapes copied from the real log). It was **not run** on the real log:
  no Rust toolchain on the PC and its permission check did not allow exporting the log lines. Released on the owner's word.
- Auto-update 0.1.21 → 0.1.23 by itself (12:34 local): **passed**.
- Grok Build agent log (`~/.grok/agent-host-daemon/daemon.log`) vs. the app's database (copy), source `grok_daemon_log`,
  cutoff 2026-12-17T08:40:08Z: **passed**, exact match with an independent count of the log.
  2 chats, 29 calls: 11 calls 266,635 in / 3,047 out / 149,632 cache read; 18 calls 1,230,467 in / 35,198 out /
  1,085,056 cache read. Model grok-4.7, timestamps equal, titles stored, cost estimate $0.3271 + $1.0445, 29 distinct ids.
- Two invocations in the log have no token line; no count was invented for them: **passed**.
- **Not run** (did not occur in this log): two chats calling the model at the same moment; a log that shrinks or rotates.
- Codex: still no `~/.codex` on the PC → nothing to read (not a bug).

## 2026-12-17 — all subscriptions, read time/live, monthly + extensions, reset alerts, Gemini · Antigravity
- Cloud: `cargo test --workspace --release` 164 passed; clippy -D warnings clean; tsc clean; vitest 44 passed (new: subscriptions-all).
- Antigravity CLI status line: fixture-tested only (payload shape from antigravity.google/docs/cli/statusline). Not run against a real Antigravity CLI.
- Windows toast (tauri-plugin-notification): not run on a real Windows PC. Gemini revert: not run on the PC.

## 2026-12-17 — one line per session, rename, manual merge (PR 20)
- Round A (cloud container, Ubuntu 24.04): `cargo test --workspace --release` all passed; `cargo clippy --workspace --all-targets -D warnings`
  clean; `npx tsc` clean; `npx vitest run` 45/45 (twice). New tests: core `rename_from_activity_…`, `conversations_merge_by_hand_…`;
  UI fold/open/rename/merge in the preview backend.
- Found and fixed: two clock-dependent tests (subscriptions-all "live" fixture at 20:22 failed after 20:37 UTC; collector
  `statusline_reports_plan_windows…` raced about 1 in 4 runs); paging counted requests instead of shown lines; split missed a key
  when the merge target was off screen.
- Browser preview at 1960×924 (Playwright): merge a request without a session id into a session → one line with 4 requests, split →
  back to separate lines. Screens checked by eye.
- Round B: CI on the PR head (Windows + Ubuntu tests, Windows installer). Round C (owner's PC after self-update): **not run yet**.
- PC check 2026-12-18 00:27 local (computer use, app 0.1.28 self-updated): quota panel shows the Claude card
  (5h 4%, weekly 25%, Fable 31%, "חי · נקרא בשעה 00:26"), month line = 7-day line (209.36M / 1358) — correct, data on this PC
  starts 11.12 (charts page); ChatGPT · Codex, Gemini · Antigravity, Grok Bot cards show "לא ידוע" + reason. Price/extension
  dialog: price 20 + extension 80 → "$100 החודש"; deleting both cleared the card (test values removed). Settings: Gemini CLI and
  Gemini · Antigravity CLI cards present ("not found on this PC"). Gemini tab back. Not run: reset toast (no ≥20% window resets
  soon; weekly 25% resets Sat 19.12 12:00, toast expected 11:30), Antigravity CLI with real data (not installed here).

# QA — automatic conversation timers (PR 19, 2026-12-18)

## Round A — automated (Linux container)
- `cargo test --workspace --release` pass (6 `convtimer` tests + SessionStart hook → running timer in the collector server test),
  `cargo clippy -D warnings` clean, `npx tsc` + `npx vitest run` 47 passed. CI on the PR: Windows/Ubuntu tests and the Windows installer smoke start pass.

## Round B — owner's real data (copy), before release
- RC on the owner's PC (read-only): app 0.1.30 running, collector listening on 127.0.0.1:47821, Claude Code hooks SessionStart / UserPromptSubmit /
  PreToolUse point at the collector. DB + WAL copied to Documents\GeekNet_Cashier\qa-pr19.
- On the copy: migration v7 → v8 with a pre-migration backup; 16 conversations still listed; 3 parallel timers (Claude Code, Codex, Grok) started at once
  and reported once to the pop-up; assign while running → stop → draft time entry (no project existed in the real data, so that step was checked by the
  unit tests); dismiss → no entry. Finding: the owner has no clients/projects yet → pop-up now says how to add them (fixed in 9420a93).

## Round C — after release on the owner's PC (2026-12-18, app 0.1.33 = PR 19 + pop-up follow-up PR 27)
- RC on the PC: schema v8; the RC's own Claude Code conversation plus two simulated SessionStart hooks (HTTP 200) ran as 3 parallel
  running timers, each its own row, last activity advancing. Pop-up window exists and was hidden after the owner answered ("anonymous"),
  which is the intended auto-hide. No project ids: the owner has no clients/projects yet (expected).
- Finding: one conversation produced 6 timer rows in 1 hour: after "לא לחיוב" or "סיים" while the agent kept working, the next activity
  started a new timer and a new pop-up. Fixed: activity within the idle window after "לא לחיוב" stays in that closed timer; after "סיים" on an
  assigned conversation the next segment keeps the project without a pop-up (test `not_billable_while_running_does_not_pop_up_again`).
- Not checked: the pop-up at the very moment a real new conversation starts (no screenshot of that moment).

## PR 22 (0.1.34 / 0.1.35): stop, pause, clear, hand-off, Fable alert — 2026-12-18
| Check | Where | Result |
|---|---|---|
| Store, gate HTTP answers (pause/stop/resume, `continue:false` + deny), hand-off note parser, UI flows | cloud, `cargo test`, `vitest` (51) | passed |
| Main window and mini panel with a Fable conversation (preview data) | cloud, Playwright screenshots | passed (layout checked by eye) |
| Update 0.1.33 → 0.1.35 from the Updates screen | owner's PC, computer use | passed |
| "שליטה" on Claude Code rows, "אין שליטה" on the ChatGPT row | owner's PC | passed |
| Pause from the details drawer: state shows "מושהית", button turns into "המשך"; no "gate not installed" warning | owner's PC, session 7abb4ee8 | passed |
| A prompt in a paused session is really blocked by Claude Code | owner's PC | **not run** (no command line or Claude app access from this session) |
| Stop now at the next tool call; clear old; new session / other agent window launch | owner's PC | **not run** |
| Fable alert sound on a real Fable conversation | owner's PC | **not run** (no Fable activity in the last 10 minutes) |

## Client's PC check (app 0.1.52) and ChatGPT chat-mode fixes — 2026-12-21
| Check | Where | Result |
|---|---|---|
| Installed version = latest release (0.1.52), DB schema 8 | client's PC, Updates screen | passed |
| Timer pop-up "+" for new project (audit shows `project_add` + `conv_timer_assign` on 2026-12-20) | client's PC, DB copy | passed |
| "קפוץ לשיחה" on a ChatGPT chat-mode timer | client's PC, computer use | **failed** on 0.1.52: ChatGPT app shows "Failed to resume chat — thread not loaded" (`codex://threads/` does not open chat-mode ids). Fixed: chat rows (channel `desktop`) open `https://chatgpt.com/c/<id>`. Test build d5cf7f8 on the client's PC: opened the right conversation in Chrome — passed |
| ChatGPT chat rows have an account | client's PC, DB copy | **failed** on 0.1.52: 325 rows "בלי שם חשבון". `codex.db` `host_id` = `chatgpt:<account id>:<user id>` (same id as Codex `creator_account_id`). Fixed: catalog reader sets `account_id`, a replay fills old rows. Test build d5cf7f8: 109 rows of the last 8 days got the account; 216 older rows stay unassigned (outside the reader's window) — passed |
| VS Code Claude Code sessions in Conversations | client's PC, DB copy | passed: 289 `vscode` + 313 `sdk` conversations from transcripts; hooks/OTEL data (tokens) for 22 sessions only |
| Claude Code tokens from session files (`message.usage` + `requestId`, merged with telemetry by request id) | client's PC, test build d5cf7f8 (prerelease), DB copy + home screen | passed: the VS Code requests are counted on their account's card; the telemetry requests kept their counts (no double count); no new timers from old lines. Desktop/sdk requests stay without an account (no source says which) |
| Re-read old events don't look live (first test build showed a false Fable alert) | client's PC, test build d5cf7f8 | passed: alert gone |

## Client's PC observation (app 0.1.53) — 2026-12-21 08:00 UTC

Observed in the background (screenshots, read-only folders):
- VS Code: Claude Code extension in use. None of them were in the app.
  Cause: VS Code `settings.json` sets `claudeCode.environmentVariables` CLAUDE_CONFIG_DIR = `D:\Settings\.claude-second`.
  That folder is signed in as another account (its `.claude.json` oauthAccount). The app read only `~/.claude`. 388 session files there since 1.12.
  Its `settings.json` has no GeekNet OTEL/hooks/status line, so live data, stop/pause and the quota line never worked for the second account.
- App DB: the newest VS Code token row was from 2.12 (the default folder stopped being used then).
- ChatGPT desktop (Chat mode) rows arrive live (4 since the update, account filled).
- Grok Bot app in use (plan "Super"). It keeps its own weekly meter in `%APPDATA%\Grok Bot\sand-client-persistence\<base32 key>.blob`: key `…weekly-usage.cache`.

Fixes on this branch (unit-tested; PC test pending):
- `claude_dirs.rs`: every Claude Code folder (default, CLAUDE_CONFIG_DIR, VS Code/Cursor/Windsurf `claudeCode.environmentVariables`) + its account from `.claude.json` (ids/e-mail only; `.credentials.json` never opened).
- Transcript scanner reads all folders; CLI/VS Code tokens get the folder's account; Claude desktop sessions get the account named in their `scratch-workspaces\<account>\<org>` folder.
- `/usage` runs once per folder (CLAUDE_CONFIG_DIR set) → a quota for each account.
- Claude Code setup and the after-update refresh also add our entries to the other folders' `settings.json` (backup first; never over another telemetry destination).
- Hand-off finds the session file in any folder.
- `grok_bot.rs`: Grok Bot weekly % → Grok card row "שבועי · Grok Bot".
- Tests: cargo test --workspace --release, clippy -D warnings, tsc, vitest 71/71: passed.

### PR 49 on the client's PC (test build test-e866a4f, 2026-12-21 08:42–09:00 UTC)
- Installed over 0.1.53 (NSIS "don't uninstall"). The first start read the second folder; its VS Code requests, quota and reset time appeared on a card of their own, and new lines kept arriving: passed.
- The second folder's `settings.json` got our entries, with a backup beside it: passed.
- Home after a restart: the second account's card live, Fable alert for the running session, Grok card with the weekly percentage: passed.

## 2026-12-21 — PR 51 double-click / right-click "פתח שיחה מקורית" (owner's PC, unsigned test builds)

Round 1 (test-e966bd8): **failed** — the first click of a double-click opened the details drawer over the name, so the second click missed. Fixed (single click waits 250 ms).
Round 2 (test-1190ce5, PR 51 + main incl. PR 49), via computer use:
- Home, OpenAI tab, double-click "Reply with OK" (Codex Work mode) → ChatGPT/Codex app opened that thread. **Passed.**
- Home, right-click "GeekNet chat test" (ChatGPT app chat mode) → our one-item menu → Chrome opened `chatgpt.com/c/<id>`. Link **passed**, but Chrome there is signed in to a different ChatGPT account (Business workspace), so ChatGPT said "You don't have access to this conversation".
- Home, Claude Code session inside the Claude desktop app → message "שיחה באפליקציית Claude לשולחן העבודה…" (no official link for an existing Code session). **Passed (as designed).**
- Right-click on the row outside the name still shows WebView2's own menu (Back/Refresh/Print). Not changed.
- Not run on PC: Conversations screen, timer pop-up, VS Code, claude.ai / Grok / Gemini web chats.

## 2026-12-21 11:38 UTC — owner: "double-click doesn't work"
- The app installed there at that time was an older unsigned test build of PR 50 (no PR 51 code): double-click opened the details drawer, right-click showed WebView2's menu. Not a bug in v0.1.55; the wrong build was installed.
- Follow-up (this PR): double-click / right-click now work on the whole row (Home activity, Conversations), not only on the name; double-click no longer selects text; the "no link" reason shows as a large banner for 8 s (it was a small grey line that was easy to miss). Fixture-tested; PC not yet re-run.

## 2026-12-21 12:22 UTC — PR 52 full QA of "open the original conversation" (unsigned test build test-5d644d4, computer use)

| Check | Result |
|---|---|
| Home: double-click on a cell that is not the name (Claude Code session inside the Claude desktop app) | Banner "אין קישור רשמי לשיחה עצמה…" shown, no text selected, row not folded. `claude://code/new` was handed to Windows; **whether the Claude app came to the front could not be seen** (the Claude app cannot be shown to computer use) — owner to confirm |
| Home: right-click on a row cell (not the name) | Our menu "פתח שיחה מקורית" — passed |
| Home: single click on a row with several requests | Folds open / closed as before — passed |
| Home, OpenAI: double-click the time cell of "Reply with OK" (Codex Work) | ChatGPT app opened that conversation — passed |
| Home, Grok: double-click a "Grok Build (app)" row | Chrome opened grok.com — **wrong place** (Grok Build conversations are not on grok.com). Fixed after this run: desktop-app rows other than Claude / ChatGPT now show the reason instead. Fix is unit-tested only |
| Conversations screen: right-click a Claude row cell | Our menu — passed |
| Conversations screen: double-click the project cell of "Reply with OK" | ChatGPT app opened that conversation — passed |
| Grok browser row without id → grok.com, Gemini, claude.ai web chats, VS Code, timer pop-up | **not run** (no such live rows / no new conversation during the run) |

## 2026-12-21 15:20 UTC — open the same Claude desktop session instead of a new one

Owner report (15:00 UTC): "פתח שיחה מקורית" on a Claude desktop-app Code session opens a NEW session
(`claude://code/new`), not that conversation. Change: try `claude --desktop --resume <session id>` first.

| Check | Result |
|---|---|
| Unit tests (session id filter, confirmation line) | passed (cloud) |
| `cargo clippy --workspace --all-targets -- -D warnings` | passed (cloud) |
| PC, test-1804ac1 (piped stdout): double-click "Reply with just the word PING." | failed: fell back to new session |
| Same, test-5795290 (shows Claude Code's answer) | failed, reason found: Claude Code 2.1.353 says `--desktop ... can't run non-interactively (... or redirected output)` |
| Same, test-7e52f70 (own minimised console, exit code) | banner "השיחה נפתחת…" within 4 s (exit code 0) |
| Claude desktop window really shows that session | not seen (Claude app is not visible to computer use); owner asked to confirm |
| Session that is still running in the Claude app | not run |

## PR 50: Fable siren in the timer pop-up + model switch (owner's PC, test build 66db7ca) — 2026-12-21
| Check | Where | Result |
|---|---|---|
| Settings switch "סירנה והבהוב אדום…" and "בדוק התראת Fable" button present | owner's PC, computer use | passed |
| Test button opens the timer pop-up with the red alarm banner; again after the pop-up was closed (hidden) | owner's PC, computer use | passed |
| Real new Fable conversation (`claude -p --model fable`, 15:49 local) shows in the open pop-up: red row + Fable badge, banner count updated, "החלף מודל" picker on the row | owner's PC, computer use | passed |
| Siren sound | owner's PC | **not verified** (no audio from remote) |
| Closed pop-up comes up by itself for a new Fable conversation | owner's PC | **not verified** (d6f4b49 build at 15:04 did not; 66db7ca not re-run with the pop-up closed) |
| "החלף מודל" actually opens a new window on the chosen model | owner's PC | **not run** (would close a real conversation) |
| Client's PC | — | **not run** (file transfer to that PC failed) |

## PR 57: Fable reminder for the Claude app window (client's PC, test build 46fa6f2) — 2026-12-22
| Check | Where | Result |
|---|---|---|
| Settings → "בדוק זיהוי באפליקציית Claude" | client's PC, computer use | first press: not found (6 controls); second press: "Fable 5.2" found (205 controls) |
| Claude window brought to the front → timer pop-up comes up by itself with the reminder | client's PC, computer use | passed once (within about 20 s) |
| Reminder sound | client's PC | not checked in this test; project notes say the owner confirmed hearing it (v0.1.61) in another thread |
| Repeat every 5 minutes for the Claude app | client's PC | **not observed** |

## PR 58: timer pop-up (client's PC, signed test build d2f9117) — 2026-12-22
| Check | Where | Result |
|---|---|---|
| Install over 0.1.62; title shows 0.1.63 | client's PC, computer use | passed |
| Buttons on one row, no "שייך" button | client's PC, computer use | passed |
| Claude window in front on Fable → reminder with "פתח שיחה"; Claude minimized → the button brings it back to the front | client's PC, computer use | passed |
| Rename from the pencil, shown in the pop-up and on the Conversations screen; original name restored | client's PC, computer use + database | passed |
| Choosing a project assigns at once | browser (Chromium) with sample data | passed; **not run** on the PC (it would write hours to the client's real projects) |
| "פתח שיחה" for a recorded Fable conversation (VS Code) | client's PC | **not run** (none was active) |

## PR 59: billable / measured without billing (client's PC, signed test build 7a7a77e) — 2026-12-23
| Check | Where | Result |
|---|---|---|
| Install over 0.1.63; schema v8 → v9 with an automatic backup; all 52 time entries (529 minutes) kept and billable | client's PC, database | passed |
| Running conversation → "בלי חיוב": saved, timer keeps running; back to "עם חיוב" | client's PC, computer use + database | passed |
| Time-entries table visible under a long list of timers, with the channel button on drafts | client's PC, computer use | passed |
| Channel button on a draft entry; approving an unbilled entry | client's PC | **not run** (real hours); the bank is not charged per unit test |

## News and offers (Linux container, release build of the app under Xvfb) — 2026-12-25
| Check | Where | Result |
|---|---|---|
| Pop-up on first start with the 7 bundled offers; Esc, Enter and a click outside do not close it | real app, Linux | passed |
| Seen / dismiss / next / "seen for all"; answers still there after a restart | real app, Linux | passed |
| Tab in Hebrew, English and Arabic (RTL); no network → last list and a plain message | real app, Linux | passed |
| Download: 404, redirect, too large, no identifying headers | unit tests with a local server | passed |
| Live list from its public address | | **not run** (address not online yet) |
| Windows: window comes up from the tray, chime, link opens the browser | | **not run** |
| Arabic texts read by a person | | **not run** |

## 2026-12-29 — accounts, resets, support, reports, restore, look (Linux container)
- Rust: core 123, collector 68, desktop 39 unit tests passed; core integration tests passed; clippy clean.
- UI: 169 tests passed; type check clean. Reports inbox: 4 tests passed.
- Real Codex program, signed out: answers and is closed (passed). Signed in: not run. A real reset: not run on purpose (it can't be returned).
- Volume: 200k requests, 5,000 chats, 261 MB: main screen query 513 ms (was 384), sum of 200 chats 8 ms, bank alerts 22 ms,
  start with a waiting restore of 258 MB 0.7 s.
- The real app was looked at under Linux at several sizes. Not run: Windows by a person, NVDA, Arabic by a person.

## Side bar without scrolling (2026-12-29, cloud Linux container)
- `tsc` and `vitest run`: passed (171 tests).
- Chromium, demo data, Hebrew and Arabic, windows from 1920x1040 down to 1000x480, display size 100, 125 and 160%: all 17
  buttons inside the window, nothing scrolls.
- Not run: the installed app on a Windows PC.

## Duet and Dot on the subscription cards (2026-12-31, cloud Linux container)
- UI only: no change in the Rust code, the database or what is stored, so sessions, names and project links are not touched.
- Chromium, demo data, Hebrew, 1920x1040, 1536x824, 1366x728, 1280x720 and 1093x560, tabs All / Claude / ChatGPT: the same
  columns and pages as before the change, nothing scrolls (passed). A card grows by one 20px line where that room is free; where it
  is not, only the name "Duet" / "Dot" stands in the card's head. A unit test checks this over a grid of window sizes.
- Separate QA and security reviews; what they found (overflow with uneven pages, clipped text in the card foot, Enterprise plan) is fixed.
- Not run: the installed app on a Windows PC; a real account with Duet or Dot. No sample of a task that Dot started was available.

## Duet's own row (2026-12-31, cloud Linux container)
- The real claude.ai usage page of the owner was read by eye and as text (not through our extension): week 36%, Duet credit
  $302.92 / $500, 24-hour limit $4.55 / $75. The extension test uses this wording in a made-up page structure
  (with a $1,500 limit, to test the comma).
- Unit tests: matching to one account, no guess with none or two, numbers only through the native host, a passed week is dropped,
  Claude Code's old numbers do not look fresh because of a fresh page.
- Chromium, demo data, 1920x1040, 1366x728, 1093x560: the row and its line are whole, nothing scrolls.
- Not run: the extension 0.2.7 on the live page; the installed app on a Windows PC.
- Separate QA and security review: no data beyond numbers and times leaves the page. Fixed: a page left open past its reset looked new, a
  reading without a reset time never ended, an unnamed conversation blocked the match, accounts with one reset time, no retry with the app closed.
