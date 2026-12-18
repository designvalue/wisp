import { describe, expect, it } from "vitest";
import { dayLabel, shortDayLabel, formatBytes, formatClock, formatDuration, groupByDay, isOverdue, meterLevel } from "./format";

describe("formatClock", () => {
  it("formats minutes and hours", () => {
    expect(formatClock(0)).toBe("0:00");
    expect(formatClock(65_000)).toBe("1:05");
    expect(formatClock(3_725_000)).toBe("1:02:05");
    expect(formatClock(-5)).toBe("0:00");
  });
});

describe("formatDuration", () => {
  it("picks a sensible unit", () => {
    expect(formatDuration(42_000)).toBe("42 s");
    expect(formatDuration(12 * 60_000)).toBe("12 min");
    expect(formatDuration(65 * 60_000)).toBe("1 h 05 min");
  });
});

describe("formatBytes", () => {
  it("scales units", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(193_580)).toBe("189 KB");
    expect(formatBytes(5 * 1024 ** 3)).toBe("5.0 GB");
  });
});

describe("dayLabel / groupByDay", () => {
  const now = new Date(2026, 11, 18, 15, 0);
  it("labels relative days", () => {
    expect(dayLabel(new Date(2026, 11, 18, 9).toISOString(), now)).toBe("Today");
    expect(dayLabel(new Date(2026, 11, 17, 23).toISOString(), now)).toBe("Yesterday");
  });
  it("groups in order", () => {
    const items = [new Date(2026, 11, 18, 10), new Date(2026, 11, 18, 8), new Date(2026, 11, 17, 8)].map((d) => ({
      at: d.toISOString(),
    }));
    const groups = groupByDay(items, (i) => i.at, now);
    expect(groups.map(([k, v]) => [k, v.length])).toEqual([
      ["Today", 2],
      ["Yesterday", 1],
    ]);
  });
});

describe("isOverdue", () => {
  const now = new Date(2026, 11, 18, 12);
  it("only flags open items with past due dates", () => {
    expect(isOverdue("2026-12-17", "open", now)).toBe(true);
    expect(isOverdue("2026-12-18", "open", now)).toBe(false);
    expect(isOverdue("2026-12-17", "completed", now)).toBe(false);
    expect(isOverdue(null, "open", now)).toBe(false);
    expect(isOverdue("garbage", "open", now)).toBe(false);
  });
});

describe("meterLevel", () => {
  it("maps rms to a dB scale", () => {
    expect(meterLevel(0)).toBe(0);
    expect(meterLevel(1)).toBe(1);
    expect(meterLevel(0.001)).toBeCloseTo(0, 5);
    expect(meterLevel(0.1)).toBeCloseTo(2 / 3, 5);
  });
});

describe("shortDayLabel", () => {
  const now = new Date(2026, 11, 18, 20);
  it("names today and yesterday, then weekday and date", () => {
    expect(shortDayLabel(new Date(2026, 11, 18, 9).toISOString(), now)).toBe("Today");
    expect(shortDayLabel(new Date(2026, 11, 17, 23).toISOString(), now)).toBe("Yesterday");
    const nov = shortDayLabel(new Date(2026, 10, 4, 10).toISOString(), now);
    expect(nov).toMatch(/4/);
    expect(nov).not.toMatch(/2026/);
    expect(shortDayLabel(new Date(2025, 10, 3, 10).toISOString(), now)).toMatch(/2025/);
  });
});
