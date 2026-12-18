import { describe, expect, it } from "vitest";
import { clampSidebar, SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN } from "./sidebar";

describe("clampSidebar", () => {
  it("keeps the width inside the limits", () => {
    expect(clampSidebar(300.4)).toBe(300);
    expect(clampSidebar(50)).toBe(SIDEBAR_MIN);
    expect(clampSidebar(5000)).toBe(SIDEBAR_MAX);
  });
  it("falls back to the default for junk", () => {
    expect(clampSidebar(NaN)).toBe(SIDEBAR_DEFAULT);
    expect(clampSidebar(Number("abc"))).toBe(SIDEBAR_DEFAULT);
  });
});
