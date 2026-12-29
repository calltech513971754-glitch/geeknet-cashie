// Measures the colours that are really used together, in every theme and every accessibility palette, from tokens.css itself.
import { describe, expect, it } from "vitest";
import { mix, ownColour, ratio, themes, type Theme } from "../appearance";
import { sources } from "./sources";

const css = sources["tokens.css"].replace(/\/\*[\s\S]*?\*\//g, "");
type Vars = Record<string, string>;
const blocks = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map(([, sel, body]) => ({ sel: sel.trim(), vars: Object.fromEntries([...body.matchAll(/--([\w-]+)\s*:\s*([^;]+)/g)].map(([, k, v]) => [k, v.trim()])) as Vars }));
const pick = (re: RegExp) => Object.assign({}, ...blocks.filter((b) => b.sel.split(",").some((s) => re.test(s.trim()))).map((b) => b.vars)) as Vars;
const root = pick(/^:root$/);
const themeVars = (t: Theme): Vars => ({ ...root, ...pick(new RegExp(`^\\[data-theme=${t}\\]$`)) });
const cb = (t: Theme) => ({ ...themeVars(t), ...pick(t === "light" || t === "clean" ? new RegExp(`^\\[data-theme=${t}\\]\\.a-cb$`) : /^:root\.a-cb$/) });
const hc = { ...root, ...pick(/^:root\.a-contrast$/) };

function colour(v: string, vars: Vars): string {
  const val = v.trim();
  if (/^#[0-9a-f]{6}$/i.test(val)) return val.toLowerCase();
  const ref = val.match(/^var\(--([\w-]+)\)$/);
  if (ref) return colour(vars[ref[1]], vars);
  const m = val.match(/^color-mix\(in srgb,\s*(.+?)\s+(\d+)%,\s*(.+)\)$/);
  if (m) return mix(colour(m[1], vars), colour(m[3], vars), Number(m[2]) / 100);
  throw new Error(`not a colour: ${v}`);
}

/** [word, ground] pairs that styles.css draws. */
const text: [string, string][] = [
  ...["bg", "surface", "bar", "input", "soft", "hover", "selected"].map((g) => ["text", g] as [string, string]),
  ...["surface", "bar", "soft", "hover", "selected"].map((g) => ["text2", g] as [string, string]),
  ...["bg", "surface", "bar", "input", "soft", "hover"].map((g) => ["muted", g] as [string, string]),
  ["on-button", "button"], ["on-red", "red"], ["surface", "ok"],
  ["link", "bg"], ["link", "surface"],
  ["ok", "surface"], ["warn", "surface"], ["red", "surface"], ["ok", "soft"], ["red", "soft"], ["ok", "bg"], ["red", "bg"],
  ["ok", "ok-soft"], ["warn", "warn-soft"], ["red", "red-soft"], ["text", "warn-soft"], ["text2", "warn-soft"], ["muted", "warn-soft"],
];
const shapes: [string, string][] = [
  ["field", "surface"], ["field", "input"], ["field", "bg"], ["field", "bar"], ["field", "soft"],
  ["accent", "surface"], ["accent", "bar"], ["mark", "selected"], ["mark", "surface"], ["red", "selected"], ["warn", "selected"], ["ok", "selected"], ["primary-2", "surface"],
  ["focus", "bg"], ["focus", "surface"], ["focus", "bar"], ["focus", "soft"], ["focus", "selected"],
  ["p-claude", "surface"], ["p-gemini", "surface"], ["p-claude", "soft"], ["p-gemini", "soft"],
];
const palettes: [string, Vars][] = [
  ...(Object.keys(themes) as Theme[]).flatMap((t) => [[t, themeVars(t)], [`${t} + colour blindness`, cb(t)]] as [string, Vars][]),
  ["high contrast", hc], ["high contrast + colour blindness", { ...hc, ...pick(/^:root\.a-contrast\.a-cb$/) }],
];

describe("contrast", () => {
  it.each(palettes)("%s: words at least 4.5, fields, icons and frames at least 3", (_, vars) => {
    const low = [...text.map((p) => [...p, 4.5] as const), ...shapes.map((p) => [...p, 3] as const)]
      .map(([a, b, need]) => ({ pair: `${a} on ${b}`, got: ratio(colour(`var(--${a})`, vars), colour(`var(--${b})`, vars)), need }))
      .filter((x) => x.got < x.need).map((x) => `${x.pair}: ${x.got.toFixed(2)} < ${x.need}`);
    expect(low).toEqual([]);
  });
  it("the values that the own-colour maths uses are the ones in tokens.css", () => {
    for (const t of Object.keys(themes) as Theme[]) {
      const v = themeVars(t);
      expect(themes[t]).toEqual({ bg: v.bg, surface: v.surface, text: v.text, button: v.button });
    }
  });
  it("an own colour always gets readable words on the button and a readable link; a colour close to the ground is reported", () => {
    for (const t of Object.keys(themes) as Theme[]) for (const own of ["#ffffff", "#000000", "#777777", "#ff0000", "#ffe600", "#1d1341", "#0066ff", "#16a34a"]) {
      const c = ownColour(own, t);
      expect(ratio(c.button, c.onButton)).toBeGreaterThanOrEqual(4.5);
      expect(Math.min(ratio(c.link, themes[t].surface), ratio(c.link, themes[t].bg))).toBeGreaterThanOrEqual(4.5);
    }
    expect(ownColour("#1d1341", "geeknet").seen).toBeLessThan(3);
    expect(ownColour("#ffe600", "geeknet").seen).toBeGreaterThan(3);
  });
});

describe("no colour and no small text outside the tokens", () => {
  // PictureMask draws real black and white pixels into the picture; PlanUsage is still to move its meter colours
  const allowed = new Set(["components/PictureMask.tsx", "components/PlanUsage.tsx"]);
  it("screens and parts take every colour by its name", () => {
    const bad = Object.keys(sources).filter((f) => f.endsWith(".tsx") && !allowed.has(f))
      .flatMap((f) => sources[f].split("\n").flatMap((l, i) => (/["'`(: ]#[0-9a-fA-F]{6}\b|["'`(: ]#[0-9a-fA-F]{3}["'`]|rgba?\(|gradient\(/.test(l) ? [`${f}:${i + 1}`] : [])));
    expect(css.length).toBeGreaterThan(1000);
    expect(bad).toEqual([]);
  });
  it("styles.css has no colours of its own, no gradients, and no text below 12 px", () => {
    const st = sources["styles.css"].replace(/\/\*[\s\S]*?\*\//g, "").replace(".mask-box { position: absolute; background: #000; }", "");
    expect(st.match(/#[0-9a-fA-F]{3,6}\b(?=[;\s,)])|rgba?\(|gradient\(/g) ?? []).toEqual([]);
    const sizes = [...st.matchAll(/font-size:\s*([^;!]+)/g)].map((m) => m[1].trim());
    expect(sizes.filter((s) => !/^var\(--t-(small|work|read|title|big)\)$/.test(s) && s !== "12px" && !s.startsWith("calc(16px"))).toEqual([]);
  });
});
