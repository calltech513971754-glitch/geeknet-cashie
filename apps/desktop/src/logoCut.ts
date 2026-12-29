// What leaves with a report is only the part of a logo that is seen. The picture he uploaded stays in the app's own
// settings, so he can still change the cut. The app refuses to make a report from a cut logo without this picture.
import { biz, type LogoInfo, type ReportRequest } from "./bizApi";
import { fit, seen, type LogoPlacement, type Which } from "./logoMath";

export const MAX_BYTES = 512 * 1024;

export async function openPicture(src: string): Promise<HTMLImageElement> {
  const img = new Image();
  img.src = src;
  await img.decode().catch(() => { throw new Error("הקובץ לא נפתח כתמונה."); });
  return img;
}

/** Draws a part of a picture as a new file: only these pixels, and nothing that a camera wrote beside them. */
export function redraw(img: HTMLImageElement, part: { x: number; y: number; w: number; h: number }, sizes: { w: number; h: number }[], type: string): string | null {
  const c = document.createElement("canvas"), g = c.getContext("2d");
  if (!g) return null;
  for (const s of sizes) {
    c.width = s.w;
    c.height = s.h;
    g.drawImage(img, part.x, part.y, part.w, part.h, 0, 0, s.w, s.h);
    // the kind stays: PNG keeps a see-through ground, and a photo stays small
    const out = c.toDataURL(type, 0.9);
    if ((out.length - out.indexOf(",")) * 0.75 <= MAX_BYTES) return out;
  }
  return null;
}

/** null = the whole picture is seen, so there is nothing to cut. */
export async function cutPicture(i: LogoInfo, p: LogoPlacement): Promise<string | null> {
  const s = seen(p, i);
  if (s.w === i.width && s.h === i.height) return null;
  const img = await openPicture(i.data_url), kx = img.naturalWidth / i.width, ky = img.naturalHeight / i.height;
  const sizes = [1, 0.7, 0.5, 0.35, 0.25].map((k) => ({ w: Math.max(1, Math.floor(s.w * k)), h: Math.max(1, Math.round((s.h * Math.max(1, Math.floor(s.w * k))) / s.w)) }));
  const out = redraw(img, { x: s.x * kx, y: s.y * ky, w: s.w * kx, h: s.h * ky }, sizes, i.data_url.startsWith("data:image/png") ? "image/png" : "image/jpeg");
  if (!out) throw new Error("לא הצלחנו לחתוך את הלוגו. אפשר לאפס את החיתוך בעריכת הלוגואים.");
  return out;
}

/** The same request, with the logos cut as they stand in this report. */
export async function withCuts<Q extends Pick<ReportRequest, "client_id" | "include_client_logo" | "logos" | "logo_cuts">>(q: Q): Promise<Q> {
  const info = await biz.reportLogos(q.client_id);
  const cut = (w: Which) => { const i = info[w], own = q.logos?.[w]; return i && (w === "business" || q.include_client_logo) ? cutPicture(i, own ? fit(own, i) : i.placement) : null; };
  const [business, client] = await Promise.all([cut("business"), cut("client")]);
  return business || client ? { ...q, logo_cuts: { business, client } } : q;
}
