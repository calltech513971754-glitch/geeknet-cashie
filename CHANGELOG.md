# Changelog
All notable changes. Format: Keep a Changelog; versions: SemVer.

## [Unreleased] - 2026-12-31 — Ultra is called Ultra
### Fixed
- A Claude Ultra account was shown as Max: Claude Code's `auth status` says "max" for both. The app now tells them apart by the
  limits Claude Code reports: Max has a five-hour limit, a verified Ultra account has none (support.claude.com 11049741, 17728952).
- "Ultra" can be chosen as a plan in the Subscriptions screen.

## [Unreleased] - 2026-12-31 — Duet's own row
### Added
- A row for Duet's weekly credit on the Claude card (percent, dollars, reset), with the 24-hour cap in its dialog. The browser
  extension (0.2.7) reads it from claude.ai's usage page when that page is open. No new browser permission. New authenticated
  loopback route `/ingest/claude_usage`; a reading that fits no single known account is dropped.
### Fixed
- The card said that Duet is inside Claude's percentages. While Anthropic's Duet credit runs (until 2027-01-08) it is not.

## [Unreleased] - 2026-12-31 — Duet and Dot
### Added
- Duet on every Claude subscription card and Dot on every ChatGPT card, with an explanation of where their use is counted.
  Neither shows a number: Duet is inside Claude's percentages, and OpenAI does not hand out Dot's own allowance.
### Security
- `cargo audit`: RUSTSEC-2026-0740 and 0741 are about crate versions that are never compiled; CI fails if that changes.

## [Unreleased] - 2026-12-29 — several accounts, project summary, internal and customer reports
### Added
- Several Claude Code accounts on one computer are checked in one round and stand side by side on the main screen, also in a
  small window. "הוספת חשבון Claude" signs one more in, in a folder of its own, so the others stay connected.
- A notice each time an account is disconnected (Claude Code, Codex; Antigravity when another account takes its place), with
  a button that opens the tool's own sign-in. The app never sees a password.
- Filter by project, client, tool, account and days; a summary of a project over every account and tool, with chats added or
  taken out by hand, details to choose, copy and CSV.
- Client reports in two versions. Internal: AI work and cost per tool and in total, no account names, marked on every page.
  Customer's: tasks, hours and the total, nothing about tools. Both right to left.
- Two logos on a report, each can be moved, sized, cropped, zoomed and turned. The file holds only the part that is seen.
- A report is shared (WhatsApp, mail) only after its file was opened and approved; a changed file needs a new approval. The
  person presses "send" in WhatsApp or in the mail program; the app sends nothing.
### Fixed
- With `CLAUDE_CONFIG_DIR` set for the whole computer, the usual folder was asked as the other account, so one account was
  read twice and the other never.
- Two accounts without a conversation yet shared one card, and the newer quota hid the other account.
- The cost of a task in a report comes from the same requests as the table of tools.
### Changed
- Making and previewing reports runs beside the window, and is much faster with a lot of work.
- Project folders opened in an editor are no longer searched for Claude Code folders; the owner's own settings are.
### Known
- Grok gives no sign that an account was disconnected, and Antigravity none for a plain sign-out.
- WhatsApp has no official way to attach a file from another program: the file is on the clipboard, Ctrl+V puts it in the chat.

## [Unreleased] - 2026-12-29 — side bar without scrolling
### Changed
- The buttons of the side bar share its full height, so it never scrolls. In a low window the mark goes first, then the names
  (they stay as tooltips and for screen readers). In a very narrow window the bar is a row at the top, as before.
### Removed
- The version number under Settings. It is still in the top bar, with the dot when an update waits.

## [Unreleased] - 2026-12-29 — the signed-in account, support, safer reports and backups, GeekNet look
### Added
- Main screen: each subscription says whether it is signed in on this computer, its plan, when each quota resets (with the
  date), this month's use (counted here, and the maker's own number for Codex) and its cost, real API cost and estimate apart.
- "איפוס" beside each subscription. A reset saved in a Codex account is used from the card or from the offer pop-up, after a
  question, through OpenAI's documented Codex interface. Claude resets open Anthropic's own page; Google and Grok offer none.
- Chats: tick several and see what they cost together, save the calculation under a name, open and delete it.
- Tabs: Updates (updates only, with what is new), Support, About. A fault report goes straight to a private inbox and gets a
  number; details in the picture can be covered first; "what is sent" shows all of it.
- Client reports: the hours in the report are checked against the approved hours before it is issued or saved as PDF.
- Hours bank: one alert at 20% left and one when it is used up, with a draft message to copy. Nothing is sent.
- Restore a backup with a click: the file is checked, today's data is saved first, and the swap happens on the next start.
- GeekNet look: four themes and an own colour, packed fonts, a bottom bar that moves, a side bar with order and hiding, seven
  accessibility options, Hebrew, Arabic and English in the frame, F1 for the guide. Guide topics 11 to 13.
### Changed
- Quotas, reset alerts and offers concern only accounts signed in on this computer. "The quota was reset" is said only after a
  new reading shows it. A reset that the maker did not confirm, or that fits another plan, does not pop up.
