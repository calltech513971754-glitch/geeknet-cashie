// The project summary as plain data: names, the period, one value from two sums, and the table for copying and for CSV.
import { niceModel, agentName, tokens } from "./format";
import { providerName } from "./i18n";
import { todayLocal, type BizProject, type ConversationCost, type CostRow, type ProjectColumn, type ProjectCosts, type ProjectPart, type ProjectSort, type ProjectView } from "./bizApi";

export const UNKNOWN = "לא ידוע";
export const NONE = "אין";

const TOOL: Record<string, string> = { claude_code: "Claude Code", codex: "Codex", gemini_cli: "Gemini CLI" };
/** null = nobody knows which tool. */
export const toolLabel = (tool: string | null | undefined): string | null => (tool ? TOOL[tool] ?? agentName(tool) : null);
export const projectLabel = (p: Pick<BizProject, "client_name" | "name">) => `${p.client_name} · ${p.name}`;

export type Period = { kind: "month" | "last" | "all" | "custom"; from: string; to: string };
export const periodHe: Record<Period["kind"], string> = { all: "כל התקופה", month: "החודש", last: "החודש הקודם", custom: "תאריכים לבחירה" };

/** Local days, inclusive; null = without a limit on that side. `error` when the chosen days make no sense. */
export function periodDays(p: Period, today = todayLocal()): { from: string | null; to: string | null; error?: string } {
  if (p.kind === "all") return { from: null, to: null };
  if (p.kind === "month") return { from: `${today.slice(0, 7)}-01`, to: today };
  if (p.kind === "last") {
    const [y, m] = today.split("-").map(Number);
    const end = new Date(Date.UTC(y, m - 1, 0)).toISOString().slice(0, 10);
    return { from: `${end.slice(0, 7)}-01`, to: end };
  }
  if (p.from && p.to && p.to < p.from) return { from: null, to: null, error: "התאריך האחרון מוקדם מהתאריך הראשון" };
  return { from: p.from || null, to: p.to || null };
}
const dmy = (d: string) => d.split("-").reverse().map(Number).join(".");
export function periodText(p: Period, today = todayLocal()): string {
  const { from, to } = periodDays(p, today);
  if (!from && !to) return "כל התקופה";
  return from && to ? `${dmy(from)} עד ${dmy(to)}` : from ? `מ־${dmy(from)}` : `עד ${dmy(to!)}`;
}

export const partHe: Record<ProjectPart, string> = { tool: "לפי כלי", account: "לפי חשבון", model: "לפי מודל", month: "לפי חודש", task: "לפי משימה", conversation: "לפי שיחה" };
export const partOrder = Object.keys(partHe) as ProjectPart[];
export const columnHe: Record<ProjectColumn, string> = { requests: "בקשות", tokens: "טוקנים", api_usd: "API אמיתי", estimate_usd: "אומדן", value_usd: "שווי לפי מחירי API", api_ils: "API אמיתי בשקלים", estimate_ils: "אומדן בשקלים" };
export const columnOrder = Object.keys(columnHe) as ProjectColumn[];
export const sortHe: Record<ProjectSort, string> = { value: "שווי לפי מחירי API", tokens: "טוקנים", requests: "בקשות", name: "שם" };
export const choiceHe: Record<ConversationCost["choice"], string> = { auto: "אוטומטית", added: "נוספה ביד", removed: "הוצאה ביד" };

/** The columns to draw, in a fixed order. The one figure never stands without its two parts beside it. */
export const shownColumns = (v: ProjectView): ProjectColumn[] =>
  columnOrder.filter((c) => v.columns.includes(c) || ((c === "api_usd" || c === "estimate_usd") && v.columns.includes("value_usd")));

/** "שווי לפי מחירי API": the one figure for real API money and the estimate together. Only under this name, with both parts beside it. */
export function valueUsd(r: Pick<CostRow, "sum">): string | null {
  const { api_usd: a, estimate_usd: e } = r.sum;
  return a == null && e == null ? null : (Number(a ?? 0) + Number(e ?? 0)).toFixed(4);
}

export const partRows = (c: ProjectCosts, p: ProjectPart): CostRow[] =>
  ({ tool: c.by_tool, account: c.by_account, model: c.by_model, month: c.by_month, task: c.by_task, conversation: c.by_conversation })[p];

export function rowName(part: ProjectPart, r: CostRow): string {
  const maker = r.provider ? providerName[r.provider] ?? r.provider : null;
  switch (part) {
    case "tool": return toolLabel(r.label) ?? (maker ? `${maker}, כלי לא ידוע` : "כלי לא ידוע");
    case "account": return r.label ?? (maker ? `${maker}, חשבון לא ידוע` : "חשבון לא ידוע");
    case "model": return r.label ? niceModel(r.label) : maker ? `${maker}, מודל לא ידוע` : "מודל לא ידוע";
    case "month": {
      const [y, m] = (r.label ?? "").split("-").map(Number);
      return y && m ? new Date(y, m - 1, 1).toLocaleDateString("he-IL", { month: "long", year: "numeric" }) : UNKNOWN;
    }
    case "task": return r.label ?? "ללא משימה";
    case "conversation": return r.key ? r.label ?? UNKNOWN : "בקשות בלי שיחה";
  }
}

