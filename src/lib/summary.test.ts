import { describe, expect, it } from "vitest";
import { isIsoDate, summaryStageLabel, summaryToMarkdown } from "./summary";
import type { IntelPayload } from "../types";

const payload: IntelPayload = {
  schema_version: "1.0",
  meeting_id: "m",
  title: "Beta launch",
  summary: "We kept the launch date.",
  topics: [{ title: "Crashes", description: "Two crashes found.", source_segment_ids: ["a"] }],
  decisions: [
    { description: "Ship on the 15th", status: "confirmed", source_segment_ids: ["b"] },
    { description: "Dark mode screenshot", status: "suggested", source_segment_ids: ["c"] },
  ],
  action_items: [{ title: "Fix Windows crash", owner: "Arun", due_date: "Thursday", status: "open", source_segment_ids: ["b"] }],
  blockers: [],
  open_questions: [{ description: "Has legal approved?", source_segment_ids: ["missing"] }],
  follow_ups: [],
  model_metadata: { provider: "local", model_id: "x", prompt_version: "1.0", template: "general", language: "auto", chunks: 1, millis: 1 },
};

describe("summary", () => {
  it("exports Markdown with evidence times and marks proposals", () => {
    const md = summaryToMarkdown("Beta", payload, [
      { id: "a", startMs: 0 },
      { id: "b", startMs: 61_000 },
      { id: "c", startMs: 125_000 },
    ]);
    expect(md).toContain("- Ship on the 15th _(1:01)_");
    expect(md).toContain("Dark mode screenshot (proposed, not agreed)");
    expect(md).toContain("- [ ] Fix Windows crash — owner: Arun, due: Thursday _(1:01)_");
    expect(md).toContain("- Has legal approved?\n"); // unknown evidence id: no time invented
    expect(md).not.toContain("## Blockers");
  });

  it("describes progress and waiting in plain words", () => {
    expect(summaryStageLabel(null, "battery", true)).toMatch(/plugged in/);
    expect(
      summaryStageLabel({ meetingId: "m", jobId: "j", stage: "part", percent: 10, part: 2, parts: 3 }, null, false),
    ).toBe("Summarizing part 2 of 3…");
  });

  it("only treats ISO strings as dates", () => {
    expect(isIsoDate("2026-12-19")).toBe(true);
    expect(isIsoDate("Friday")).toBe(false);
  });
});
