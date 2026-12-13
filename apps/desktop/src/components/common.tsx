import { Aperture, Asterisk, Info, Sparkle, X as XIcon } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useT, type Key } from "../i18n";

// Neutral provider glyphs (not the providers' trademarks).
export function ProviderGlyph({ p, size = 20 }: { p: string; size?: number }) {
  const s = { width: size, height: size };
  switch (p) {
    case "anthropic": return <Asterisk style={s} color="#d97757" aria-hidden />;
    case "openai": return <Aperture style={s} color="#111" aria-hidden />;
    case "google": return <Sparkle style={s} color="#4f8df5" fill="#9ec1ff" aria-hidden />;
    case "xai": return <XIcon style={s} color="#111" aria-hidden />;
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

/** Long explanations live behind a "more info" button, so pages fit the window without scrolling. */
export function More({ title, children }: { title: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [open]);
  return (
    <>
      <button className="btn" onClick={() => setOpen(true)} aria-label={`מידע נוסף: ${title}`}><Info size={15} aria-hidden /> מידע נוסף</button>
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
