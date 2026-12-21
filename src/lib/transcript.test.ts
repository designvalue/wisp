import { describe, expect, it } from "vitest";
import { formatClock } from "./format";
import {
  activeSegmentIndex,
  isLowConfidence,
  languageName,
  makeNameOf,
  startsTurn,
  transcriptLanguages,
  transcriptToMarkdown,
  transcriptToSrt,
  transcriptToText,
  transcriptToVtt,
} from "./transcript";
import type { Speaker } from "../types";

const line = { speakerId: null as string | null, channel: "microphone" };
const segs = [
  { ...line, startMs: 0, endMs: 4000, text: "Good morning", language: "en" },
  { ...line, startMs: 4000, endMs: 9000, text: "நாளைக்கு", language: "ta" },
  { ...line, startMs: 12000, endMs: 15000, text: "Thanks", language: "en" },
];

const speaker = (id: string, label: string, displayName: string | null = null): Speaker => ({
  id,
  meetingId: "m",
  label,
  displayName,
  channel: "system",
  position: 0,
  recognized: false,
  nameSource: null,
  hasVoice: false,
});

describe("transcript helpers", () => {
  it("finds the segment playing at a time", () => {
    expect(activeSegmentIndex(segs, 0)).toBe(0);
    expect(activeSegmentIndex(segs, 3999)).toBe(0);
    expect(activeSegmentIndex(segs, 4000)).toBe(1);
    expect(activeSegmentIndex(segs, 10000)).toBe(-1); // gap
    expect(activeSegmentIndex(segs, 14000)).toBe(2);
    expect(activeSegmentIndex(segs, 20000)).toBe(-1);
    expect(activeSegmentIndex([], 0)).toBe(-1);
  });

  it("exports plain text with timestamps", () => {
    expect(transcriptToText(segs, formatClock)).toBe("[0:00] Good morning\n[0:04] நாளைக்கு\n[0:12] Thanks");
  });

  it("names languages and orders them by frequency", () => {
    expect(languageName("ta")).toBe("Tamil");
    expect(languageName("hi")).toBe("Hindi");
    expect(languageName(null)).toBeNull();
    expect(transcriptLanguages(segs)).toEqual(["en", "ta"]);
  });

  it("flags low-confidence segments but not unknown confidence", () => {
    expect(isLowConfidence({ confidence: 0.3 })).toBe(true);
    expect(isLowConfidence({ confidence: 0.9 })).toBe(false);
    expect(isLowConfidence({ confidence: null })).toBe(false);
  });
});

describe("speakers and exports", () => {
  const call = [
    { speakerId: "a", channel: "system", startMs: 0, endMs: 1500, text: "Hi <all> & welcome" },
    { speakerId: "a", channel: "system", startMs: 1500, endMs: 3000, text: "Let's start." },
    { speakerId: null, channel: "microphone", startMs: 3_725_250, endMs: 3_727_000, text: "Sounds good" },
  ];
  const nameOf = makeNameOf([speaker("a", "Speaker 1", "Priya")], call);

  it("names by speaker, then by channel, never inventing names", () => {
    expect(nameOf(call[0])).toBe("Priya");
    expect(nameOf(call[2])).toBe("You");
    const unnamed = makeNameOf([speaker("a", "Speaker 1")], call);
    expect(unnamed(call[0])).toBe("Speaker 1");
    expect(makeNameOf([], segs)(segs[0])).toBeNull();
    // Your profile name replaces "You" on your own lines; the call stays "Call".
    const named = makeNameOf([], call, "Priya Raman");
    expect(named(call[2])).toBe("Priya Raman");
    expect(makeNameOf([], call, "  ")(call[2])).toBe("You");
    expect(startsTurn(call, 1, nameOf)).toBe(false);
    expect(startsTurn(call, 2, nameOf)).toBe(true);
  });

  it("writes text, SRT, VTT and Markdown", () => {
    expect(transcriptToText(call, formatClock, nameOf).split("\n")[0]).toBe("[0:00] Priya: Hi <all> & welcome");
    const srt = transcriptToSrt(call, nameOf);
    expect(srt).toContain("1\n00:00:00,000 --> 00:00:01,500\nPriya: Hi <all> & welcome\n");
    expect(srt).toContain("3\n01:02:05,250 --> 01:02:07,000\nYou: Sounds good");
    const vtt = transcriptToVtt(call, nameOf);
    expect(vtt.startsWith("WEBVTT\n\n00:00:00.000 --> 00:00:01.500\n<v Priya>Hi &lt;all&gt; &amp; welcome")).toBe(true);
    const md = transcriptToMarkdown("Standup", call, formatClock, nameOf);
    expect(md).toBe("# Standup\n\n**Priya** · 0:00\nHi <all> & welcome\nLet's start.\n\n**You** · 1:02:05\nSounds good\n");
  });
});
