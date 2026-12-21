import clsx from "clsx";
import { ArrowUp, Loader2, SearchX } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "../../components/ui";
import { dayLabel, formatClock } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AskResult, AskSource } from "../../types";
import { PROVIDER_NAMES, useCloud } from "../cloud/useCloud";

type Range = "any" | "week" | "month" | "quarter";
const RANGES: { id: Range; label: string; days: number | null }[] = [
  { id: "any", label: "All meetings", days: null },
  { id: "week", label: "Past week", days: 7 },
  { id: "month", label: "Past month", days: 31 },
  { id: "quarter", label: "Past 3 months", days: 92 },
];

interface Turn {
  question: string;
  result?: AskResult;
  error?: string;
}

const KIND_LABEL: Record<AskSource["kind"], string> = {
  line: "Transcript",
  summary: "Summary",
  decision: "Decision",
  action: "Action item",
  notes: "Your notes",
  question: "Open question",
  blocker: "Blocker",
  followup: "Follow-up",
  memory: "Memory",
};

/**
 * Ask Wisp AI (FR-16) about one meeting or all of them. Answers come only
 * from the user's meetings, cite where each fact came from, and say so when
 * the meetings don't answer the question. Runs on this computer.
 */
export function AskView({ meetingId, initial }: { meetingId?: string; initial?: string }) {
  const where = useCloud().route("ask");
  const whereText = where === "local" ? "on this computer" : `by ${PROVIDER_NAMES[where] ?? where}, after you approve sending excerpts`;
  const [question, setQuestion] = useState("");
  const [range, setRange] = useState<Range>("any");
  const [turns, setTurns] = useState<Turn[]>([]);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLDivElement>(null);

  useEffect(() => input.current?.focus(), []);
  // A question typed on Home: ask it once on arrival.
  const askedInitial = useRef(false);
  useEffect(() => end.current?.scrollIntoView({ block: "end", behavior: "smooth" }), [turns.length, busy]);

  const ask = async (q: string) => {
    const text = q.trim();
    if (!text || busy) return;
    setQuestion("");
    setBusy(true);
    setTurns((t) => [...t, { question: text }]);
    const days = RANGES.find((r) => r.id === range)?.days;
    try {
      const result = await ipc.ask({
        question: text,
        meetingId: meetingId ?? null,
        from: !meetingId && days ? new Date(Date.now() - days * 86_400_000).toISOString() : null,
      });
      setTurns((t) => t.map((x, i) => (i === t.length - 1 ? { ...x, result } : x)));
    } catch (e) {
      setTurns((t) => t.map((x, i) => (i === t.length - 1 ? { ...x, error: errorMessage(e) } : x)));
    } finally {
      setBusy(false);
      input.current?.focus();
    }
  };

  useEffect(() => {
    if (!initial?.trim() || askedInitial.current) return;
    askedInitial.current = true;
    ask(initial);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initial]);

  const suggestions = meetingId
    ? ["What was decided?", "What is still open or unresolved?", "Who agreed to do what?"]
    : ["What did we decide last week?", "Which action items are still open?", "What are the open questions about the launch?"];

  return (
    <div className="flex flex-col gap-5">
      {turns.length === 0 && (
        <div className="text-[13px] text-ink-3">
          <p>
            {meetingId ? "Ask about this meeting." : "Ask about all your meetings."} Answers come only from your transcripts, summaries and notes,
            with links to where each fact came from. Answers are written {whereText}.
          </p>
          <div className="mt-3 flex flex-wrap gap-2">
            {suggestions.map((s) => (
              <button key={s} onClick={() => ask(s)} className="rounded-full border border-line px-3 py-1 text-[12.5px] text-ink-2 hover:bg-sunken hover:text-ink">
                {s}
              </button>
            ))}
          </div>
        </div>
      )}

      {turns.map((t, i) => (
        <div key={i} className="space-y-3">
          <div className="ml-auto w-fit max-w-[85%] rounded-2xl bg-sunken px-4 py-2 text-[14px]">{t.question}</div>
          {t.result ? (
            <AnswerCard result={t.result} where={where === "local" ? "on this computer" : `by ${PROVIDER_NAMES[where] ?? where}`} />
          ) : t.error ? (
            <p className="rounded-lg bg-rec/5 px-3 py-2 text-[13px] text-rec" role="alert">
              {t.error}
            </p>
          ) : (
            <p className="flex items-center gap-2 text-[13px] text-ink-3" role="status">
              <Loader2 size={14} className="animate-spin" /> Reading {meetingId ? "the meeting" : "your meetings"}…
            </p>
          )}
        </div>
      ))}
      <div ref={end} />

      <form
        className="sticky bottom-0 rounded-2xl border border-line bg-canvas p-2 shadow-sm focus-within:border-accent"
        onSubmit={(e) => {
          e.preventDefault();
          ask(question);
        }}
      >
        <textarea
          ref={input}
          value={question}
          rows={2}
          maxLength={1000}
          onChange={(e) => setQuestion(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              ask(question);
            }
          }}
          placeholder={meetingId ? "Ask about this meeting" : "Ask about your meetings"}
          aria-label="Question"
          className="w-full resize-none bg-transparent px-2 py-1 text-[14px] placeholder:text-ink-3 focus:outline-none"
        />
        <div className="flex items-center justify-between gap-2 px-1">
          {meetingId ? (
            <span className="text-[11.5px] text-ink-3">This meeting only</span>
          ) : (
            <select
              value={range}
              onChange={(e) => setRange(e.target.value as Range)}
              aria-label="Which meetings"
              className="h-7 rounded-md border border-line bg-canvas px-1.5 text-[12px]"
            >
              {RANGES.map((r) => (
                <option key={r.id} value={r.id}>
                  {r.label}
                </option>
              ))}
            </select>
          )}
          <Button size="sm" type="submit" disabled={busy || !question.trim()} aria-label="Ask">
            {busy ? <Loader2 size={14} className="animate-spin" /> : <ArrowUp size={14} />}
          </Button>
        </div>
      </form>
    </div>
  );
}

