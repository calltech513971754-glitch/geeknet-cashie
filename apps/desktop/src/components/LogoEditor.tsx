// The head of a report at its real proportions, with the two logos on it: drag, resize, crop, turn, zoom. Everything
// can also be done with the keyboard and in number fields. The pictures are not changed: only their place is saved, and a
// report gets a new picture of the part that is seen (logoCut.ts).
import { Crop as CropIcon, ImagePlus, RotateCcw, RotateCw, Trash2, Undo2, ZoomIn, ZoomOut } from "lucide-react";
import { useEffect, useLayoutEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent as RPointerEvent } from "react";
import { biz, type LogoInfo, type ReportLogos } from "../bizApi";
import { auto, bounds, collisions, fit, frameStyle, HEAD_H, HEAD_W, NAME_W, pictureStyle, recrop, type Collision, type Crop, type LogoPair, type LogoPlacement, type Which } from "../logoMath";
import { MAX_BYTES, openPicture, redraw } from "../logoCut";
import { BizDialog } from "./BizDialog";
import { nudge } from "./PictureMask";
import { Empty, Loading, SubTabs } from "./common";

const MAX_SIDE = 4000;
const names: Record<Which, string> = { business: "לוגו העסק", client: "לוגו הלקוח" };
const say: Record<Collision, string> = { business_name: "לוגו העסק מכסה את שם העסק.", client_name: "לוגו הלקוח מכסה את שם העסק.", logos: "הלוגואים מכסים זה את זה." };
const err = (e: unknown) => String(e).replace(/^Error:\s*/, "").replace(/^invalid:\s*/, "");

const read = (f: Blob) => new Promise<string>((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result)); r.onerror = () => no(new Error("הקובץ לא נקרא")); r.readAsDataURL(f); });

/** A photo can say "show me turned" and carry a place and a camera (EXIF): it is drawn again as it is seen. */
const hasExif = (src: string) => { try { return atob(src.slice(src.indexOf(",") + 1, src.indexOf(",") + 1 + 4 * 40_000)).includes("Exif\0"); } catch { return false; } };

/** A picture that fits the limits goes as it is. A larger one is made smaller here, and never cut. */
export async function smallPicture(f: File): Promise<string> {
  if (f.type !== "image/png" && f.type !== "image/jpeg") throw new Error("אפשר להעלות רק תמונת PNG או JPEG.");
  if (f.size > 40 * 1024 * 1024) throw new Error("התמונה גדולה מ־40MB.");
  const src = await read(f);
  const img = await openPicture(src), w = img.naturalWidth, h = img.naturalHeight, side = Math.max(w, h);
  if (f.size <= MAX_BYTES && side <= MAX_SIDE && !(f.type === "image/jpeg" && hasExif(src))) return src;
  const sizes = [1600, 1100, 750, 500].map((max) => Math.min(1, max / side)).map((k) => ({ w: Math.max(1, Math.round(w * k)), h: Math.max(1, Math.round(h * k)) }));
  const out = redraw(img, { x: 0, y: 0, w, h }, sizes, f.type);
  if (!out) throw new Error("לא הצלחנו להכין את התמונה. אפשר לנסות תמונה קטנה יותר, עד 512KB.");
  return out;
}

function Num({ label, value, set, min, max, step = 1 }: { label: string; value: number; set: (v: number) => void; min: number; max: number; step?: number }) {
  const [typed, setTyped] = useState<string | null>(null);
  return (
    <label>{label}
      <input type="number" dir="ltr" min={min} max={max} step={step} value={typed ?? String(Math.round(value * 10) / 10)}
        onChange={(e) => { setTyped(e.target.value); const v = Number(e.target.value); if (e.target.value.trim() !== "" && Number.isFinite(v)) set(Math.min(max, Math.max(min, v))); }}
        onBlur={() => setTyped(null)} />
    </label>
  );
}

const corners = [["nw", 0, 0], ["ne", 1, 0], ["sw", 0, 1], ["se", 1, 1]] as const;

