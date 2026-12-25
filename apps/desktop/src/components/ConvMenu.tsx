import { ExternalLink } from "lucide-react";
import { useEffect, useState, type MouseEvent } from "react";

/**
 * Right-click on a conversation name: a one-item menu "פתח שיחה מקורית" (same as double-click).
 * Closes on any click, scroll or Escape.
 */
export function useConvMenu() {
  const [at, setAt] = useState<{ x: number; y: number; open: () => void } | null>(null);
  useEffect(() => {
    if (!at) return;
    const close = () => setAt(null);
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") close(); };
    window.addEventListener("click", close);
    window.addEventListener("scroll", close, true);
    window.addEventListener("keydown", esc);
    return () => { window.removeEventListener("click", close); window.removeEventListener("scroll", close, true); window.removeEventListener("keydown", esc); };
  }, [at]);
  const onContextMenu = (open: () => void) => (e: MouseEvent) => { e.preventDefault(); e.stopPropagation(); setAt({ x: e.clientX, y: e.clientY, open }); };
  const node = at ? (
    <div className="ctx-menu" role="menu" style={{ left: Math.min(at.x, window.innerWidth - 200), top: Math.min(at.y, window.innerHeight - 50) }}>
      <button role="menuitem" className="btn" autoFocus onClick={(e) => { e.stopPropagation(); setAt(null); at.open(); }}><ExternalLink size={14} aria-hidden /> פתח שיחה מקורית</button>
    </div>
  ) : null;
  return { onContextMenu, node };
}
