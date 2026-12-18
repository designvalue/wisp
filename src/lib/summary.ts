import { formatClock } from "./format";
import type { IntelligenceProgress, IntelPayload, TranscriptSegment } from "../types";

/** Plain-language progress for a summary job. */
export function summaryStageLabel(p: IntelligenceProgress | null, waiting: string | null, queued: boolean): string {
  if (waiting === "recording") return "Waiting until the recording stops…";
  if (waiting === "battery") return "Waiting until your computer is plugged in…";
  if (!p) return queued ? "Waiting for the transcript queue…" : "Starting…";
  switch (p.stage) {
    case "loading":
      return "Loading the AI model…";
    case "preparing":
      return "Reading the transcript…";
    case "part":
      return p.parts && p.parts > 1 ? `Summarizing part ${p.part} of ${p.parts}…` : "Writing the summary…";
    case "combining":
      return "Combining the parts…";
    case "checking":
      return "Checking every item against the transcript…";
  }
}

/** A spoken deadline ("Friday") is shown as said; only ISO dates are dates. */
export const isIsoDate = (s: string | null | undefined) => !!s && /^\d{4}-\d{2}-\d{2}$/.test(s);

/** Markdown of a summary, with timestamps for every item's evidence. */
export function summaryToMarkdown(meetingTitle: string, p: IntelPayload, segments: Pick<TranscriptSegment, "id" | "startMs">[]): string {
  const at = new Map(segments.map((s) => [s.id, s.startMs]));
  const refs = (ids: string[]) => {
    const times = ids.map((id) => at.get(id)).filter((t): t is number => t !== undefined).map(formatClock);
    return times.length ? ` _(${times.join(", ")})_` : "";
  };
  const out: string[] = [`# ${meetingTitle}`, "", p.summary, ""];
  const list = (title: string, items: string[]) => {
    if (!items.length) return;
    out.push(`## ${title}`, "", ...items, "");
  };
  list(
    "Decisions",
    p.decisions.map((d) => `- ${d.description}${d.status === "suggested" ? " (proposed, not agreed)" : ""}${refs(d.source_segment_ids)}`),
  );
  list(
    "Action items",
    p.action_items.map((a) => {
      const who = [a.owner && `owner: ${a.owner}`, a.due_date && `due: ${a.due_date}`].filter(Boolean).join(", ");
      return `- [ ] ${a.title}${who ? ` — ${who}` : ""}${refs(a.source_segment_ids)}`;
    }),
  );
  list("Topics", p.topics.map((t) => `- **${t.title}** — ${t.description}${refs(t.source_segment_ids)}`));
  list("Blockers", p.blockers.map((n) => `- ${n.description}${refs(n.source_segment_ids)}`));
  list("Open questions", p.open_questions.map((n) => `- ${n.description}${refs(n.source_segment_ids)}`));
  list("Follow-ups", p.follow_ups.map((n) => `- ${n.description}${refs(n.source_segment_ids)}`));
  out.push("---", "_Made on this computer by Wisp AI. Check suggestions against the transcript before relying on them._", "");
  return out.join("\n");
}
