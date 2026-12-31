// Look and accessibility, languages, bars and dialogs.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { a11yKeys, applyAppearance, defaultAppearance, fitViewport, loadAppearance } from "../appearance";
import { defaultDock, dropAt, fullOrder, loadBars, moveOver, moveScreen, placeDock, reloadBars, resetDock, resetRail, setDock, setRail } from "../bars";
import { useDialog } from "../components/common";
import { nudge } from "../components/PictureMask";
import { firstLang, words } from "../i18n";
import { footPages, railPages, screens } from "../screens";
import { sources } from "./sources";

beforeEach(() => { localStorage.clear(); reloadBars(); applyAppearance(loadAppearance()); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });
const html = document.documentElement;

describe("languages", () => {
  const letters = { he: /[\u0590-\u05FF]/, ar: /[\u0600-\u06FF]/ };
  it("every text exists in the three languages, each in its own letters", () => {
    for (const [k, [he, ar, en]] of Object.entries(words)) {
      expect(he.trim() && ar.trim() && en.trim(), k).toBeTruthy();
      expect(letters.ar.test(ar) || !letters.he.test(he), `${k}: Arabic`).toBe(true);
      expect(letters.he.test(ar) || letters.he.test(en) || letters.ar.test(en) || letters.ar.test(he), `${k}: letters of another language`).toBe(false);
    }
  });
  it("the same blanks are filled in every language, and there are no exclamation marks, long dashes or picture characters", () => {
    for (const [k, t] of Object.entries(words)) {
      const blanks = t.map((x) => (x.match(/\{\d\}/g) ?? []).sort().join());
      expect(new Set(blanks).size, k).toBe(1);
      for (const x of t) expect(/[!\u2014\u{1F300}-\u{1FAFF}]|גיקנט|جيك/u.test(x), `${k}: ${x}`).toBe(false);
    }
  });
  it("the frame, the bars, their menus and the translated pages hold no text of their own", () => {
    const files = ["App.tsx", "screens.ts", "bars.ts", ...["common", "Dock", "Rail", "PopMenu", "AutoUpdater", "BugReport", "PictureMask", "LoopGuard"].map((f) => `components/${f}.tsx`), ...["SettingsLook", "Support", "About", "Updates"].map((f) => `pages/${f}.tsx`)];
    for (const f of files) expect(sources[f].match(/[\u0590-\u06FF]+/g) ?? [], f).toEqual([]);
  });
  it("starts in the computer's language when it is one of the three, else in Hebrew; a choice wins", () => {
    const lang = vi.spyOn(navigator, "language", "get");
    for (const [own, want] of [["ar-IL", "ar"], ["en-US", "en"], ["he", "he"], ["iw-IL", "he"], ["fr-FR", "he"], ["", "he"]] as const) { lang.mockReturnValue(own); expect(firstLang()).toBe(want); }
    lang.mockReturnValue("en-US");
    localStorage.setItem("lang", "ar");
    expect(firstLang()).toBe("ar");
    localStorage.setItem("lang", "xx");
    expect(firstLang()).toBe("en");
  });
  it("Arabic turns the frame right to left with Arabic words, and says which screens are still in Hebrew", async () => {
    localStorage.setItem("lang", "ar");
    render(<App />);
    await waitFor(() => expect(html.dir).toBe("rtl"));
    expect(html.lang).toBe("ar");
    expect(screen.getByRole("navigation", { name: "الشريط الجانبي" })).toBeTruthy();
    expect(screen.getByTestId("he-only")).toBeTruthy();
    fireEvent.click(screen.getByTitle("حول البرنامج"));
    expect(await screen.findByRole("heading", { name: "بياناتك" })).toBeTruthy();
    expect(screen.queryByTestId("he-only")).toBeNull();
  });
});

