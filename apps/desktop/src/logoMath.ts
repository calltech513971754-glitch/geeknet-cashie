// Where a logo stands in the head of a report. The same arithmetic as crates/core/src/logoplace.rs, which has the last
// word: both sides are tested against crates/core/tests/fixtures/logo_cases.json.
import type { CSSProperties } from "react";

export type Crop = { x: number; y: number; w: number; h: number };
/** Lengths in mm. x: from the logo's own side of the page to its centre. y: from the top of the strip to its centre. */
export type LogoPlacement = { crop: Crop; width: number; x: number; y: number; rotation: number; zoom: number };
export type LogoPair = { business: LogoPlacement | null; client: LogoPlacement | null };
/** The logos with only the part that is seen, for one report. null = nothing was cut. */
export type LogoCuts = { business: string | null; client: string | null };
export type Which = keyof LogoPair;
/** Pixels of the picture; only the ratio matters. */
export type Img = { width: number; height: number };

export const HEAD_W = 178, HEAD_H = 26, NAME_W = 58;
const AUTO_W = 52, AUTO_H = 20, MIN_W = 5;

const within = (v: number, lo: number, hi: number, other: number) => (Number.isFinite(v) ? Math.min(Math.max(v, lo), Math.max(hi, lo)) : other);
/** Halves go away from zero, as in Rust. */
const round = (v: number, k: number) => (Math.sign(v) * Math.round(Math.abs(v * k))) / k || 0;

export const auto = (img: Img): LogoPlacement => {
  const width = Math.min(AUTO_W, (AUTO_H * img.width) / img.height);
  return fit({ crop: { x: 0, y: 0, w: 1, h: 1 }, width, x: width / 2, y: HEAD_H / 2, rotation: 0, zoom: 1 }, img);
};

/** Width and height of the frame before the turn. */
export const frame = (p: LogoPlacement, img: Img) => ({ w: p.width, h: (p.width * p.crop.h * img.height) / (p.crop.w * img.width) });

/** Width and height of the box around the turned frame. */
export function bounds(p: LogoPlacement, img: Img) {
  const { w, h } = frame(p, img), a = (p.rotation * Math.PI) / 180, s = Math.abs(Math.sin(a)), c = Math.abs(Math.cos(a));
  return { w: w * c + h * s, h: w * s + h * c };
}

/** Every number inside its limits and the whole logo inside the strip. */
export function fit(p: LogoPlacement, img: Img): LogoPlacement {
  const w = round(within(p.crop.w, 0.05, 1, 1), 1e4), h = round(within(p.crop.h, 0.05, 1, 1), 1e4);
  const r = Number.isFinite(p.rotation) ? p.rotation : 0;
  const out: LogoPlacement = {
    crop: { x: round(within(p.crop.x, 0, 1 - w, 0), 1e4), y: round(within(p.crop.y, 0, 1 - h, 0), 1e4), w, h },
    zoom: round(within(p.zoom, 0.25, 4, 1), 1e2),
    rotation: round(Math.abs(r) > 180 ? r - 360 * round(r / 360, 1) : r, 10),
    width: within(p.width, MIN_W, HEAD_W, AUTO_W),
    x: 0, y: 0,
  };
  let b = bounds(out, img);
  const scale = Math.min(HEAD_W / b.w, HEAD_H / b.h);
  // made smaller: rounded down and finely, because a very tall picture turns 0.01 mm of width into a whole mm
  out.width = scale < 1 ? Math.max(Math.floor(out.width * scale * 1e4 + 1e-6) / 1e4, 1e-4) : round(out.width, 1e4);
  b = bounds(out, img);
  out.x = round(within(p.x, b.w / 2, HEAD_W - b.w / 2, b.w / 2), 1e4);
  out.y = round(within(p.y, b.h / 2, HEAD_H - b.h / 2, HEAD_H / 2), 1e4);
  return out;
}

/** The whole pixels of the picture that are seen. A pixel that is seen in part is left out. */
export function seen(p: LogoPlacement, img: Img) {
  const zoom = Math.max(p.zoom, 1);
  const side = (from: number, size: number, all: number) => {
    const s = size / zoom, a = Math.max(Math.min(Math.ceil((from + (size - s) / 2) * all - 1e-6), all - 1), 0);
    return [a, Math.max(Math.min(Math.floor((from + (size + s) / 2) * all + 1e-6), all) - a, 1)];
  };
  const [x, w] = side(p.crop.x, p.crop.w, img.width), [y, h] = side(p.crop.y, p.crop.h, img.height);
  return { x, y, w, h };
}

/** Another crop: what is still seen keeps its size on the page. */
export const recrop = (p: LogoPlacement, crop: Crop, img: Img): LogoPlacement => fit({ ...p, crop, width: (p.width * crop.w) / p.crop.w }, img);

const pct = (v: number) => `${v * 100}%`;
/** The frame and the picture as shares of the strip, so the editor needs no measuring. */
export function frameStyle(p: LogoPlacement, img: Img, which: Which): CSSProperties {
  const { w, h } = frame(p, img);
  return { [which === "business" ? "right" : "left"]: pct((p.x - w / 2) / HEAD_W), top: pct((p.y - h / 2) / HEAD_H), width: pct(w / HEAD_W), height: pct(h / HEAD_H), transform: `rotate(${p.rotation}deg)` };
}
export function pictureStyle({ crop: c, zoom }: LogoPlacement): CSSProperties {
  const w = zoom / c.w, h = zoom / c.h;
  return { left: pct(0.5 - (c.x + c.w / 2) * w), top: pct(0.5 - (c.y + c.h / 2) * h), width: pct(w), height: pct(h), clipPath: `inset(${pct(c.y)} ${pct(1 - c.x - c.w)} ${pct(1 - c.y - c.h)} ${pct(c.x)})` };
}

export type Collision = "business_name" | "client_name" | "logos";
/** What the logos cover: the business name in the middle, or each other. */
export function collisions(business: { p: LogoPlacement; img: Img } | null, client: { p: LogoPlacement; img: Img } | null): Collision[] {
  const edge = (HEAD_W - NAME_W) / 2, inner = (l: { p: LogoPlacement; img: Img } | null) => (l ? l.p.x + bounds(l.p, l.img).w / 2 : 0);
  const near = 0.05, out: Collision[] = [];
  const covers = (l: { p: LogoPlacement; img: Img } | null) => !!l && inner(l) > edge + near && l.p.x - bounds(l.p, l.img).w / 2 < edge + NAME_W - near;
  if (covers(business)) out.push("business_name");
  if (covers(client)) out.push("client_name");
  if (business && client) {
    const b = bounds(business.p, business.img), c = bounds(client.p, client.img);
    const dx = Math.abs(HEAD_W - business.p.x - client.p.x), dy = Math.abs(business.p.y - client.p.y);
    if (dx < (b.w + c.w) / 2 - near && dy < (b.h + c.h) / 2 - near) out.push("logos");
  }
  return out;
}
