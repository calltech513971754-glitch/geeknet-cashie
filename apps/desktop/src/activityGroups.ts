// Folds the activity rows of one session (same provider + session id) into one group, so a
// conversation with several requests shows as one line that opens to its requests.
// Rows without a session id are never merged (no guessing by name, time or account).
import type { RequestRow } from "./types";

export interface ActivityGroup {
  key: string;
  rows: RequestRow[]; // newest first, as the backend sends them
}

export function groupBySession(rows: RequestRow[]): ActivityGroup[] {
  const out: ActivityGroup[] = [];
  const at = new Map<string, ActivityGroup>();
  for (const r of rows) {
    const key = r.session_id ? `${r.provider ?? ""}|${r.session_id}` : `req|${r.id}`;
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
