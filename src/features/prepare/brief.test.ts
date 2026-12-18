import { describe, expect, it } from "vitest";
import type { PrepBrief } from "../../types";
import { toMarkdown } from "./brief";

const brief: PrepBrief = {
  subject: "Mobile launch",
  meetings: [{ id: "m1", title: "Launch sync", startedAt: "2026-12-17T10:00:00Z", summary: "iOS passed review." }],
  actions: [
    {
      id: "a1",
      meetingId: "m1",
      meetingTitle: "Launch sync",
      title: "Send screenshots",
      owner: null,
      dueDate: null,
      status: "open",
      origin: "ai",
      confirmed: false,
      sourceSegmentIds: [],
      createdAt: "",
      updatedAt: "",
    },
  ],
  notes: [{ meetingId: "m1", meetingTitle: "Launch sync", startedAt: "2026-12-17T10:00:00Z", kind: "question", text: "Trial 14 or 7 days?" }],
  decisions: [{ id: "d1", meetingId: "m1", meetingTitle: "Launch sync", startedAt: "", description: "Ship iOS first", status: "suggested" }],
  memory: [],
  overview: {
    found: true,
    text: "- iOS is ready [1].",
    sources: [{ n: 1, meetingId: "m1", meetingTitle: "Launch sync", startedAt: "", kind: "summary", refId: "m1", startMs: null, text: "iOS passed review." }],
  },
  overviewNote: null,
  millis: 1200,
};

describe("preparation brief as Markdown", () => {
  it("keeps what is unknown or unconfirmed visible", () => {
    const md = toMarkdown(brief);
    expect(md).toContain("# Brief: Mobile launch");
    expect(md).toContain("- Send screenshots · no owner given · suggested, not confirmed");
    expect(md).toContain("- Ship iOS first (proposed) (Launch sync)");
    expect(md).toContain("## Sources\n\n1. Launch sync: iOS passed review.");
    expect(md).not.toContain("What Wisp remembers");
  });

  it("leaves out an overview that wasn't found", () => {
    const md = toMarkdown({ ...brief, overview: { found: false, text: "Not enough.", sources: [] } });
    expect(md).not.toContain("Not enough.");
    expect(md).not.toContain("## Sources");
  });
});
