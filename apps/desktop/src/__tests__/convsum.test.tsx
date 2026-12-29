import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { Conversations } from "../pages/Conversations";

afterEach(cleanup);

describe("the sum of several conversations", () => {
  it("adds marked conversations, keeps real cost and the estimate apart, saves and opens again", async () => {
    render(<Conversations />);
    fireEvent.click(await screen.findByLabelText("סימון לסכום: מסך תשלום חדש"));
    fireEvent.click(screen.getByLabelText("סימון לסכום: הדגמה: תיקון כפתור ייצוא"));
    expect(screen.queryByText("פרטי שיחה")).toBeNull(); // marking does not open the conversation
    fireEvent.click(screen.getByText("חישוב הסכום (2)"));
    const box = screen.getByTestId("conv-sum");
    await waitFor(() => expect(within(box).getAllByRole("row")).toHaveLength(3));
    expect(box.querySelector(".sum-totals")!.textContent).toBe("עלות API אמיתית$1.25אומדן לשימוש במנוי≈$3.00טוקנים60.0Kבקשות29");
    fireEvent.change(within(box).getByLabelText(/שם לחישוב/), { target: { value: "אתר חדש" } });
    fireEvent.click(within(box).getByText("שמירת החישוב"));
    await within(box).findByText(/נשמר/);
    fireEvent.click(within(box).getByLabelText("הסרת מסך תשלום חדש מהסכום"));
    await waitFor(() => expect(within(box).getAllByRole("row")).toHaveLength(2));
    fireEvent.click(within(box).getByText("סגירה"));
    fireEvent.click(screen.getByText("ניקוי הסימון"));
    fireEvent.click(screen.getByText("סכום של כמה שיחות"));
    fireEvent.click(await screen.findByRole("button", { name: /אתר חדש \(2\)/ }));
    await waitFor(() => expect(within(screen.getByTestId("conv-sum")).getAllByRole("row")).toHaveLength(3));
    fireEvent.click(screen.getByLabelText("מחיקת אתר חדש"));
    fireEvent.click(screen.getByText("מחיקה"));
    await waitFor(() => expect(screen.queryByRole("button", { name: /אתר חדש/ })).toBeNull());
  });
  it("says when a price is not known, never zero", async () => {
    render(<Conversations />);
    fireEvent.click(await screen.findByLabelText(/סימון לסכום: GeekNet One/));
    fireEvent.click(screen.getByText("חישוב הסכום (1)"));
    const box = screen.getByTestId("conv-sum");
    await waitFor(() => expect(within(box).getAllByRole("row")).toHaveLength(2));
    expect(box.querySelector(".sum-totals")!.textContent).toContain("אומדן לשימוש במנוילא ידוע");
    expect(box.textContent).toContain("בלי מחיר ידוע");
  });
});