describe("look", () => {
  it("a new install gets the GeekNet theme; older choices keep the nearest look and size", () => {
    expect(loadAppearance()).toEqual(defaultAppearance);
    expect(defaultAppearance.theme).toBe("geeknet");
    const old = (o: object) => { localStorage.setItem("appearance", JSON.stringify({ font: "default", size: 15, density: "normal", ...o })); return loadAppearance(); };
    expect(old({ theme: "light" })).toMatchObject({ theme: "light", scale: 100, font: "", a11y: { contrast: false } });
    expect(old({ theme: "dark", size: 18, density: "compact" })).toMatchObject({ theme: "dark", scale: 120, density: "compact" });
    expect(old({ theme: "contrast" })).toMatchObject({ theme: "dark", a11y: { contrast: true } });
    expect(old({ theme: "light", font: "\"Segoe UI Variable\", \"Segoe UI\", sans-serif" }).font).toBe("Segoe UI");
  });
  it("damaged values fall back to the default, part by part", () => {
    localStorage.setItem("appearance", JSON.stringify({ v: 2, theme: "neon", own: "red", scale: 900, font: "Comic", a11y: { big: true, motion: "yes" } }));
    expect(loadAppearance()).toMatchObject({ theme: "geeknet", own: "", scale: 160, font: "", a11y: { big: true, motion: false } });
    localStorage.setItem("appearance", "{oops");
    expect(loadAppearance()).toEqual(defaultAppearance);
  });
  it("the layout follows the room that is left at the chosen display size", () => {
    const set = (w: number, h: number, scale: number) => { Object.assign(window, { innerWidth: w, innerHeight: h }); applyAppearance({ ...defaultAppearance, scale }); fitViewport(); };
    set(1440, 900, 100); expect(html.className).not.toMatch(/w-|h-/);
    set(1440, 900, 160); expect(html.classList.contains("w-tablet")).toBe(true); expect(html.classList.contains("h-shorter")).toBe(true);
    set(1093, 560, 100); expect(html.classList.contains("w-narrow")).toBe(true); expect(html.classList.contains("w-tablet")).toBe(false);
    set(360, 640, 100); expect(html.classList.contains("w-phone")).toBe(true);
    set(1024, 768, 100);
  });
  const settings = async (part: string) => {
    render(<App />);
    fireEvent.click(await screen.findByTitle("הגדרות"));
    fireEvent.click(await screen.findByRole("tab", { name: "מראה ונגישות" }));
    fireEvent.click(within(screen.getByRole("navigation", { name: "מראה ונגישות" })).getByText(part));
  };
  it("a theme, an own colour and a size are applied and saved at once; the reset of one part leaves the others", async () => {
    await settings("ערכת נושא וצבע");
    fireEvent.click(screen.getByRole("button", { name: "בהיר" }));
    expect(html.dataset.theme).toBe("light");
    expect(loadAppearance().theme).toBe("light");
    fireEvent.change(screen.getByLabelText("צבע אישי", { selector: "input" }), { target: { value: "#fdf6d0" } });
    expect(html.style.getPropertyValue("--on-button")).toBe("#101014");
    expect(screen.getByText(/הצבע קרוב מדי לרקע/)).toBeTruthy();
    fireEvent.click(screen.getByText("טקסט וגודל"));
    fireEvent.change(screen.getByLabelText("גודל תצוגה"), { target: { value: "130" } });
    expect(html.style.getPropertyValue("--scale")).toBe("1.3");
    fireEvent.click(screen.getByText("ערכת נושא וצבע"));
    fireEvent.click(screen.getByText("חזרה לברירת המחדל"));
    expect(loadAppearance()).toMatchObject({ theme: "geeknet", own: "", scale: 130 });
    expect(html.style.getPropertyValue("--accent")).toBe("");
  });
  it("the seven accessibility choices each put their mark on the page and are saved", async () => {
    await settings("נגישות");
    const boxes = within(screen.getByRole("heading", { name: "נגישות" }).closest("section")!).getAllByRole("checkbox");
    expect(boxes).toHaveLength(7);
    boxes.forEach((b) => fireEvent.click(b));
    for (const k of a11yKeys) { expect(html.classList.contains(`a-${k}`), k).toBe(true); expect(loadAppearance().a11y[k]).toBe(true); }
    fireEvent.click(screen.getByText("חזרה לברירת המחדל"));
    expect(html.className).not.toMatch(/a-/);
    const css = sources["styles.css"] + sources["tokens.css"];
    for (const k of a11yKeys) expect(css, k).toContain(`.a-${k}`);
    expect(css).toContain("prefers-reduced-motion");
  });
});

