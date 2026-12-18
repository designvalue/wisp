import { describe, expect, it } from "vitest";
import type { ExportInfo } from "../types";
import { type ExportChoice, choiceToItems, fileCount, suggestedName } from "./exports";

const info: ExportInfo = {
  hasTranscript: true,
  hasSummary: true,
  hasActions: false,
  hasNotes: true,
  hasAudio: true,
  audioTracks: 2,
  translationLanguage: "Tamil",
  hasIntelTranslation: false,
  baseName: "Weekly sync",
};

describe("export choices", () => {
  it("expands the transcript language and audio tracks", () => {
    const items = choiceToItems({ rows: { transcript: "pdf", audio: "flac", actions: "xlsx" }, language: "both", separateTracks: true }, info);
    expect(items).toEqual([
      { artifact: "transcript", format: "pdf" },
      { artifact: "transcript", format: "pdf", translated: true },
      { artifact: "audioChannels", format: "flac" },
    ]);
    // Action items are unavailable, so they are dropped; two tracks are two files.
    expect(fileCount(items, info)).toBe(4);
  });

  it("ignores the language choice when there is no translation", () => {
    const items = choiceToItems({ rows: { transcript: "md" }, language: "translated", separateTracks: false }, { ...info, translationLanguage: null });
    expect(items).toEqual([{ artifact: "transcript", format: "md" }]);
    expect(fileCount(items, info)).toBe(1);
  });

  it("applies the language to the summary only when it was translated", () => {
    const choice: ExportChoice = { rows: { summary: "pdf", transcript: "md" }, language: "translated", separateTracks: false };
    expect(choiceToItems(choice, info)).toEqual([
      { artifact: "transcript", format: "md", translated: true },
      { artifact: "summary", format: "pdf" },
    ]);
    expect(choiceToItems(choice, { ...info, hasIntelTranslation: true })).toEqual([
      { artifact: "transcript", format: "md", translated: true },
      { artifact: "summary", format: "pdf", translated: true },
    ]);
  });

  it("names files like the archive does", () => {
    expect(suggestedName({ artifact: "transcript", format: "pdf", translated: true }, info)).toBe("Weekly sync - Transcript (Tamil).pdf");
    expect(suggestedName({ artifact: "audioMix", format: "flac" }, info)).toBe("Weekly sync - Recording.flac");
  });
});
