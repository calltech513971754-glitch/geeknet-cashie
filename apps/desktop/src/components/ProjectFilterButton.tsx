// "Show me only this project, or several": a small button for a table that is not the conversations list.
import { ListFilter, X } from "lucide-react";
import { useEffect, useState } from "react";
import { biz, type BizProject } from "../bizApi";
import { projectLabel } from "../projectSum";
import { BizDialog } from "./BizDialog";
import { ProjectPicker } from "./ProjectPicker";

export type PickedProject = { id: number; name: string };
const KEY = "homeProjects";
/** Kept while the app is open, and not after it: live activity must not stay hidden without anyone remembering why. */
export function loadPicked(): PickedProject[] {
  try {
    const v: unknown = JSON.parse(sessionStorage.getItem(KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is PickedProject => Number.isInteger(x?.id) && typeof x?.name === "string").slice(0, 100) : [];
  } catch { return []; }
}
export const savePicked = (v: PickedProject[]) => { try { sessionStorage.setItem(KEY, JSON.stringify(v)); } catch { /* no storage: only for this screen */ } };

/** There is little room beside the title: the project, and its client in the title of the button. */
const shortName = (n: string) => n.slice(n.indexOf(" · ") < 0 ? 0 : n.indexOf(" · ") + 3);

export function ProjectFilterButton({ value, onChange }: { value: PickedProject[]; onChange: (v: PickedProject[]) => void }) {
  const [open, setOpen] = useState(false);
  const [projects, setProjects] = useState<BizProject[]>([]);
  const [err, setErr] = useState<string | null>(null);
  useEffect(() => { if (open) biz.overview().then((o) => { setProjects(o.projects); setErr(null); }).catch((e) => setErr(String(e))); }, [open]);
  const pick = (ids: number[]) => onChange(ids.slice(0, 100).map((id) => { const p = projects.find((x) => x.id === id); return p ? { id, name: projectLabel(p) } : value.find((x) => x.id === id) ?? { id, name: `פרויקט ${id}` }; }));
  const names = value.map((x) => x.name).join(", ");
  return (
    <span className="home-filter">
      {value.length > 0 && <button className="btn chip-x" aria-label={`ביטול הסינון: ${names}`} title={`מוצג רק: ${names}. לחיצה מבטלת את הסינון`} onClick={() => onChange([])}><bdi>{value.length === 1 ? shortName(names) : `${value.length} פרויקטים`}</bdi><X size={14} aria-hidden /></button>}
      <button className="btn icon-only" aria-haspopup="dialog" aria-label="סינון הפעילות לפי פרויקט" title="סינון הפעילות לפי פרויקט" onClick={() => setOpen(true)}><ListFilter size={15} aria-hidden /></button>
      {open && (
        <BizDialog title="פעילות של פרויקטים" onClose={() => setOpen(false)}>
          <ProjectPicker projects={projects} value={value.map((x) => x.id)} onChange={pick} />
          <p className="hint" style={{ margin: 0 }}>הסינון חל על טבלת הפעילות בלבד, ונשאר עד שמבטלים אותו או סוגרים את האפליקציה.</p>
          {err && <div className="err" role="alert">{err}</div>}
          <div className="actions"><button className="btn primary" onClick={() => setOpen(false)}>הצגת הפעילות</button><button className="btn" disabled={!value.length} onClick={() => onChange([])}>ניקוי הסינון</button></div>
        </BizDialog>
      )}
    </span>
  );
}