describe("side bar", () => {
  const names = () => within(screen.getByRole("navigation", { name: "סרגל צד" })).getAllByRole("button").map((b) => b.dataset.page).filter(Boolean);
  it("holds every screen, marks the current one, and keeps guide and settings at the foot", async () => {
    render(<App />);
    await screen.findByRole("navigation", { name: "סרגל צד" });
    expect(names()).toEqual([...railPages, ...footPages]);
    expect(Object.keys(screens).sort()).toEqual([...railPages, ...footPages].sort());
    fireEvent.click(screen.getByTitle("אודות"));
    expect(screen.getByTitle("אודות").getAttribute("aria-current")).toBe("page");
  });
  it("shows no version and has no scroll buttons; a low window drops the mark, then the names, and room brings them back", async () => {
    let need = 0;
    const high = vi.spyOn(Element.prototype, "scrollHeight", "get").mockImplementation(function (this: Element) { return this.classList.contains("rail-item") ? need : 0; });
    render(<App />);
    const bar = await screen.findByRole("navigation", { name: "סרגל צד" });
    expect(bar.querySelector(".rail-ver, .rail-more")).toBeNull();
    expect(bar.className).toBe("rail");
    need = 50; fireEvent(window, new Event("resize"));
    expect(bar.className).toBe("rail low lowest");
    expect(within(bar).getByRole("button", { name: "הגדרות" })).toBeTruthy(); // the name stays for a screen reader
    need = 0; fireEvent(window, new Event("resize"));
    expect(bar.className).toBe("rail");
    high.mockRestore();
  });
  it("order changes with the keyboard and the right-click menu, hiding works, and all of it is saved", async () => {
    render(<App />);
    const acc = await screen.findByTitle("חשבונות");
    fireEvent.keyDown(acc, { key: "ArrowUp", altKey: true });
    expect(names().slice(0, 2)).toEqual(["accounts", "home"]);
    fireEvent.contextMenu(screen.getByTitle("חשבונות"));
    fireEvent.click(screen.getByRole("menuitem", { name: "הזזה למטה" }));
    expect(names().slice(0, 2)).toEqual(["home", "accounts"]);
    fireEvent.contextMenu(screen.getByTitle("סוכנים"));
    fireEvent.click(screen.getByRole("menuitem", { name: "הסתרה" }));
    expect(names()).not.toContain("agents");
    expect(loadBars().rail.off).toEqual(["agents"]);
    fireEvent.contextMenu(screen.getByTitle("חשבונות"));
    fireEvent.click(screen.getByRole("menuitem", { name: "העברת הסרגל לצד השני" }));
    expect(document.querySelector(".shell")!.className).toContain("rail-end");
    resetRail();
    await waitFor(() => expect(names()).toContain("agents"));
  });
  it("a move passes hidden screens, and an older saved order gets the screens of this version", () => {
    const rail = { side: "start" as const, order: [...railPages], off: ["accounts" as const] };
    expect(moveScreen(rail, "conversations", -1).slice(0, 3)).toEqual(["conversations", "home", "accounts"]);
    expect(moveScreen(rail, "home", -1)).toEqual(rail.order);
    expect(moveOver([...railPages], "about", "home").slice(0, 2)).toEqual(["about", "home"]);
    const o = fullOrder(["reports", "gone", "home", "home"]);
    expect(o).toHaveLength(railPages.length);
    expect(new Set(o).size).toBe(railPages.length);
    expect(o.indexOf("reports")).toBeLessThan(o.indexOf("home"));
  });
  it("order and hiding are also in the settings", async () => {
    render(<App />);
    fireEvent.contextMenu(await screen.findByTitle("דוחות"));
    fireEvent.click(screen.getByRole("menuitem", { name: "סידור הסרגל בהגדרות" }));
    fireEvent.click(await screen.findByLabelText("הזזה למטה: קופה ראשית"));
    expect(names().slice(0, 2)).toEqual(["accounts", "home"]);
    fireEvent.click(screen.getByLabelText("הסתרה: דוחות"));
    expect(names()).not.toContain("reports");
    fireEvent.click(screen.getByLabelText("הצגה: דוחות"));
    expect(names()).toContain("reports");
  });
});

