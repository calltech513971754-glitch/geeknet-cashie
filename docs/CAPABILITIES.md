# Capability matrix (by evidence, not intent) — v0.1.0, 2026-12-11

Legend: **T** implemented and tested in a real run · **F** tested against fixtures/mocks only (no live provider) ·
**U** implemented, not verified in this environment · **P** planned, not implemented · **N** not exposed by provider / unsupported.
Source of truth for the UI: `apps/desktop/src/capabilities.ts`.

| Provider / channel | Measure | Actual model | Cost | Subscription | History | Destination | Stop | Hard budget |
|---|---|---|---|---|---|---|---|---|
| Claude Code (CLI) | F | F | F (Claude Code's own estimate) | N | N (from setup on) | P | U on Windows / T on Linux (managed launch only) | N |
| Anthropic API | P | P | U (catalog estimate) | N | P | P | P | P |
| claude.ai (Chrome) | U (visible model only) | U | N | N | N | N | P | N |
| OpenAI API | P | P | U | N | P | P | P | P |
| ChatGPT (Chrome) | U | U ("Auto" → actual unknown) | N | N | N | N | P | N |
| Gemini API | P | P | N (no prices loaded) | N | P | P | P | P |
| Gemini (Chrome) | U | U | N | N | N | N | P | N |
| xAI API | P | P | N | N | P | P | P | P |
| Grok (Chrome) | U | U | N | N | N | N | P | N |

Connection checks (no model call, no token charge): Anthropic `GET /v1/models`, OpenAI `GET /v1/models`, Gemini `GET v1beta/models`,
xAI `GET /v1/api-key`; admin scopes: Anthropic usage report, OpenAI `/v1/organization/costs`. Status: **U** (code + unit test of status
mapping; never run against live providers in this environment — no keys were provided).

Other:
- WSL, Docker: detection only (**U**); no control. No global shutdown of WSL/Docker is ever issued.
- Windows Job Object stop: compiled for Windows; Windows CI test `job_object_stops_child_and_grandchild_only` — see QA_REPORT for result.
  Known gap: a child that spawns descendants before `AssignProcessToJobObject` runs could leave them outside the job.
- Graceful stop on Windows (CTRL_BREAK) is best effort; GUI host may not share a console → bounded wait then forced job termination.
- Browser Stop: content script clicks the site's own Stop button in that tab only (**U**); closing a tab is not proof of cancellation.
- Stop ≠ billing stopped: UI and audit say "stopped locally; no provider confirmation".
- Price catalog ships **empty** (no unverified prices). Add dated entries manually; Claude Code rows use Claude Code's own cost estimate.
