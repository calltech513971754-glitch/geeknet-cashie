import { render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { biz } from "../bizApi";
import { Conversations } from "../pages/Conversations";
import { Subscriptions } from "../pages/Subscriptions";

afterEach(() => vi.restoreAllMocks());

describe("while data is loading", () => {
  it("conversations say loading, and only a real answer says there are none", async () => {
    let answer: (v: { items: []; total: number }) => void = () => {};
    vi.spyOn(biz, "conversations").mockImplementation(() => new Promise((r) => { answer = r; }));
    render(<Conversations />);
    expect(screen.getByText("טוען נתונים…")).toBeTruthy();
    expect(screen.queryByText(/אין שיחות להצגה/)).toBeNull();
    expect(screen.queryByText("0 שיחות")).toBeNull();
    answer({ items: [], total: 0 });
    expect(await screen.findByText(/אין שיחות להצגה/)).toBeTruthy();
    expect(screen.queryByText("טוען נתונים…")).toBeNull();
  });
  it("pending identities have readable names", async () => {
    vi.spyOn(biz, "subscriptions").mockResolvedValue({ items: [], pending: [
      { provider: "xai", account_id: null, email: null, requests: 32, last_at: null },
      { provider: "openai", account_id: "13193d06-8af2-4c78-97d6-d4be0071ec78", email: null, requests: 1, last_at: null },
    ] });
    render(<Subscriptions provider={null} />);
    expect(await screen.findByText("פעילות Grok בלי שם חשבון")).toBeTruthy();
    expect(screen.getByTitle("13193d06-8af2-4c78-97d6-d4be0071ec78").textContent).toContain("13193d06");
    expect(screen.getByText("ממתין לשיוך (2)")).toBeTruthy();
  });
});
