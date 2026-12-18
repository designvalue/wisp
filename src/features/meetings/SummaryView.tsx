import clsx from "clsx";
import { ask } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ArrowLeftRight,
  Check,
  CircleHelp,
  Copy,
  CornerDownRight,
  Gavel,
  Hash,
  ListChecks,
  Loader2,
  RotateCcw,
  Sparkles,
  Trash2,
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

  const run = async (options: SummaryOptions = {}) => {
    if (summary && !options.runNow) {
      const ok = await ask(
        "Make a new summary? Suggestions you have not confirmed are replaced. Confirmed actions, your notes and your edits to actions are kept.",
        { title: "Redo summary", kind: "info", okLabel: "Redo" },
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

  if (isLive) {
    return (
      <EmptyState icon={<Sparkles size={26} />} title="Summary comes after the meeting">
        Wisp writes the summary once the recording stops and the transcript is ready.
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
    <div className="flex flex-wrap items-center gap-2">
      {info && (
        <select
          aria-label="Meeting type"
          value={chosenTemplate}
          onChange={(e) => setTemplate(e.target.value)}
          disabled={busy}
          className="h-7 rounded-lg border border-line bg-canvas px-2 text-[13px] text-ink-2"
          title={info.templates.find((t) => t.id === chosenTemplate)?.focus}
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
          className="h-7 rounded-lg border border-line bg-canvas px-2 text-[13px] text-ink-2"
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
      ) : (
        <Button size="sm" variant={summary ? "secondary" : "primary"} onClick={() => run()} disabled={!transcriptReady}>
          {summary ? <RotateCcw size={13} /> : <Sparkles size={13} />}
          {summary ? "Redo" : "Summarize"}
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
          {payload ? (
            <>
              {modelName} · {info?.templates.find((t) => t.id === usedTemplate)?.name ?? usedTemplate} ·{" "}
              {new Date(summary!.createdAt).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}
            </>
          ) : transcriptReady ? (
            runsOn === "local" ? "Summaries are made on this computer. Nothing leaves it." : `Summaries are made by ${PROVIDER_NAMES[runsOn] ?? runsOn} after you approve sending this meeting.`
          ) : (
            "Transcribe this meeting first; the summary is made from the transcript."
          )}
        </div>
        {controls}
      </div>

      {busy && (
        <div className="mt-4 rounded-xl border border-line bg-panel px-4 py-3" aria-live="polite">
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
        <div className="mt-5 space-y-7">
          <p className="text-[15px] leading-7">{tx("summary", payload.summary)}</p>

          <Block icon={<Gavel size={14} />} title="Decisions" empty="No decisions were made." count={view!.decisions.length}>
            {view!.decisions.map((d) => (
              <DecisionRow key={d.id} d={d} text={tx(`decision.${d.id}`, d.description)} segById={segById} onEvidence={onEvidence} onChanged={load} />
            ))}
          </Block>

          <Block
            icon={<ListChecks size={14} />}
            title="Action items"
            hint="Suggested by Wisp AI. Confirm the ones that are real; only confirmed actions go to your Actions list."
            empty="No tasks were assigned."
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

          <Block icon={<Hash size={14} />} title="Topics" count={payload.topics.length}>
            {payload.topics.map((t, i) => (
              <Item key={i} ids={t.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                <span className="font-medium">{tx(`topic.${i}.title`, t.title)}</span>
                {t.description && <span className="text-ink-2"> — {tx(`topic.${i}.description`, t.description)}</span>}
              </Item>
            ))}
          </Block>

          <Block icon={<AlertTriangle size={14} />} title="Blockers" count={payload.blockers.length}>
            {payload.blockers.map((n, i) => (
              <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {tx(`blocker.${i}`, n.description)}
              </Item>
            ))}
          </Block>

          <Block icon={<CircleHelp size={14} />} title="Open questions" count={payload.open_questions.length}>
            {payload.open_questions.map((n, i) => (
              <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {tx(`question.${i}`, n.description)}
              </Item>
            ))}
          </Block>

          <Block icon={<CornerDownRight size={14} />} title="Follow-ups" count={payload.follow_ups.length}>
            {payload.follow_ups.map((n, i) => (
              <Item key={i} ids={n.source_segment_ids} segById={segById} onEvidence={onEvidence}>
                {tx(`followup.${i}`, n.description)}
              </Item>
            ))}
          </Block>

          <p className="border-t border-line pt-3 text-[12px] leading-relaxed text-ink-3">
            Made on this computer in {Math.max(1, Math.round(payload.model_metadata.millis / 1000))} s
            {payload.model_metadata.chunks > 1 && ` from ${payload.model_metadata.chunks} parts`}. Every item links to
            what was said; owners and deadlines appear only when someone said them. Wisp AI can still misread a
            meeting — check before relying on it. Your notes are never changed.
          </p>
        </div>
      )}
    </div>
  );
}

function Block({
  icon,
  title,
  hint,
  empty,
  count,
  children,
}: {
  icon: React.ReactNode;
  title: string;
  hint?: string;
  empty?: string;
  count: number;
  children: React.ReactNode;
}) {
  if (count === 0 && !empty) return null;
  return (
    <section>
      <h3 className="flex items-center gap-1.5 text-[13px] font-semibold text-ink-2">
        {icon}
        {title}
        {count > 0 && <span className="font-normal text-ink-3">{count}</span>}
      </h3>
      {hint && count > 0 && <p className="mt-0.5 text-[12px] text-ink-3">{hint}</p>}
      {count === 0 ? <p className="mt-1.5 text-[13px] text-ink-3">{empty}</p> : <ul className="mt-2 space-y-2">{children}</ul>}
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
          className="rounded-md bg-sunken px-1.5 py-px text-[11.5px] tabular-nums text-ink-2 hover:bg-accent/10 hover:text-accent"
        >
          {formatClock(s.startMs)}
        </button>
      ))}
    </span>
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
    <li className="text-[14px] leading-6">
      {children} <Evidence ids={ids} segById={segById} onEvidence={onEvidence} />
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
    <li className="group flex items-start gap-2 text-[14px] leading-6">
      <button
        onClick={() => act(() => ipc.setDecisionStatus(d.id, agreed ? "suggested" : "confirmed"))}
        title={agreed ? "Agreed in the meeting. Click to mark as only proposed." : "Proposed, not agreed. Click to mark as agreed."}
        className={clsx(
          "mt-0.5 shrink-0 rounded-full px-2 py-px text-[11px] font-medium",
          agreed ? "bg-ok/10 text-ok" : "bg-sunken text-ink-3",
        )}
      >
        {agreed ? "Agreed" : "Proposed"}
      </button>
      <div className="min-w-0 flex-1">
        {text} <Evidence ids={d.sourceSegmentIds} segById={segById} onEvidence={onEvidence} />
      </div>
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
    <li className={clsx("rounded-xl border px-3 py-2.5", a.confirmed ? "border-line" : "border-dashed border-line bg-panel/60")}>
      <div className="flex items-start gap-2">
        <div className="min-w-0 flex-1">
          <input
            defaultValue={a.title}
            aria-label="Action title"
            onBlur={(e) => e.target.value.trim() && e.target.value !== a.title && act(() => ipc.updateAction(a.id, { title: e.target.value }))}
            onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
            className={clsx("w-full bg-transparent text-[14px] focus:outline-none", a.status === "completed" && "text-ink-3 line-through")}
          />
          {translated && <div className="text-[13px] text-ink-2">{translated}</div>}
          <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] text-ink-3">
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
        {a.confirmed ? (
          <span className="inline-flex shrink-0 items-center gap-1 pt-0.5 text-[12px] text-ok">
            <Check size={13} /> In your actions
          </span>
        ) : (
          <div className="flex shrink-0 items-center gap-1">
            <Button size="sm" onClick={() => act(() => ipc.updateAction(a.id, { confirmed: true }))}>
              <Check size={13} /> Confirm
            </Button>
            <IconButton label="Dismiss suggestion" onClick={() => act(() => ipc.deleteAction(a.id))}>
              <X size={15} />
            </IconButton>
          </div>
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
