import clsx from "clsx";
import { ArrowUp, ChevronDown, Loader2, SearchX, SquarePen } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { TopBarSlot } from "../../components/TopBarSlot";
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
  memory: "What Wisp knows",
};

const SUGGESTIONS = ["What did we decide last week?", "Which action items are still open?", "What are the open questions about the launch?"];

/**
 * Ask Wisp AI (FR-16) about all your meetings, as a chat: your questions on
 * the right, answers under them, the box at the bottom. Answers come only
 * from the user's meetings, cite where each fact came from, and say so when
 * the meetings don't answer the question.
 */
export function AskView({ initial }: { initial?: string }) {
  const where = useCloud().route("ask");
  const whereText = where === "local" ? "on this computer" : `by ${PROVIDER_NAMES[where] ?? where}`;
  const [question, setQuestion] = useState("");
  const [range, setRange] = useState<Range>("any");
  const [turns, setTurns] = useState<Turn[]>([]);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLTextAreaElement>(null);
  const end = useRef<HTMLDivElement>(null);
  const askedInitial = useRef(false);

  useEffect(() => input.current?.focus(), [turns.length === 0]);
  useEffect(() => end.current?.scrollIntoView({ block: "end", behavior: "smooth" }), [turns, busy]);
  // The box grows with the question, up to a few lines.
  useLayoutEffect(() => {
    const el = input.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 200)}px`;
  }, [question]);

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
        meetingId: null,
        from: days ? new Date(Date.now() - days * 86_400_000).toISOString() : null,
      });
      setTurns((t) => t.map((x, i) => (i === t.length - 1 ? { ...x, result } : x)));
    } catch (e) {
      setTurns((t) => t.map((x, i) => (i === t.length - 1 ? { ...x, error: errorMessage(e) } : x)));
    } finally {
      setBusy(false);
      input.current?.focus();
    }
  };

  // A question typed on Home: ask it once on arrival.
  useEffect(() => {
    if (!initial?.trim() || askedInitial.current) return;
    askedInitial.current = true;
    ask(initial);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initial]);

  const composer = (
    <form
      onSubmit={(e) => {
        e.preventDefault();
        ask(question);
      }}
      className="rounded-[24px] border border-line bg-panel px-4 pb-2.5 pt-3 shadow-[0_8px_28px_-14px_rgb(0_0_0/0.3)] focus-within:border-ink-3"
    >
      <textarea
        ref={input}
        value={question}
        rows={1}
        maxLength={1000}
        onChange={(e) => setQuestion(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            ask(question);
          }
        }}
        placeholder={turns.length ? "Reply…" : "Ask anything about your meetings"}
        aria-label="Question"
        className="block max-h-[200px] w-full resize-none bg-transparent px-1 text-[15px] leading-6 placeholder:text-ink-3 focus:outline-none"
      />
      <div className="mt-2 flex items-center justify-between gap-2">
        <select
          value={range}
          onChange={(e) => setRange(e.target.value as Range)}
          aria-label="Which meetings"
          className="h-8 rounded-full bg-transparent px-2 text-[12.5px] text-ink-2 hover:bg-sunken focus:outline-none"
        >
          {RANGES.map((r) => (
            <option key={r.id} value={r.id}>
              {r.label}
            </option>
          ))}
        </select>
        <button
          type="submit"
          aria-label="Ask"
          disabled={busy || !question.trim()}
          className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-ink text-canvas hover:opacity-90 disabled:opacity-25"
        >
          {busy ? <Loader2 size={15} className="animate-spin" /> : <ArrowUp size={16} />}
        </button>
      </div>
    </form>
  );

  if (turns.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center px-10 pb-[14vh]">
        <h1 className="mb-7 text-center font-display text-[32px] leading-tight tracking-tight">What do you want to know?</h1>
        <div className="w-full max-w-[720px]">{composer}</div>
        <div className="mt-4 flex max-w-[720px] flex-wrap justify-center gap-2">
          {SUGGESTIONS.map((s) => (
            <button
              key={s}
              onClick={() => ask(s)}
              className="rounded-full border border-line px-3.5 py-1.5 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
            >
              {s}
            </button>
          ))}
        </div>
        <p className="mt-6 max-w-[520px] text-center text-[12px] leading-relaxed text-ink-3">
          Answers come only from your transcripts, summaries and notes, with links to where each fact came from. Written {whereText}.
        </p>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col">
      <TopBarSlot id="topbar-end">
        <button
          onClick={() => {
            if (busy) return;
            setTurns([]);
            setQuestion("");
          }}
          disabled={busy}
          className="inline-flex h-8 items-center gap-1.5 rounded-lg px-2.5 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink disabled:opacity-40"
        >
          <SquarePen size={14} /> New chat
        </button>
      </TopBarSlot>
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[720px] space-y-9 px-10 pb-8 pt-4">
          {turns.map((t, i) => (
            <div key={i} className="space-y-4">
              <div className="ml-auto w-fit max-w-[80%] whitespace-pre-wrap rounded-[20px] bg-sunken px-4 py-2.5 text-[15px] leading-6">
                {t.question}
              </div>
              {t.result ? (
                <AnswerCard result={t.result} where={whereText} />
              ) : t.error ? (
                <p className="rounded-lg bg-rec/5 px-3 py-2 text-[13.5px] text-rec" role="alert">
                  {t.error}
                </p>
              ) : (
                <p className="flex items-center gap-2 text-[14px] text-ink-3" role="status">
                  <Loader2 size={14} className="animate-spin" /> Reading your meetings…
                </p>
              )}
            </div>
          ))}
          <div ref={end} />
        </div>
      </div>
      <div className="mx-auto w-full max-w-[720px] px-10 pb-3">
        {composer}
        <p className="mt-1.5 text-center text-[11px] text-ink-3">Answers come only from your meetings, written {whereText}. Wisp AI can make mistakes.</p>
      </div>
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
  // Folded by default, like citations in a chat; the numbers in the answer still link to each source.
  const [showSources, setShowSources] = useState(!result.found);
  return (
    <div className="space-y-3">
      {result.found ? (
        <p className="whitespace-pre-wrap text-[15px] leading-7">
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
          <button
            onClick={() => setShowSources((v) => !v)}
            aria-expanded={showSources}
            className="inline-flex items-center gap-1 rounded-full border border-line px-2.5 py-1 text-[12px] text-ink-2 hover:bg-sunken hover:text-ink"
          >
            {result.sources.length} {result.found ? "source" : "closest passage"}
            {result.sources.length === 1 ? "" : "s"}
            <ChevronDown size={13} className={clsx("transition-transform", showSources && "rotate-180")} />
          </button>
          {showSources && (
            <ul className="mt-2 space-y-1">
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
          )}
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
