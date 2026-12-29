// Hide details in a picture before it is sent: drag over a part to black it out. The covered pixels are really gone:
// the picture is redrawn with the boxes on it, also smaller and as JPEG, so nothing under a box travels.
import { Eraser, Undo2 } from "lucide-react";
import { useEffect, useRef, useState, type PointerEvent } from "react";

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

export function PictureMask({ src, boxes, onChange }: { src: string; boxes: Box[]; onChange: (b: Box[]) => void }) {
  const area = useRef<HTMLDivElement>(null);
  const [from, setFrom] = useState<{ x: number; y: number } | null>(null);
  const [now, setNow] = useState<Box | null>(null);
  useEffect(() => { setFrom(null); setNow(null); }, [src]);
  const at = (e: PointerEvent) => {
    const r = area.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height };
  };
  const pct = (b: Box) => ({ left: `${b.x * 100}%`, top: `${b.y * 100}%`, width: `${b.w * 100}%`, height: `${b.h * 100}%` });
  return (
    <div className="mask">
      <div ref={area} className="mask-area" dir="ltr" data-testid="mask-area"
        onPointerDown={(e) => { if (e.button) return; e.currentTarget.setPointerCapture?.(e.pointerId); setFrom(at(e)); }}
        onPointerMove={(e) => { if (from) setNow(boxOf(from, at(e))); }}
        onPointerUp={(e) => { const b = from && boxOf(from, at(e)); if (b) onChange([...boxes, b]); setFrom(null); setNow(null); }}
        onPointerCancel={() => { setFrom(null); setNow(null); }}>
        <img src={src} alt="התמונה שתישלח" draggable={false} data-testid="bug-thumb" />
        {[...boxes, ...(now ? [now] : [])].map((b, i) => <span key={i} className="mask-box" style={pct(b)} />)}
      </div>
      <div className="row" style={{ gap: 8 }}>
        <span className="hint" style={{ margin: 0 }}><Eraser size={14} aria-hidden /> להסתרת פרט: גוררים עליו עם העכבר, והוא נמחק מהתמונה שנשלחת.</span>
        {boxes.length > 0 && <button className="btn" onClick={() => onChange(boxes.slice(0, -1))}><Undo2 size={14} aria-hidden /> ביטול ההסתרה האחרונה</button>}
      </div>
    </div>
  );
}
