// Weekly history: daily points (Asia/Jerusalem days) folded into weeks that start on Sunday.
// Unknown stays unknown: a week where every active day lacks a value keeps null, and a week
// that mixes known and unknown days is marked partial (the missing requests are still counted).
import type { DayPoint } from "./bizApi";

/** Sunday of the week that holds `day` ("YYYY-MM-DD", calendar date, no time zone shift). */
export function weekStart(day: string): string {
  const [y, m, d] = day.split("-").map(Number);
  const t = new Date(Date.UTC(y, m - 1, d));
  t.setUTCDate(t.getUTCDate() - t.getUTCDay());
  return t.toISOString().slice(0, 10);
}

/** First day (a Sunday) of a range of `weeks` whole weeks ending with the week of `today`. */
export function weeksFrom(today: string, weeks: number): string {
  const s = weekStart(today);
  const [y, m, d] = s.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d - 7 * (Math.max(1, weeks) - 1))).toISOString().slice(0, 10);
}

const addN = (a: number | null, b: number | null) => (a == null ? b : b == null ? a : a + b);
const addS = (a: string | null, b: string | null) => (a == null ? b : b == null ? a : String(Number((Number(a) + Number(b)).toFixed(6))));

function fold(acc: DayPoint, d: DayPoint): DayPoint {
  return {
    day: acc.day,
    requests: acc.requests + d.requests,
    has_activity: acc.has_activity || d.has_activity,
    partial: acc.partial || d.partial,
    input_tokens: addN(acc.input_tokens, d.input_tokens),
    output_tokens: addN(acc.output_tokens, d.output_tokens),
    cache_read_tokens: addN(acc.cache_read_tokens, d.cache_read_tokens),
    cache_write_tokens: addN(acc.cache_write_tokens, d.cache_write_tokens),
    reasoning_tokens: addN(acc.reasoning_tokens, d.reasoning_tokens),
    requests_without_tokens: acc.requests_without_tokens + d.requests_without_tokens,
    cost_usd: addS(acc.cost_usd, d.cost_usd),
    requests_without_cost: acc.requests_without_cost + d.requests_without_cost,
    cost_ils: addS(acc.cost_ils, d.cost_ils),
    requests_without_rate: acc.requests_without_rate + d.requests_without_rate,
    human_minutes_approved: acc.human_minutes_approved + d.human_minutes_approved,
    human_minutes_pending: acc.human_minutes_pending + d.human_minutes_pending,
    ai_cumulative_secs: addN(acc.ai_cumulative_secs, d.ai_cumulative_secs),
    ai_wall_secs: addN(acc.ai_wall_secs, d.ai_wall_secs),
    requests_without_duration: acc.requests_without_duration + d.requests_without_duration,
  };
}

/** One point per week (oldest first, like the daily series); `day` is the week's Sunday. */
export function weeklyPoints(days: DayPoint[]): DayPoint[] {
  const out: DayPoint[] = [];
  for (const d of [...days].sort((a, b) => a.day.localeCompare(b.day))) {
    const w = weekStart(d.day);
    const last = out[out.length - 1];
    if (last && last.day === w) out[out.length - 1] = fold(last, d);
    else out.push({ ...d, day: w });
  }
  return out;
}

/** "14.12–20.12" for the week that starts on `sunday`. */
export function weekLabel(sunday: string): string {
  const [y, m, d] = sunday.split("-").map(Number);
  const e = new Date(Date.UTC(y, m - 1, d + 6));
  return `${d}.${m}–${e.getUTCDate()}.${e.getUTCMonth() + 1}`;
}
