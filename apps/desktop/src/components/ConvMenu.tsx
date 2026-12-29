import { ExternalLink, type LucideIcon } from "lucide-react";
import { useEffect, useRef, useState, type MouseEvent } from "react";

export type ConvMenuItem = { label: string; icon: LucideIcon; run: () => void };

/**
 * Right-click on a conversation name: "פתיחת השיחה המקורית" (same as double-click), and what the screen adds to it.
 * Closes on any click, scroll or Escape.
 */
export function useConvMenu() {
  const back = useRef<Element | null>(null);
  const [at, setAt] = useState<{ x: number; y: number; open: () => void; more: ConvMenuItem[] } | null>(null);
  useEffect(() => {
    if (!at) return;
    const close = () => setAt(null);
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") { e.preventDefault(); close(); if (back.current instanceof HTMLElement) back.current.focus(); } };
    window.addEventListener("click", close);
    window.addEventListener("scroll", close, true);
    window.addEventListener("keydown", esc, true);
    return () => { window.removeEventListener("click", close); window.removeEventListener("scroll", close, true); window.removeEventListener("keydown", esc, true); };
  }, [at]);
  const onContextMenu = (open: () => void, more: ConvMenuItem[] = []) => (e: MouseEvent) => { e.preventDefault(); e.stopPropagation(); back.current = document.activeElement; setAt({ x: e.clientX, y: e.clientY, open, more }); };
  const node = at ? (
    <div className="ctx-menu" role="menu" style={{ left: Math.min(at.x, window.innerWidth - 200), top: Math.min(at.y, window.innerHeight - 50 - at.more.length * 40) }}
      onKeyDown={(e) => {
        if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        e.preventDefault();
        const all = [...e.currentTarget.querySelectorAll("button")], i = all.indexOf(document.activeElement as HTMLButtonElement);
        all[(i + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length].focus();
      }}>
      <button role="menuitem" className="btn" autoFocus onClick={(e) => { e.stopPropagation(); setAt(null); at.open(); }}><ExternalLink size={14} aria-hidden /> פתיחת השיחה המקורית</button>
      {at.more.map((m) => <button key={m.label} role="menuitem" className="btn" onClick={(e) => { e.stopPropagation(); setAt(null); m.run(); }}><m.icon size={14} aria-hidden /> {m.label}</button>)}
    </div>
  ) : null;
  return { onContextMenu, node };
}