describe("movable bar", () => {
  const area = { left: 72, top: 50, width: 1000, height: 600 }, size = { w: 460, h: 66 };
  it("sticks to an edge within 70 px and floats elsewhere", () => {
    expect(dropAt(572, 600, 572, 600, area)).toEqual({ at: "bottom", pos: 0.5 });
    expect(dropAt(300, 119, 322, 119, area)).toEqual({ at: "top", pos: 0.25 });
    expect(dropAt(141, 300, 200, 350, area)).toEqual({ at: "left", pos: 0.5 });
    expect(dropAt(1010, 200, 900, 200, area)).toEqual({ at: "right", pos: 0.25 });
    expect(dropAt(143, 300, 572, 350, area)).toEqual({ at: "free", x: 0.5, y: 0.5 });
    expect(dropAt(590, 640, 585, 640, area)).toMatchObject({ pos: 0.5 }); // nearly the middle is the middle
  });
  it("always stays inside the work area, at every place and size, and the content leaves its room", () => {
    for (const at of ["bottom", "top", "left", "right", "free"] as const) for (const s of [60, 100, 160]) for (const pos of [0, 0.5, 1]) for (const a of [area, { left: 0, top: 40, width: 700, height: 480 }]) {
      const d = at === "left" || at === "right" ? { w: size.h, h: size.w } : size;
      const p = placeDock({ ...defaultDock, at, pos, x: pos, y: pos, size: s }, a, d, false);
      expect(p.x).toBeGreaterThanOrEqual(a.left); expect(p.y).toBeGreaterThanOrEqual(a.top);
      expect(p.x + p.w).toBeLessThanOrEqual(a.left + a.width); expect(p.y + p.h).toBeLessThanOrEqual(a.top + a.height);
      if (at === "bottom") expect(p.pad.bottom).toBeGreaterThanOrEqual(a.top + a.height - p.y);
      if (at === "top") expect(p.pad.top).toBeGreaterThanOrEqual(p.y + p.h - a.top);
      if (at === "left") expect(p.pad.left).toBeGreaterThanOrEqual(p.x + p.w - a.left);
      if (at === "right") expect(p.pad.right).toBeGreaterThanOrEqual(a.left + a.width - p.x);
    }
    const phone = placeDock(defaultDock, { left: 0, top: 90, width: 360, height: 500 }, { w: 344, h: 60 }, true);
    expect(phone).toMatchObject({ x: 8, w: 344, y: 522, pad: { bottom: 76 } });
  });
  it("home stands in the middle, the current screen is marked, and the handle's menu works from the keyboard", async () => {
    render(<App />);
    const dock = await screen.findByTestId("dock");
    const buttons = within(dock).getAllByRole("button").slice(0, 5);
    expect(buttons[2].textContent).toBe("בית");
    expect(buttons[2].getAttribute("aria-current")).toBe("page");
    const grip = within(dock).getByRole("button", { name: "אפשרויות הסרגל" });
    grip.focus();
    fireEvent.click(grip);
    const menu = screen.getByRole("menu", { name: "אפשרויות הסרגל" });
    expect(document.activeElement?.textContent).toContain("למטה");
    fireEvent.keyDown(menu, { key: "ArrowDown" });
    fireEvent.keyDown(menu, { key: "ArrowDown" });
    expect(document.activeElement?.textContent).toContain("ימין");
    fireEvent.click(document.activeElement!);
    expect(dock.dataset.at).toBe("right");
    expect(document.activeElement).toBe(grip);
    fireEvent.contextMenu(dock); // right click opens the same menu
    fireEvent.keyDown(screen.getByRole("menu"), { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(grip);
    for (const [name, check] of [["הגדלה", () => loadBars().dock.size === 110], ["נעילה במקום", () => loadBars().dock.lock], ["הסתרה כשלא משתמשים", () => loadBars().dock.auto], ["חזרה לברירת המחדל", () => loadBars().dock.size === 100 && loadBars().dock.at === "bottom" && !loadBars().dock.lock]] as const) {
      fireEvent.click(grip);
      fireEvent.click(within(screen.getByRole("menu")).getByText(name));
      expect(check(), name).toBe(true);
    }
  });
  it("dragging moves it, a lock holds it, Esc cancels, and the click that ends a drag opens nothing", async () => {
    render(<App />);
    const dock = await screen.findByTestId("dock");
    const main = screen.getByRole("main");
    main.getBoundingClientRect = () => ({ left: 0, top: 0, width: 1000, height: 600, right: 1000, bottom: 600 }) as DOMRect;
    const drag = (x: number, y: number) => {
      fireEvent.pointerDown(dock, { button: 0, pointerId: 1, clientX: 500, clientY: 560 });
      fireEvent.pointerMove(window, { pointerId: 1, clientX: x, clientY: y });
    };
    drag(500, 30);
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 500, clientY: 30 });
    fireEvent.click(within(dock).getByText("הגדרות"));
    expect(dock.dataset.at).toBe("top");
    expect(within(dock).getByText("הגדרות").closest("button")!.getAttribute("aria-current")).toBeNull();
    drag(500, 300);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(dock.dataset.at).toBe("top");
    setDock({ lock: true });
    await waitFor(() => expect(loadBars().dock.lock).toBe(true));
    drag(500, 300);
    fireEvent.pointerUp(window, { pointerId: 1, clientX: 500, clientY: 300 });
    expect(dock.dataset.at).toBe("top");
    resetDock();
  });
  it("hides when unused and comes back with its button", async () => {
    setDock({ auto: true });
    vi.useFakeTimers();
    render(<App />);
    await vi.advanceTimersByTimeAsync(2500);
    vi.useRealTimers();
    const show = await screen.findByText("הצגת הסרגל");
    expect(screen.getByTestId("dock").className).toContain("away");
    fireEvent.click(show);
    expect(screen.getByTestId("dock").className).not.toContain("away");
  });
  it("damaged saved places fall back", () => {
    localStorage.setItem("bars", JSON.stringify({ dock: { at: "moon", pos: 7, size: 500, lock: "x" }, rail: { side: 3, order: "no", off: ["settings", "home"] } }));
    expect(loadBars()).toEqual({ dock: { ...defaultDock, pos: 1, size: 160 }, rail: { side: "start", order: [...railPages], off: ["home"] } });
    setRail({}); resetRail(); resetDock();
  });
});

