// The logos in the head of a report: the arithmetic (shared with Rust) and the editor, with the mouse and without it.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi, type Mock } from "vitest";
import cases from "../../../../crates/core/tests/fixtures/logo_cases.json";
import { biz, type ReportLogos, type ReportRequest } from "../bizApi";
import { LogoEditor, smallPicture } from "../components/LogoEditor";
import { withCuts } from "../logoCut";
import { auto, bounds, collisions, fit, frameStyle, HEAD_H, HEAD_W, pictureStyle, recrop, seen, type LogoPair } from "../logoMath";

afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });

const wide = { width: 560, height: 132 }, square = { width: 300, height: 300 };

describe("places of the logos", () => {
  it.each(cases.map((c) => [c.name, c] as const))("same numbers as in Rust: %s", (_n, c) => {
    const img = { width: c.img[0], height: c.img[1] };
    const p = c.place ? fit(c.place, img) : auto(img);
    for (const k of ["width", "x", "y", "rotation", "zoom"] as const) expect(Math.abs(p[k] - c.fit[k]), k).toBeLessThan(0.011);
    for (const k of ["x", "y", "w", "h"] as const) expect(Math.abs(p.crop[k] - c.fit.crop[k]), k).toBeLessThan(0.0002);
    const b = bounds(p, img);
    expect(Math.abs(b.w - c.bounds[0]) + Math.abs(b.h - c.bounds[1])).toBeLessThan(0.02);
    const s = seen(p, img);
    expect([s.x, s.y, s.w, s.h]).toEqual(c.seen);
    expect([b.w - HEAD_W, b.h - HEAD_H, b.w / 2 - p.x, p.x + b.w / 2 - HEAD_W, b.h / 2 - p.y, p.y + b.h / 2 - HEAD_H].every((over) => over < 0.001)).toBe(true);
    expect(fit(p, img)).toEqual(p);
  });

  it("the business logo is measured from the right and the customer's from the left", () => {
    expect(frameStyle(auto(wide), wide, "business")).toMatchObject({ right: "0%" });
    expect(frameStyle(auto(wide), wide, "client")).toMatchObject({ left: "0%" });
    // half of the picture at zoom 2: four times the frame, moved so that the crop's centre is in the middle
    expect(pictureStyle({ ...auto(wide), crop: { x: 0.5, y: 0, w: 0.5, h: 1 }, zoom: 2 })).toEqual({ left: "-250%", top: "-50%", width: "400%", height: "200%", clipPath: "inset(0% 0% 0% 50%)" });
  });

  it("a crop keeps the size of what is left", () => {
    const p = recrop({ ...auto(wide), width: 40 }, { x: 0, y: 0, w: 0.5, h: 1 }, wide);
    expect(p.width).toBe(20);
  });

  it("says what is covered, and says nothing for the automatic places", () => {
    const b = { p: auto(wide), img: wide }, c = { p: auto(square), img: square };
    expect(collisions(b, c)).toEqual([]);
    expect(collisions(b, null)).toEqual([]);
    expect(collisions({ ...b, p: fit({ ...b.p, x: 60 }, wide) }, c)).toEqual(["business_name"]);
    expect(collisions(b, { ...c, p: fit({ ...c.p, x: 89 }, square) })).toEqual(["client_name"]);
    expect(collisions(b, { ...c, p: fit({ ...c.p, x: 160 }, square) })).toEqual(["logos"]);
  });
});

