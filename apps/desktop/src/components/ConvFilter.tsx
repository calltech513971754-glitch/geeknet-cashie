// The filter of the conversations list: several projects, tools, accounts and days together. Every active choice is a chip.
import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { biz, type BizProject, type ConvFilterOptions, type ConvQuery } from "../bizApi";
import { providerName } from "../i18n";
import { projectLabel, toolLabel } from "../projectSum";
import { BizDialog } from "./BizDialog";
import { Parts } from "./common";
import { PickList, ProjectPicker } from "./ProjectPicker";

export type ConvFilter = { projects: number[]; tools: string[]; accounts: string[]; from: string; to: string };
export const noFilter: ConvFilter = { projects: [], tools: [], accounts: [], from: "", to: "" };

export const filterQuery = (f: ConvFilter): Pick<ConvQuery, "project_ids" | "tools" | "accounts" | "from" | "to"> =>
  ({ project_ids: f.projects, tools: f.tools, accounts: f.accounts, from: f.from || null, to: f.to || null });

const day = (d: string) => d.split("-").reverse().join(".");
const toolText = (key: string) => {
  const [p, ...t] = key.split("|"), maker = providerName[p] ?? p;
  return toolLabel(t.join("|")) ?? (maker ? `${maker}, כלי לא ידוע` : "כלי לא ידוע");
};
const accountText = (a: string) => a || "חשבון לא ידוע";

/** One entry for every active choice: its text, and the filter without it. */
export function filterChips(f: ConvFilter, projects: BizProject[]): { id: string; text: string; without: ConvFilter }[] {
  const name = (id: number) => { const p = projects.find((x) => x.id === id); return id === 0 ? "ללא פרויקט" : p ? projectLabel(p) : `פרויקט ${id}`; };
  return [
    ...f.projects.map((p) => ({ id: `p${p}`, text: name(p), without: { ...f, projects: f.projects.filter((x) => x !== p) } })),
    ...f.tools.map((t) => ({ id: `t${t}`, text: toolText(t), without: { ...f, tools: f.tools.filter((x) => x !== t) } })),
    ...f.accounts.map((a) => ({ id: `a${a}`, text: accountText(a), without: { ...f, accounts: f.accounts.filter((x) => x !== a) } })),
    ...(f.from ? [{ id: "from", text: `מ־${day(f.from)}`, without: { ...f, from: "" } }] : []),
    ...(f.to ? [{ id: "to", text: `עד ${day(f.to)}`, without: { ...f, to: "" } }] : []),
  ];
}

export function FilterChips({ value, projects, onChange }: { value: ConvFilter; projects: BizProject[]; onChange: (f: ConvFilter) => void }) {
  const chips = filterChips(value, projects);
  if (!chips.length) return null;
  return (
    <div className="chips" role="group" aria-label="הסינון הפעיל">
      <span className="hint">מוצג רק:</span>
      {chips.map((c) => <button key={c.id} className="btn chip-x" aria-label={`הסרה מהסינון: ${c.text}`} title="הסרה מהסינון" onClick={() => onChange(c.without)}><span><Parts text={c.text} /></span><X size={14} aria-hidden /></button>)}
      <button className="btn quiet" onClick={() => onChange(noFilter)}>ניקוי הסינון</button>
    </div>
  );
}

/** Every choice works at once; the list behind the window shows the result. */
export function FilterDialog({ value, projects, total, onChange, onClose }: { value: ConvFilter; projects: BizProject[]; total: number | null; onChange: (f: ConvFilter) => void; onClose: () => void }) {
  const [options, setOptions] = useState<ConvFilterOptions | null>(null);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { biz.conversationFilters().then(setOptions).catch((e) => setErr(String(e))); }, []);
  const set = (part: Partial<ConvFilter>) => onChange({ ...value, ...part });
  const wrong = value.from && value.to && value.to < value.from;
  return (
    <BizDialog title="סינון השיחות" onClose={onClose}>
      <p className="hint" style={{ margin: 0 }}>בכל רשימה אפשר לסמן כמה אפשרויות. שיחה שייכת לפרויקט אם שויכה אליו ביד, או אם התיקייה שלה משויכת אליו.</p>
      <div className="filter-parts">
        <ProjectPicker projects={projects} value={value.projects} onChange={(v) => set({ projects: v })} none />
        <PickList title="כלים" nameOf={toolText} items={(options?.tools ?? []).map((t) => ({ key: t.key, label: toolText(t.key), note: t.conversations.toLocaleString("en-US") }))} value={value.tools} onChange={(v) => set({ tools: v })} empty={options ? "עוד אין שיחות" : "טוען…"} />
        <PickList title="חשבונות" nameOf={accountText} items={(options?.accounts ?? []).map((a) => ({ key: a.label ?? "", label: accountText(a.label ?? ""), note: a.conversations.toLocaleString("en-US") }))} value={value.accounts} onChange={(v) => set({ accounts: v })} search={(options?.accounts.length ?? 0) > 6 ? "חיפוש חשבון" : undefined} empty={options ? "עוד אין שיחות" : "טוען…"} />
        <fieldset className="pick">
          <legend>ימי פעילות</legend>
          <div className="filter-dates">
            <label>מתאריך <input type="date" value={value.from} max={value.to || undefined} onChange={(e) => set({ from: e.target.value })} /></label>
            <label>עד תאריך <input type="date" value={value.to} min={value.from || undefined} aria-invalid={wrong ? true : undefined} aria-describedby={wrong ? "filter-dates-err" : undefined} onChange={(e) => set({ to: e.target.value })} /></label>
          </div>
          {wrong && <p id="filter-dates-err" className="err" role="alert">התאריך האחרון מוקדם מהתאריך הראשון, ולכן אין תוצאות.</p>}
        </fieldset>
      </div>
      {err && <div className="err" role="alert">{err}</div>}
      <div className="actions">
        <button className="btn primary" onClick={onClose}>{total == null ? "סגירה" : `הצגת השיחות (${total.toLocaleString("en-US")})`}</button>
        <button className="btn" disabled={!filterChips(value, projects).length} onClick={() => onChange(noFilter)}>ניקוי הסינון</button>
      </div>
    </BizDialog>
  );
}
