// Appearance: font family, size, density and theme. Saved on this computer and applied to the whole app.
export type Theme = "light" | "dark" | "contrast";
export type Density = "compact" | "normal" | "comfortable";
export type Appearance = { font: string; size: number; density: Density; theme: Theme };

/** Fonts that ship with Windows 11 (plus the app default). Nothing is downloaded. */
export const fonts: [string, string][] = [
  ["default", "ברירת מחדל (Segoe UI)"],
  ["\"Segoe UI Variable\", \"Segoe UI\", sans-serif", "Segoe UI Variable"],
  ["Arial, sans-serif", "Arial"],
  ["Tahoma, sans-serif", "Tahoma"],
  ["Calibri, sans-serif", "Calibri"],
  ["David, \"David Libre\", serif", "David"],
  ["\"Courier New\", monospace", "Courier New"],
];

export const defaultAppearance: Appearance = { font: "default", size: 15, density: "normal", theme: "light" };
const KEY = "appearance";

export function loadAppearance(): Appearance {
  try {
    const r = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Appearance>;
    const d = defaultAppearance;
    const size = Number(r.size);
    return {
      font: fonts.some(([v]) => v === r.font) ? (r.font as string) : d.font,
      size: Number.isFinite(size) ? Math.min(20, Math.max(13, Math.round(size))) : d.size,
      density: r.density === "compact" || r.density === "comfortable" ? r.density : "normal",
      theme: r.theme === "dark" || r.theme === "contrast" ? r.theme : "light",
    };
  } catch {
    return { ...defaultAppearance };
  }
}

/** Applies without saving (used for the live preview). */
export function applyAppearance(a: Appearance) {
  const el = document.documentElement;
  el.dataset.theme = a.theme;
  el.dataset.density = a.density;
  el.style.setProperty("--app-font", a.font === "default" ? "\"Segoe UI\", \"Segoe UI Variable\", Rubik, Assistant, Arial, sans-serif" : a.font);
  el.style.setProperty("--app-size", `${a.size}px`);
  el.style.setProperty("--app-scale", String(a.size / 15));
}

export function saveAppearance(a: Appearance) {
  localStorage.setItem(KEY, JSON.stringify(a));
  applyAppearance(a);
}