describe("logo editor", () => {
  const info = (p: Partial<ReportLogos> = {}): ReportLogos => ({
    business_name: "GeekNet", business: { data_url: "data:image/png;base64,AA", ...wide, placement: auto(wide), saved: false, own: false },
    client: { data_url: "data:image/png;base64,BB", ...square, placement: auto(square), saved: false, own: true }, ...p,
  });
  let save: ReturnType<typeof vi.spyOn>, saved: Mock<(own: LogoPair | null) => void>, close: Mock<() => void>;
  const open = async (start: Parameters<typeof LogoEditor>[0]["start"] = null, i = info()) => {
    vi.spyOn(biz, "reportLogos").mockResolvedValue(i);
    save = vi.spyOn(biz, "saveLogoPlaces").mockResolvedValue();
    saved = vi.fn(); close = vi.fn();
    render(<LogoEditor clientId={1} start={start} onSaved={saved} onClose={close} />);
    const strip = await screen.findByTestId("head-strip");
    // 10 pixels for a millimetre
    vi.spyOn(strip, "getBoundingClientRect").mockReturnValue({ left: 0, top: 0, width: 1780, height: 260, right: 1780, bottom: 260, x: 0, y: 0, toJSON: () => "" });
  };
  const press = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
  const field = (label: string) => screen.getByLabelText(label) as HTMLInputElement;
  const last = (): LogoPair => save.mock.calls.at(-1)![1] as never;

  it("untouched logos stay automatic when saved", async () => {
    await open();
    press("שמירת הלוגואים");
    await waitFor(() => expect(saved).toHaveBeenCalledWith(null));
    expect(save).toHaveBeenCalledWith(1, { business: null, client: null });
    expect(close).toHaveBeenCalled();
  });

  it("drag moves each logo to where the pointer goes, and one undo takes the whole drag back", async () => {
    await open();
    // ten mm to the right: against the right edge already for one, further from the left edge for the other
    for (const [which, side] of [["business", "0"], ["client", "10"]] as const) {
      const l = screen.getByTestId(`logo-${which}`);
      fireEvent.pointerDown(l, { clientX: 500, clientY: 100, pointerId: 1 });
      for (const x of [530, 560, 600]) fireEvent.pointerMove(l, { clientX: x, clientY: 100, pointerId: 1 });
      fireEvent.pointerUp(l, { pointerId: 1 });
      expect(field("מהצד (מ״מ)").value, which).toBe(side);
    }
    press("ביטול צעד");
    expect(field("מהצד (מ״מ)").value).toBe("0");
    press("ביטול צעד");
    expect((screen.getByRole("button", { name: "ביטול צעד" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("a corner resizes around the middle", async () => {
    await open();
    const l = screen.getByTestId("logo-business"), corner = l.querySelector(".handle")!;
    vi.spyOn(l, "getBoundingClientRect").mockReturnValue({ left: 100, top: 100, width: 200, height: 0, right: 300, bottom: 100, x: 100, y: 100, toJSON: () => "" });
    fireEvent.pointerDown(corner, { clientX: 100, clientY: 100, pointerId: 1 });
    fireEvent.pointerMove(corner, { clientX: 150, clientY: 100, pointerId: 1 });
    expect(field("רוחב (מ״מ)").value).toBe("26");
  });

  it("everything works from the keyboard: move, size, zoom, turn", async () => {
    await open();
    const l = screen.getByRole("group", { name: "לוגו העסק" });
    l.focus();
    fireEvent.keyDown(l, { key: "ArrowLeft" }); // away from the right edge
    expect(field("מהצד (מ״מ)").value).toBe("1");
    fireEvent.keyDown(l, { key: "ArrowDown", shiftKey: true });
    expect(field("רוחב (מ״מ)").value).toBe("51");
    fireEvent.keyDown(l, { key: "+" });
    expect(field("זום (%)").value).toBe("110");
    fireEvent.keyDown(l, { key: "]" });
    expect(field("זווית (מעלות)").value).toBe("1");
    press("90° ימינה");
    expect(field("זווית (מעלות)").value).toBe("91");
    press("איפוס");
    expect([field("זווית (מעלות)").value, field("זום (%)").value, field("רוחב (מ״מ)").value]).toEqual(["0", "100", "52"]);
  });

  it("the wheel zooms, and number fields and the crop are saved", async () => {
    await open();
    fireEvent.wheel(screen.getByTestId("head-strip"), { deltaY: -100 });
    expect(field("זום (%)").value).toBe("106");
    fireEvent.change(field("רוחב (מ״מ)"), { target: { value: "40" } });
    press("חיתוך");
    fireEvent.change(field("חיתוך מימין (%)"), { target: { value: "25" } });
    const box = screen.getByRole("group", { name: "החלק שנשאר" });
    fireEvent.keyDown(box, { key: "ArrowRight" });
    press("שמירת הלוגואים");
    await waitFor(() => expect(save).toHaveBeenCalled());
    expect(last().business).toMatchObject({ width: 30, zoom: 1.06, crop: { x: 0.02, y: 0, w: 0.75, h: 1 } });
    expect(last().client).toBeNull();
  });

  it("a logo on the name is said at once", async () => {
    await open();
    expect(screen.queryByText(/מכסה את שם העסק/)).toBeNull();
    fireEvent.change(field("מהצד (מ״מ)"), { target: { value: "40" } });
    expect(screen.getByText(/לוגו העסק מכסה את שם העסק/)).toBeTruthy();
  });

  it("for this report only: nothing is remembered, and it opens again with those places", async () => {
    const own = { business: { ...auto(wide), x: 40 }, client: null };
    await open(own);
    expect(field("מהצד (מ״מ)").value).toBe("14");
    expect((screen.getByLabelText("רק לדוח הזה") as HTMLInputElement).checked).toBe(true);
    press("שמירת הלוגואים");
    await waitFor(() => expect(saved).toHaveBeenCalledWith(expect.objectContaining({ business: expect.objectContaining({ x: 40 }) })));
    expect(save).not.toHaveBeenCalled();
  });

  it("leaving with changes asks first", async () => {
    await open();
    press("זום פנימה");
    fireEvent.keyDown(window, { key: "Escape" });
    const d = within(await screen.findByRole("alertdialog"));
    expect(close).not.toHaveBeenCalled();
    fireEvent.click(d.getByText("יציאה בלי שמירה"));
    expect(close).toHaveBeenCalled();
  });

  it("a customer without a logo gets one here; removing asks first", async () => {
    await open(null, info({ client: null }));
    fireEvent.click(screen.getByRole("tab", { name: "לוגו הלקוח" }));
    expect(screen.getByText(/עוד אין לוגו/)).toBeTruthy();
    const put = vi.spyOn(biz, "setClientLogo").mockResolvedValue();
    vi.stubGlobal("Image", class { src = ""; naturalWidth = 300; naturalHeight = 300; decode() { return Promise.resolve(); } });
    vi.mocked(biz.reportLogos).mockResolvedValue(info());
    fireEvent.change(screen.getByLabelText("העלאת לוגו הלקוח"), { target: { files: [new File(["x"], "a.png", { type: "image/png" })] } });
    expect(await screen.findByText("לוגו הלקוח נשמר.")).toBeTruthy();
    expect(put).toHaveBeenCalledWith(1, expect.stringMatching(/^data:image\/png;base64,/));
    press("הסרה");
    expect(put).toHaveBeenCalledTimes(1);
    fireEvent.click(within(await screen.findByRole("alertdialog")).getByText("הסרת הלוגו"));
    await waitFor(() => expect(put).toHaveBeenLastCalledWith(1, null));
  });
});

describe("a picture that is too large", () => {
  let sizes: [number, number][] = [];
  beforeEach(() => {
    sizes = [];
    vi.stubGlobal("Image", class { src = ""; naturalWidth = 6000; naturalHeight = 3000; decode() { return Promise.resolve(); } });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage: () => {} } as never);
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockImplementation(function (this: HTMLCanvasElement) { sizes.push([this.width, this.height]); return "data:image/png;base64," + "A".repeat(this.width > 1200 ? 900_000 : 1000); });
  });
  it("is made smaller until it fits, in its own shape", async () => {
    const out = await smallPicture(new File(["x"], "a.png", { type: "image/png" }));
    expect(out.length).toBeLessThan(2000);
    expect(sizes).toEqual([[1600, 800], [1100, 550]]);
  });
  it("a photo with a place and a camera in it is drawn again, a plain one goes as it is", async () => {
    vi.stubGlobal("Image", class { src = ""; naturalWidth = 300; naturalHeight = 200; decode() { return Promise.resolve(); } });
    const jpeg = (...x: string[]) => new File(x, "a.jpg", { type: "image/jpeg" });
    expect(await smallPicture(jpeg("plain"))).toMatch(/^data:image\/jpeg;base64,cGxhaW4=/);
    expect(sizes).toEqual([]);
    expect(await smallPicture(jpeg("xxExif\0\0place"))).toMatch(/^data:image\/png;base64,A+$/);
    expect(sizes).toEqual([[300, 200]]);
  });
  it("another kind of file is refused with a reason", async () => {
    await expect(smallPicture(new File(["<svg/>"], "a.svg", { type: "image/svg+xml" }))).rejects.toThrow("PNG או JPEG");
  });
});

describe("the logos of a report", () => {
  const request: ReportRequest = { client_id: 1, project_id: null, period_start: "2026-12-01", period_end: "2026-12-31", ai_exposure: "detailed", show_internal_cost: true, include_client_logo: true, note: null };
  const crop = { x: 0.25, y: 0, w: 0.5, h: 1 };
  const drawn: unknown[][] = [];
  beforeEach(() => {
    drawn.length = 0;
    vi.stubGlobal("Image", class { src = ""; naturalWidth = 300; naturalHeight = 300; decode() { return Promise.resolve(); } });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({ drawImage: (_i: unknown, ...a: number[]) => drawn.push(a) } as never);
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockImplementation(function (this: HTMLCanvasElement, type?: string) { return `data:${type};base64,${this.width}x${this.height}`; });
    vi.spyOn(biz, "reportLogos").mockResolvedValue({
      business_name: "GeekNet", business: { data_url: "data:image/png;base64,AA", ...wide, placement: auto(wide), saved: false, own: false },
      client: { data_url: "data:image/jpeg;base64,BB", ...square, placement: fit({ ...auto(square), crop }, square), saved: true, own: true },
    });
  });
  it("hold only the pixels that are seen", async () => {
    const q = await withCuts(request);
    expect(q.logo_cuts).toEqual({ business: null, client: "data:image/jpeg;base64,150x300" });
    expect(drawn).toEqual([[75, 0, 150, 300, 0, 0, 150, 300]]);
  });
  it("a place for this report only decides, and zoom hides too", async () => {
    const q = await withCuts({ ...request, logos: { business: null, client: { ...auto(square), zoom: 2 } } });
    expect(q.logo_cuts!.client).toBe("data:image/jpeg;base64,150x150");
    expect(await withCuts({ ...request, logos: { business: null, client: auto(square) } })).not.toHaveProperty("logo_cuts");
    expect(await withCuts({ ...request, include_client_logo: false })).not.toHaveProperty("logo_cuts");
  });
  it("a cut that can't be made is said, and nothing goes on without it", async () => {
    vi.mocked(HTMLCanvasElement.prototype.getContext).mockReturnValue(null);
    await expect(withCuts(request)).rejects.toThrow("לא הצלחנו לחתוך");
  });
});
