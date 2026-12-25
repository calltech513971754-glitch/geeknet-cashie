import { ArrowLeftRight } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

/** Saved layout of a two-column split: share of the first (start-side) column and whether the panes are swapped. */
export interface SplitLayout { ratio: number; swapped: boolean }

export const SPLIT_MIN = 0.2;
export const SPLIT_MAX = 0.8;
const STEP = 0.05;

export function clampRatio(r: number): number {
  if (!Number.isFinite(r)) return 0.5;
  return Math.min(SPLIT_MAX, Math.max(SPLIT_MIN, r));
}

export function loadSplit(key: string, fallback: SplitLayout): SplitLayout {
  try {
    const raw = JSON.parse(localStorage.getItem(key) ?? "null") as Partial<SplitLayout> | null;
    if (!raw) return fallback;
    return { ratio: clampRatio(Number(raw.ratio ?? fallback.ratio)), swapped: raw.swapped === true };
  } catch {
    return fallback;
  }
}

/**
 * Two panes side by side with a divider the user can drag (or move with the arrow keys) to make
 * one wider and the other narrower, and a button on the divider that swaps their sides.
 * Double-click on the divider restores the default split. The layout is kept in localStorage.
 */
export function SplitPane({ storageKey, defaultRatio, first, second, className, labels, minPx = 380 }: {
  storageKey: string;
  /** Narrowest a column may get, in px (each column's content is laid out for at least this). */
  minPx?: number;
  defaultRatio: number;
  first: ReactNode;
  second: ReactNode;
  className?: string;
  labels: { divider: string; swap: string };
}) {
  const fallback = { ratio: clampRatio(defaultRatio), swapped: false };
  const [layout, setLayout] = useState<SplitLayout>(() => loadSplit(storageKey, fallback));
  const [dragging, setDragging] = useState(false);
  const root = useRef<HTMLDivElement>(null);

  useEffect(() => { localStorage.setItem(storageKey, JSON.stringify(layout)); }, [storageKey, layout]);

  const setRatio = useCallback((r: number) => setLayout((l) => ({ ...l, ratio: clampRatio(r) })), []);

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("button")) return;
    const el = root.current;
    if (!el) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    setDragging(true);
  };
  const onPointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging || !root.current) return;
    const rect = root.current.getBoundingClientRect();
    if (rect.width <= 0) return;
    const rtl = getComputedStyle(root.current).direction === "rtl";
    // The first column sits on the start side: the right in RTL, the left in LTR.
    const startW = rtl ? rect.right - e.clientX : e.clientX - rect.left;
    // Keep both columns at least minPx wide (or as close as the window allows).
    const lo = Math.min(0.5, minPx / rect.width);
    setRatio(Math.min(1 - lo, Math.max(lo, startW / rect.width)));
  };
  const endDrag = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    (e.currentTarget as HTMLElement).releasePointerCapture?.(e.pointerId);
    setDragging(false);
  };
  const onKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).closest("button")) return;
    const rtl = root.current ? getComputedStyle(root.current).direction === "rtl" : false;
    // Arrow toward the far side widens the first (start-side) column.
    const grow = rtl ? "ArrowLeft" : "ArrowRight";
    const shrink = rtl ? "ArrowRight" : "ArrowLeft";
    if (e.key === grow) { e.preventDefault(); setRatio(layout.ratio + STEP); }
    else if (e.key === shrink) { e.preventDefault(); setRatio(layout.ratio - STEP); }
    else if (e.key === "Home") { e.preventDefault(); setRatio(SPLIT_MIN); }
    else if (e.key === "End") { e.preventDefault(); setRatio(SPLIT_MAX); }
  };

  // Keyed panes: swapping moves the DOM nodes instead of remounting them (keeps their measured size).
  const paneA = <div key="first" className="split-pane">{first}</div>;
  const paneB = <div key="second" className="split-pane">{second}</div>;
  const [a, b] = layout.swapped ? [paneB, paneA] : [paneA, paneB];
  const pct = Math.round(layout.ratio * 100);
  return (
    <div
      ref={root}
      className={`split ${dragging ? "dragging" : ""} ${className ?? ""}`}
      style={{ gridTemplateColumns: `minmax(min(${minPx}px, 45%), ${layout.ratio * 100}fr) 16px minmax(min(${minPx}px, 45%), ${(1 - layout.ratio) * 100}fr)` }}
    >
      {a}
      <div
        key="divider"
        className="split-divider"
        role="separator"
        aria-orientation="vertical"
        aria-label={labels.divider}
        aria-valuemin={SPLIT_MIN * 100}
        aria-valuemax={SPLIT_MAX * 100}
        aria-valuenow={pct}
        tabIndex={0}
        title={labels.divider}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onDoubleClick={() => setRatio(fallback.ratio)}
        onKeyDown={onKeyDown}
        data-testid="split-divider"
      >
        <span className="split-grip" aria-hidden />
        <button type="button" className="split-swap" title={labels.swap} aria-label={labels.swap}
          onClick={() => setLayout((l) => ({ ...l, swapped: !l.swapped, ratio: clampRatio(1 - l.ratio) }))}>
          <ArrowLeftRight size={11} />
        </button>
      </div>
      {b}
    </div>
  );
}