describe("keyboard", () => {
  it("the first stop skips to the content, and F1 opens the guide", async () => {
    const { container } = render(<App />);
    const first = container.querySelector<HTMLElement>("a[href],button")!;
    expect(first.textContent).toBe("דילוג לתוכן");
    fireEvent.click(first);
    expect(document.activeElement).toBe(screen.getByRole("main"));
    fireEvent.keyDown(window, { key: "F1" });
    expect(await screen.findByRole("heading", { name: "מדריך שימוש" })).toBeTruthy();
  });
});

function Box({ ask = false, inner = false }: { ask?: boolean; inner?: boolean }) {
  const [open, setOpen] = useState(false);
  const box = useDialog(ask ? null : () => setOpen(false));
  return <>
    <button onClick={() => setOpen(true)}>{inner ? "open inner" : "open"}</button>
    {open && <div ref={box} role="dialog" aria-label={inner ? "inner" : "outer"}><button>first</button>{!inner && <Box inner />}<button onClick={() => setOpen(false)}>last</button></div>}
  </>;
}
describe("useDialog", () => {
  const openIt = (name: string) => { const b = screen.getByText(name); b.focus(); fireEvent.click(b); return b; };
  it("moves focus in, keeps Tab inside, closes on Esc and returns the focus", async () => {
    render(<><Box /><button>behind</button></>);
    const opener = openIt("open");
    const box = screen.getByRole("dialog");
    expect(document.activeElement).toBe(box);
    fireEvent.keyDown(document.activeElement!, { key: "Tab" });
    expect(document.activeElement?.textContent).toBe("first");
    fireEvent.keyDown(document.activeElement!, { key: "Tab", shiftKey: true });
    expect(document.activeElement?.textContent).toBe("last");
    fireEvent.keyDown(document.activeElement!, { key: "Tab" });
    expect(document.activeElement?.textContent).toBe("first");
    screen.getByText("behind").focus();
    fireEvent.keyDown(document.activeElement!, { key: "Tab" });
    expect(document.activeElement?.textContent).toBe("first");
    fireEvent.keyDown(document.activeElement!, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });
  it("only the window on top answers, one Esc at a time", async () => {
    render(<Box />);
    openIt("open");
    const inner = openIt("open inner");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog", { name: "inner" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "outer" })).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(inner));
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });
  it("null waits for an answer: Esc does nothing, focus is still handled", async () => {
    render(<Box ask />);
    const opener = openIt("open");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(document.activeElement).toBe(screen.getByRole("dialog"));
    fireEvent.click(screen.getByText("last"));
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });
  it("every window of the app uses it", () => {
    const later: string[] = [];
    const boxes = Object.entries(sources).filter(([f]) => f.endsWith(".tsx") && !later.includes(f)).flatMap(([f, s]) => (s.match(/<div[^>]*role="(alert)?dialog"/g) ?? []).map((b) => ({ f, b })));
    expect(boxes.length).toBeGreaterThanOrEqual(9);
    expect(boxes.filter((x) => !x.b.includes("ref={")).map((x) => x.f)).toEqual([]);
  });
});

describe("hiding a part of a picture without a mouse", () => {
  it("arrows move the cover, Shift changes its size, and it stays in the picture", () => {
    const b = { x: 0.5, y: 0.5, w: 0.2, h: 0.2 };
    expect(nudge(b, "ArrowRight", false)).toMatchObject({ x: 0.52 });
    expect(nudge(b, "ArrowDown", true)).toMatchObject({ y: 0.5 });
    expect(nudge({ ...b, x: 0.8 }, "ArrowRight", false)).toMatchObject({ x: 0.8 });
    expect(nudge(b, "Enter", false)).toBeNull();
  });
});
