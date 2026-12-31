import { Aperture, Asterisk, Info, Sparkle, X as XIcon } from "lucide-react";
import { Fragment, useEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { createPortal } from "react-dom";
import { uiScale } from "../appearance";
import { useT, type Key } from "../i18n";

// Neutral provider glyphs (not the providers' trademarks).
export function ProviderGlyph({ p, size = 20 }: { p: string; size?: number }) {
  const s = { width: size, height: size };
  switch (p) {
    case "anthropic": return <Asterisk style={s} color="var(--p-claude)" aria-hidden />;
    case "openai": return <Aperture style={s} color="currentColor" aria-hidden />;
    case "google": return <Sparkle style={s} color="var(--p-gemini)" aria-hidden />;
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

const accStatus: Record<string, string> = { connected: "ok", unverified: "warn", disconnected: "bad", missing_permission: "bad", delayed: "warn", reauth_required: "bad", error: "bad" };

export function AccountStatus({ status }: { status: string }) {
  const t = useT();
  return <span className={`badge ${accStatus[status] ?? "muted"}`}>{t(`acc_${status}` as Key) ?? status}</span>;
}

export function Certainty({ kind }: { kind: "reported" | "estimated" | "partial" | "unknown" | "unsupported" }) {
  const t = useT();
  const cls = kind === "reported" ? "ok" : kind === "estimated" || kind === "partial" ? "warn" : "muted";
  return <span className={`badge nodot small ${cls}`}>{t(kind)}</span>;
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
  const t = useT();
  return <div className="hint" role="status" style={{ padding: 16, textAlign: "center" }}>{t("loading")}</div>;
}

// ---- dialogs ----
const focusable = "a[href],button:not(:disabled),input:not(:disabled):not([type=hidden]),select:not(:disabled),textarea:not(:disabled),summary,[tabindex]:not([tabindex='-1'])";
type Open = { node: HTMLElement; close: () => void; canClose: () => boolean };
/** Open dialogs, the last one on top. Only that one answers the keyboard. */
const stack: Open[] = [];

function onDialogKey(e: KeyboardEvent) {
  const top = stack[stack.length - 1];
  if (!top || e.defaultPrevented || e.isComposing) return;
  if (e.key === "Escape") {
    if (top.canClose()) { e.preventDefault(); top.close(); }
  } else if (e.key === "Tab") {
    const all = [...top.node.querySelectorAll<HTMLElement>(focusable)].filter((x) => !x.closest("[hidden]") && (x.checkVisibility?.() ?? true));
    const now = document.activeElement;
    const inside = top.node.contains(now) && now !== top.node;
    const first = all[0] ?? top.node, last = all[all.length - 1] ?? top.node;
    if (!inside || now === (e.shiftKey ? first : last)) { e.preventDefault(); (e.shiftKey ? last : first).focus(); }
  }
}

/** For every window that opens over the app. Put the returned ref on the element with role="dialog"; it may be mounted
 *  only while the window is open. Focus moves in (to the field with autoFocus, else to the window itself, so a key
 *  pressed while it comes up answers nothing), Tab stays inside, Esc calls `onClose`, and focus goes back to where it was.
 *  `onClose` null: the window waits for an answer and Esc does nothing. */
export function useDialog(onClose: (() => void) | null): RefObject<HTMLDivElement | null> {
  const close = useRef(onClose);
  useEffect(() => { close.current = onClose; });
  const [ref] = useState(() => {
    let entry: Open | null = null;
    return {
      opener: null as Element | null,
      get current() { return entry?.node as HTMLDivElement | null ?? null; },
      set current(node: HTMLDivElement | null) {
        if (entry) {
          const gone = entry;
          entry = null;
          stack.splice(stack.indexOf(gone), 1);
          if (!stack.length) window.removeEventListener("keydown", onDialogKey);
          const back = this.opener;
          // after the window left the page: return the focus, unless something else already took it
          queueMicrotask(() => {
            const now = document.activeElement, top = stack[stack.length - 1];
            if (now && now !== document.body && !gone.node.contains(now)) return;
            if (back instanceof HTMLElement && back.isConnected && (!top || top.node.contains(back))) back.focus();
          });
        }
        if (node) {
          entry = { node, close: () => close.current?.(), canClose: () => close.current != null };
          if (!stack.length) window.addEventListener("keydown", onDialogKey);
          stack.push(entry);
          if (!node.hasAttribute("tabindex")) node.tabIndex = -1;
          if (!node.contains(document.activeElement)) node.focus();
        }
      },
    };
  });
  // read before the window is drawn: a field with autoFocus takes the focus before the ref is set
  if (!ref.current && typeof document !== "undefined") ref.opener = document.activeElement;
  return ref;
}

/** Long explanations open in a dialog, so the screen itself stays short. `work`: the window has a main button of its own, so closing is not it. A portal: nothing around the button can cut the dialog. */
export function More({ title, children, iconOnly = false, label, className = "", work = false }: { title: string; children: ReactNode; iconOnly?: boolean; label?: ReactNode; className?: string; work?: boolean }) {
  const t = useT();
  const [open, setOpen] = useState(false);
  const box = useDialog(() => setOpen(false));
  return (
    <>
      <button className={`btn ${iconOnly ? "icon-only" : ""} ${className}`} aria-haspopup="dialog" onClick={() => setOpen(true)} aria-label={label ? undefined : `${t("more_info")}: ${title}`} title={label ? title : t("more_info")}>{label ?? <><Info size={16} aria-hidden />{iconOnly ? null : ` ${t("more_info")}`}</>}</button>
      {open && createPortal(
        <div className="drawer-bg" onClick={() => setOpen(false)}>
          <div ref={box} className="card drawer more-dialog" role="dialog" aria-modal="true" aria-label={title} onClick={(e) => e.stopPropagation()}>
            <h3>{title}</h3>
            {children}
            <button className={`btn ${work ? "" : "primary"}`} onClick={() => setOpen(false)}>{t(work ? "close" : "got_it")}</button>
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}

/** Inner size of an element in units of 100% display size, kept up to date: heights in rem in styles.css and the numbers
 *  that callers compare with stay equal at every display size. null = not measured (tests): callers then show everything. */
export function useSize<T extends HTMLElement>(): [RefObject<T | null>, { w: number; h: number } | null] {
  const ref = useRef<T | null>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const read = () => {
      const k = uiScale(), w = Math.floor(el.clientWidth / k), h = Math.floor(el.clientHeight / k);
      setSize((s) => (s && s.w === w && s.h === h ? s : { w, h }));
    };
    read();
    const ro = new ResizeObserver(read);
    ro.observe(el);
    window.addEventListener("appearance", read);
    return () => { ro.disconnect(); window.removeEventListener("appearance", read); };
  }, []);
  return [ref, size];
}

/** Pages instead of a scrollbar. Hidden when everything fits. */
export function Pager({ page, pages, label, onPage }: { page: number; pages: number; label: string; onPage: (p: number) => void }) {
  const t = useT();
  if (pages <= 1) return null;
  return (
    <div className="pager" role="group" aria-label={label}>
      <button className="btn" disabled={page <= 0} onClick={() => onPage(page - 1)}>{t("prev")}</button>
      <span className="hint">{label}</span>
      <button className="btn" disabled={page >= pages - 1} onClick={() => onPage(page + 1)}>{t("next")}</button>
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

/** "client · project": each name in its own direction, and the first one always first in the reading direction of the screen. */
export function Parts({ text }: { text: string }) {
  return <>{text.split(" · ").map((x, i) => <Fragment key={i}>{i > 0 && " · "}<bdi>{x}</bdi></Fragment>)}</>;
}

/** Text that may be English inside Hebrew (emails, paths, ids, numbers): isolated so it reads correctly. */
export function Bidi({ children }: { children: ReactNode }) {
  return <bdi className="ltr">{children}</bdi>;
}
