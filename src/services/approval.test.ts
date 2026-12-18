import { describe, expect, it } from "vitest";
import { approvalNeeded, errorMessage } from "./ipc";

describe("cloud approval errors", () => {
  const raw = 'needs-approval:{"task":"summary","provider":"anthropic","meetingIds":["m1"]}';

  it("reads what the approval dialog needs", () => {
    expect(approvalNeeded(raw)).toEqual({ task: "summary", provider: "anthropic", meetingIds: ["m1"] });
    expect(approvalNeeded(new Error(raw))?.provider).toBe("anthropic");
    expect(approvalNeeded("Something else")).toBeNull();
    expect(approvalNeeded("needs-approval:not json")).toBeNull();
  });

  it("never shows the raw marker to people", () => {
    expect(errorMessage(raw)).not.toContain("needs-approval");
    expect(errorMessage("Plain error")).toBe("Plain error");
  });
});
