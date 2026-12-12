# QA report — v0.1.0 (2026-12-11)

All runs use synthetic fixtures/mocks. **No live provider call was made** (no keys provided). "Not run" ≠ "passed".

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

## v0.1.3 — Round B (CI on main, commit aeade28, runs 48871660547 / 48871661166)
- tests (windows-latest): passed · tests (ubuntu-24.04): passed · tests (macos-latest): **cancelled** (runner capacity; not passed).
- Windows installer (unsigned) and Linux bundles: built. macOS bundle: cancelled → no macOS build exists.

## v0.1.3 — Round C (release gates, 2026-12-11/12)
- Signed release workflow run 48871660586: **passed** after fixing a BOM in the signing secret (two earlier attempts of run
  48867934035 failed at signing: "Invalid symbol 239").
- Release v0.1.3 published (not draft) with setup.exe, .sig and latest.json. latest.json fetched from
  `releases/latest/download/latest.json`: version 0.1.3, signature present, URL points at the v0.1.3 setup.exe (checked 2026-12-12).
- Owner's PC: signed v0.1.3 installed over the unsigned build via "add/reinstall" (2026-12-12 23:24 Asia/Jerusalem); app running,
  collector accepted=3, no ingest errors; accounts kept (owner screenshot of Settings).
- Not yet verified: Updates screen shows "configured" on the signed build (screenshot pending); an actual auto-update from
  0.1.3 to a newer version (needs the next release); Stop now / siren / loop popup on real Windows; real Codex CLI telemetry; macOS.

## Not run / open
Install + upgrade + uninstall on a real Windows 11 PC; tray menu interaction on Windows; DPI 150% on Windows; keyboard-only and screen-reader pass;
live connection checks; Chrome extension on live sites; update flow (not implemented); CPU/RAM idle/soak measurement; disk-full and sleep/wake tests.
No open blocking failure in the implemented scope.
