// A list to mark one or several things in, with a search inside. Used for projects, tools and accounts.
import { useState, type ReactNode } from "react";
import type { BizProject } from "../bizApi";
import { projectLabel } from "../projectSum";
import { Parts } from "./common";

/** `parts`: the label is several names, "client · project" */
export type Pick<K> = { key: K; label: string; note?: ReactNode; parts?: boolean };

/** Marked entries that are not on offer (now) still show, named by `nameOf`, so that they can be taken off. */
export function PickList<K extends string | number>({ title, items, value, onChange, search, empty, nameOf = String }: { title: string; items: Pick<K>[]; value: K[]; onChange: (v: K[]) => void; search?: string; empty: string; nameOf?: (k: K) => string }) {
  const [q, setQ] = useState("");
  const n = q.trim().toLowerCase();
  const all = [...value.filter((v) => !items.some((i) => i.key === v)).map((v): Pick<K> => ({ key: v, label: nameOf(v) })), ...items];
  const shown = all.filter((i) => !n || i.label.toLowerCase().includes(n));
  return (
    <fieldset className="pick">
      <legend>{title}{value.length > 0 ? ` (${value.length})` : ""}</legend>
      {search && <input type="search" aria-label={search} placeholder={search} value={q} onChange={(e) => setQ(e.target.value)} />}
      <div className="pick-list">
        {shown.length === 0 && <p className="hint" role="status">{all.length ? "לא נמצאה התאמה" : empty}</p>}
        {shown.map((i) => (
          <label key={i.key}>
            <input type="checkbox" checked={value.includes(i.key)} onChange={(e) => onChange(e.target.checked ? [...value, i.key] : value.filter((v) => v !== i.key))} />
            {i.parts ? <span><Parts text={i.label} /></span> : <span dir="auto">{i.label}</span>}
            {i.note != null && <span className="hint count">{i.note}</span>}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

/** `none` = also offer "belongs to no project" (id 0). */
export function ProjectPicker({ projects, value, onChange, none = false }: { projects: BizProject[]; value: number[]; onChange: (ids: number[]) => void; none?: boolean }) {
  const items = [...(none ? [{ key: 0, label: "ללא פרויקט" }] : []), ...projects.map((p) => ({ key: p.id, label: projectLabel(p), parts: true }))];
  return <PickList title="פרויקטים" nameOf={(id) => `פרויקט ${id}`} items={items} value={value} onChange={onChange} search="חיפוש פרויקט או לקוח" empty="עוד אין פרויקטים. מוסיפים אותם במסך לקוחות ופרויקטים." />;
}
