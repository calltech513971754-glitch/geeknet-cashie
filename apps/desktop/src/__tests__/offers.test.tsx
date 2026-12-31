import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { ilDate, ilTime, leftText, offersApi, offerWords } from "../offers";
import { resetPreviewOffers } from "../previewOffers";

beforeEach(() => { resetPreviewOffers(); localStorage.setItem("preview_offers", "new"); localStorage.setItem("lang", "he"); });
afterEach(() => { cleanup(); localStorage.clear(); resetPreviewOffers(); vi.restoreAllMocks(); });
const popup = () => screen.findByTestId("offer-popup");

describe("offers pop-up", () => {
  it("stays on Esc and on a click outside, and closes only after every offer is answered", async () => {
    render(<App />);
    const box = await popup();
    expect(box.textContent).toContain("1 מתוך 3");
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.keyDown(box, { key: "Escape" });
    fireEvent.click(box.parentElement!);
    expect(screen.getByTestId("offer-popup")).toBeTruthy();
    fireEvent.click(within(box).getByText("אישור צפייה"));
    await waitFor(() => expect(screen.getByTestId("offer-popup").textContent).toContain("חודש חינם"));
    fireEvent.click(within(screen.getByTestId("offer-popup")).getByText("דחיית המבצע"));
    await waitFor(() => expect(screen.getByTestId("offer-popup").textContent).toContain("איפוס שמור"));
    fireEvent.click(within(screen.getByTestId("offer-popup")).getByText("אישור צפייה"));
    await waitFor(() => expect(screen.queryByTestId("offer-popup")).toBeNull());
    fireEvent.click(screen.getByTitle("חדשות ומבצעים"));
    expect((await screen.findByTestId("offer-demo-double")).textContent).toContain("נצפה");
    expect(screen.getByTestId("offer-demo-trial").textContent).toContain("נדחה");
  });
  it("does not come back for an answered offer", async () => {
    const first = render(<App />);
    fireEvent.click(await screen.findByText("אישור צפייה לכולם (3)"));
    await waitFor(() => expect(screen.queryByTestId("offer-popup")).toBeNull());
    first.unmount();
    render(<App />);
    await screen.findByTitle("חדשות ומבצעים");
    await new Promise((r) => setTimeout(r, 50));
    expect(screen.queryByTestId("offer-popup")).toBeNull();
  });
  it("opens a link only on a click, by id, and focus starts on the window and not on a button", async () => {
    const open = vi.spyOn(offersApi, "open");
    render(<App />);
    const box = await popup();
    expect(document.activeElement).toBe(box);
    expect(open).not.toHaveBeenCalled();
    expect(box.querySelector("a")).toBeNull();
    fireEvent.click(within(box).getByText(/פתיחת הדף של היצרן/));
    expect(open).toHaveBeenCalledWith("demo-double");
    fireEvent.click(within(box).getByLabelText("הבא"));
    expect(within(box).getByText("לא אומת מול היצרן")).toBeTruthy();
    expect(within(box).getByText("לא פורסם מועד סיום")).toBeTruthy();
  });
  it("can be switched off on this computer, in the tab", async () => {
    localStorage.removeItem("preview_offers");
    render(<App />);
    fireEvent.click(await screen.findByTitle("חדשות ומבצעים"));
    const set = vi.spyOn(offersApi, "setPopup");
    const box = await screen.findByLabelText(/חלון קופץ לכל מבצע חדש/);
    await waitFor(() => expect((box as HTMLInputElement).disabled).toBe(false));
    fireEvent.click(box);
    await waitFor(() => expect((box as HTMLInputElement).checked).toBe(false));
    expect(set).toHaveBeenCalledWith(false);
  });
});

describe("offers texts and dates", () => {
  it("has every word in the three languages", () => {
    const keys = (o: object): string[] => Object.entries(o).flatMap(([k, v]) => (typeof v === "string" ? (v.trim() ? [k] : []) : keys(v).map((x) => `${k}.${x}`)));
    expect(keys(offerWords.en)).toEqual(keys(offerWords.he));
    expect(keys(offerWords.ar)).toEqual(keys(offerWords.he));
  });
  it("shows the end by the clock and calendar in Israel", () => {
    const end = "2027-01-04T00:00:00Z";
    expect(`${ilDate(end)} ${ilTime(end)}`).toBe("04.01.2027 02:00");
    const left = (now: string) => leftText({ ends_at: end, ended: false }, offerWords.he, Date.parse(now));
    expect(left("2027-01-02T21:30:00Z")).toBe("נותרו 2 ימים"); // 23:30 on the 2nd in Israel
    expect(left("2027-01-02T22:30:00Z")).toBe("מסתיים מחר"); // 00:30 on the 3rd
    expect(left("2027-01-03T22:30:00Z")).toBe("מסתיים היום");
    expect(left("2026-12-25T13:00:00Z")).toBe("נותרו 10 ימים");
    expect(leftText({ ends_at: null, ended: false }, offerWords.he)).toBeNull();
  });
});
