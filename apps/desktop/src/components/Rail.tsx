// The side bar (GeekNet design rules, part 7): icon and name, 68 px, the current screen marked.
// The buttons share the full height, so nothing scrolls: in a low window the mark goes first, then the names.
// The person changes the order, hides screens and moves it to the other side: by dragging, by right click, by
// Alt with the arrows, or in the settings. Guide and Settings always stay at its foot.
import { ArrowDown, ArrowLeftRight, ArrowUp, EyeOff, SlidersHorizontal } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type MouseEvent, type PointerEvent } from "react";
import { isPhone } from "../appearance";
import markUrl from "../assets/geeknet-mark.png";
import { moveOver, moveScreen, setRail, useBars } from "../bars";
import { useT } from "../i18n";
import { footPages, screens, type Page, type RailPage } from "../screens";
import { PopMenu, type MenuItem } from "./PopMenu";

export function Rail({ page, go, counts, onSettings }: { page: Page; go: (p: Page) => void; counts: Partial<Record<Page, { n: number; label: string }>>; onSettings: () => void }) {
  const t = useT();
  const { rail } = useBars();
  const bar = useRef<HTMLElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const [menu, setMenu] = useState<{ page: RailPage; x: number; y: number; back: HTMLElement } | null>(null);
  const [live, showLive] = useState<RailPage[] | null>(null); // the order while a button is dragged
  const liveNow = useRef<RailPage[] | null>(null);
  const drag = useRef<{ page: RailPage; id: number; x: number; y: number; on: boolean } | null>(null);
  const order = live ?? rail.order;
  const shown = order.filter((p) => !rail.off.includes(p));

  /** Takes away the mark, then the names, only when a button is too low for what it holds. */
  const fit = useCallback(() => {
    const el = bar.current;
    if (!el) return;
    el.classList.remove("low", "lowest");
    if (isPhone()) return;
    const cut = () => [...el.querySelectorAll(".rail-item")].some((b) => b.scrollHeight > b.clientHeight + 1);
    if (cut()) el.classList.add("low");
    if (cut()) el.classList.add("lowest");
  }, []);
  useLayoutEffect(fit); // names, language and the shown screens can change with any render
  useEffect(() => {
    window.addEventListener("resize", fit);
    window.addEventListener("appearance", fit);
    const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(fit);
    if (bar.current) ro?.observe(bar.current);
    void document.fonts?.ready.then(fit);
    return () => { window.removeEventListener("resize", fit); window.removeEventListener("appearance", fit); ro?.disconnect(); };
  }, [fit]);
  useEffect(() => { list.current?.querySelector("[aria-current]")?.scrollIntoView?.({ block: "nearest", inline: "nearest" }); }, [page]);

  const down = (p: RailPage) => (e: PointerEvent) => { if (!e.button && e.pointerType !== "touch") drag.current = { page: p, id: e.pointerId, x: e.clientX, y: e.clientY, on: false }; };
  useEffect(() => {
    const setLive = (o: RailPage[] | null) => { liveNow.current = o; showLive(o); };
    const move = (e: globalThis.PointerEvent) => {
      const g = drag.current;
      if (!g || e.pointerId !== g.id) return;
      if (!g.on) { if (Math.hypot(e.clientX - g.x, e.clientY - g.y) < 9) return; g.on = true; }
      const over = [...(list.current?.querySelectorAll<HTMLElement>("[data-page]") ?? [])].find((el) => { const r = el.getBoundingClientRect(); return isPhone() ? e.clientX >= r.left && e.clientX <= r.right : e.clientY >= r.top && e.clientY <= r.bottom; });
      const target = over?.dataset.page as RailPage | undefined;
      const now = liveNow.current ?? rail.order;
      setLive(target ? moveOver(now, g.page, target) : now);
    };
    const end = (keep: boolean) => {
      const g = drag.current;
      drag.current = null;
      if (!g?.on) return;
      if (keep && liveNow.current) setRail({ order: liveNow.current });
      setLive(null);
      const no = (ev: Event) => { ev.preventDefault(); ev.stopPropagation(); };
      window.addEventListener("click", no, true);
      window.setTimeout(() => window.removeEventListener("click", no, true), 60);
    };
    const up = () => end(true), stop = () => end(false);
    const esc = (e: globalThis.KeyboardEvent) => { if (e.key === "Escape" && drag.current?.on) { e.preventDefault(); end(false); } };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", stop);
    window.addEventListener("keydown", esc, true);
    return () => { window.removeEventListener("pointermove", move); window.removeEventListener("pointerup", up); window.removeEventListener("pointercancel", stop); window.removeEventListener("keydown", esc, true); };
  }, [rail.order]);

  const key = (p: RailPage) => (e: KeyboardEvent) => {
    if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
    e.preventDefault();
    setRail({ order: moveScreen(rail, p, e.key === "ArrowUp" ? -1 : 1) });
  };
  const rightClick = (p: RailPage) => (e: MouseEvent<HTMLButtonElement>) => {
    e.preventDefault();
    const r = e.currentTarget.getBoundingClientRect(); // the menu key on the keyboard gives no place of its own
    setMenu({ page: p, x: e.clientX || r.left, y: e.clientY || r.top, back: e.currentTarget });
  };
  const closeMenu = useCallback(() => setMenu(null), []);
  const items = (p: RailPage): MenuItem[] => {
    const i = shown.indexOf(p);
    return [
      { id: "up", label: t("move_up"), icon: ArrowUp, off: i <= 0, run: () => setRail({ order: moveScreen(rail, p, -1) }) },
      { id: "down", label: t("move_down"), icon: ArrowDown, off: i >= shown.length - 1, run: () => setRail({ order: moveScreen(rail, p, 1) }) },
      { id: "hide", label: t("hide"), icon: EyeOff, run: () => { const next = shown[i + 1] ?? shown[i - 1]; setRail({ off: [...rail.off, p] }); list.current?.querySelector<HTMLElement>(`[data-page="${next}"]`)?.focus(); } },
      { id: "side", label: t("other_side"), icon: ArrowLeftRight, run: () => setRail({ side: rail.side === "start" ? "end" : "start" }) },
      { id: "settings", label: t("arrange_bar"), icon: SlidersHorizontal, run: onSettings },
    ];
  };
  const item = (p: Page, movable: boolean) => {
    const s = screens[p], c = counts[p];
    return (
      <button key={p} type="button" className="rail-item" data-page={p} aria-label={c && c.n > 0 ? `${t(s.short)}, ${c.label}: ${c.n}` : t(s.short)} aria-current={page === p ? "page" : undefined} title={p === "guide" ? t("guide_key") : t(s.name)} onClick={() => go(p)}
        {...(movable ? { onPointerDown: down(p as RailPage), onKeyDown: key(p as RailPage), onContextMenu: rightClick(p as RailPage) } : {})}>
        <s.icon size={18} aria-hidden /><span>{t(s.short)}</span>
        {c && c.n > 0 && <b className="nav-count" aria-label={`${c.label}: ${c.n}`}>{c.n > 99 ? "99+" : c.n}</b>}
      </button>
    );
  };
  return (
    <nav ref={bar} className="rail" aria-label={t("side_nav")}>
      <img className="rail-mark" src={markUrl} alt="" />
      <div ref={list} className={`rail-list ${live ? "drag" : ""}`} style={{ "--n": shown.length } as CSSProperties}>{shown.map((p) => item(p, true))}</div>
      <div className="rail-foot">
        {footPages.map((p) => item(p, false))}
      </div>
      {menu && <PopMenu label={`${t("rail_menu")}: ${t(screens[menu.page].name)}`} at={menu} back={menu.back} items={items(menu.page)} onClose={closeMenu} />}
    </nav>
  );
}