export function AnswerCard({ result, where = "on this computer" }: { result: AskResult; where?: string }) {
  const { navigate } = useApp();
  const open = (s: AskSource) => {
    if (s.kind === "line") navigate({ name: "meetings", meetingId: s.meetingId, lineId: s.refId });
    else if (s.kind === "notes") navigate({ name: "meetings", meetingId: s.meetingId, tab: "notes" });
    else navigate({ name: "meetings", meetingId: s.meetingId, tab: "summary" });
  };
  const byN = new Map(result.sources.map((s) => [s.n, s]));
  return (
    <div className="space-y-3">
      {result.found ? (
        <p className="whitespace-pre-wrap text-[14.5px] leading-7">
          <Cited text={result.answer} sources={byN} onOpen={open} />
        </p>
      ) : (
        <div className="rounded-xl border border-line px-4 py-3">
          <p className="flex items-center gap-2 text-[14px] font-medium">
            <SearchX size={15} className="text-ink-3" /> Wisp couldn’t find this in your meetings.
          </p>
          {result.answer && <p className="mt-1 text-[13px] text-ink-2">{result.answer}</p>}
        </div>
      )}
      {result.sources.length > 0 && (
        <div>
          <div className="mb-1 text-[11.5px] font-medium uppercase tracking-wide text-ink-3">{result.found ? "Sources" : "Closest passages"}</div>
          <ul className="space-y-1">
            {result.sources.map((s) => (
              <li key={s.n}>
                <button onClick={() => open(s)} className="flex w-full gap-3 rounded-lg px-2 py-1.5 text-left hover:bg-sunken">
                  {result.found && <span className="mt-0.5 shrink-0 text-[11.5px] font-semibold text-accent">[{s.n}]</span>}
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[12.5px] font-medium">
                      {s.meetingTitle}
                      <span className="font-normal text-ink-3">
                        {" "}
                        · {dayLabel(s.startedAt)} · {s.kind === "line" && s.startMs != null ? formatClock(s.startMs) : KIND_LABEL[s.kind]}
                      </span>
                    </span>
                    <span className="line-clamp-2 text-[12.5px] text-ink-2">{s.text}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      )}
      <p className="text-[11.5px] text-ink-3">
        Read {result.considered} passage{result.considered === 1 ? "" : "s"} in {(result.millis / 1000).toFixed(1)} s {where}. Check
        important details in the sources.
      </p>
    </div>
  );
}

/** The answer with each [n] turned into a link to its source. */
export function Cited({ text, sources, onOpen }: { text: string; sources: Map<number, AskSource>; onOpen: (s: AskSource) => void }) {
  const parts = text.split(/(\[\d+(?:,\s*\d+)*\])/g);
  return (
    <>
      {parts.map((p, i) => {
        const m = p.match(/^\[(.+)\]$/);
        if (!m) return <span key={i}>{p}</span>;
        const nums = m[1].split(",").map((n) => Number(n.trim()));
        return (
          <span key={i} className="whitespace-nowrap">
            {nums.map((n) => {
              const s = sources.get(n);
              return s ? (
                <button
                  key={n}
                  onClick={() => onOpen(s)}
                  title={`${s.meetingTitle}: ${s.text.slice(0, 120)}`}
                  className={clsx("mx-px rounded px-1 align-super text-[10.5px] font-semibold text-accent hover:bg-accent/10")}
                >
                  {n}
                </button>
              ) : null;
            })}
          </span>
        );
      })}
    </>
  );
}