/** `start`: places that hold for this report only. `onSaved` null = remembered for the next reports too. */
export function LogoEditor({ clientId, start, onSaved, onClose }: { clientId: number; start: LogoPair | null; onSaved: (own: LogoPair | null) => void; onClose: () => void }) {
  const [info, setInfo] = useState<ReportLogos | null>(null);
  const [places, setPlaces] = useState<LogoPair>({ business: null, client: null });
  const [past, setPast] = useState<LogoPair[]>([]);
  const [which, setWhich] = useState<Which>("business");
  const [cropping, setCropping] = useState(false);
  const [once, setOnce] = useState(start != null);
  const [msg, setMsg] = useState<string | null>(null);
  const [removing, setRemoving] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const strip = useRef<HTMLDivElement>(null), picture = useRef<HTMLDivElement>(null);
  const last = useRef({ group: "", at: 0 });
  const help = useId();

  const place = (i: LogoInfo | null, own?: LogoPlacement | null) => (i ? (own ? fit(own, i) : i.placement) : null);
  useEffect(() => {
    let live = true;
    biz.reportLogos(clientId).then((r) => { if (live) { setInfo(r); setPlaces({ business: place(r.business, start?.business), client: place(r.client, start?.client) }); } }, (e) => { if (live) setMsg(err(e)); });
    return () => { live = false; };
  }, [clientId]); // eslint-disable-line react-hooks/exhaustive-deps

  const img = info?.[which] ?? null, p = places[which];
  /** One step back for each action. Small steps of one kind that follow quickly (wheel, slider, keys) are one action. */
  const change = (next: LogoPlacement, group: string) => {
    if (!img) return;
    const now = Date.now(), same = last.current.group === `${which}:${group}` && now - last.current.at < 900;
    last.current = { group: `${which}:${group}`, at: now };
    if (!same) setPast((x) => [...x.slice(-49), places]);
    setPlaces({ ...places, [which]: fit(next, img) });
  };
  const undo = () => { const back = past[past.length - 1]; if (back) { setPlaces(back); setPast(past.slice(0, -1)); last.current.group = ""; } };

  // ---- drag. The start is kept, so a long drag does not gather rounding.
  const drag = useRef<{ id: string; x: number; y: number; from: LogoPlacement; move: (dx: number, dy: number, e: RPointerEvent) => LogoPlacement } | null>(null);
  const grab = (e: RPointerEvent, from: LogoPlacement, move: (dx: number, dy: number, e: RPointerEvent) => LogoPlacement) => {
    if (e.button) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture?.(e.pointerId);
    drag.current = { id: `drag${e.timeStamp}`, x: e.clientX, y: e.clientY, from, move };
  };
  const dragging = {
    onPointerMove: (e: RPointerEvent) => { const d = drag.current; if (d) { last.current.at = Date.now(); change(d.move(e.clientX - d.x, e.clientY - d.y, e), d.id); } },
    onPointerUp: () => { drag.current = null; },
    onPointerCancel: () => { drag.current = null; },
  };
  const mm = () => HEAD_W / (strip.current?.getBoundingClientRect().width || HEAD_W);
  const out = (w: Which) => (w === "business" ? -1 : 1); // the business logo is measured from the right
  const grabLogo = (w: Which) => (e: RPointerEvent) => {
    const from = places[w];
    setWhich(w);
    if (from) grab(e, from, (dx, dy) => ({ ...from, x: from.x + dx * mm() * out(w), y: from.y + dy * mm() }));
  };
  const grabCorner = (e: RPointerEvent) => {
    if (!p) return;
    const box = (e.currentTarget as HTMLElement).parentElement!.getBoundingClientRect(), cx = box.left + box.width / 2, cy = box.top + box.height / 2;
    const reach = Math.max(4, Math.hypot(e.clientX - cx, e.clientY - cy)), from = p;
    grab(e, from, (_x, _y, now) => ({ ...from, width: (from.width * Math.hypot(now.clientX - cx, now.clientY - cy)) / reach }));
  };
  const grabCrop = (cx: number | null, cy: number | null) => (e: RPointerEvent) => {
    const r = picture.current?.getBoundingClientRect();
    if (!p || !img || !r?.width) return;
    const from = p, c = p.crop;
    grab(e, from, (dxPx, dyPx) => {
      const dx = dxPx / r.width, dy = dyPx / r.height, lim = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
      if (cx == null || cy == null) return recrop(from, { ...c, x: lim(c.x + dx, 0, 1 - c.w), y: lim(c.y + dy, 0, 1 - c.h) }, img);
      const x0 = cx ? c.x : lim(c.x + dx, 0, c.x + c.w - 0.05), x1 = cx ? lim(c.x + c.w + dx, c.x + 0.05, 1) : c.x + c.w;
      const y0 = cy ? c.y : lim(c.y + dy, 0, c.y + c.h - 0.05), y1 = cy ? lim(c.y + c.h + dy, c.y + 0.05, 1) : c.y + c.h;
      return recrop(from, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }, img);
    });
  };

  const zoom = (k: number) => { if (p) change({ ...p, zoom: p.zoom * k }, "zoom"); };
  const wheel = useRef(zoom);
  // layout effects: the wheel works from the moment the strip is seen, not a moment later on a busy computer
  useLayoutEffect(() => { wheel.current = zoom; });
  const ready = info != null && !cropping;
  useLayoutEffect(() => {
    // React's own wheel listener can't stop the window from scrolling
    const el = strip.current;
    const on = (e: WheelEvent) => { e.preventDefault(); wheel.current(e.deltaY < 0 ? 1.06 : 1 / 1.06); };
    el?.addEventListener("wheel", on, { passive: false });
    return () => el?.removeEventListener("wheel", on);
  }, [ready]);

  const key = (w: Which) => (e: KeyboardEvent) => {
    const q = places[w];
    if (!q || w !== which) return;
    const d = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
    if (d) { e.preventDefault(); change(e.shiftKey ? { ...q, width: q.width + (d[0] || -d[1]) } : { ...q, x: q.x + d[0] * out(w), y: q.y + d[1] }, "key"); }
    else if (e.key === "+" || e.key === "=" || e.key === "-") { e.preventDefault(); zoom(e.key === "-" ? 1 / 1.1 : 1.1); }
    else if (e.key === "[" || e.key === "]") { e.preventDefault(); change({ ...q, rotation: q.rotation + (e.key === "]" ? 1 : -1) }, "key"); }
  };

  /** Another picture is saved at once, and stands in the automatic place. The other logo keeps what he did here. */
  const setPicture = async (data: string | null) => {
    const w = which;
    try {
      await (w === "business" ? biz.setBrandLogo(data) : biz.setClientLogo(clientId, data));
      const r = await biz.reportLogos(clientId);
      setInfo(r);
      setPlaces((x) => ({ ...x, [w]: place(r[w]) }));
      setPast([]);
      setCropping(false);
      setMsg(data ? `${names[w]} נשמר.` : `${names[w]} הוסר.`);
    } catch (e) { setMsg(err(e)); }
  };
  const upload = async (f: File | undefined) => { if (f) try { await setPicture(await smallPicture(f)); } catch (e) { setMsg(err(e)); } };

  const save = async () => {
    if (!info) return;
    const own = (w: Which) => { const i = info[w], q = places[w]; return i && q && JSON.stringify(q) !== JSON.stringify(auto(i)) ? q : null; };
    try {
      if (once) onSaved(places);
      else { await biz.saveLogoPlaces(clientId, { business: own("business"), client: own("client") }); onSaved(null); }
      onClose();
    } catch (e) { setMsg(err(e)); }
  };

  const both = (w: Which) => { const i = info?.[w], q = places[w]; return i && q ? { p: q, img: i } : null; };
  const hits = info ? collisions(both("business"), both("client")) : [];
  const b = p && img ? bounds(p, img) : null;
  const cut = (c: Partial<{ l: number; r: number; t: number; b: number }>) => {
    if (!p || !img) return;
    const now = { l: p.crop.x, t: p.crop.y, r: 1 - p.crop.x - p.crop.w, b: 1 - p.crop.y - p.crop.h, ...c };
    change(recrop(p, { x: now.l, y: now.t, w: Math.max(0.05, 1 - now.l - now.r), h: Math.max(0.05, 1 - now.t - now.b) } satisfies Crop, img), "cut");
  };

  return (
    <BizDialog title="עריכת הלוגואים" onClose={() => { if (past.length) setLeaving(true); else onClose(); }} className="logo-dialog">
      {!info ? (msg ? <p role="alert">{msg}</p> : <Loading />) : (
        <>
          <SubTabs label="איזה לוגו" tabs={[["business", names.business], ["client", names.client]]} value={which} onChange={(w) => { setWhich(w); setCropping(false); }} />
          {cropping && img && p ? (
            <div className="crop-stage" dir="ltr">
              <div ref={picture} className="crop-picture" {...dragging}>
                <img src={img.data_url} alt={names[which]} draggable={false} />
                <div className="crop-box" role="group" tabIndex={0} aria-label="החלק שנשאר" aria-describedby={help} style={{ left: `${p.crop.x * 100}%`, top: `${p.crop.y * 100}%`, width: `${p.crop.w * 100}%`, height: `${p.crop.h * 100}%` }}
                  onPointerDown={grabCrop(null, null)} onKeyDown={(e) => { const c = nudge(p.crop, e.key, e.shiftKey); if (c) { e.preventDefault(); change(recrop(p, c, img), "key"); } }}>
                  {corners.map(([k, x, y]) => <i key={k} className={`handle ${k}`} aria-hidden onPointerDown={grabCrop(x, y)} />)}
                </div>
              </div>
            </div>
          ) : (
            <div className="head-stage" dir="ltr">
              <div ref={strip} className="head-strip" style={{ aspectRatio: `${HEAD_W} / ${HEAD_H}` }} data-testid="head-strip" {...dragging}>
                <div className="head-name" style={{ width: `${(NAME_W / HEAD_W) * 100}%` }}><bdi>{info.business_name}</bdi></div>
                {(["business", "client"] as const).map((w) => {
                  const i = info[w], q = places[w];
                  return i && q && (
                    <div key={w} className={`head-logo ${w === which ? "on" : ""}`} role="group" tabIndex={0} aria-label={names[w]} aria-describedby={help} style={frameStyle(q, i, w)} data-testid={`logo-${w}`}
                      onFocus={() => setWhich(w)} onPointerDown={grabLogo(w)} onKeyDown={key(w)}>
                      <span className="head-clip"><img src={i.data_url} alt="" draggable={false} style={pictureStyle(q)} /></span>
                      {w === which && corners.map(([k]) => <i key={k} className={`handle ${k}`} aria-hidden onPointerDown={grabCorner} />)}
                    </div>
                  );
                })}
              </div>
            </div>
          )}
          <p id={help} className="hint">{cropping ? "גוררים את המסגרת או את הפינות. במקלדת: חיצים מזיזים, Shift עם חיצים משנה גודל." : "גוררים כדי להזיז, וגוררים פינה כדי לשנות גודל. זום (גם בגלגלת) מקרב את התמונה בתוך המסגרת, ומה שיוצא ממנה נחתך. במקלדת: חיצים מזיזים, Shift עם חיצים משנה גודל, פלוס ומינוס לזום, סוגריים מרובעים לסיבוב."}</p>
          {hits.length > 0 && !cropping && <p className="badge warn logo-hits" role="status">{hits.map((h) => say[h]).join(" ")}</p>}
          <div className="row">
            <label className="btn"><ImagePlus aria-hidden /> {img?.own ? "החלפת הלוגו" : "העלאת לוגו"}<input type="file" className="file-in-label" aria-label={`העלאת ${names[which]}`} accept="image/png,image/jpeg" onChange={(e) => { void upload(e.target.files?.[0]); e.target.value = ""; }} /></label>
            {img?.own && <button className="btn" onClick={() => setRemoving(true)}><Trash2 aria-hidden /> הסרה</button>}
            {img && p && <>
              <button className="btn" aria-pressed={cropping} onClick={() => setCropping(!cropping)}><CropIcon aria-hidden /> חיתוך</button>
              <button className="btn" onClick={() => zoom(1.1)}><ZoomIn aria-hidden /> זום פנימה</button>
              <button className="btn" onClick={() => zoom(1 / 1.1)}><ZoomOut aria-hidden /> זום החוצה</button>
              <button className="btn" onClick={() => change({ ...p, rotation: p.rotation + 90 }, "turn+")}><RotateCw aria-hidden /> 90° ימינה</button>
              <button className="btn" onClick={() => change({ ...p, rotation: p.rotation - 90 }, "turn-")}><RotateCcw aria-hidden /> 90° שמאלה</button>
              <button className="btn" onClick={() => change(auto(img), "reset")}>איפוס</button>
            </>}
            <button className="btn" disabled={!past.length} title={past.length ? undefined : "עוד לא שונה כלום"} onClick={undo}><Undo2 aria-hidden /> ביטול צעד</button>
          </div>
          {img && p && b ? (
            <div className="logo-fields">
              <label className="logo-turn">זווית<input type="range" min={-180} max={180} step={1} value={p.rotation} onChange={(e) => change({ ...p, rotation: Number(e.target.value) }, "slider")} /></label>
              <Num label="זווית (מעלות)" min={-180} max={180} value={p.rotation} set={(v) => change({ ...p, rotation: v }, "num")} />
              <Num label="רוחב (מ״מ)" min={5} max={HEAD_W} value={p.width} set={(v) => change({ ...p, width: v }, "num")} />
              <Num label="זום (%)" min={25} max={400} step={5} value={p.zoom * 100} set={(v) => change({ ...p, zoom: v / 100 }, "num")} />
              <Num label="מהצד (מ״מ)" min={0} max={HEAD_W} value={p.x - b.w / 2} set={(v) => change({ ...p, x: v + b.w / 2 }, "num")} />
              <Num label="מלמעלה (מ״מ)" min={0} max={HEAD_H} value={p.y - b.h / 2} set={(v) => change({ ...p, y: v + b.h / 2 }, "num")} />
              {cropping && <>
                <Num label="חיתוך מימין (%)" min={0} max={95} value={(1 - p.crop.x - p.crop.w) * 100} set={(v) => cut({ r: Math.min(v / 100, 0.95 - p.crop.x) })} />
                <Num label="חיתוך משמאל (%)" min={0} max={95} value={p.crop.x * 100} set={(v) => cut({ l: Math.min(v / 100, p.crop.x + p.crop.w - 0.05) })} />
                <Num label="חיתוך מלמעלה (%)" min={0} max={95} value={p.crop.y * 100} set={(v) => cut({ t: Math.min(v / 100, p.crop.y + p.crop.h - 0.05) })} />
                <Num label="חיתוך מלמטה (%)" min={0} max={95} value={(1 - p.crop.y - p.crop.h) * 100} set={(v) => cut({ b: Math.min(v / 100, 0.95 - p.crop.y) })} />
              </>}
            </div>
          ) : <Empty>{which === "client" ? "ללקוח הזה עוד אין לוגו. אפשר להעלות PNG או JPEG." : "לוגו העסק לא נקרא. אפשר להעלות PNG או JPEG."}</Empty>}
          {msg && <p className="hint" role="status">{msg}</p>}
          <fieldset className="logo-scope">
            <legend>איפה לשמור את המקום</legend>
            <label><input type="radio" name={help} checked={!once} onChange={() => setOnce(false)} /> לזכור גם לדוחות הבאים</label>
            <label><input type="radio" name={help} checked={once} onChange={() => setOnce(true)} /> רק לדוח הזה</label>
          </fieldset>
          <div className="actions">
            <button className="btn primary" onClick={() => void save()}>שמירת הלוגואים</button>
            <button className="btn" onClick={onClose}>ביטול</button>
          </div>
          {leaving && (
            <BizDialog title="לצאת בלי לשמור?" role="alertdialog" onClose={() => setLeaving(false)}>
              <p>המקום החדש של הלוגואים עוד לא נשמר.</p>
              <div className="actions">
                <button className="btn primary" onClick={() => setLeaving(false)}>חזרה לעריכה</button>
                <button className="btn" onClick={onClose}>יציאה בלי שמירה</button>
              </div>
            </BizDialog>
          )}
          {removing && (
            <BizDialog title={`הסרת ${names[which]}`} role="alertdialog" onClose={() => setRemoving(false)}>
              <p>{which === "business" ? "הלוגו יוסר מכל הדוחות הבאים, ובמקומו יופיע הלוגו של GeekNet. דוחות שכבר הופקו לא ישתנו." : "הלוגו יוסר מכרטיס הלקוח. דוחות שכבר הופקו לא ישתנו."}</p>
              <div className="actions">
                <button className="btn danger solid" onClick={() => { setRemoving(false); void setPicture(null); }}>הסרת הלוגו</button>
                <button className="btn" onClick={() => setRemoving(false)}>ביטול</button>
              </div>
            </BizDialog>
          )}
        </>
      )}
    </BizDialog>
  );
}
