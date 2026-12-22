import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { biz } from "../bizApi";
import { FableAlarm } from "../components/FableAlarm";

afterEach(() => { cleanup(); vi.restoreAllMocks(); localStorage.clear(); });

describe("Fable reminder leads straight to the conversation", () => {
  it("opens a recorded conversation by its session, and the Claude app window for a chat seen there", async () => {
    const open = vi.spyOn(biz, "openConversation").mockResolvedValue(true);
    const focus = vi.spyOn(biz, "claudeAppFocus").mockResolvedValue(true);
    render(<FableAlarm list={[
      { session_id: "abc-123", title: "בניית אתר", channel: "vscode", provider: "anthropic" },
      { session_id: "claude-app-2", title: "אפליקציית Claude (חלון הצ'אט) · Fable 5.2", channel: "desktop", provider: "anthropic" },
    ] as never} />);
    const buttons = await screen.findAllByTestId("fable-open");
    expect(buttons).toHaveLength(2);
    fireEvent.click(buttons[0]);
    await waitFor(() => expect(open).toHaveBeenCalledWith("anthropic", "abc-123", "vscode"));
    fireEvent.click(buttons[1]);
    await waitFor(() => expect(focus).toHaveBeenCalled());
    expect(await screen.findByText(/החלון של Claude עלה לפניך/)).toBeTruthy();
  });
});
