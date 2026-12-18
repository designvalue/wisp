import clsx from "clsx";
import { ClipboardList, Copy, Loader2, SearchX } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button, inputCls } from "../../components/ui";
import { dayLabel } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AskSource, PrepBrief } from "../../types";
import { Cited } from "../ask/AskView";
import { toMarkdown } from "./brief";

const NOTE_LABEL = { question: "Open question", blocker: "Blocker", followup: "Follow-up" } as const;

/**
 * Meeting preparation (FR-18): a brief about a person, project or topic, or
 * the next meeting in a series, from the user's own meetings. No calendar
 * needed. The sections come straight from the meetings; Wisp AI's overview
 * cites them.
 */
export function PreparePage({ subject: initial, meetingId }: { subject?: string; meetingId?: string }) {
  const { navigate, meetings, toast } = useApp();
  const [subject, setSubject] = useState(initial ?? "");
  const [people, setPeople] = useState<string[]>([]);
  const [brief, setBrief] = useState<PrepBrief | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [series, setSeries] = useState<string | undefined>(meetingId);
  const input = useRef<HTMLInputElement>(null);

  const prepare = async (text: string, seed?: string) => {
    const s = text.trim();
    if (!s || busy) return;
    setBusy(true);
    setError(null);
    setBrief(null);
    try {
      setBrief(await ipc.prepareBrief({ subject: s, meetingId: seed ?? null }));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    ipc.knownPeople().then(setPeople, () => setPeople([]));
    if (initial) prepare(initial, meetingId);
    else input.current?.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initial, meetingId]);

  const open = (s: AskSource) => {
    if (s.kind === "memory") navigate({ name: "memory" });
    else if (!s.meetingId) navigate({ name: "actions" });
    else if (s.kind === "action") navigate({ name: "meetings", meetingId: s.meetingId, tab: "actions" });
    else navigate({ name: "meetings", meetingId: s.meetingId, tab: "summary" });
  };

  const suggestions = [...people.slice(0, 5), ...meetings.filter((m) => m.status === "completed").slice(0, 3).map((m) => m.title)];

  return (
    <div className="mx-auto max-w-3xl px-10 pb-10 pt-12">
      <h1 className="font-display text-[30px] leading-tight tracking-tight">Prepare</h1>
      <p className="mt-1 max-w-xl text-[13px] leading-relaxed text-ink-2">
        A brief for your next meeting: what was said before, what was decided, and what is still open. Built from your own meetings on this computer; no
        calendar needed.
      </p>

      <form
        className="mt-5 flex gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          setSeries(undefined);
          prepare(subject);
        }}
      >
        <input
          ref={input}
          value={subject}
          maxLength={200}
          onChange={(e) => setSubject(e.target.value)}
          placeholder="Who or what is the meeting about? A person, project or topic"
          aria-label="Person, project or topic"
          className={inputCls}
        />
        <Button variant="primary" type="submit" disabled={busy || !subject.trim()}>
          {busy ? <Loader2 size={14} className="animate-spin" /> : <ClipboardList size={14} />} Prepare
        </Button>
      </form>
      {!brief && !busy && suggestions.length > 0 && (
        <div className="mt-3 flex flex-wrap gap-2">
          {suggestions.map((s) => (
            <button
              key={s}
              onClick={() => {
                setSubject(s);
                setSeries(undefined);
                prepare(s);
              }}
              className="max-w-[16rem] truncate rounded-full border border-line px-3 py-1 text-[12.5px] text-ink-2 hover:bg-sunken hover:text-ink"
            >
              {s}
            </button>
          ))}
        </div>
      )}

      {busy && (
        <p className="mt-8 flex items-center gap-2 text-[13px] text-ink-3" role="status">
          <Loader2 size={14} className="animate-spin" /> Reading your meetings{series ? " in this series" : ""}…
        </p>
      )}
      {error && (
        <p className="mt-6 rounded-lg bg-rec/5 px-3 py-2 text-[13px] text-rec" role="alert">
          {error}
        </p>
      )}

      {brief && (
        <article className="mt-8 space-y-8">
          <div className="flex items-start justify-between gap-4">
            <div>
              <h2 className="text-[19px] font-semibold">{brief.subject}</h2>
              <p className="text-[12.5px] text-ink-3">
                From {brief.meetings.length} meeting{brief.meetings.length === 1 ? "" : "s"}
                {brief.memory.length > 0 && ` and ${brief.memory.length} memor${brief.memory.length === 1 ? "y" : "ies"}`}
              </p>
            </div>
            <Button
              size="sm"
              onClick={async () => {
                await navigator.clipboard.writeText(toMarkdown(brief));
                toast("Brief copied as Markdown", "info");
              }}
            >
              <Copy size={13} /> Copy
            </Button>
          </div>

          {brief.overview ? (
            brief.overview.found ? (
              <div className="rounded-xl bg-sunken/60 px-4 py-3">
                <div className="mb-1 text-[11.5px] font-medium uppercase tracking-wide text-ink-3">Overview by Wisp AI</div>
                <p className="whitespace-pre-wrap text-[14px] leading-7">
                  <Cited text={brief.overview.text} sources={new Map(brief.overview.sources.map((s) => [s.n, s]))} onOpen={open} />
                </p>
              </div>
            ) : (
              <div className="rounded-xl border border-line px-4 py-3 text-[13px] text-ink-2">
                <span className="flex items-center gap-2 font-medium text-ink">
                  <SearchX size={14} className="text-ink-3" /> Wisp AI couldn’t write an overview from these meetings.
                </span>
                {brief.overview.text && <span className="mt-1 block">{brief.overview.text}</span>}
              </div>
            )
          ) : (
            brief.overviewNote && <p className="rounded-xl border border-line px-4 py-3 text-[13px] text-ink-2">{brief.overviewNote}</p>
          )}

          {brief.actions.length > 0 && (
            <Part title="Still open">
              {brief.actions.map((a) => (
                <Row
                  key={a.id}
                  onClick={() => (a.meetingId ? navigate({ name: "meetings", meetingId: a.meetingId, tab: a.confirmed ? "actions" : "summary" }) : navigate({ name: "actions" }))}
                  title={a.title}
                  meta={[a.owner ?? "No owner given", a.dueDate ? `due ${a.dueDate}` : null, a.meetingTitle].filter(Boolean).join(" · ")}
                  tag={a.confirmed ? undefined : "Suggested, not confirmed"}
                />
              ))}
            </Part>
          )}

          {brief.notes.length > 0 && (
            <Part title="Open questions and blockers">
              {brief.notes.map((n, i) => (
                <Row
                  key={i}
                  onClick={() => navigate({ name: "meetings", meetingId: n.meetingId, tab: "summary" })}
                  title={n.text}
                  meta={`${NOTE_LABEL[n.kind]} · ${n.meetingTitle} · ${dayLabel(n.startedAt)}`}
                />
              ))}
            </Part>
          )}

          {brief.decisions.length > 0 && (
            <Part title="Decisions">
              {brief.decisions.map((d) => (
                <Row
                  key={d.id}
                  onClick={() => navigate({ name: "meetings", meetingId: d.meetingId, tab: "summary" })}
                  title={d.description}
                  meta={`${d.meetingTitle} · ${dayLabel(d.startedAt)}`}
                  tag={d.status === "confirmed" ? undefined : "Proposed"}
                />
              ))}
            </Part>
          )}

          {brief.meetings.length > 0 && (
            <Part title="Previous meetings">
              {brief.meetings.map((m) => (
                <Row
                  key={m.id}
                  onClick={() => navigate({ name: "meetings", meetingId: m.id })}
                  title={`${m.title} · ${dayLabel(m.startedAt)}`}
                  meta={m.summary ?? "Not summarized yet"}
                  wrap
                />
              ))}
            </Part>
          )}

          {brief.memory.length > 0 && (
            <Part title="What Wisp remembers">
              {brief.memory.map((e) => (
                <Row key={e.id} onClick={() => navigate({ name: "memory" })} title={e.subject} meta={e.detail} wrap />
              ))}
            </Part>
          )}

          <p className="text-[11.5px] text-ink-3">
            Built in {(brief.millis / 1000).toFixed(1)} s on this computer. The lists come straight from your meetings; check the overview against them.
          </p>
        </article>
      )}
    </div>
  );
}

function Part({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h3 className="mb-1.5 text-[11.5px] font-medium uppercase tracking-wide text-ink-3">{title}</h3>
      <ul className="space-y-0.5">{children}</ul>
    </section>
  );
}

function Row({ title, meta, tag, onClick, wrap }: { title: string; meta: string; tag?: string; onClick: () => void; wrap?: boolean }) {
  return (
    <li>
      <button onClick={onClick} className="w-full rounded-lg px-2 py-1.5 text-left hover:bg-sunken">
        <span className="flex items-baseline gap-2 text-[13.5px]">
          <span className="min-w-0">{title}</span>
          {tag && <span className="shrink-0 rounded-full bg-sunken px-2 py-0.5 text-[11px] text-ink-3">{tag}</span>}
        </span>
        <span className={clsx("block text-[12.5px] text-ink-3", wrap ? "line-clamp-3" : "truncate")}>{meta}</span>
      </button>
    </li>
  );
}
