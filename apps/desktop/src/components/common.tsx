import { Aperture, Asterisk, Info, Sparkle, X as XIcon } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { useT, type Key } from "../i18n";

// Neutral provider glyphs (not the providers' trademarks).
export function ProviderGlyph({ p, size = 20 }: { p: string; size?: number }) {
  const s = { width: size, height: size };
  switch (p) {
    case "anthropic": return <Asterisk style={s} color="#d97757" aria-hidden />;
    case "openai": return <Aperture style={s} color="currentColor" aria-hidden />;
    case "google": return <Sparkle style={s} color="#4f8df5" fill="#9ec1ff" aria-hidden />;
    case "xai": return <XIcon style={s} color="currentColor" aria-hidden />;
    default: return null;
  }
}

export function StateBadge({ state }: { state: string }) {
  const t = useT();
  const cls = state === "running" ? "ok" : state === "partial" || state === "stop_requested" || state === "unknown" ? "warn" : state === "failed" ? "bad" : "muted";
  const key = `state_${state}` as Key;
  return <span className={`badge ${cls}`}>{t(key) ?? state}</span>;
}

const accStatus: Record<string, [string, string]> = {
  connected: ["ok", "מחובר (אומת)"],
  unverified: ["warn", "לא אומת"],
  disconnected: ["bad", "מנותק"],
  missing_permission: ["bad", "חסרה הרשאה"],
  delayed: ["warn", "נתונים מתעכבים"],
  reauth_required: ["bad", "נדרשת התחברות מחדש"],
  error: ["bad", "שגיאה"],
};

export function AccountStatus({ status }: { status: string }) {
  const [c, l] = accStatus[status] ?? ["muted", status];
  return <span className={`badge ${c}`}>{l}</span>;
}

export function Certainty({ kind }: { kind: "reported" | "estimated" | "partial" | "unknown" | "unsupported" }) {
  const t = useT();
  const cls = kind === "reported" ? "ok" : kind === "estimated" || kind === "partial" ? "warn" : "muted";
  return <span className={`badge nodot ${cls}`} style={{ fontSize: 11, padding: "1px 7px" }}>{t(kind)}</span>;
}

export function Card({ title, extra, children, className = "" }: { title?: ReactNode; extra?: ReactNode; children: ReactNode; className?: string }) {
  return (
    <section className={`card ${className}`}>
      {(title || extra) && (
        <div className="row space" style={{ marginBottom: 8 }}>
          {title && <h3 style={{ margin: 0 }}>{title}</h3>}
          {extra}
        </div>
      )}
      {children}
    </section>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="hint" style={{ padding: 16, textAlign: "center" }}>{children}</div>;
}

/** Shown until the first answer arrives, so an empty table is never mistaken for "no data". */
export function Loading() {
  return <div className="hint" role="status" style={{ padding: 16, textAlign: "center" }}>טוען נתונים…</div>;
}

/** Long explanations open in a dialog, so every screen fits the minimum window (1024x680) without scrolling.
 *  Portal: .card has backdrop-filter, which would trap a fixed-position dialog inside the card. */
export function More({ title, children, iconOnly = false, label, className = "" }: { title: string; children: ReactNode; iconOnly?: boolean; label?: ReactNode; className?: string }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [open]);
  return (
    <>
      <button className={`btn ${iconOnly ? "icon-only" : ""} ${className}`} onClick={() => setOpen(true)} aria-label={label ? undefined : `מידע נוסף: ${title}`} title="מידע נוסף">{label ?? <><Info size={15} aria-hidden />{iconOnly ? null : " מידע נוסף"}</>}</button>
      {open && createPortal(
        <div className="drawer-bg" onClick={() => setOpen(false)}>
          <div className="card drawer more-dialog" role="dialog" aria-modal="true" aria-label={title} onClick={(e) => e.stopPropagation()}>
            <h3>{title}</h3>
            {children}
            <button className="btn primary" autoFocus onClick={() => setOpen(false)}>הבנתי</button>
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}

/** Inner size of an element, kept up to date. null = not measured (tests): callers then show everything. */
export function useSize<T extends HTMLElement>(): [RefObject<T | null>, { w: number; h: number } | null] {
  const ref = useRef<T | null>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const read = () => setSize((s) => (s && s.w === el.clientWidth && s.h === el.clientHeight ? s : { w: el.clientWidth, h: el.clientHeight }));
    read();
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, size];
}

/** Pages instead of a scrollbar. Hidden when everything fits. */
export function Pager({ page, pages, label, onPage }: { page: number; pages: number; label: string; onPage: (p: number) => void }) {
  if (pages <= 1) return null;
  return (
    <div className="pager" role="group" aria-label={label}>
      <button className="btn" disabled={page <= 0} onClick={() => onPage(page - 1)}>הקודם</button>
      <span className="hint">{label}</span>
      <button className="btn" disabled={page >= pages - 1} onClick={() => onPage(page + 1)}>הבא</button>
    </div>
  );
}

/** A list that shows as many rows as fit in its box, with pages for the rest. Unmeasured (tests): everything. */
export function usePaged<T>(items: T[], rowH: number, reserve = 34, colW = 0) {
  const [ref, size] = useSize<HTMLDivElement>();
  const cols = size && colW ? Math.max(1, Math.floor((size.w + 8) / (colW + 8))) : 1;
  const per = size ? Math.max(1, Math.floor((size.h - reserve) / rowH)) * cols : Math.max(1, items.length);
  const pages = Math.max(1, Math.ceil(items.length / per));
  const [page, setPage] = useState(0);
  const p = Math.min(page, pages - 1);
  return { ref, slice: items.slice(p * per, p * per + per), page: p, pages, setPage, per };
}

export function SubTabs<K extends string>({ tabs, value, onChange, label }: { tabs: [K, string][]; value: K; onChange: (k: K) => void; label: string }) {
  return (
    <div className="sub-tabs" role="tablist" aria-label={label}>
      {tabs.map(([k, l]) => (
        <button key={k} role="tab" aria-selected={value === k} className={`seg-btn ${value === k ? "active" : ""}`} onClick={() => onChange(k)}>{l}</button>
      ))}
    </div>
  );
}

/** Text that may be English inside Hebrew (emails, paths, ids, numbers): isolated so it reads correctly. */
export function Bidi({ children }: { children: ReactNode }) {
  return <bdi className="ltr">{children}</bdi>;
}