- An offer in the list may name its plans (`plans`); older versions ignore the field.
- The installer is built on one machine and signed on another; a check that installed apps will accept the update runs before publishing.
- The window can be made as small as 360x480 and opens inside the screen.
### Fixed
- Every window closes with Esc (except the offer pop-up, which waits for an answer), keeps Tab inside and returns the focus.
- Reports: the table by tool, the tasks, the models and the AI time count the same work as the project summary, changes by hand
  included. "Only this project" in the chats lists the same. Assigning a chat again brings it back after it was taken out by hand.
- Reports are made about 200 times faster with a year of work, and the window does not wait for them.
- A report file holds only the part of a logo that is seen, loads nothing, and is shared as a copy of the approved file.
- Project summary: an API cost that is not known says "לא ידוע" and not "אין".
### Known
- Twelve screens and most Settings tabs are still in Hebrew only; the guide has no Arabic and no pictures.
- Look and bar choices are not in the backup, which holds the database only.

## [Unreleased] - 2026-12-25 — news and offers
### Added
- "חדשות ומבצעים" tab: offers, quota resets and news of the AI makers. For each one: what it is, for whom, until when
  (Israel time), what to do, a link, and whether it was read on the maker's own page. Hebrew, English and Arabic.
- Every new offer opens a pop-up that stays until "אישור צפייה" or "דחיית המבצע"; Esc or a click outside do not close it.
  Several offers are pages of one window, with "אישור צפייה לכולם". The answer is kept on this computer, so the same offer
  does not come back. Ended offers and plain news never pop up. A new offer brings the window up once, with the soft chime
  (silent on "נא לא להפריע"). The pop-up can be switched off per computer, at the top of the tab.
- The list is a small public file that the app downloads every half hour (nothing about the person or the computer is sent),
  so a new offer needs no new version. A list ships with the app for the first start and for working offline.
- Guide, topic 10.

## [Unreleased] - 2026-12-25 — prices, hard budgets, timers and export
### Fixed
- Prices: Opus 5.6 and Sonnet 5.6 had the price of Opus 5 and Sonnet 5, because their rows matched every later 5.x model.
  Each has its own row now, and a model that is not on the list shows "unknown" instead of an older model's price. On the
  first start, costs that came from the old list are worked out again; costs a tool reported itself and prices entered by
  hand stay as they were.
- Hard budgets: a budget on an account counts and blocks its own requests; a budget on a model also counts requests that
  were answered with a dated model id; a cancelled request or a restart gives back the amount that was held.
- Gemini CLI and Grok Build: model calls of one user turn were merged into one request. Each call is its own request now
  (the prompt id was the turn's, not the request's). Calls that were already merged cannot be recovered.
- Conversation timer: sleep, or time with the app closed, is no longer counted when the conversation goes on before the
  timer was ended. The segment ends at the last activity and a new one starts on the same project.
- CSV export holds every request of the filter (was: silently the newest 1000).
- Settings of Claude Code, Codex and Grok: a file that exists but cannot be read is left alone, with a message.
### Changed
- With a hard budget, paid calls whose price cannot be known in advance (embeddings, images, audio, batches) are refused by
  the gateway instead of passing unmetered. Without a hard budget nothing changes.

## [Unreleased] - 2026-12-25 — client report totals add up
### Fixed
- Client report: approved time without a task was left out. It now has its own line per project ("עבודה ללא משימה") and is
  in all totals; its overage shows as waiting for a decision. Hours on a task whose request date is after the period count too.
- A billing decision was applied again in every later month. It is now used once over the task's whole history: oldest work
  first, only on work already approved when the decision was made; newer overage stays undecided. No database change, so
  existing data gives the right result; reports already issued are not changed. Issue a corrected version where needed.
- Bank table: hours used follow the work date, like the hours table (was: the approval time); additions follow the day in the
  report's time zone; opening hours count from the first day of the bank; a corrected entry is no longer counted twice.
- A report for a whole client includes a bank that belongs to one project, one table per bank. Overage is valued at the rate
  of its own bank; different currencies are never added up, and overage without a rate is said to be missing from the amount.
- "אושר וירד מהבנק" is shown only when hours were really deducted; otherwise the message says overage, or that no bank covers the date.
### Added
- Report lines "עבודה בלי חיוב" and "לא מכוסות בבנק שעות", so worked = deducted + overage + without billing + not covered.
- "שייך למשימה" on approved time without a task, so that its overage can be decided (not on a task that already has a decision).
- Tasks list and decision box show overage that still waits for a decision.

## [Unreleased] - 2026-12-21 — security scan fixes (release pipeline hardening)
### Security
- `release.yml`: the updater signing key and the Authenticode certificate are no longer job-wide; each is passed
  only to the step that uses it, so `npm ci` and `cargo test` (dependency install/build scripts) cannot read them.
  Checkout no longer leaves the write token in `.git/config` (`persist-credentials: false`); `npm ci --ignore-scripts`.