/** Months keep their order in time; what was taken out by hand stays last. */
export function sortRows<T extends CostRow>(part: ProjectPart, rows: T[], by: ProjectSort): T[] {
  if (part === "month") return rows;
  const out = (r: T) => Number((r as Partial<ConversationCost>).choice === "removed");
  const num = (r: T) => (by === "value" ? Number(valueUsd(r) ?? -1) : by === "tokens" ? r.sum.tokens ?? -1 : r.sum.requests);
  return [...rows].sort((a, b) => out(a) - out(b) || (by === "name" ? rowName(part, a).localeCompare(rowName(part, b), "he") : num(b) - num(a) || b.sum.requests - a.sum.requests));
}

/** What a cell says, as text. `plain` = for a spreadsheet: the bare number. An unknown is a word, never 0. */
export function cellText(r: CostRow, c: ProjectColumn, plain = false): string {
  const s = r.sum;
  if (c === "requests") return plain ? String(s.requests) : s.requests.toLocaleString("en-US");
  if (c === "tokens") return s.tokens == null ? (s.requests ? UNKNOWN : NONE) : plain ? String(s.tokens) : tokens(s.tokens);
  const missing = s.requests_without_cost > 0 ? UNKNOWN : NONE;
  const about = c === "api_usd" || c === "api_ils" || (c === "value_usd" && s.estimate_usd == null) ? "" : "≈";
  const usdOf = c === "api_usd" || c === "api_ils" ? s.api_usd : c === "value_usd" ? valueUsd(r) : s.estimate_usd;
  if (usdOf == null) return c === "api_usd" || c === "api_ils" ? NONE : missing;
  // a cost without shekels: a day without an exchange rate
  const v = c === "api_ils" ? r.api_ils : c === "estimate_ils" ? r.estimate_ils : usdOf;
  if (v == null) return UNKNOWN;
  if (plain) return v;
  const n = Number(v), two = n.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  if (c === "api_ils" || c === "estimate_ils") return `${about}${two} ₪`;
  return n > 0 && n < 0.01 ? "<$0.01" : `${about}$${two}`;
}

/** Everything that is shown, for the clipboard. Conversations that were taken out are not in the sum and not in the text. */
export function summaryText(names: string[], period: string, c: ProjectCosts, view: ProjectView, most = 50): string {
  const cols = shownColumns(view);
  const t = c.total;
  const out = [`סיכום ${names.length > 1 ? "פרויקטים" : "פרויקט"}: ${names.join(", ")}`, `תקופה: ${period}`];
  if (!t) return [...out, "אין פעילות בתקופה הזאת"].join("\n");
  out.push(`עלות API אמיתית: ${cellText(t, "api_usd")}`, `אומדן לשימוש במנוי: ${cellText(t, "estimate_usd")} (כלול במחיר המנוי, לא חיוב נוסף)`);
  if (t.sum.api_usd != null && t.sum.estimate_usd != null) out.push(`שווי לפי מחירי API: ${cellText(t, "value_usd")}, משני הסכומים למעלה`);
  out.push(`טוקנים: ${cellText(t, "tokens")}`, `בקשות: ${cellText(t, "requests")}`);
  if (t.sum.requests_without_cost) out.push(`בקשות בלי מחיר ידוע: ${t.sum.requests_without_cost.toLocaleString("en-US")}`);
  for (const p of partOrder.filter((x) => view.parts.includes(x))) {
    const rows = sortRows(p, partRows(c, p), view.sort).filter((r) => (r as Partial<ConversationCost>).choice !== "removed");
    if (!rows.length) continue;
    out.push("", partHe[p]);
    for (const r of rows.slice(0, most)) out.push(`• ${rowName(p, r)}${cols.length ? ": " : ""}${cols.map((k) => `${columnHe[k]} ${cellText(r, k)}`).join(", ")}`);
    if (rows.length > most) out.push(`ועוד ${rows.length - most}`);
  }
  return out.join("\n");
}

/** The same as one table for a spreadsheet: every row says which break-down it belongs to, so nothing is added twice by mistake. */
export function summaryTable(names: string[], period: string, c: ProjectCosts, view: ProjectView): { headers: string[]; rows: string[][] } {
  const cols = shownColumns(view);
  const unit = (k: ProjectColumn) => `${columnHe[k]}${k.endsWith("_usd") ? " ($)" : ""}`;
  const headers = ["פירוט", "שם", "יצרן", "כלי", "חשבון", "מצב", ...cols.map(unit)];
  const line = (part: string, name: string, r: CostRow, more = ["", "", ""]) => [part, name.slice(0, 1000), r.provider ? providerName[r.provider] ?? r.provider : "", ...more, ...cols.map((k) => cellText(r, k, true))];
  const rows = c.total ? [line("סך הכול", `${names.join(", ")} · ${period}`, c.total)] : [];
  for (const p of partOrder.filter((x) => view.parts.includes(x)))
    for (const r of sortRows(p, partRows(c, p), view.sort)) {
      const k = r as Partial<ConversationCost>;
      rows.push(line(partHe[p], rowName(p, r), r, p === "conversation" ? [toolLabel(k.tool) ?? UNKNOWN, accountOf(k), k.choice === "removed" ? "הוצאה ביד, לא בסכום" : choiceHe[k.choice ?? "auto"]] : undefined));
    }
  return { headers, rows };
}

export const accountOf = (k: Partial<ConversationCost>) => k.account ?? ((k.accounts ?? 0) > 1 ? `${k.accounts} חשבונות` : UNKNOWN);
