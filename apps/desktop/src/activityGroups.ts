// Folds the activity rows of one session (same provider + session id) into one group, so a
// conversation with several requests shows as one line that opens to its requests.
// Rows without a session id are never merged automatically (no guessing by name, time or account);
// the user can merge conversations by hand (group_key from the backend).
import type { RequestRow } from "./types";

export interface ActivityGroup {
  key: string;
  rows: RequestRow[]; // newest first, as the backend sends them
}

/** The row's own conversation key, as the backend names it: session id, else "req:<request id>". */
export const convKey = (r: RequestRow) => r.session_id ?? `req:${r.id}`;

export function groupBySession(rows: RequestRow[]): ActivityGroup[] {
  const out: ActivityGroup[] = [];
  const at = new Map<string, ActivityGroup>();
  for (const r of rows) {
    const key = `${r.provider ?? ""}|${r.group_key ?? convKey(r)}`;
    const g = at.get(key);
    if (g) g.rows.push(r);
    else {
      const n = { key, rows: [r] };
      at.set(key, n);
      out.push(n);
    }
  }
  return out;
}

/** The row that names the group: the conversation others were merged into, else the newest. */
export function headRow(g: ActivityGroup): RequestRow {
  const target = g.rows[0].group_key;
  return g.rows.find((r) => convKey(r) === target) ?? g.rows[0];
}

/** Input + output of one row; null when either side is unknown. */
export function rowTokens(r: RequestRow): number | null {
  return r.usage.input_total != null && r.usage.output_total != null ? r.usage.input_total + r.usage.output_total : null;
}

/** Sum of the known rows; null only when none is known. `partial` says some rows are unknown. */
export function groupTokens(g: ActivityGroup): { total: number | null; partial: boolean } {
  let total: number | null = null;
  let partial = false;
  for (const r of g.rows) {
    const t = rowTokens(r);
    if (t == null) partial = true;
    else total = (total ?? 0) + t;
  }
  return { total, partial: partial && total != null };
}

/** "claude-fable-5-2 ×3, claude-haiku-5-5" in first-seen order; `short` keeps the most used one
 * and counts the rest ("claude-fable-5-2 ×3 +1"), for a narrow column. */
export function groupModels(g: ActivityGroup, label: (r: RequestRow) => string, short = false): string {
  const counts = new Map<string, number>();
  for (const r of g.rows) {
    const m = label(r);
    counts.set(m, (counts.get(m) ?? 0) + 1);
  }
  const list = [...counts];
  if (short && list.length > 1) {
    const [m, n] = list.reduce((a, b) => (b[1] > a[1] ? b : a));
    return `${n > 1 ? `${m} ×${n}` : m} +${list.length - 1}`;
  }
  return list.map(([m, n]) => (n > 1 ? `${m} ×${n}` : m)).join(", ");
}

/** What the app knows about a whole conversation, not only about its recently loaded requests. */
export interface ConvInfo { provider: string | null; source_session_id: string; requests: number; tokens_known: number | null; created_at: string }

export interface GroupTotals {
  requests: number;
  tokens: { total: number | null; partial: boolean };
  /** when the conversation started */
  start: string;
  /** false: only the loaded requests could be counted, older ones may exist */
  full: boolean;
}

/** Totals of a line. The home screen loads only the newest requests, so an older conversation is counted from its own
 *  record. `allLoaded` = every request there is was loaded. A merged line may hold conversations that are not loaded at
 *  all, so it is complete only then. */
export function groupTotals(g: ActivityGroup, convs: ConvInfo[], allLoaded: boolean): GroupTotals {
  const loaded: GroupTotals = { requests: g.rows.length, tokens: groupTokens(g), start: g.rows[g.rows.length - 1].first_seen_at, full: allLoaded };
  if (allLoaded) return loaded;
  const r = g.rows[0];
  if (!r.session_id) return { ...loaded, full: g.rows.length === 1 && (r.group_key ?? convKey(r)) === convKey(r) };
  const merged = g.rows.some((x) => convKey(x) !== convKey(r) || (x.group_key ?? convKey(x)) !== convKey(x));
  const c = merged ? undefined : convs.find((x) => x.source_session_id === r.session_id && (x.provider ?? "") === (r.provider ?? ""));
  // fewer than what is on screen: the record was read before the newest request arrived
  if (!c || c.requests < g.rows.length) return loaded;
  return { requests: c.requests, tokens: { total: c.tokens_known, partial: c.tokens_known != null && loaded.tokens.partial }, start: c.created_at, full: true };
}