- `release.yml`: a manual run on a branch other than main is a dry run (build + sign, artifact only, no release).
- CI: new `cargo audit` job. It found RUSTSEC-2026-0459 (bundled SQLite in `libsqlite3-sys` 0.35); fixed by
  `rusqlite` 0.37 → 0.41. Remaining notices are "unmaintained" warnings only (chrono, zbus/zvariant).
- Extension popup builds its table with `textContent` instead of `innerHTML`.

## [Unreleased] - 2026-12-20 — timer pop-up: jump to the conversation, visible "+" buttons
### Added
- Timer pop-up: a "jump to conversation" button on each row where there is an official link: browser chats
  (chatgpt.com, claude.ai, grok.com, gemini), Claude Code in VS Code (`vscode://anthropic.claude-code/open?session=`)
  and the ChatGPT/Codex app (`codex://threads/<id>`). The link is built in the app from the stored session and
  checked before Windows opens it. Terminal (CLI) sessions have no link.
- "+" buttons beside the client and project lists (the same new-client / new-project form, now visible at a glance).
### Fixed
- A Claude Code conversation first seen by a hook (guessed "cli") takes the real channel (e.g. VS Code) from its session file.
## [Unreleased] - 2026-12-20 — whose subscription each card is
### Changed
- "מנויים ומכסות": a card whose provider reports no account e-mail (Gemini · Antigravity, ChatGPT, Grok) now shows the
  owner from the Subscriptions screen instead of a raw id, e.g. "ChatGPT · joseph gpt": the subscription linked to that
  account (or to the provider's unnamed activity), else the provider's only active subscription. Hover says it comes
  from the subscription you entered. Claude keeps the e-mail Claude Code reports. Also in the mini window and reset alerts.

## [Unreleased] - 2026-12-20 — report a bug
### Added
- "GitHub ועדכונים" screen: "דיווח על תקלה" dialog (what happened, app screenshot / attach / Ctrl+V paste, optional
  technical details with a "מה נשלח?" preview, optional contact). The report is saved in `bug-reports/<time>/` in the
  data folder and a pre-filled GitHub issue opens in the browser; the person presses Submit there (nothing is sent in
  the background, no token in the app). Details: version, Windows, schema, last 20 app errors, scrubbed of secrets,
  e-mails, phone numbers and the Windows user name.

## [Unreleased] - 2026-12-20 — Claude Code sessions in VS Code show up without hooks
### Fixed
- A Claude Code session (VS Code extension, CLI, desktop) that sent no hook or telemetry to the app never appeared in
  Conversations. The app now also creates the conversation from Claude Code's own session file
  (`~/.claude/projects/<folder>/<id>.jsonl`): start time, last activity, name, project folder and where it ran
  (`entrypoint`, e.g. VS Code). Tokens stay "unknown" until telemetry arrives; prompts are still not read or kept.



## [Unreleased] - 2026-12-20 — new client and project straight from the timer pop-up
### Added
- Timer pop-up: the client list ends with "+ new client" and the project list with "+ new project for <client>".
  A small form opens in the row; the new project is created under the chosen client and selected, ready for "assign".

## [Unreleased] - 2026-12-20 — live activity by recent conversations
### Changed
- Home "live activity" is built from the most recent conversations: the newest 200 requests, at most 10 of each
  conversation (`Filter.per_session`). One busy conversation no longer pushes the others off the list; its line still
  shows the whole conversation's totals.

## [Unreleased] - 2026-12-20 — subscriptions: edit, delete, link unnamed activity
### Fixed
- "Pending" identities without an account or e-mail (Grok Build, browser sites) failed to link ("invalid type: null").
  They now link as "<provider> activity without an account name" (stored as account id `unnamed:<provider>`).
### Added
- Subscription cards: edit (name, e-mail, plan, workspace), delete (archived; history kept, identities return to pending),
  and "unlink" per linked identity, shown in readable words.
## [Unreleased] - 2026-12-20 — full conversation totals on the home screen
### Fixed
- Live activity counted requests and tokens of a conversation only from the newest 200 requests, so older conversations
  looked small and were named by a wrong start time. A line now shows the whole conversation, as in Conversations; where
  that is not known (merged conversations) it says "of the last 200 requests" and marks the tokens with "+".

## [Unreleased] - 2026-12-20 — nothing cut, nothing that looks empty while loading
### Fixed
- Home, Conversations, Charts, Subscriptions, Computers and Projects say "loading" until the first answer, instead of 0 or "no data".
- Pending identities: Hebrew word order, and a readable short name instead of a long account id (whole id in the tooltip).
- Charts: the period total and the number of requests without data no longer mix.
- Home: the Grok card and the small-window button are not cut; conversation names get the model column's room when the
  column is narrow (the model moves under the name). In compact quota cards the 7-day count moved to the tooltip.

## [Unreleased] - 2026-12-20 — clearer data on every screen
### Fixed
- Dark theme: the open-alerts card had light text on a light background; a long model name is cut at its end, not its start.
- Daily and weekly token charts counted cache tokens twice (the input count already includes them), showing almost double.
- Dark theme: the ChatGPT and Grok marks were black on a dark background; they now follow the text colour.
- Computers and Projects: tokens and cost that are not known read "unknown" instead of 0; projects use the name you gave them.
### Changed
- Live activity and Conversations: a conversation whose "name" was only an attached file path, or that has no name, is
  called by its project and start time. Rows from earlier days show the day, in local time. The name column is wider, model
  names are short (Opus 5.5; the full id is in the tooltip). Conversations has a token column and the tool under each name.
- Antigravity card: the separate Claude/GPT quota that Antigravity includes is shown only once it was used; the info dialog
  explains that it is not the Claude or ChatGPT subscription.
- Request details, alerts, budgets, charts, agents and the audit log: readable dates, Hebrew labels, values next to labels.

## [Unreleased] - 2026-12-20 — Grok weekly quota and Grok card
### Added
- Grok: the weekly included usage of the plan (% used, reset day, plan name) is read from the visible text of grok.com's own
  "Usage & Billing" page when it is open with the extension (0.2.6). Only those three values leave the page. New authenticated
  route `/ingest/plan_usage`. The reset time is not shown there, so midnight UTC of that day is stored.
- The Grok card counts every Grok request (Grok Build, grok.com) and appears even without a quota (percentage unknown).

## [Unreleased] - 2026-12-20 — readable quota cards
### Changed
- Antigravity card: one row per quota (newest reading), Gemini first; quota labels and the Grok Bot note are no longer cut.
- Subscription cards: a card without a sign-in name shows the subscription ("Gemini · Antigravity", "ChatGPT · 13193d06")
  instead of "unidentified subscription". Antigravity buckets read "5 hours · Gemini" / "weekly · Claude/GPT" instead of raw
  ids; a Codex quota without a window length whose reset is a month away reads "monthly". Wider label column.

## [Unreleased] - 2026-12-19 — Antigravity quota without an open CLI
### Added
- Gemini · Antigravity: every 5 minutes, when the Antigravity CLI is installed, the app runs its documented
  `agy usage --json` (no model turn, no tokens) and stores the quota buckets (Gemini and Claude/GPT groups, 5 hours and
  weekly, with reset times). The status line only fires inside an interactive `agy` session. Parser tested against the
  real output of CLI 1.6.1.

## [Unreleased] - 2026-12-18 — updates every 30 minutes
### Changed
- Automatic update check runs every 30 minutes instead of every hour (owner's request).

## [Unreleased] - 2026-12-17 — ChatGPT / Codex conversation names and source
### Added
- Codex (app, CLI, VS Code): rows get the conversation name (the name given in Codex, `session_index.jsonl`, else the start of
  the first message, the same rule Codex uses for its own titles) and the project (working folder's name). Obeys the
  conversation-names switch. Fixture-tested.
- Browser extension 0.2.5: a sent message carries the conversation id from the address and the tab title (= the conversation's
  name on chatgpt.com / claude.ai / grok.com) and which browser (Chrome / Edge). New `/ingest/conversation` (authenticated).
- ChatGPT desktop app, "Work" mode: it writes Codex session files (`~/.codex`, originator `codex_work_desktop`), so its
  chats are counted with real tokens and named from `session_index.jsonl`; shown as "ChatGPT (אפליקציה)". Its per-chat
  scratch folder (`Documents\Codex\<date>\<slug>`) is not taken as a project. Format checked on the owner's PC 2026-12-18.
- Home activity rows show the source (e.g. "Codex (app)", "chatgpt.com (Chrome)") beside the account.
- ChatGPT desktop app, "Chat" mode: no session file, but the app lists each chat in `~/.codex/sqlite/codex.db`
  (`local_thread_catalog`, read-only). Each exchange counts as one request with its name; model and tokens stay unknown.
  Undocumented table, seen on the owner's PC 2026-12-18.
- Not possible: tokens or model of ChatGPT "Chat" mode (no local record); Visual Studio (not VS Code) has no
  Codex integration that writes session files.
## [Unreleased] - 2026-12-18 — conversation timer pop-up redesign
### Changed
- "טיימר שיחה" pop-up: proper RTL header (title right, small open/hide buttons left, no longer floating over the content),
  each row shows title · clock · state on one line, client/project pickers side by side at full width (no more cut-off
  "לק…"/"פ…"), action buttons in an even grid, shorter texts, readable row background in the dark theme. Checked in the
  browser preview at 420 and 340 px wide, light and dark.
### Added
- Timer pop-up "אנונימי" button (owner's request): no client and no project. The timer keeps measuring, never asks again
  (also for the next segments of the same conversation), closes without a time entry, and the pop-up hides itself once
  nothing waits for an answer. A project can still be chosen later from the hour bank page. Unit-tested (core + UI).

## [Unreleased] - 2026-12-18 — Gemini · Antigravity quota from the app itself (opt-in)
### Added
- Settings → "Gemini · Antigravity (התוכנה עצמה)": a switch (off by default) that reads the quota % and reset time of each model
  group from the Antigravity app's own local server on 127.0.0.1 every 5 minutes, the way other quota tools do. Owner's decision
  after being told Google does not permit third-party access. Read-only; the CSRF token is never stored or logged. Fixture-tested.

## [Unreleased] - 2026-12-17 — one line per session, rename conversation and project
### Added
- Live activity: requests of the same session (same provider + session id) fold into one line with summed tokens, the most
  used model (+N others, full list on hover) and a count badge; a click opens the requests under it. Rows without a session
  id are never merged. Fixture-tested (vitest).
- Rename from the activity line (pencil on hover): conversation name is stored as the manual title (wins over names detected
  later, empty restores the detected one); project name is a display alias for the detected folder, so folder mappings keep
  working. Tested (cargo + vitest); unverified on the owner's PC.
- Merge conversations by hand from the same dialog ("צרף אל" another conversation of the same provider, or split again).
  Display only: usage and cost rows are untouched. Rows without a session id (e.g. ChatGPT web messages) can now be named
  and merged too, keyed as `req:<request id>`. Tested (cargo + vitest).

## [Unreleased] - 2026-12-17 — all subscriptions, read time / live, monthly + extensions, reset alerts, Gemini back
### Added
- "מנויים ומכסות" shows a card for every subscription: Claude, ChatGPT · Codex, Gemini · Antigravity and Grok Bot. One with no
  quota source yet says "לא ידוע" and why (never 0).
- Each card shows when the quota was last read and whether it is live ("חי · נקרא בשעה 20:22" = read in the last 15 minutes).
- Monthly line: this app's own token count since the 1st of the month (no provider publishes a monthly quota), plus the plan price
  and any extension/upgrade the user enters on the card; extensions count in the month they were bought.
- Windows toast ~30 minutes before a quota that is at least 20% used resets, and again when it has reset (tauri-plugin-notification).
- Gemini · Antigravity: quota per model group (% + reset), conversation name, model and tokens from the Antigravity CLI's documented
  status line (Settings → "Gemini · Antigravity CLI" writes our relay as `statusLine`, with a backup, never replacing the user's own).
  Fixture-tested only. The Antigravity IDE and Gemini app/site are not measurable (Google allows no third-party access).
### Changed
- Gemini is back in the app (owner's request 2026-12-17): reverts the 2026-12-16 removal (tab, Gemini CLI telemetry, site counting
  in the extension 0.2.4, desktop-app detection).

## [Unreleased] - 2026-12-17 — weekly history, start with Windows, second Claude account, mini panel
### Added
- Weekly history: the charts page has a "שבועי" view (weeks start on Sunday, 4/12/26/52 weeks, chart or table). Unknown stays
  "לא ידוע"; partial weeks are marked. Fixture-tested (vitest).
- Start with Windows: installed builds register themselves once in the user's Run key (tauri-plugin-autostart, no admin rights);
  Settings → General has the switch, and switching it off stays off. Unverified until checked on the owner's PC.
- Every Claude account that sent requests in the last 30 days gets its own card under "מנויים ומכסות", even when no quota
  percentage was reported for it (shown as unknown, never 0), with this app's own 7-day token count. Fixture-tested.
### Fixed
- "חלון קטן" opened an empty black/white window on Windows: the window was built inside a synchronous command, which deadlocks
  WebView2. The command is async now.

## [Unreleased] - 2026-12-17 — Grok Build tokens
### Added
- Grok Build desktop app: real tokens per model call (input, output, cache), model, chat name and cost, read-only from the
  app's own agent log (`~/.grok/agent-host-daemon/daemon.log`, title from `sessions/<id>/meta.json`). No setup needed.
  Undocumented DEBUG line, seen in one app version; classifier calls carry no counts, so totals can be slightly low.
- Conversation names read from local files apply to any provider, not only Claude.

## [Unreleased] - 2026-12-16 — Gemini removed (owner's request)
### Removed
- Everything Gemini in the app: the provider tab, Home card, mini panel row, Settings (Gemini CLI card, gateway line), connection
  check card, Accounts/subscriptions/charts/agents provider choice, guide and capability rows. Google data is no longer recorded
  (`REMOVED_PROVIDERS` in the store) and old Google rows are hidden; they stay in the database untouched. The browser extension
  (0.2.2) no longer runs on gemini.google.com and the native host refuses it.
### Fixed
- Opening an AI site in Chrome (extension "page seen") is no longer counted as a request; only a sent message counts.

## [Unreleased] - 2026-12-14 — fixes from the owner's PC check (0.1.18 screenshots)
### Fixed (after checking 0.1.19 on the PC)
- A first-prompt title never starts from a machine envelope (`<relay ...>`, `<system-reminder>`); the desktop app placeholder
  "Local session (from a project)" is not kept as a name; old rows are repaired; one tool name ("Claude Code").
### Fixed
- Conversation names and project: read from Claude Code's own session files (`~/.claude/projects/*/<session>.jsonl`,
  only the `ai-title` / `custom-title` lines and the first `cwd`, read-only, new bytes only). Sessions from before the hooks
  were installed now get their real name and project. The user's rename in Claude Code wins over its summary; a manual
  name in the app still wins over both; a project from the SessionStart hook is never overwritten. Names off = not stored.
- After an update, our own Claude Code hooks/status line are brought up to date automatically (only when Claude Code already
  reports to this app; backup first; audited as `claude_settings_refresh`). No more "already configured" with a locked button.
- Tool name of a conversation first seen by the gate hook is "Claude Code" (was "claude_code").
- Browser extension card shows the real state step by step: registered for Chrome/Edge, which browser profiles have it
  loaded (and which not), and when the browser last contacted the app with the result. The folder path stays visible.
  The native host now records its last contact (time, result code, site; no content) and reads the live collector port.
- Home: Gemini/Grok cards no longer say "connected" before any data arrived from that route. Cost/tokens today show 0 when
  no request was counted today (was "—"); monthly budget says "אין" when none is set.
- Capability map: Claude Code (CLI) measure/model/estimate/plan windows marked tested on the owner's PC.

## [0.1.17] - 2026-12-14 — business layer (master prompt, sections 1–22)
### Added
- Subscriptions: several per provider, each with its own card, usage (24 h / 30 days), control state and ON/OFF button.
  Requests are attributed only by proven identity (account id, account email reported by the tool, API key hash); everything
  else waits under "ממתין לשיוך". OFF blocks new requests on controlled channels only (managed runs, local API gateway,
  Claude Code `UserPromptSubmit`/`PreToolUse` http hook) and stops that subscription's managed runs; other subscriptions keep
  working; ON never restarts stopped work. Web/desktop chat apps are listed as "monitor only". Schema v7.
- Conversations page: real names (manual → tool's own name → short redacted first-prompt title → provider · project · date · id),
  rename, search, assign to project/work item, copy id, open a safe provider link. "שיחה ללא שם" is gone.
- Clients → projects → work items (15 statuses, history, completion / owner approval / delivery / client approval kept apart),
  per-project daily timeline with notes, folder→project mapping, progress from items (never from tokens).
- Hours: timer (start/pause/resume/stop), manual entries, approval deducts from the hour bank exactly once, overage is recorded
  and decided explicitly (billed / waived with reason / partial / pending), corrections keep a trace. AI time is shown apart.
- USD→ILS: Bank of Israel representative rate (SDMX, every 6 h), per-day conversion with carry-forward marking, manual rate
  with a reason, exact decimals, rounding only for display.
- Daily charts (tokens, cost USD/ILS, human hours, AI cumulative / wall time) with filters, table view and Asia/Jerusalem days.
- Client reports: summary and full, Hebrew RTL, from one stored snapshot, numbered with versions, "not a tax invoice",
  PDF through the system Edge/Chrome (headless, local), issuing-business branding with a validated logo.
- Loop guard runs in the background service: stored 60-second deadline, atomic continue-vs-timeout, verified stop result,
  per-subscription / per-project rules, quiet hours mute sound only. The popup shows subscription, conversation, client,
  project, task, models, tokens and cost.
- Appearance: font, text size, density, light / dark / high-contrast themes with live preview, save and reset.
- Connection check per provider (Accounts → בדיקת חיבורים): extension installed, site seen, messages counted, Grok Build,
  CLIs. Grok Bot documented as unsupported (cloud agents, no official usage source, not on Free/Plus).
### Changed
- Live activity names a conversation the same way as the Conversations page.
- Menu: Conversations, Clients & projects, Daily charts. Every screen fits 1024×680 without page scrolling.

## [0.1.16] - 2026-12-13
### Added
- Grok Build desktop app is counted with no setup: every message you send is one request with its model. The app's local state
  file is opened read-only and only the message time, model name and token counters are read (never the text or sign-in data).
  The app itself stores 0 tokens, so tokens stay "unknown". Undocumented format, seen on one conversation: unverified.
- Grok Build CLI: Settings → חיבור כלים → "Grok Build" writes the `[telemetry]` table of `~/.grok/config.toml` (official opt-in
  OpenTelemetry stream) so tokens per request and model are counted. The collector now accepts OTLP protobuf logs on a
  Grok-only route whose key is derived from the collector token. Fixture-tested only.
- Browser extension 0.2.1: starts counting in tabs that were already open when it was loaded (no page refresh needed), and an
  already set-up extension folder is refreshed after an app update.

### Fixed
- Home: the Gemini and Grok tiles said "install browser extension" even when it was installed. They now say "connected, nothing
  counted yet today". Settings explains that the extension is loaded per Chrome profile.
- Gemini, Grok, ChatGPT and Claude websites are counted on Windows (Chrome / Edge): every message you send is one request with the
  model shown; tokens stay "unknown" (these sites publish none). One-click setup in Settings → חיבור כלים → "אתרי AI בדפדפן";
  the browser then needs the folder loaded once. The extension now ships inside the app, and the app itself is its native host.
- Home: the Gemini and Grok cards point to the browser setup when nothing was counted.

### Changed
- Main Cashier redesigned to fit the window with no scrolling (checked from 1024x680 up): subscriptions and quotas first, one line
  per quota (label, bar, percent, reset); five small numbers of the day that open the screen behind them, including the monthly
  budget and the newest alert; one row of providers instead of separate "cost by provider" and "connections" blocks. Live activity
  shows as many rows as fit, with "הקודם"/"הבא" pages, and now the time of each request. With many subscriptions or a small window
  the quotas get a denser view, then pages. The action column appears only while a managed agent runs.
- A problem with the weekly percent per model is a named button ("נדרשת התחברות") that opens the full instruction.
### Fixed
- The quotas card said "not checked yet" while showing percentages from an earlier check.
- In a small window the update indicator covered the "Reports" button.

### Fixed
- Claude `/usage` check: the reset time is rounded to the nearest minute (Claude reports 09:09:59 on one call and 09:10:00 on
  the next, which looked like a change every 10 minutes and showed 11:09 instead of 11:10); the user's hooks and MCP servers
  are never started by a check (settings file + `--strict-mcp-config`, also for npm installs); quota reports are kept per
  sign-in, so switching to a second subscription cannot show the first one's percent.
- Codex quota: a report now keeps the time Codex wrote it, so with several Codex conversations in the last week the newest
  report is shown (before, the last file scanned won and an old percent could appear after starting the app). A 5-hour-only
  report no longer hides the weekly window. Codex tokens are read from the session files unless Codex telemetry points at
  this collector with the current token (a stale token no longer leaves Codex uncounted).

### Changed
- Every screen fits the window without page scrolling. Reports are split into tabs; the guide shows one topic at a time; long
  explanations moved behind "מידע נוסף". On screens other than the Main Cashier only a long list scrolls, inside its own frame.

### Added
- Plan usage per subscription and per model: inside each 5-hour / weekly window, the tokens, requests and share counted
  per model for that subscription (card and compact panel). Labelled as our own count: Claude Code reports one % per
  subscription window, not per model.
- Claude weekly percent per model (for example Fable) on the quotas card and the small quota window. Source: Claude Code's own
  `/usage` command, run directly (no shell) every 10 minutes and on "רענן"; it makes no model call. The app says clearly when
  Claude Code is not logged in or not found, and stops checking by itself if a run ever shows a model turn or cost.
- Codex quota rows written by the previous build are rebuilt with the right time (migration); each quota window keeps the time
  of its own report; Codex session-file tokens are skipped for sessions Codex telemetry already reported.
- Codex (GPT) without setup: the app reads, read-only, the session files Codex itself keeps (`~/.codex/sessions`, written by the
  CLI, the VS Code extension and the Codex app) and takes only the `token_count` lines: tokens per model call, plan usage
  percent and reset time. Codex subscriptions now appear on the quotas card and in the small quota window. No double counting
  when Codex's OTLP telemetry is also set up. Fixture-tested only.
- Gemini CLI: token counting through its official OpenTelemetry (`gemini_cli.api_response`), set up from Settings → Connect
  tools (backup first, never replaces another destination, prompts off, e-mail not stored). Fixture-tested only. Note: per
  Google, since 2026-06-18 Gemini CLI serves only paid API keys / enterprise licences; Antigravity is not supported yet.
- Real state badge per tool in Settings: "counted" (data stored), "waiting for data" (connected, nothing arrived), "not connected".
- Compact always-on-top quota panel (tray → "חלון מכסות קטן", or "חלון קטן" on the quotas card): every Claude
  subscription with 5-hour and weekly % and reset time, today's tokens per provider, stop-all button. Codex/ChatGPT, Gemini
  and Grok rows say "subscription quota: unknown, no official source".
- "Subscriptions & quotas" card on the Main Cashier: per Claude subscription (told apart by sign-in e-mail), how much of the
  5-hour and weekly windows is used/left and when each resets (local time + countdown), the tokens this app counted inside
  each window, number of conversations and the latest conversation name. Values are reported by Claude Code (Pro/Max/Ultra),
  kept in the database, and shown as unknown after a reset until a new report arrives.
- Provider cards on the Main Cashier say whether usage was actually counted today; a verified key alone is labelled as "key OK, nothing counted" (a key does not pull usage).
- Live activity now shows the conversation name, the subscription and the tokens of every request; CSV export gains
  "conversation" and "account" columns.
- One-click setup adds a Claude Code status line (`statusLine`) that relays plan windows to the app and prints
  `GeekNet | 5h 34% (reset 14:05) | 7d 52%` at the bottom of Claude Code. An existing personal status line is never replaced
  silently. Settings switch to stop storing conversation names. Database schema v4 (backup is taken before migration).
### Changed
- Settings: long explanations moved to a "מידע נוסף" dialog and the tabs stay on one row, so no tab scrolls at the minimum window
  (1024x680); exception: "חיבור כלים" when Claude Code already has a personal status line (about 30 px).
- Deleting old history asks for confirmation first.
- Automatic update check every hour (was 6 hours), with a small always-visible indicator: "checking…", "installing…",
  or the time of the last and next check.

## [0.1.3] - 2026-12-11
### Added
- Owner's GeekNet logo in the header; "Overview" renamed to "Main Cashier" (קופה ראשית).
- "Stop now" next to every running managed agent (Home and Agents): no grace period, the agent's whole process tree
  (and its Docker container / WSL process group) is terminated at once. Stop-all, tray stop and the kill switch are immediate.
- Loop guard: per-agent loop detection (same request repeated, retry storm, token burn above a threshold) opens a popup with
  a synthesised siren (default 5 s), a countdown to automatic stop (default 60 s, 0 = never), "Stop now", "It's fine, let it
  continue" (snooze) and Do Not Disturb (no siren). Decisions go to the audit log.
- GPT usage from OpenAI Codex CLI: collector maps `codex.sse_event` / `response.completed` token counts; Settings card
  writes an `[otel]` section to `~/.codex/config.toml` (backup first, never replaces another exporter silently).
- In-app user guide in Hebrew and English.
- Automatic updates: every push to `main` builds, signs and publishes a release with an automatically bumped patch
  version; the app checks on start and every 6 hours and installs signed updates when no managed agent runs.
- Upgrade safety: the database is snapshotted to `backups/` before any schema migration.
### Fixed
- Claude Code settings pointing at our own collector with an old token (e.g. from an earlier install) were reported as a
  "conflict" and left stale, so the collector rejected the data (401). The token is now refreshed for our own endpoint.
- Home and Settings no longer hide the Claude Code setup silently when settings.json cannot be read: the reason is shown.
- Settings: the setup button names what it does (monitoring and/or project detection) and explains why it is disabled.

## [0.1.2] - 2026-12-11
### Added
- Original GeekNet logo (supplied by the owner) in the header, replacing the marked temporary text logo; app/installer icon made
  from the logo's own connector mark (no new artwork).
- Local API gateway on 127.0.0.1:47822 (opt-in per client via base-URL overrides) for Anthropic, OpenAI, Gemini and xAI:
  forwards only to the official API hosts, meters usage from real JSON and SSE responses, enforces the kill switch and
  hard budgets *before* sending (all applicable budgets reserved atomically; unknown price with a hard budget = refused).
  Client keys pass through and are never stored; no prompt/response content is stored.
- Agents screen: "via gateway" option sets the provider base URL for that managed run only.
- Settings: gateway status, base URLs and counters.
- Billing import (admin keys) for reconciliation only: Anthropic `/v1/organizations/analytics/cost` (daily, cents→USD,
  checked in docs 2026-12-11) and OpenAI `/v1/organization/costs` (daily; shape unverified). Paginated, re-import replaces
  the same day. Reports screen shows provider total vs. per-request estimate per day.
- Signed auto-update pipeline: Tauri updater enabled only in builds with an updater public key; `release.yml` (tag on main →
  tests → signed NSIS + `latest.json` → draft release; optional Authenticode). Install refused during active managed runs,
  signature verified, no silent restart. Blocked until the owner adds the signing key (see docs/RELEASE_AND_UPDATE.md).
- Managed runs inside Docker (labelled container, stop only that container) and WSL (own process group via `setsid`,
  stop only that group). Never stops all of Docker or WSL.

## [0.1.1] - 2026-12-11
### Fixed
- Windows: launching `claude` from the Agents screen failed with "program not found". The launcher now resolves programs via PATH × PATHEXT plus common tool folders (`%USERPROFILE%\.local\bin`, `%APPDATA%\npm`), runs `.cmd` shims through cmd.exe, and opens interactive tools in their own console window (still inside the Job Object).
- When the Claude Code CLI is not installed (the Claude desktop app does not include the `claude` command), the Agents screen now says so and shows the official install command.
- Budgets: a disabled "Add" button now says what is missing; inputs are trimmed.
### Added
- Projects are detected automatically: an optional Claude Code `SessionStart` http hook (added by the same one-click setup, other hooks untouched) tells the collector each session's working folder; the project is the git repo folder name (or folder name), never the full path. Past and future requests of that session are tagged. DB schema v3.
- Home banner: one-click "enable real-time monitoring" for Claude Code (backs up settings.json, never overwrites another telemetry destination).
- Dated official price catalog (Anthropic, OpenAI, Gemini, xAI; checked 2026-12-11) with long-context tiers; DB schema v2.

## [0.1.0] - 2026-12-11
### Added
- Core: usage normalization for Anthropic, Claude Code OTel, OpenAI Chat/Responses, Gemini, xAI; SQLite store with migrations,
  idempotent ingest and cross-source de-duplication; dated price catalog; budgets with atomic reservations; anomaly rules; redaction; CSV export.
- Collector: authenticated loopback OTLP/HTTP JSON receiver with backpressure; Claude Code settings merge with backup and conflict detection.
- Launcher: managed process trees with Job Objects (Windows) and process groups (Unix).
- Desktop: Tauri 2 app, tray, keyring-backed accounts, free connection checks, managed runs, kill switch, demo mode, Hebrew RTL UI.
- Chrome MV3 extension and native messaging host (visible model name only).
- CI for Windows/Ubuntu/macOS tests and unsigned bundles.
