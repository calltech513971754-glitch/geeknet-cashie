// Look and accessibility: theme, own colour, font, display size, density and the seven accessibility options.
// Every choice is kept on this computer (localStorage "appearance") and applied to every window of the app.
export type Theme = "geeknet" | "light" | "clean" | "dark";
export type Density = "compact" | "normal" | "comfortable";
export const a11yKeys = ["contrast", "motion", "links", "focus", "readable", "big", "cb"] as const;
export type A11y = Record<(typeof a11yKeys)[number], boolean>;
export type Appearance = { v: 2; theme: Theme; own: string; font: string; scale: number; density: Density; a11y: A11y };

/** [screen background, panel, text] of each theme: the same values as tokens.css (a test compares them). */
export const themes: Record<Theme, { bg: string; surface: string; text: string; button: string }> = {
  geeknet: { bg: "#0d0920", surface: "#1d1341", text: "#f4f1ff", button: "#7746cc" },
  light: { bg: "#e9edf6", surface: "#ffffff", text: "#14172b", button: "#12823b" },
  clean: { bg: "#f9f9fb", surface: "#ffffff", text: "#18181b", button: "#2b2b2e" },
  dark: { bg: "#07071a", surface: "#101024", text: "#eeeef8", button: "#25d366" },
};
/** Fonts to choose from: the app's own, or one that Windows has. "" = the app's own. */
export const fonts = ["", "Segoe UI", "Arial", "Tahoma", "Calibri", "David", "Miriam", "Verdana"];
export const SCALE_MIN = 80, SCALE_MAX = 160;

const noA11y = (): A11y => ({ contrast: false, motion: false, links: false, focus: false, readable: false, big: false, cb: false });
export const defaultAppearance: Appearance = { v: 2, theme: "geeknet", own: "", font: "", scale: 100, density: "normal", a11y: noA11y() };
const KEY = "appearance";
const isHex = (c: unknown): c is string => typeof c === "string" && /^#[0-9a-f]{6}$/i.test(c);
const scaleOf = (n: number) => (Number.isFinite(n) ? Math.min(SCALE_MAX, Math.max(SCALE_MIN, Math.round(n / 5) * 5)) : 100);

/** Choices made before version 2 keep their nearest look: light, dark, and contrast = dark with high contrast.
 *  The old text size was 13 to 20 with 15 as the default. */
function migrate(r: { font?: string; size?: number; density?: Density; theme?: string }): Appearance {
  const a = structuredClone(defaultAppearance);
  if (r.theme === "light") a.theme = "light";
  if (r.theme === "dark" || r.theme === "contrast") a.theme = "dark";
  a.a11y.contrast = r.theme === "contrast";
  if (r.size != null) a.scale = scaleOf((Math.min(20, Math.max(13, Number(r.size))) / 15) * 100);
  if (r.density === "compact" || r.density === "comfortable") a.density = r.density;
  a.font = fonts.find((f) => f && String(r.font ?? "").replace(/^"/, "").startsWith(f)) ?? "";
  return a;
}

export function loadAppearance(): Appearance {
  const d = structuredClone(defaultAppearance);
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return d;
    const r = JSON.parse(raw) as Partial<Appearance>;
    if (r.v !== 2) return migrate(r as never);
    return {
      v: 2,
      theme: r.theme && r.theme in themes ? r.theme : d.theme,
      own: isHex(r.own) ? r.own.toLowerCase() : "",
      font: fonts.includes(r.font ?? "") ? r.font ?? "" : "",
      scale: scaleOf(Number(r.scale ?? 100)),
      density: r.density === "compact" || r.density === "comfortable" ? r.density : "normal",
      a11y: Object.fromEntries(a11yKeys.map((k) => [k, r.a11y?.[k] === true])) as A11y,
    };
  } catch {
    return d;
  }
}

// ---- colour maths (WCAG 2.x) ----
const rgb = (c: string) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const hex = (c: number[]) => "#" + c.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("");
/** a with `part` (0..1) of it kept and the rest taken from b, like CSS color-mix in srgb. */
export const mix = (a: string, b: string, part: number) => { const x = rgb(a), y = rgb(b); return hex(x.map((v, i) => v * part + y[i] * (1 - part))); };
const lum = (c: string) => { const [r, g, b] = rgb(c).map((v) => { const s = v / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
export const ratio = (a: string, b: string) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };

/** Everything an own colour sets: the button with black or white words on it, and a link that can be read on a panel. */
export function ownColour(own: string, theme: Theme): { accent: string; button: string; onButton: string; link: string; seen: number } {
  const t = themes[theme];
  let button = own;
  const ink = ratio(own, "#101014") >= ratio(own, "#ffffff") ? "#101014" : "#ffffff";
  while (ratio(button, ink) < 4.5) button = mix(button, ink === "#ffffff" ? "#000000" : "#ffffff", 0.92);
  let link = own;
  for (let i = 0; i < 40 && Math.min(ratio(link, t.surface), ratio(link, t.bg)) < 4.5; i++) link = mix(link, t.text, 0.92);
  return { accent: own, button, onButton: ink, link, seen: Math.min(ratio(own, t.surface), ratio(own, t.bg)) };
}

/** Puts the choices on <html>. Does not save. */
export function applyAppearance(a: Appearance) {
  const el = document.documentElement;
  el.dataset.theme = a.theme;
  el.dataset.density = a.density;
  for (const k of a11yKeys) el.classList.toggle(`a-${k}`, a.a11y[k]);
  el.style.setProperty("--scale", String(a.scale / 100));
  if (a.font) el.style.setProperty("--font", `"${a.font}",Heebo,"Noto Sans Arabic",sans-serif`); else el.style.removeProperty("--font");
  const own = a.own && !a.a11y.contrast ? ownColour(a.own, a.theme) : null;
  for (const [k, v] of [["--accent", own?.accent], ["--button", own?.button], ["--on-button", own?.onButton], ["--link", own?.link]] as const) {
    if (v) el.style.setProperty(k, v); else el.style.removeProperty(k);
  }
  fitViewport();
  window.dispatchEvent(new Event("appearance"));
}

export function saveAppearance(a: Appearance) {
  try { localStorage.setItem(KEY, JSON.stringify(a)); } catch { /* the look still applies until the app closes */ }
  applyAppearance(a);
}

/** The display size as a number: 1 = 100%. */
export const uiScale = () => Number(document.documentElement.style.getPropertyValue("--scale")) || 1;

/** Room on screen in units of 100%, as classes on <html>. Media queries don't know the display size, these do:
 *  a 1400 px window at 160% has the room of an 875 px one and gets its layout. */
export function fitViewport() {
  const s = uiScale(), w = window.innerWidth / s, h = window.innerHeight / s, c = document.documentElement.classList;
  c.toggle("w-narrow", w <= 1180);
  c.toggle("w-tablet", w <= 1000);
  c.toggle("w-phone", w <= 760);
  c.toggle("h-short", h <= 820);
  c.toggle("h-shorter", h <= 720);
}
export const isPhone = () => window.innerWidth / uiScale() <= 760;

/** Once in every window: apply the saved choices, and follow a resize and a change made in another window of the app. */
export function startAppearance() {
  applyAppearance(loadAppearance());
  window.addEventListener("resize", fitViewport);
  window.addEventListener("storage", (e) => { if (e.key === KEY) applyAppearance(loadAppearance()); });
}
