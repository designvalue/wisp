import type { PrepBrief } from "../../types";

/** The brief as Markdown, citations as written. */
export function toMarkdown(b: PrepBrief): string {
  const out: string[] = [`# Brief: ${b.subject}`, ""];
  if (b.overview?.found) out.push(b.overview.text, "");
  const list = (title: string, items: string[]) => {
    if (items.length) out.push(`## ${title}`, "", ...items.map((i) => `- ${i}`), "");
  };
  list(
    "Still open",
    b.actions.map((a) => [a.title, a.owner ? `owner: ${a.owner}` : "no owner given", a.dueDate ? `due ${a.dueDate}` : null, a.confirmed ? null : "suggested, not confirmed"].filter(Boolean).join(" · ")),
  );
  list("Open questions and blockers", b.notes.map((n) => `${n.text} (${n.meetingTitle})`));
  list("Decisions", b.decisions.map((d) => `${d.description}${d.status === "confirmed" ? "" : " (proposed)"} (${d.meetingTitle})`));
  list("Previous meetings", b.meetings.map((m) => `${m.title} (${m.startedAt.slice(0, 10)})${m.summary ? `: ${m.summary}` : ""}`));
  list("What Wisp remembers", b.memory.map((e) => `${e.subject}: ${e.detail}`));
  if (b.overview?.found && b.overview.sources.length) {
    out.push("## Sources", "", ...b.overview.sources.map((s) => `${s.n}. ${s.meetingTitle}: ${s.text}`), "");
  }
  return out.join("\n").trimEnd() + "\n";
}
