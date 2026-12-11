# ADR 0002 — Observations vs canonical requests vs billing; cost provenance
Status: accepted (2026-12-11)

- Every source writes observations; replays are ignored by `(source, source_event_id)`.
- Observations join a canonical request only by provider request id (or explicit correlation id). No fuzzy matching.
- Usage across observations of one request = field-wise max (handles cumulative streaming frames and multi-source reports).
- Cost priority: earlier source-reported cost (e.g. Claude Code `cost_usd`, itself an estimate) > dated catalog estimate > unknown.
  `reported_billing` is reserved for provider billing data, kept in `billing_records` and compared, never summed with requests.
- Claude Code metrics (cumulative counters) are not summed into totals; events are the per-request source. A `CumulativeTracker`
  exists for future counter sources (handles resets and replays).
