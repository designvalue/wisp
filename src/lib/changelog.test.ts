import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { compareVersions, parseChangelog, publishedReleases, releasesSince } from "./changelog";

const SAMPLE = `# Changelog

Intro text.

## [Unreleased]

### Added

- Something in progress

## [0.2.0] - 2027-01-10

Transcription arrives.

### Added

- Local transcription
- A long item that wraps
  onto a second line

### Fixed

- A bug

## [0.1.0] - 2026-12-18

### Added

- First build
`;

describe("parseChangelog", () => {
  const releases = parseChangelog(SAMPLE);

  it("reads versions, dates, summaries and sections", () => {
    expect(releases.map((r) => r.version)).toEqual(["Unreleased", "0.2.0", "0.1.0"]);
    const r = releases[1];
    expect(r.date).toBe("2027-01-10");
    expect(r.summary).toBe("Transcription arrives.");
    expect(r.sections.map((s) => s.title)).toEqual(["Added", "Fixed"]);
    expect(r.sections[0].items).toEqual(["Local transcription", "A long item that wraps onto a second line"]);
  });

  it("ignores the preamble and unreleased work for published notes", () => {
    expect(publishedReleases(releases).map((r) => r.version)).toEqual(["0.2.0", "0.1.0"]);
  });

  it("selects what is new since the last seen version", () => {
    expect(releasesSince(releases, "0.1.0", "0.2.0").map((r) => r.version)).toEqual(["0.2.0"]);
    expect(releasesSince(releases, "0.2.0", "0.2.0")).toEqual([]);
    expect(releasesSince(releases, "0.0.0", "0.1.0").map((r) => r.version)).toEqual(["0.1.0"]);
  });
});

describe("compareVersions", () => {
  it("compares numerically", () => {
    expect(compareVersions("1.2.10", "1.2.9")).toBeGreaterThan(0);
    expect(compareVersions("0.1.0", "0.1.0")).toBe(0);
    expect(compareVersions("0.1", "0.1.1")).toBeLessThan(0);
  });
});

describe("repository CHANGELOG.md", () => {
  const read = (p: string) => readFileSync(new URL(p, import.meta.url), "utf8");
  const releases = publishedReleases(parseChangelog(read("../../CHANGELOG.md")));
  const pkg = JSON.parse(read("../../package.json")).version as string;
  const tauri = JSON.parse(read("../../src-tauri/tauri.conf.json")).version as string;
  const cargo = /^version\s*=\s*"([^"]+)"/m.exec(read("../../src-tauri/Cargo.toml"))![1];

  it("has notes for the current version, and all version numbers agree", () => {
    expect(releases.length).toBeGreaterThan(0);
    expect(releases[0].version).toBe(pkg);
    expect(tauri).toBe(pkg);
    expect(cargo).toBe(pkg);
  });
});
