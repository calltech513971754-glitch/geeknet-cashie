import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it } from "vitest";
import { SplitPane, clampRatio, loadSplit } from "../components/SplitPane";

const labels = { divider: "divider", swap: "swap" };
const panes = () => (
  <SplitPane storageKey="t" defaultRatio={0.45} labels={labels} first={<div>A</div>} second={<div>B</div>} />
);

describe("SplitPane", () => {
  beforeEach(() => { cleanup(); localStorage.clear(); });

  it("clamps ratios and ignores broken saved data", () => {
    expect(clampRatio(0.05)).toBe(0.2);
    expect(clampRatio(0.95)).toBe(0.8);
    expect(clampRatio(Number.NaN)).toBe(0.5);
    localStorage.setItem("t", "{oops");
    expect(loadSplit("t", { ratio: 0.4, swapped: false })).toEqual({ ratio: 0.4, swapped: false });
  });

  it("swaps the panes, keeps each pane's width, and remembers it", () => {
    const { container, unmount } = render(panes());
    const order = () => Array.from(container.querySelectorAll(".split-pane")).map((p) => p.textContent);
    expect(order()).toEqual(["A", "B"]);
    fireEvent.click(screen.getByRole("button", { name: "swap" }));
    expect(order()).toEqual(["B", "A"]);
    const saved = JSON.parse(localStorage.getItem("t")!);
    expect(saved.swapped).toBe(true);
    expect(saved.ratio).toBeCloseTo(0.55);
    unmount();
    const again = render(panes());
    expect(Array.from(again.container.querySelectorAll(".split-pane")).map((p) => p.textContent)).toEqual(["B", "A"]);
  });

  it("resizes with the keyboard and resets on double-click", () => {
    render(panes());
    const sep = screen.getByRole("separator");
    expect(sep.getAttribute("aria-valuenow")).toBe("45");
    fireEvent.keyDown(sep, { key: "ArrowRight" }); // LTR in tests: widens the first column
    expect(sep.getAttribute("aria-valuenow")).toBe("50");
    fireEvent.keyDown(sep, { key: "End" });
    expect(sep.getAttribute("aria-valuenow")).toBe("80");
    fireEvent.doubleClick(sep);
    expect(sep.getAttribute("aria-valuenow")).toBe("45");
  });
});
