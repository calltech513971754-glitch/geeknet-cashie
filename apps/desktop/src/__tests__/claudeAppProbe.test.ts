import { describe, expect, it } from "vitest";
import { probeText } from "../pages/SettingsExtra";

const base = { supported: true, windows: 1, controls: 40, label: null, in_front: true, error: null };

describe("Claude app check text", () => {
  it("says what was seen and never claims a find without a label", () => {
    expect(probeText({ ...base, supported: false })).toContain("רק ב-Windows");
    expect(probeText({ ...base, windows: 0 })).toContain("לא נמצא חלון");
    expect(probeText({ ...base, label: "Fable 5.2" })).toContain("זוהה Fable 5.2");
    expect(probeText({ ...base, controls: 0, error: "access denied" })).toContain("אי אפשר לזהות");
    expect(probeText(base)).toContain("לא נמצא Fable");
  });
});
