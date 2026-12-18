// Parses CHANGELOG.md (Keep a Changelog format) so release notes can be shown in the app.

export interface ReleaseSection {
  title: string; // "Added", "Fixed", "Privacy", ...
  items: string[];
}

export interface Release {
  version: string; // "0.1.0" or "Unreleased"
  date: string | null; // "2026-12-18"
  summary: string; // free text between the heading and the first section
  sections: ReleaseSection[];
}

const RELEASE_RE = /^## \[([^\]]+)\](?:\s*-\s*(\d{4}-\d{2}-\d{2}))?\s*$/;

export function parseChangelog(markdown: string): Release[] {
  const releases: Release[] = [];
  let current: Release | null = null;
  let section: ReleaseSection | null = null;
  let summary: string[] = [];

  const finishSummary = () => {
    if (current && !current.summary) current.summary = summary.join(" ").trim();
    summary = [];
  };

  for (const raw of markdown.split(/\r?\n/)) {
    const line = raw.trimEnd();
    const rel = RELEASE_RE.exec(line);
    if (rel) {
      finishSummary();
      current = { version: rel[1], date: rel[2] ?? null, summary: "", sections: [] };
      section = null;
      releases.push(current);
      continue;
    }
    if (!current) continue; // preamble
    if (line.startsWith("### ")) {
      finishSummary();
      section = { title: line.slice(4).trim(), items: [] };
      current.sections.push(section);
    } else if (/^[-*] /.test(line)) {
      if (section) section.items.push(line.slice(2).trim());
    } else if (/^\s+\S/.test(raw) && section?.items.length) {
      // continuation of a wrapped bullet
      section.items[section.items.length - 1] += " " + line.trim();
    } else if (!section && line.trim()) {
      summary.push(line.trim());
    }
  }
  finishSummary();
  return releases;
}

/** Released versions only (drops "Unreleased" and empty entries), newest first as written. */
export function publishedReleases(releases: Release[]): Release[] {
  return releases.filter((r) => r.version.toLowerCase() !== "unreleased" && r.sections.length > 0);
}

/** Compares "1.2.10" vs "1.2.9" numerically. */
export function compareVersions(a: string, b: string): number {
  const pa = a.split(/[.-]/).map((n) => parseInt(n, 10) || 0);
  const pb = b.split(/[.-]/).map((n) => parseInt(n, 10) || 0);
  for (let i = 0; i < Math.max(pa.length, pb.length); i++) {
    const d = (pa[i] ?? 0) - (pb[i] ?? 0);
    if (d !== 0) return d;
  }
  return 0;
}

/** Releases newer than `lastSeen` and no newer than `current` — what to show in “What’s new”. */
export function releasesSince(releases: Release[], lastSeen: string, current: string): Release[] {
  return publishedReleases(releases).filter(
    (r) => compareVersions(r.version, lastSeen) > 0 && compareVersions(r.version, current) <= 0,
  );
}
