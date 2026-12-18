import type { Speaker, TranscriptSegment } from "../types";

/** Languages offered as a hint; the model also auto-detects ~100 others. */
export const LANGUAGE_HINTS: { code: string; label: string }[] = [
  { code: "auto", label: "Detect automatically" },
  { code: "en", label: "English" },
  { code: "ta", label: "Tamil" },
  { code: "hi", label: "Hindi" },
  { code: "te", label: "Telugu" },
  { code: "kn", label: "Kannada" },
  { code: "ml", label: "Malayalam" },
  { code: "bn", label: "Bengali" },
  { code: "mr", label: "Marathi" },
  { code: "es", label: "Spanish" },
  { code: "fr", label: "French" },
  { code: "de", label: "German" },
  { code: "ja", label: "Japanese" },
  { code: "zh", label: "Chinese" },
];

/** Human name for an ISO 639-1 code, falling back to the code itself. */
export function languageName(code: string | null | undefined): string | null {
  if (!code) return null;
  try {
    const name = new Intl.DisplayNames(["en"], { type: "language" }).of(code);
    if (name && name !== code) return name;
  } catch {
    // unknown code
  }
  return code.toUpperCase();
}

/** Segments below this mean token probability are shown as uncertain (FR-06.14). */
export const LOW_CONFIDENCE = 0.5;

export const isLowConfidence = (s: Pick<TranscriptSegment, "confidence">) =>
  s.confidence !== null && s.confidence < LOW_CONFIDENCE;

/** Index of the segment playing at `ms`, or -1. Segments are sorted by start. */
export function activeSegmentIndex(segments: Pick<TranscriptSegment, "startMs" | "endMs">[], ms: number): number {
  let lo = 0;
  let hi = segments.length - 1;
  let found = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (segments[mid].startMs <= ms) {
      found = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return found >= 0 && ms < segments[found].endMs ? found : -1;
}

type Line = Pick<TranscriptSegment, "startMs" | "endMs" | "text" | "speakerId" | "channel">;
/** Who said a line, for display and export; null when unknown. */
export type NameOf = (s: Line) => string | null;

/** Channel labels: the microphone is the people in the room, system audio is the call. */
export const CHANNEL_LABEL: Record<string, string> = { microphone: "You", system: "Call", combined: "Mixed" };

/** A channel's label; your own (microphone) lines carry your profile name when set. */
export function channelLabel(channel: string, me?: string | null) {
  const name = me?.trim();
  return channel === "microphone" && name ? name : (CHANNEL_LABEL[channel] ?? channel);
}

export const speakerName = (s: Pick<Speaker, "displayName" | "label">) => s.displayName?.trim() || s.label;

/**
 * Names lines by speaker when speakers were detected, else by channel when
 * the meeting has more than one. Never invents a person's name.
 */
export function makeNameOf(speakers: Speaker[], segments: Pick<TranscriptSegment, "channel">[], me?: string | null): NameOf {
  const byId = new Map(speakers.map((sp) => [sp.id, speakerName(sp)]));
  const multiChannel = new Set(segments.map((s) => s.channel)).size > 1;
  return (s) => (s.speakerId && byId.get(s.speakerId)) || (multiChannel ? channelLabel(s.channel, me) : null);
}

/** Plain-text export: "[m:ss] Name: text" per line. */
export function transcriptToText(segments: Line[], clock: (ms: number) => string, nameOf: NameOf = () => null) {
  return segments
    .map((s) => {
      const who = nameOf(s);
      return `[${clock(s.startMs)}] ${who ? `${who}: ` : ""}${s.text}`;
    })
    .join("\n");
}

function stamp(ms: number, sep: "," | ".") {
  const t = Math.max(0, Math.round(ms));
  const h = Math.floor(t / 3_600_000);
  const m = Math.floor((t % 3_600_000) / 60_000);
  const s = Math.floor((t % 60_000) / 1000);
  const pad = (n: number, w = 2) => String(n).padStart(w, "0");
  return `${pad(h)}:${pad(m)}:${pad(s)}${sep}${pad(t % 1000, 3)}`;
}

/** SubRip subtitles (FR-06.12). */
export function transcriptToSrt(segments: Line[], nameOf: NameOf = () => null) {
  return (
    segments
      .map((s, i) => {
        const who = nameOf(s);
        return `${i + 1}\n${stamp(s.startMs, ",")} --> ${stamp(s.endMs, ",")}\n${who ? `${who}: ` : ""}${s.text}\n`;
      })
      .join("\n")
  );
}

/** WebVTT subtitles, with speakers as voice tags. */
export function transcriptToVtt(segments: Line[], nameOf: NameOf = () => null) {
  const esc = (t: string) => t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const cues = segments.map((s) => {
    const who = nameOf(s);
    return `${stamp(s.startMs, ".")} --> ${stamp(s.endMs, ".")}\n${who ? `<v ${esc(who)}>` : ""}${esc(s.text)}`;
  });
  return `WEBVTT\n\n${cues.join("\n\n")}\n`;
}

/** Markdown export: consecutive lines by the same person are grouped. */
export function transcriptToMarkdown(title: string, segments: Line[], clock: (ms: number) => string, nameOf: NameOf = () => null) {
  const out = [`# ${title}`, ""];
  let last: string | null | undefined;
  for (const s of segments) {
    const who = nameOf(s);
    if (who !== last) {
      if (last !== undefined) out.push("");
      out.push(who ? `**${who}** · ${clock(s.startMs)}` : `*${clock(s.startMs)}*`);
      last = who;
    }
    out.push(s.text);
  }
  return out.join("\n") + "\n";
}

/** True when this line starts a new turn (a different person than the line before). */
export function startsTurn(segments: Line[], i: number, nameOf: NameOf) {
  return i === 0 || nameOf(segments[i]) !== nameOf(segments[i - 1]);
}

/** Distinct languages in a transcript, most frequent first. */
export function transcriptLanguages(segments: Pick<TranscriptSegment, "language">[]): string[] {
  const counts = new Map<string, number>();
  for (const s of segments) if (s.language) counts.set(s.language, (counts.get(s.language) ?? 0) + 1);
  return [...counts.entries()].sort((a, b) => b[1] - a[1]).map(([l]) => l);
}
