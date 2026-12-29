// The menu of the bars: opens by click, by keyboard and by right click. Always inside the window; arrows move in it,
// Esc, Tab or a click outside closes it, and the focus goes back to what opened it.
import { Check, type LucideIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";

/** on: null = an action, true/false = a choice that is on or off. */
export type MenuItem = { id: string; label: string; icon: LucideIcon; on?: boolean; off?: boolean; run: () => void };

export function PopMenu({ label, at, back, items, onClose }: { label: string; at: { x: number; y: number }; back: HTMLElement | null; items: MenuItem[]; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const close = (focus: boolean) => { onClose(); if (focus) back?.focus(); };
  useLayoutEffect(() => {
    const el = box.current!, r = el.getBoundingClientRect();
    el.style.left = `${Math.max(8, Math.min(at.x, window.innerWidth - r.width - 8))}px`;
    el.style.top = `${Math.max(8, at.y - r.height - 8 > 8 ? at.y - r.height - 8 : Math.min(at.y + 8, window.innerHeight - r.height - 8))}px`;
    el.querySelector<HTMLElement>("button:not(:disabled)")?.focus();
  }, [at]);
  useEffect(() => {
    const out = (e: PointerEvent) => { if (!box.current?.contains(e.target as Node)) onClose(); };
    window.addEventListener("pointerdown", out, true);
    window.addEventListener("resize", onClose);
    return () => { window.removeEventListener("pointerdown", out, true); window.removeEventListener("resize", onClose); };
  }, [onClose]);
  const key = (e: KeyboardEvent) => {
    const all = [...box.current!.querySelectorAll<HTMLElement>("button:not(:disabled)")], i = all.indexOf(document.activeElement as HTMLElement);
    const to = ({ ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: all.length - 1 } as Record<string, number>)[e.key];
    if (to !== undefined) { e.preventDefault(); all[(to + all.length) % all.length].focus(); }
    else if (e.key === "Escape" || e.key === "Tab") { e.preventDefault(); e.stopPropagation(); close(true); }
  };
  return createPortal(
    <div ref={box} className="pop-menu" role="menu" aria-label={label} onKeyDown={key} onContextMenu={(e) => e.preventDefault()}>
      {items.map((m) => (
        <button key={m.id} type="button" role={m.on == null ? "menuitem" : "menuitemcheckbox"} aria-checked={m.on} disabled={m.off} onClick={() => { close(true); m.run(); }}>
          <m.icon size={18} aria-hidden /> <span>{m.label}</span> {m.on && <Check size={16} aria-hidden />}
        </button>
      ))}
    </div>,
    document.body,
  );
}
