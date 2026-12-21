import { FileText, Gavel, Languages, ListChecks, MessageSquareText, NotebookPen, Search, Sparkles, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { dayLabel, formatClock } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { SearchHit } from "../../types";

const KIND: Record<SearchHit["kind"], { label: string; icon: React.ReactNode }> = {
  line: { label: "Transcript", icon: <MessageSquareText size={13} /> },
  title: { label: "Title", icon: <FileText size={13} /> },
  notes: { label: "Your notes", icon: <NotebookPen size={13} /> },
  summary: { label: "Summary", icon: <Sparkles size={13} /> },
  action: { label: "Action item", icon: <ListChecks size={13} /> },
  decision: { label: "Decision", icon: <Gavel size={13} /> },
  translation: { label: "Translation", icon: <Languages size={13} /> },
};

type Range = "any" | "week" | "month" | "year";
const RANGES: { id: Range; label: string; days: number | null }[] = [
  { id: "any", label: "Any time", days: null },
  { id: "week", label: "Past week", days: 7 },
  { id: "month", label: "Past month", days: 31 },
  { id: "year", label: "Past year", days: 366 },
];

/** Keyword search across every meeting (FR-15.01). Runs on this computer. */
export function SearchPage({ initial }: { initial?: string }) {
  const { navigate, toast } = useApp();
  const [text, setText] = useState(initial ?? "");
  const [range, setRange] = useState<Range>("any");
  const [archived, setArchived] = useState(false);
  const [hits, setHits] = useState<SearchHit[] | null>(null);
  const [meta, setMeta] = useState<{ semantic: boolean; pending: number } | null>(null);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => input.current?.focus(), []);

  useEffect(() => {
    const q = text.trim();
    if (!q) {
      setHits(null);
      return;
    }
    let stale = false;
    const t = setTimeout(async () => {
      const days = RANGES.find((r) => r.id === range)?.days;
      const from = days ? new Date(Date.now() - days * 86_400_000).toISOString() : null;
      try {
        const r = await ipc.search({ text: q, from, includeArchived: archived, limit: 200 });
        if (!stale) {
          setHits(r.hits);
          setMeta({ semantic: r.semantic, pending: r.pending });
        }
      } catch (e) {
        if (!stale) toast(errorMessage(e));
      }
    }, 180);
    return () => {
      stale = true;
      clearTimeout(t);
    };
  }, [text, range, archived, toast]);

  // Group by meeting, keeping the best-ranked meeting first.
  const groups = useMemo(() => {
    const m = new Map<string, SearchHit[]>();
    for (const h of hits ?? []) m.set(h.meetingId, [...(m.get(h.meetingId) ?? []), h]);
    return [...m.values()];
  }, [hits]);

  const open = (h: SearchHit) => {
    if (h.kind === "line") navigate({ name: "meetings", meetingId: h.meetingId, lineId: h.refId });
    else if (h.kind === "notes") navigate({ name: "meetings", meetingId: h.meetingId, tab: "notes" });
    else if (h.kind === "title") navigate({ name: "meetings", meetingId: h.meetingId });
    else navigate({ name: "meetings", meetingId: h.meetingId, tab: "summary" });
  };

  return (
    <div className="mx-auto max-w-3xl px-10 pb-16 pt-2">
      <h1 className="font-display text-[30px] leading-tight tracking-tight">Search</h1>
      <p className="mt-1 text-[13px] text-ink-3">
        Titles, transcripts and their translations, notes, summaries, decisions and actions. Searched on this computer.
      </p>

      <label className="relative mt-5 block">
        <Search size={16} className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-ink-3" />
        <input
          ref={input}
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder="Search your meetings"
          aria-label="Search your meetings"
          className="h-11 w-full rounded-xl border border-line bg-canvas pl-10 pr-9 text-[15px] placeholder:text-ink-3 focus:border-accent focus:outline-none"
        />
        {text && (
          <button aria-label="Clear search" onClick={() => setText("")} className="absolute right-3 top-1/2 -translate-y-1/2 text-ink-3 hover:text-ink">
            <X size={15} />
          </button>
        )}
      </label>

      <div className="mt-3 flex flex-wrap items-center gap-3 text-[12.5px] text-ink-2">
        <select
          value={range}
          onChange={(e) => setRange(e.target.value as Range)}
          aria-label="Date range"
          className="h-7 rounded-md border border-line bg-canvas px-1.5"
        >
          {RANGES.map((r) => (
            <option key={r.id} value={r.id}>
              {r.label}
            </option>
          ))}
        </select>
        <label className="flex items-center gap-1.5">
          <input type="checkbox" checked={archived} onChange={(e) => setArchived(e.target.checked)} />
          Include archived
        </label>
        <span className="text-ink-3">Use quotes for an exact phrase.</span>
      </div>
      {meta && !meta.semantic && (
        <p className="mt-3 text-[12.5px] text-ink-3">
          Searching exact words.{" "}
          <button className="text-accent hover:underline" onClick={() => navigate({ name: "settings", section: "models" })}>
            Get Wisp Search
          </button>{" "}
          to also find meetings by meaning and ask questions about them.
        </p>
      )}
      {meta?.semantic && meta.pending > 0 && (
        <p className="mt-3 text-[12.5px] text-ink-3">
          Still indexing {meta.pending} meeting{meta.pending === 1 ? "" : "s"} for search by meaning; their exact words are already searchable.
        </p>
      )}

      <div className="mt-6" aria-live="polite">
        {hits === null ? null : hits.length === 0 ? (
          <p className="py-10 text-center text-[13.5px] text-ink-3">Nothing matches “{text.trim()}”.</p>
        ) : (
          <>
            <p className="mb-3 text-[12px] text-ink-3">
              {hits.length === 200 ? "First 200 results" : `${hits.length} result${hits.length === 1 ? "" : "s"}`} in {groups.length} meeting
              {groups.length === 1 ? "" : "s"}
            </p>
            <div className="space-y-5">
              {groups.map((g) => (
                <section key={g[0].meetingId}>
                  <button
                    onClick={() => navigate({ name: "meetings", meetingId: g[0].meetingId })}
                    className="text-left text-[14.5px] font-semibold hover:underline"
                  >
                    {g[0].meetingTitle}
                  </button>
                  <div className="text-[12px] text-ink-3">{dayLabel(g[0].startedAt)}</div>
                  <ul className="mt-1.5 space-y-0.5">
                    {g.slice(0, 8).map((h) => (
                      <li key={`${h.kind}-${h.refId}`}>
                        <button onClick={() => open(h)} className="flex w-full items-start gap-3 rounded-lg px-2 py-1.5 text-left hover:bg-sunken">
                          <span className="flex w-28 shrink-0 items-center gap-1.5 pt-0.5 text-[11.5px] text-ink-3">
                            {KIND[h.kind].icon}
                            {h.kind === "line" && h.startMs != null ? formatClock(h.startMs) : KIND[h.kind].label}
                          </span>
                          <span className="min-w-0 flex-1 text-[13.5px] leading-6 text-ink-2">
                            <Highlighted text={h.snippet} ranges={h.highlights} />
                            {h.matched === "meaning" && (
                              <span className="ml-2 whitespace-nowrap rounded-full bg-sunken px-1.5 py-px text-[10.5px] text-ink-3">similar meaning</span>
                            )}
                          </span>
                        </button>
                      </li>
                    ))}
                    {g.length > 8 && (
                      <li className="px-2 text-[12px] text-ink-3">
                        and {g.length - 8} more in this meeting
                      </li>
                    )}
                  </ul>
                </section>
              ))}
            </div>
          </>
        )}
      </div>
    </div>
  );
}

/** The snippet with matched ranges marked; overlapping ranges are merged. */
export function Highlighted({ text, ranges }: { text: string; ranges: [number, number][] }) {
  const merged: [number, number][] = [];
  for (const [a, b] of [...ranges].sort((x, y) => x[0] - y[0])) {
    const last = merged[merged.length - 1];
    if (last && a <= last[1]) last[1] = Math.max(last[1], b);
    else merged.push([a, b]);
  }
  const out: React.ReactNode[] = [];
  let at = 0;
  merged.forEach(([a, b], i) => {
    if (a > at) out.push(text.slice(at, a));
    out.push(
      <mark key={i} className="rounded-sm bg-accent/20 px-px text-ink">
        {text.slice(a, b)}
      </mark>,
    );
    at = b;
  });
  out.push(text.slice(at));
  return <>{out}</>;
}
