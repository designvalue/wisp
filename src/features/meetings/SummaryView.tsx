import clsx from "clsx";
import { ask } from "@tauri-apps/plugin-dialog";
import {
  ArrowLeftRight,
  Check,
  Copy,
  Loader2,
  RotateCcw,
  Sparkles,
  Trash2,
  Undo2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { Button, EmptyState, IconButton, Segmented } from "../../components/ui";
import type { TranscriptMode } from "./TranslationControls";
import { formatClock } from "../../lib/format";
import { isIsoDate, summaryStageLabel, summaryToMarkdown } from "../../lib/summary";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import { HandoffDialog } from "../cloud/HandoffDialog";
import { PROVIDER_NAMES, useCloud } from "../cloud/useCloud";
import type {
  LiveNotes,
  IntelPayload,
  ActionItem,
  AiInfo,
  Decision,
  IntelligenceProgress,
  IntelligenceView,
  MeetingDetail,
  ModelInfo,
  SummaryOptions,
  TranscriptSegment,
} from "../../types";

/**
 * Summary, decisions, suggested actions, topics, blockers, open questions and
 * follow-ups (FR-11), each linked to the transcript lines it comes from
 * (FR-11.08). AI actions are suggestions until confirmed (FR-12). Generated
 * content never touches the user's notes (FR-11.09).
 */
export function SummaryView({
  detail,
  onEvidence,
  onChanged,
}: {
  detail: MeetingDetail;
  onEvidence: (segmentId: string) => void;
  onChanged: () => void;
}) {
  const { toast, navigate } = useApp();
  const cloud = useCloud();
  const [engine, setEngine] = useState<string | null>(null);
  const [handoff, setHandoff] = useState(false);
  const { meeting, transcript, actions } = detail;
  const [view, setView] = useState<IntelligenceView | null>(null);
  const [info, setInfo] = useState<AiInfo | null>(null);
  const [models, setModels] = useState<ModelInfo[] | null>(null);
  const [progress, setProgress] = useState<IntelligenceProgress | null>(null);
  const [template, setTemplate] = useState<string | null>(null);
  const [mode, setMode] = useState<TranscriptMode>("original");
  const [live, setLive] = useState<LiveNotes | null>(null);
  useEffect(() => {
    const get = () => ipc.liveNotes(meeting.id).then(setLive).catch(() => {});
    get();
    const un = events.onLiveNotes((id) => id === meeting.id && get());
    return () => {
      un.then((f) => f());
    };
  }, [meeting.id]);

  const load = useCallback(async () => {
    try {
      setView(await ipc.getIntelligence(meeting.id));
    } catch (e) {
      toast(errorMessage(e));
    }
  }, [meeting.id, toast]);

  useEffect(() => {
    load();
    ipc.aiInfo().then(setInfo).catch(() => {});
    ipc.listModels().then(setModels).catch(() => setModels([]));
    const a = events.onMeetingsChanged(load);
    const b = events.onTranscriptionDone(load);
    const c = events.onIntelligenceProgress((p) => p.meetingId === meeting.id && setProgress(p));
    return () => {
      [a, b, c].forEach((u) => u.then((f) => f()));
    };
  }, [load, meeting.id]);

  const job = view?.job ?? null;
  const busy = job?.status === "queued" || job?.status === "running";
  useEffect(() => {
    if (!busy) setProgress(null);
  }, [busy]);
  // Poll lightly while waiting (power or recording can change without an event).
  useEffect(() => {
    if (!view?.waiting) return;
    const t = setInterval(load, 15_000);
    return () => clearInterval(t);
  }, [view?.waiting, load]);

  const summary = view?.summary ?? null;
  const payload = summary?.payload;
  const usedTemplate = payload?.model_metadata.template ?? "general";
  const chosenTemplate = template ?? usedTemplate;
  const hasModel = models?.some((m) => m.kind === "llm" && m.state.state === "installed") ?? true;
  const modelName =
    summary?.provider && summary.provider !== "local"
      ? PROVIDER_NAMES[summary.provider] ?? summary.provider
      : models?.find((m) => m.id === summary?.modelId)?.name ?? summary?.modelId;
  const runsOn = engine ?? cloud.route("summary");
  const segById = useMemo(() => new Map(transcript.map((s) => [s.id, s])), [transcript]);
  const suggestions = actions.filter((a) => a.origin === "ai");
  const translation = view?.translation ?? null;
  const translatedCount = translation ? Object.keys(translation.items).length : 0;
  const shown: TranscriptMode = translatedCount > 0 ? mode : "original";
  /** Original, translated or both, for one translatable text (ML-05). */
  const tx = (key: string, text: string) => <Translated text={text} translated={translation?.items[key]} mode={shown} />;
  const isLive = meeting.status === "recording" || meeting.status === "paused";
  const transcriptReady = transcript.length > 0 && !transcript.every((s) => s.modelRevision?.startsWith("live:"));

  /** The user can edit the summary in its own language (not a translation
   * view), and not while a new one is being written. */
  const editable = shown === "original" && !isLive && !busy;
  /** Saves one change to the summary text; an emptied item is removed. */
  const change = async (fn: (p: IntelPayload) => void) => {
    if (!summary || !payload) return;
    const next: IntelPayload = structuredClone(payload);
    fn(next);
    try {
      await ipc.editSummary(summary.id, next);
      load();
    } catch (e) {
      toast(errorMessage(e));
    }
  };
  const editNote = (list: "blockers" | "open_questions" | "follow_ups", i: number) => (text: string) =>
    change((p) => {
      if (text) p[list][i].description = text;
      else p[list].splice(i, 1);
    });

  const run = async (options: SummaryOptions = {}) => {
    if (summary && !options.runNow) {
      const ok = await ask(
        payload?.edited
          ? "Make a new summary? Your edits to this summary are replaced by the new one. Confirmed actions and your notes are kept."
          : "Make a new summary? Suggestions you have not confirmed are replaced. Confirmed actions, your notes and your edits to actions are kept.",
        { title: "Redo summary", kind: payload?.edited ? "warning" : "info", okLabel: "Redo" },
      );
      if (!ok) return;
    }
    try {
      await ipc.summarizeMeeting(meeting.id, { template: chosenTemplate, engine, ...options });
      load();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const cancel = async () => {
    try {
      await ipc.cancelSummary(meeting.id);
      load();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  if (isLive || (live && !summary)) {
    return live ? (
      <LiveNotesView notes={live} recording={isLive} segById={segById} onEvidence={onEvidence} />
    ) : (
      <EmptyState icon={<Sparkles size={26} />} title="Summary comes after the meeting">
        Wisp writes the summary once the recording stops and the transcript is ready. With “Take notes during the
        meeting” on (Settings → AI notes), notes appear here a few minutes in.
      </EmptyState>
    );
  }

  if (!hasModel && !summary && runsOn === "local" && cloud.usable.length === 0) {
    return (
      <EmptyState icon={<Sparkles size={26} />} title="Add an AI model to get summaries">
        <p>
          Wisp AI writes summaries, decisions and action items on this computer, with links to the exact moments in the
          transcript. It needs a one-time download.
        </p>
        <Button className="mt-4" variant="primary" onClick={() => navigate({ name: "settings", section: "ai" })}>
          Choose an AI model
        </Button>
      </EmptyState>
    );
  }

  const controls = (
    <div className="flex flex-wrap items-center gap-1.5">
      {info && (
        <select
          aria-label="Meeting type"
          value={chosenTemplate}
          onChange={(e) => setTemplate(e.target.value)}
          disabled={busy}
          className="h-8 cursor-pointer rounded-full bg-sunken/60 px-3 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
          title={`Meeting type: ${info.templates.find((t) => t.id === chosenTemplate)?.focus ?? ""}`}
        >
          {info.templates
            .filter((t) => t.id !== "custom")
            .map((t) => (
              <option key={t.id} value={t.id}>
                {t.name}
              </option>
            ))}
        </select>
      )}
      {cloud.enabled && cloud.usable.length > 0 && (
        <select
          aria-label="Run with"
          value={runsOn}
          onChange={(e) => setEngine(e.target.value)}
          disabled={busy}
          className="h-8 cursor-pointer rounded-full bg-sunken/60 px-3 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
        >
          <option value="local">On this computer</option>
          {cloud.usable.map((p) => (
            <option key={p.id} value={p.id}>
              {PROVIDER_NAMES[p.id]}
            </option>
          ))}
        </select>
      )}
      {runsOn === "chatgpt" && (
        <button className="text-[12px] text-ink-3 hover:text-ink" onClick={() => ipc.chatgptManageUsage().catch(() => {})}>
          Using ChatGPT plan · Manage usage
        </button>
      )}
      {busy ? (
        <Button size="sm" variant="ghost" onClick={cancel}>
          <X size={14} /> Cancel
        </Button>
      ) : summary ? (
        <IconButton label="Redo summary" onClick={() => run()} disabled={!transcriptReady}>
          <RotateCcw size={15} />
        </IconButton>
      ) : (
        <Button size="sm" variant="primary" onClick={() => run()} disabled={!transcriptReady}>
          <Sparkles size={13} /> Summarize
        </Button>
      )}
      {!busy && transcriptReady && (
        <IconButton label="Summarize with another AI tool" onClick={() => setHandoff(true)}>
          <ArrowLeftRight size={15} />
        </IconButton>
      )}
      {payload && !busy && (
        <IconButton
          label="Copy summary as Markdown"
          onClick={() =>
            navigator.clipboard
              .writeText(summaryToMarkdown(meeting.title, payload, transcript))
              .then(() => toast("Summary copied"))
              .catch((e) => toast(errorMessage(e)))
          }
        >
          <Copy size={15} />
        </IconButton>
      )}
    </div>
  );

  return (
    <div>
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="text-[12.5px] text-ink-3">
          {payload ? null : transcriptReady ? (
            runsOn === "local" ? "Summaries are made on this computer. Nothing leaves it." : `Summaries are made by ${PROVIDER_NAMES[runsOn] ?? runsOn} after you approve sending this meeting.`
          ) : (
            "Transcribe this meeting first; the summary is made from the transcript."
          )}
        </div>
        {controls}
      </div>

      {busy && (
        <div className="mt-4 rounded-2xl bg-sunken/60 px-4 py-3" aria-live="polite">
          <div className="flex items-center gap-2 text-[13px]">
            <Loader2 size={14} className="animate-spin text-ink-3" />
            {summaryStageLabel(progress, view?.waiting ?? null, job?.status === "queued")}
            {view?.waiting === "battery" && (
              <Button size="sm" variant="ghost" className="ml-auto" onClick={() => run({ runNow: true })}>
                Run now
              </Button>
            )}
          </div>
          {progress && (
            <div className="mt-2 h-1 overflow-hidden rounded-full bg-sunken">
              <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${progress.percent}%` }} />
            </div>
          )}
        </div>
      )}

      {handoff && (
        <HandoffDialog meetingId={meeting.id} template={chosenTemplate} onClose={() => setHandoff(false)} onSaved={load} />
      )}

      {job?.status === "failed" && !busy && (
        <div className="mt-4 rounded-xl border border-rec/30 bg-rec/5 px-4 py-3 text-[13px]">
          <div className="font-medium text-rec">The summary could not be made</div>
          <div className="mt-0.5 text-ink-2">{errorMessage(job.error ?? "")}</div>
          {runsOn !== "local" && (
            <Button size="sm" className="mt-2" onClick={() => run({ engine: "local", runNow: true })} disabled={!hasModel}>
              Use Wisp AI on this computer instead
            </Button>
          )}
        </div>
      )}

      {payload && translation && translatedCount > 0 && (
        <div className="mt-4 flex flex-wrap items-center justify-between gap-2">
          <Segmented<TranscriptMode>
            label="Summary language"
            value={shown}
            onChange={setMode}
            options={[
              { label: "Original", value: "original" },
              { label: translation.language, value: "translated" },
              { label: "Both", value: "both" },
            ]}
          />
          {shown !== "original" && (
            <span className="text-[11.5px] text-ink-3">Machine translation by Wisp AI · check important details against the original</span>
          )}
        </div>
      )}

      {payload && (
        <div className="mt-6 space-y-8">
          {editable ? (
            <div className="text-[15.5px] leading-[1.75]">
              <Editable value={payload.summary} label="Overview" onSave={(text) => text && change((p) => void (p.summary = text))} />
            </div>
          ) : (
            <p className="text-[15.5px] leading-[1.75]">{tx("summary", payload.summary)}</p>
          )}

          <Block title="Decisions" count={view!.decisions.length}>
            {view!.decisions.map((d) => (
              <DecisionRow
                key={`${d.id}-${d.description}`}
                d={d}
                text={
                  editable ? (
                    <Editable
                      value={d.description}
                      label="Decision"
                      onSave={async (text) => {
                        try {
                          await (text ? ipc.setDecisionText(d.id, text) : ipc.deleteDecision(d.id));
                          load();
                        } catch (e) {
                          toast(errorMessage(e));
                        }
                      }}
                    />
                  ) : (
                    tx(`decision.${d.id}`, d.description)
                  )
                }
                segById={segById}
                onEvidence={onEvidence}
                onChanged={load}
              />
            ))}
          </Block>

          <Block
            title="Action items"
            hint="Suggested by Wisp AI. Confirm the real ones to add them to your Actions."
            count={suggestions.length}
          >
            {suggestions.map((a) => (
              <SuggestionRow
                key={`${a.id}-${a.updatedAt}`}
                a={a}
                translated={shown !== "original" ? translation?.items[`action.${a.id}`] : undefined}
                segById={segById}
                onEvidence={onEvidence}
                onChanged={onChanged}
              />
            ))}
          </Block>

          <Block title="Topics" count={payload.topics.length}>
            {payload.topics.map((t, i) => (
              <Item key={i} ids={t.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {editable ? (
                  <>
                    <Editable
                      value={t.title}
                      label="Topic"
                      className="font-medium"
                      onSave={(text) =>
                        change((p) => {
                          if (text) p.topics[i].title = text;
                          else p.topics.splice(i, 1);
                        })
                      }
                    />
                    <span className="text-ink-2"> — </span>
                    <Editable
                      value={t.description}
                      label="Topic details"
                      placeholder="Add details"
                      className="text-ink-2"
                      onSave={(text) => change((p) => void (p.topics[i].description = text))}
                    />
                  </>
                ) : (
                  <>
                    <span className="font-medium">{tx(`topic.${i}.title`, t.title)}</span>
                    {t.description && <span className="text-ink-2"> — {tx(`topic.${i}.description`, t.description)}</span>}
                  </>
                )}
              </Item>
            ))}
          </Block>

          <Block title="Blockers" count={payload.blockers.length}>
            {payload.blockers.map((n, i) => (
              <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {editable ? <Editable value={n.description} label="Blocker" onSave={editNote("blockers", i)} /> : tx(`blocker.${i}`, n.description)}
              </Item>
            ))}
          </Block>

          <Block title="Open questions" count={payload.open_questions.length}>
            {payload.open_questions.map((n, i) => (
              <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {editable ? (
                  <Editable value={n.description} label="Open question" onSave={editNote("open_questions", i)} />
                ) : (
                  tx(`question.${i}`, n.description)
                )}
              </Item>
            ))}
          </Block>

          <Block title="Follow-ups" count={payload.follow_ups.length}>
            {payload.follow_ups.map((n, i) => (
              <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {editable ? <Editable value={n.description} label="Follow-up" onSave={editNote("follow_ups", i)} /> : tx(`followup.${i}`, n.description)}
              </Item>
            ))}
          </Block>

          <p className="border-t border-line pt-4 text-[12px] leading-relaxed text-ink-3">
            {modelName} · {info?.templates.find((t) => t.id === usedTemplate)?.name ?? usedTemplate} ·{" "}
            {new Date(summary!.createdAt).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}
            {payload.edited && " · Edited by you"}. Click any text to edit it. Every
            item links to what was said; owners and deadlines appear only when someone said them. Wisp AI can misread a
            meeting, so check before relying on it.
          </p>
        </div>
      )}
    </div>
  );
}

function Block({ title, hint, count, children }: { title: string; hint?: string; count: number; children: React.ReactNode }) {
  if (count === 0) return null;
  return (
    <section>
      <h3 className="text-[15px] font-semibold tracking-tight">{title}</h3>
      {hint && <p className="mt-0.5 text-[12.5px] text-ink-3">{hint}</p>}
      <ul className="mt-2.5 space-y-2">{children}</ul>
    </section>
  );
}

/** Timestamp chips that jump to the cited transcript lines. */
function Evidence({
  ids,
  segById,
  onEvidence,
}: {
  ids: string[];
  segById: Map<string, TranscriptSegment>;
  onEvidence: (id: string) => void;
}) {
  const segs = ids.map((id) => segById.get(id)).filter((s): s is TranscriptSegment => !!s);
  if (!segs.length) {
    return <span className="text-[11.5px] text-ink-3">(source line was edited away)</span>;
  }
  return (
    <span className="inline-flex flex-wrap gap-1 align-middle">
      {segs.map((s) => (
        <button
          key={s.id}
          onClick={() => onEvidence(s.id)}
          title={`“${s.text}”`}
          aria-label={`Show what was said at ${formatClock(s.startMs)}`}
          className="rounded px-1 text-[11.5px] tabular-nums text-ink-3 hover:bg-accent/10 hover:text-accent"
        >
          {formatClock(s.startMs)}
        </button>
      ))}
    </span>
  );
}

/** Short notes from the live transcript, refreshed every few minutes. */
function LiveNotesView({
  notes,
  recording,
  segById,
  onEvidence,
}: {
  notes: LiveNotes;
  recording: boolean;
  segById: Map<string, TranscriptSegment>;
  onEvidence: (id: string) => void;
}) {
  const p = notes.payload;
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 30_000);
    return () => clearInterval(t);
  }, []);
  const mins = Math.max(0, Math.round((Date.now() - new Date(notes.updatedAt).getTime()) / 60_000));
  const ago = mins === 0 ? "just now" : mins === 1 ? "1 min ago" : `${mins} min ago`;
  return (
    <div>
      <div className="flex items-center gap-2 text-[12.5px] text-ink-3">
        {recording && <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-rec-solid" aria-hidden />}
        <span>
          {recording ? "Live notes" : "Notes from the meeting"} · updated {ago} ·{" "}
          {recording ? "the full summary comes after the meeting" : "the full summary is on its way"}
        </span>
      </div>
      <div className="mt-5 space-y-8">
        <p className="text-[15.5px] leading-[1.75]">{p.summary}</p>
        <Block title="Decisions so far" count={p.decisions.length}>
          {p.decisions.map((d, i) => (
            <Item key={i} ids={d.source_segment_ids} segById={segById} onEvidence={onEvidence}>
              {d.description}
              {d.status !== "confirmed" && <span className="text-[12px] text-ink-3"> (proposed)</span>}
            </Item>
          ))}
        </Block>
        <Block title="Action items so far" count={p.action_items.length}>
          {p.action_items.map((a, i) => (
            <Item key={i} ids={a.source_segment_ids} segById={segById} onEvidence={onEvidence}>
              {a.title}
              {a.owner && <span className="text-ink-2"> — {a.owner}</span>}
            </Item>
          ))}
        </Block>
        <Block title="Open questions" count={p.open_questions.length}>
          {p.open_questions.map((n, i) => (
            <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
              {n.description}
            </Item>
          ))}
        </Block>
        <p className="border-t border-line pt-4 text-[12px] leading-relaxed text-ink-3">
          Written by Wisp AI on this computer from the live transcript ({notes.lines} lines). Not saved: the summary after
          the meeting replaces these notes.
        </p>
      </div>
    </div>
  );
}

/**
 * Text you can click into and change, like a note: it looks like the text
 * around it until clicked. Enter or clicking away saves, Escape cancels,
 * and clearing it removes the item.
 */
function Editable({
  value,
  label,
  placeholder,
  className,
  onSave,
}: {
  value: string;
  label: string;
  placeholder?: string;
  className?: string;
  onSave: (text: string) => void;
}) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(value);
  if (!editing) {
    return (
      <span
        role="button"
        tabIndex={0}
        aria-label={`Edit ${label.toLowerCase()}`}
        title="Click to edit"
        onClick={() => {
          setDraft(value);
          setEditing(true);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            setDraft(value);
            setEditing(true);
          }
        }}
        className={clsx("cursor-text rounded-[4px] decoration-line underline-offset-4 hover:bg-sunken/70", className, !value && "text-ink-3")}
      >
        {value || placeholder}
      </span>
    );
  }
  const done = (save: boolean) => {
    setEditing(false);
    const text = draft.replace(/\s+/g, " ").trim();
    if (save && text !== value) onSave(text);
  };
  return (
    <textarea
      autoFocus
      aria-label={label}
      value={draft}
      placeholder={placeholder}
      onFocus={(e) => e.target.setSelectionRange(e.target.value.length, e.target.value.length)}
      onChange={(e) => setDraft(e.target.value)}
      onBlur={() => done(true)}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          done(false);
        } else if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          done(true);
        }
      }}
      style={{ fieldSizing: "content" } as React.CSSProperties}
      className={clsx(
        "block w-full resize-none rounded-md bg-sunken/70 px-1.5 py-0.5 -mx-1.5 focus:outline-none",
        className,
      )}
    />
  );
}

function Item({
  ids,
  segById,
  onEvidence,
  children,
}: {
  ids: string[];
  segById: Map<string, TranscriptSegment>;
  onEvidence: (id: string) => void;
  children: React.ReactNode;
}) {
  return (
    <li className="flex gap-3 text-[14.5px] leading-[1.65]">
      <span className="mt-[0.7em] h-1 w-1 shrink-0 rounded-full bg-ink-3" aria-hidden />
      <span className="min-w-0">
        {children} <Evidence ids={ids} segById={segById} onEvidence={onEvidence} />
      </span>
    </li>
  );
}

function DecisionRow({
  d,
  text,
  segById,
  onEvidence,
  onChanged,
}: {
  d: Decision;
  /** The description as shown (original, translated or both). */
  text: React.ReactNode;
  segById: Map<string, TranscriptSegment>;
  onEvidence: (id: string) => void;
  onChanged: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const agreed = d.status === "confirmed";
  const act = async (fn: () => Promise<void>) => {
    try {
      await fn();
      onChanged();
    } catch (e) {
      toast(errorMessage(e));
    }
  };
  return (
    <li className="group flex items-start gap-3 text-[14.5px] leading-[1.65]">
      <span className="mt-[0.7em] h-1 w-1 shrink-0 rounded-full bg-ink-3" aria-hidden />
      <div className="min-w-0 flex-1">
        {text}{" "}
        {!agreed && <span className="text-[12px] text-ink-3">(proposed)</span>}{" "}
        <Evidence ids={d.sourceSegmentIds} segById={segById} onEvidence={onEvidence} />
      </div>
      <IconButton
        label={agreed ? "Mark as only proposed" : "Mark as agreed"}
        className="h-6 w-6 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
        onClick={() => act(() => ipc.setDecisionStatus(d.id, agreed ? "suggested" : "confirmed"))}
      >
        {agreed ? <Undo2 size={13} /> : <Check size={13} />}
      </IconButton>
      <IconButton
        label="Remove decision"
        className="h-6 w-6 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
        onClick={() => act(() => ipc.deleteDecision(d.id))}
      >
        <Trash2 size={13} />
      </IconButton>
    </li>
  );
}

function SuggestionRow({
  a,
  translated,
  segById,
  onEvidence,
  onChanged,
}: {
  a: ActionItem;
  /** Machine translation of the title, shown under it. */
  translated?: string;
  segById: Map<string, TranscriptSegment>;
  onEvidence: (id: string) => void;
  onChanged: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const act = async (fn: () => Promise<unknown>) => {
    try {
      await fn();
      onChanged();
    } catch (e) {
      toast(errorMessage(e));
    }
  };
  const spokenDue = a.dueDate && !isIsoDate(a.dueDate) ? a.dueDate : null;
  return (
    <li className="group">
      <div className="flex items-start gap-3">
        <button
          onClick={() => !a.confirmed && act(() => ipc.updateAction(a.id, { confirmed: true }))}
          disabled={a.confirmed}
          aria-label={a.confirmed ? "In your actions" : "Confirm: add to your actions"}
          title={a.confirmed ? "In your actions" : "Confirm: add to your actions"}
          className={clsx(
            "mt-[3px] inline-flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-full border transition-colors",
            a.confirmed ? "border-ok bg-ok text-canvas" : "border-ink-3/60 text-transparent hover:border-ok hover:text-ok",
          )}
        >
          <Check size={11} strokeWidth={3} />
        </button>
        <div className="min-w-0 flex-1">
          <input
            defaultValue={a.title}
            aria-label="Action title"
            onBlur={(e) => e.target.value.trim() && e.target.value !== a.title && act(() => ipc.updateAction(a.id, { title: e.target.value }))}
            onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            className={clsx("w-full bg-transparent text-[14.5px] leading-[1.65] focus:outline-none", a.status === "completed" && "text-ink-3 line-through")}
          />
          {translated && <div className="text-[13px] text-ink-2">{translated}</div>}
          <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-[12px] text-ink-3">
            <label className="flex items-center gap-1">
              Owner
              <input
                defaultValue={a.owner ?? ""}
                placeholder="not said"
                aria-label="Owner"
                onBlur={(e) => e.target.value !== (a.owner ?? "") && act(() => ipc.updateAction(a.id, { owner: e.target.value || null }))}
                className="w-28 bg-transparent text-ink-2 placeholder:text-ink-3 focus:outline-none"
              />
            </label>
            <span>
              Due{" "}
              {spokenDue ? (
                <span className="text-ink-2" title="As said in the meeting">
                  “{spokenDue}”
                </span>
              ) : a.dueDate ? (
                <span className="text-ink-2">{a.dueDate}</span>
              ) : (
                "not said"
              )}
            </span>
            <Evidence ids={a.sourceSegmentIds} segById={segById} onEvidence={onEvidence} />
          </div>
        </div>
        {!a.confirmed && (
          <IconButton
            label="Dismiss suggestion"
            className="h-6 w-6 opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
            onClick={() => act(() => ipc.deleteAction(a.id))}
          >
            <X size={14} />
          </IconButton>
        )}
      </div>
    </li>
  );
}

/** One translatable text in the chosen view. A missing translation shows the
 * original, marked, so nothing silently disappears. */
function Translated({ text, translated, mode }: { text: string; translated?: string; mode: TranscriptMode }) {
  if (mode === "original") return <>{text}</>;
  if (mode === "translated")
    return translated ? (
      <>{translated}</>
    ) : (
      <>
        {text}
        <span className="ml-1.5 align-middle text-[10.5px] text-ink-3" title="Not translated yet. Translate again to fill it in.">
          not translated
        </span>
      </>
    );
  return (
    <>
      {text}
      {translated && <span className="mt-0.5 block text-[0.92em] text-ink-2">{translated}</span>}
    </>
  );
}
