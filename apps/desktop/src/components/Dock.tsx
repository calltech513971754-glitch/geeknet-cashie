// The movable bar with the main screens (GeekNet design rules, part 7). Drag it anywhere: near an edge it sticks, in the
// middle it floats. Everything the mouse does is also in the menu of its handle, on right click, and in the settings.
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, EyeOff, GripVertical, Lock, Minus, Move, Plus, RotateCcw, SlidersHorizontal } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type MouseEvent, type PointerEvent, type RefObject } from "react";
import { isPhone } from "../appearance";
import { clampSize, dropAt, placeDock, resetDock, setDock, useBars, type Area, type Place } from "../bars";
import { useT } from "../i18n";
import { dockPages, screens, type Page } from "../screens";
import { PopMenu, type MenuItem } from "./PopMenu";

export const places: [Place, "p_bottom" | "p_top" | "p_right" | "p_left" | "p_free", typeof Move][] = [
  ["bottom", "p_bottom", ArrowDown], ["top", "p_top", ArrowUp], ["right", "p_right", ArrowRight], ["left", "p_left", ArrowLeft], ["free", "p_free", Move],
];
const HIDE_AFTER = 2000;

export function Dock({ page, go, area, onSettings }: { page: Page; go: (p: Page) => void; area: RefObject<HTMLElement | null>; onSettings: () => void }) {
  const t = useT();
  const { dock: d } = useBars();
  const bar = useRef<HTMLElement>(null);
  const grip = useRef<HTMLButtonElement>(null);
  const [menu, setMenu] = useState<{ x: number; y: number } | null>(null);
  const [away, setAway] = useState(false);
  const [phone, setPhone] = useState(isPhone);
  const [peek, setPeek] = useState<{ left: number; top: number } | null>(null);
  const spot = useRef({ x: 0, y: 0, w: 0, h: 0 });
  const drag = useRef<{ id: number; x: number; y: number; dx: number; dy: number; on: boolean } | null>(null);

  const place = useCallback(() => {
    const el = bar.current, m = area.current;
    if (!el || !m || drag.current?.on) return;
    const small = isPhone();
    setPhone(small);
    const r = m.getBoundingClientRect(), a: Area = { left: r.left, top: r.top, width: r.width, height: r.height };
    el.style.width = small ? `${a.width - 16}px` : ""; // before measuring: a phone-wide bar must not count as the natural size
    const p = placeDock(d, a, { w: el.offsetWidth, h: el.offsetHeight }, small);
    spot.current = p;
    el.style.left = `${p.x}px`;
    el.style.top = `${p.y}px`;
    el.style.transform = p.z === 1 ? "" : `scale(${p.z})`;
    for (const k of ["top", "bottom", "left", "right"] as const) document.documentElement.style.setProperty(`--dock-${k}`, `${p.pad[k]}px`);
    const bottom = a.top + a.height - 26;
    setPeek({ left: Math.max(a.left, p.x + p.w / 2 - 64), top: d.at === "top" ? a.top + 2 : d.at === "bottom" || small ? bottom : p.y + p.h / 2 - 12 });
  }, [d, area]);

  useLayoutEffect(place, [place, page, phone]);
  useEffect(() => {
    window.addEventListener("resize", place);
    window.addEventListener("appearance", place);
    document.fonts?.ready.then(place).catch(() => {});
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(place);
    if (area.current) ro?.observe(area.current);
    if (bar.current) ro?.observe(bar.current);
    return () => { window.removeEventListener("resize", place); window.removeEventListener("appearance", place); ro?.disconnect(); };
  }, [place, area]);

  // hide when unused
  const timer = useRef(0);
  const later = useCallback(() => {
    window.clearTimeout(timer.current);
    if (!d.auto) return;
    timer.current = window.setTimeout(() => {
      const el = bar.current;
      if (drag.current || !el || el.contains(document.activeElement) || el.matches(":hover")) later();
      else setAway(true);
    }, HIDE_AFTER);
  }, [d.auto]);
  const wake = useCallback(() => { setAway(false); later(); }, [later]);
  useEffect(() => { wake(); return () => window.clearTimeout(timer.current); }, [wake, d, page]);
  useEffect(() => { if (menu) wake(); }, [menu, wake]);

  const down = (e: PointerEvent) => {
    if (e.button || d.lock || phone) return;
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, dx: e.clientX - spot.current.x, dy: e.clientY - spot.current.y, on: false };
  };
  useEffect(() => {
    const el = bar.current;
    const move = (e: globalThis.PointerEvent) => {
      const g = drag.current;
      if (!g || !el || e.pointerId !== g.id) return;
      if (!g.on) {
        if (Math.hypot(e.clientX - g.x, e.clientY - g.y) < 9) return;
        g.on = true;
        setMenu(null);
        el.classList.add("drag");
      }
      el.style.left = `${e.clientX - g.dx}px`;
      el.style.top = `${e.clientY - g.dy}px`;
    };
    const end = (e: { pointerId?: number; clientX?: number; clientY?: number }, keep: boolean) => {
      const g = drag.current;
      if (!g || (e.pointerId !== undefined && e.pointerId !== g.id)) return;
      drag.current = null;
      el?.classList.remove("drag");
      if (!g.on) return;
      const r = area.current?.getBoundingClientRect();
      if (!keep || !r) { place(); return; }
      const x = e.clientX!, y = e.clientY!;
      setDock(dropAt(x, y, x - g.dx + spot.current.w / 2, y - g.dy + spot.current.h / 2, r));
      // the click that ends a drag opens nothing
      const no = (ev: Event) => { ev.preventDefault(); ev.stopPropagation(); };
      window.addEventListener("click", no, true);
      window.setTimeout(() => window.removeEventListener("click", no, true), 60);
    };
    const up = (e: globalThis.PointerEvent) => end(e, true);
    const stop = (e: globalThis.PointerEvent) => end(e, false);
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape" && drag.current?.on) { e.preventDefault(); end({}, false); } };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", stop);
    window.addEventListener("keydown", esc, true);
    return () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); window.removeEventListener("pointercancel", stop); window.removeEventListener("keydown", esc, true); };
  }, [area, place]);

  const openMenu = () => { const r = grip.current!.getBoundingClientRect(); setMenu({ x: r.left, y: r.top }); };
  const rightClick = (e: MouseEvent) => { e.preventDefault(); setMenu({ x: e.clientX, y: e.clientY }); };
  const closeMenu = useCallback(() => setMenu(null), []);
  const items: MenuItem[] = [
    ...places.filter(([k]) => !phone || k === "bottom" || k === "top").map(([k, l, icon]) => ({ id: k, label: t(l), icon, on: d.at === k, run: () => setDock({ at: k, pos: 0.5 }) })),
    ...(phone ? [] : [
      { id: "bigger", label: t("bigger"), icon: Plus, off: d.size >= 160, run: () => setDock({ size: clampSize(d.size + 10) }) },
      { id: "smaller", label: t("smaller"), icon: Minus, off: d.size <= 60, run: () => setDock({ size: clampSize(d.size - 10) }) },
      { id: "lock", label: t("dock_lock"), icon: Lock, on: d.lock, run: () => setDock({ lock: !d.lock }) },
    ]),
    { id: "auto", label: t("dock_auto"), icon: EyeOff, on: d.auto, run: () => setDock({ auto: !d.auto }) },
    { id: "reset", label: t("to_default"), icon: RotateCcw, run: resetDock },
    { id: "settings", label: t("arrange_bar"), icon: SlidersHorizontal, run: onSettings },
  ];
  const upright = !phone && (d.at === "left" || d.at === "right");
  const hidden = away && d.auto && !menu;
  return (
    <>
      <nav ref={bar} className={`dock ${upright ? "upright" : ""} ${hidden ? "away" : ""}`} aria-label={t("bottom_nav")} data-testid="dock" data-at={d.at}
        onPointerDown={down} onContextMenu={rightClick} onPointerEnter={wake} onPointerLeave={later} onFocus={wake} onBlur={later}>
        {dockPages.map((p) => {
          const s = screens[p];
          return <button key={p} type="button" className="dock-item" aria-current={page === p ? "page" : undefined} onClick={() => go(p)}><s.icon size={19} aria-hidden /><span>{t(s.short)}</span></button>;
        })}
        <button ref={grip} type="button" className="dock-grip" aria-label={t("dock_menu")} title={t("dock_menu")} aria-haspopup="menu" aria-expanded={menu != null} onClick={openMenu}><GripVertical size={18} aria-hidden /></button>
      </nav>
      {hidden && peek && <button type="button" className="dock-peek" style={peek} onPointerEnter={wake} onClick={() => { wake(); bar.current?.querySelector("button")?.focus(); }}>{t("dock_show")}</button>}
      {menu && <PopMenu label={t("dock_menu")} at={menu} back={grip.current} items={items} onClose={closeMenu} />}
    </>
  );
}
