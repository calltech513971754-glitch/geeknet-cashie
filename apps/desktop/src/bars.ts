// Where the two bars stand and what they hold. Kept on this computer (localStorage "bars").
import { useSyncExternalStore } from "react";
import { railPages, type RailPage } from "./screens";

export type Edge = "bottom" | "top" | "left" | "right";
export type Place = Edge | "free";
/** pos: where along the edge (0..1). x, y: the middle of a floating bar inside the work area (0..1). size: percent. */
export type DockPrefs = { at: Place; pos: number; x: number; y: number; size: number; auto: boolean; lock: boolean };
export type RailPrefs = { side: "start" | "end"; order: RailPage[]; off: RailPage[] };
export type Bars = { dock: DockPrefs; rail: RailPrefs };

export const SIZE_MIN = 60, SIZE_MAX = 160, SNAP = 70, GAP = 14;
export const defaultDock: DockPrefs = { at: "bottom", pos: 0.5, x: 0.5, y: 0.7, size: 100, auto: false, lock: false };
export const defaultRail: RailPrefs = { side: "start", order: [...railPages], off: [] };
const KEY = "bars";

const part01 = (v: number) => Math.min(1, Math.max(0, v));
const num = (v: unknown, d: number) => (typeof v === "number" && Number.isFinite(v) ? part01(v) : d);
export const clampSize = (v: number) => (Number.isFinite(v) ? Math.min(SIZE_MAX, Math.max(SIZE_MIN, Math.round(v))) : 100);

/** The saved order with what this version has: a removed screen is dropped, a new one enters after the screen it follows by default. */
export function fullOrder(saved: unknown): RailPage[] {
  const known = (Array.isArray(saved) ? saved : []).filter((p, i, a): p is RailPage => railPages.includes(p) && a.indexOf(p) === i);
  railPages.forEach((p, i) => { if (!known.includes(p)) known.splice(i === 0 ? 0 : known.indexOf(railPages[i - 1]) + 1, 0, p); });
  return known;
}

export function loadBars(): Bars {
  let r: { dock?: Partial<DockPrefs>; rail?: Partial<RailPrefs> } = {};
  try { r = JSON.parse(localStorage.getItem(KEY) ?? "{}") ?? {}; } catch { /* the first places */ }
  const d = r.dock ?? {}, l = r.rail ?? {};
  return {
    dock: {
      at: (["bottom", "top", "left", "right", "free"] as const).find((p) => p === d.at) ?? defaultDock.at,
      pos: num(d.pos, defaultDock.pos), x: num(d.x, defaultDock.x), y: num(d.y, defaultDock.y),
      size: clampSize(Number(d.size ?? 100)), auto: d.auto === true, lock: d.lock === true,
    },
    rail: { side: l.side === "end" ? "end" : "start", order: fullOrder(l.order), off: railPages.filter((p) => Array.isArray(l.off) && l.off.includes(p)) },
  };
}

let state = loadBars();
const listeners = new Set<() => void>();
const set = (next: Bars) => {
  state = next;
  try { localStorage.setItem(KEY, JSON.stringify(state)); } catch { /* stays until the app closes */ }
  listeners.forEach((f) => f());
};
export const setDock = (p: Partial<DockPrefs>) => set({ ...state, dock: { ...state.dock, ...p } });
export const setRail = (p: Partial<RailPrefs>) => set({ ...state, rail: { ...state.rail, ...p } });
export const resetDock = () => setDock(defaultDock);
export const resetRail = () => setRail({ ...defaultRail, order: [...railPages] });
/** Reads the saved places again (tests; a change made outside). */
export const reloadBars = () => { state = loadBars(); listeners.forEach((f) => f()); };
const subscribe = (f: () => void) => { listeners.add(f); return () => { listeners.delete(f); }; };
export const useBars = () => useSyncExternalStore(subscribe, () => state);

/** Moves a screen by `by` places among the ones that show, so a press is always seen on the bar. */
export function moveScreen(rail: RailPrefs, page: RailPage, by: -1 | 1): RailPage[] {
  const order = [...rail.order], from = order.indexOf(page);
  let to = from + by;
  while (order[to] && rail.off.includes(order[to]) && !rail.off.includes(page)) to += by;
  if (from < 0 || !order[to]) return order;
  order.splice(from, 1);
  order.splice(to, 0, page);
  return order;
}
/** Puts `page` at the place where `over` stands. */
export function moveOver(order: RailPage[], page: RailPage, over: RailPage): RailPage[] {
  const to = order.indexOf(over), out = order.filter((p) => p !== page);
  if (to < 0 || page === over) return order;
  out.splice(to, 0, page);
  return out;
}

export type Area = { left: number; top: number; width: number; height: number };
export type Size = { w: number; h: number };
const fit = (v: number, lo: number, hi: number) => Math.min(Math.max(v, lo), Math.max(lo, hi));

/** Dropped at (px, py) with its middle at (cx, cy): within 70 px of an edge it sticks there, else it floats. */
export function dropAt(px: number, py: number, cx: number, cy: number, a: Area): Partial<DockPrefs> {
  const [at, far] = ([["bottom", a.top + a.height - py], ["top", py - a.top], ["left", px - a.left], ["right", a.left + a.width - px]] as [Edge, number][]).sort((x, y) => x[1] - y[1])[0];
  const along = part01((cx - a.left) / a.width), down = part01((cy - a.top) / a.height);
  if (far >= SNAP) return { at: "free", x: along, y: down };
  const pos = at === "left" || at === "right" ? down : along;
  return { at, pos: Math.abs(pos - 0.5) < 0.04 ? 0.5 : pos };
}

/** Where the bar is drawn, how much it is enlarged, and the room the content leaves for it on each side. `size` = its natural size. */
export function placeDock(d: DockPrefs, a: Area, size: Size, phone: boolean) {
  const pad = { top: 0, bottom: 0, left: 0, right: 0 };
  if (phone) {
    const top = d.at === "top";
    if (!d.auto) pad[top ? "top" : "bottom"] = size.h + 16;
    return { x: a.left + 8, y: top ? a.top + 8 : a.top + a.height - size.h - 8, z: 1, w: a.width - 16, h: size.h, pad };
  }
  const z = Math.min(d.size / 100, size.w ? Math.max(0.3, (a.width - 16) / size.w) : 9, size.h ? Math.max(0.3, (a.height - 16) / size.h) : 9);
  const w = size.w * z, h = size.h * z;
  const along = (from: number, len: number, own: number) => fit(from + len * d.pos - own / 2, from + 8, from + len - own - 8);
  let x: number, y: number;
  if (d.at === "bottom" || d.at === "top") { x = along(a.left, a.width, w); y = d.at === "top" ? a.top + GAP : a.top + a.height - h - GAP; }
  else if (d.at === "free") { x = fit(a.left + a.width * d.x - w / 2, a.left + 8, a.left + a.width - w - 8); y = fit(a.top + a.height * d.y - h / 2, a.top + 8, a.top + a.height - h - 8); }
  else { y = along(a.top, a.height, h); x = d.at === "left" ? a.left + 8 : a.left + a.width - w - 8; }
  // hidden when unused: only its small handle needs room. Floating: room under the last row, so a scrolled page can pass the bar.
  if (d.auto) pad[d.at === "free" ? "bottom" : d.at] = 28;
  else if (d.at === "left" || d.at === "right") pad[d.at] = w + 12;
  else pad[d.at === "top" ? "top" : "bottom"] = h + 2 * GAP;
  return { x, y, z, w, h, pad };
}
