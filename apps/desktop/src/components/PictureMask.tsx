// Hide details in a picture before it is sent: drag over a part to black it out. The covered pixels are really gone:
// the picture is redrawn with the boxes on it, also smaller and as JPEG, so nothing under a box travels.
import { Eraser, Undo2 } from "lucide-react";
import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { useT } from "../i18n";

export type Box = { x: number; y: number; w: number; h: number };
const MAX_SIDE = 1920;

/** Drag from any corner → a box inside 0..1 of the picture; null when it is too small to be meant. */
export function boxOf(a: { x: number; y: number }, b: { x: number; y: number }): Box | null {
  const c = (n: number) => Math.min(1, Math.max(0, n));
  const x = Math.min(c(a.x), c(b.x)), y = Math.min(c(a.y), c(b.y));
  const w = Math.max(c(a.x), c(b.x)) - x, h = Math.max(c(a.y), c(b.y)) - y;
  return w > 0.005 && h > 0.005 ? { x, y, w, h } : null;
}

/** The picture as it will be sent. */
export async function flatten(src: string, boxes: Box[]): Promise<string> {
  const img = new Image();
  img.src = src;
  await img.decode();
  const k = Math.min(1, MAX_SIDE / Math.max(img.naturalWidth, img.naturalHeight));
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(img.naturalWidth * k));
  c.height = Math.max(1, Math.round(img.naturalHeight * k));
  const g = c.getContext("2d");
  if (!g) throw new Error("canvas");
  g.fillStyle = "#fff";
  g.fillRect(0, 0, c.width, c.height);
  g.drawImage(img, 0, 0, c.width, c.height);
  g.fillStyle = "#000";
  for (const b of boxes) g.fillRect(Math.floor(b.x * c.width), Math.floor(b.y * c.height), Math.ceil(b.w * c.width) + 1, Math.ceil(b.h * c.height) + 1);
  for (const q of [0.85, 0.7, 0.5]) {
    const out = c.toDataURL("image/jpeg", q);
    if (out.length < 3_000_000) return out;
  }
  return c.toDataURL("image/jpeg", 0.3);
}

const STEP = 0.02;
/** The arrow keys on a cover: move it, or with Shift change its size. Null for any other key. */
export function nudge(b: Box, key: string, resize: boolean): Box | null {
  const d = ({ ArrowLeft: [-STEP, 0], ArrowRight: [STEP, 0], ArrowUp: [0, -STEP], ArrowDown: [0, STEP] } as Record<string, [number, number]>)[key];
  if (!d) return null;
  const c = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  return resize ? { ...b, w: c(b.w + d[0], STEP, 1 - b.x), h: c(b.h + d[1], STEP, 1 - b.y) } : { ...b, x: c(b.x + d[0], 0, 1 - b.w), y: c(b.y + d[1], 0, 1 - b.h) };
}

export function PictureMask({ src, boxes, onChange }: { src: string; boxes: Box[]; onChange: (b: Box[]) => void }) {
  const t = useT();
  const area = useRef<HTMLDivElement>(null);
  const [from, setFrom] = useState<{ x: number; y: number } | null>(null);
  const [now, setNow] = useState<Box | null>(null);
  useEffect(() => { setFrom(null); setNow(null); }, [src]);
  const at = (e: PointerEvent) => {
    const r = area.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height };
  };
  const key = (i: number) => (e: KeyboardEvent) => { const b = nudge(boxes[i], e.key, e.shiftKey); if (b) { e.preventDefault(); onChange(boxes.map((x, j) => (j === i ? b : x))); } };
  const pct = (b: Box) => ({ left: `${b.x * 100}%`, top: `${b.y * 100}%`, width: `${b.w * 100}%`, height: `${b.h * 100}%` });
  return (
    <div className="mask">
      <div ref={area} className="mask-area" dir="ltr" data-testid="mask-area"
        onPointerDown={(e) => { if (e.button) return; e.currentTarget.setPointerCapture?.(e.pointerId); setFrom(at(e)); }}
        onPointerMove={(e) => { if (from) setNow(boxOf(from, at(e))); }}
        onPointerUp={(e) => { const b = from && boxOf(from, at(e)); if (b) onChange([...boxes, b]); setFrom(null); setNow(null); }}
        onPointerCancel={() => { setFrom(null); setNow(null); }}>
        <img src={src} alt={t("mask_alt")} draggable={false} data-testid="bug-thumb" />
        {boxes.map((b, i) => <span key={i} className="mask-box" role="group" tabIndex={0} aria-label={t("mask_box", i + 1)} style={pct(b)} onKeyDown={key(i)} />)}
        {now && <span className="mask-box" style={pct(now)} />}
      </div>
      <p className="hint">{t("mask_help")}</p>
      <div className="row" style={{ gap: 8 }}>
        <button type="button" className="btn" onClick={() => { onChange([...boxes, { x: 0.35, y: 0.42, w: 0.3, h: 0.16 }]); window.setTimeout(() => area.current?.querySelector<HTMLElement>(".mask-box:last-of-type")?.focus()); }}><Eraser size={16} aria-hidden /> {t("mask_add")}</button>
        {boxes.length > 0 && <button className="btn" onClick={() => onChange(boxes.slice(0, -1))}><Undo2 size={16} aria-hidden /> {t("mask_undo")}</button>}
      </div>
    </div>
  );
}
