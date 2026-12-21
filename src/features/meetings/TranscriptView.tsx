import clsx from "clsx";
import { ask } from "@tauri-apps/plugin-dialog";
import { AlertTriangle, AudioLines, ChevronDown, Copy, Download, Headphones, Loader2, Mic, Pencil, Radio, RotateCcw, Search, Users, Video, X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { Button, EmptyState } from "../../components/ui";
import { FORMAT_LABEL, suggestedName } from "../../lib/exports";
import { formatClock } from "../../lib/format";
import {
  activeSegmentIndex,
  CHANNEL_LABEL,
  channelLabel,
  isLowConfidence,
  languageName,
  makeNameOf,
  speakerName,
  startsTurn,
  transcriptLanguages,
  transcriptToText,
} from "../../lib/transcript";
import { errorMessage, events, ipc } from "../../services/ipc";
import { TranslateMenu, TranslationBar, type TranscriptMode } from "./TranslationControls";
import { useApp } from "../../stores/app";
import type { MeetingDetail, ModelInfo, Speaker, TranscriptionProgress, TranscriptSegment } from "../../types";

const STAGE: Record<TranscriptionProgress["stage"], string> = {
  loading: "Starting the speech engine…",
  transcribing: "Transcribing on this device…",
  speakers: "Telling speakers apart…",
  saving: "Saving transcript…",
};

/** Stable, theme-neutral hues for speaker dots. */
const HUES = [212, 152, 32, 282, 342, 92, 188, 8];
const speakerColor = (position: number) => `hsl(${HUES[position % HUES.length]} 60% 52%)`;

type ExportKind = "pdf" | "docx" | "txt" | "md" | "srt" | "vtt";

/**
 * Transcript tab (FR-06): speakers, timestamps, click to play from that
 * moment, search, corrections, exports. Everything here was produced on
 * this device. Speaker labels are estimates the user can fix.
 */
export function TranscriptView({
  detail,
  audio,
  live,
  focus,
}: {
  detail: MeetingDetail;
  audio: React.RefObject<HTMLAudioElement | null>;
  live: boolean;
  /** Scroll to, highlight and play this line (evidence from a summary). */
  focus?: { id: string; n: number; play?: boolean } | null;
}) {
  const { toast, navigate } = useApp();
  const { meeting, transcript, speakers, transcriptionJob: job, recordings } = detail;
  const [progress, setProgress] = useState<TranscriptionProgress | null>(null);
  const [models, setModels] = useState<ModelInfo[] | null>(null);
  const [query, setQuery] = useState("");
  const [nowMs, setNowMs] = useState(-1);
  const [editing, setEditing] = useState<string | null>(null);
  const [showSpeakers, setShowSpeakers] = useState(false);
  const [mode, setMode] = useState<TranscriptMode>("original");
  const bottom = useRef<HTMLDivElement>(null);

  const busy = job?.status === "queued" || job?.status === "running";
  const hasAudio = recordings.some((r) => r.retained);
  const hasModel = models?.some((m) => m.kind === "speech" && m.state.state === "installed") ?? true;
  const isDraft = transcript.length > 0 && transcript.every((s) => s.modelRevision?.startsWith("live:"));

  useEffect(() => {
    ipc.listModels().then(setModels).catch(() => setModels([]));
  }, [job?.status]);

  useEffect(() => {
    const un = events.onTranscriptionProgress((p) => p.meetingId === meeting.id && setProgress(p));
    return () => {
      un.then((f) => f());
    };
  }, [meeting.id]);

  useEffect(() => {
    if (!busy) setProgress(null);
  }, [busy]);

  // While recording, keep the newest live lines in view.
  useEffect(() => {
    if (live) bottom.current?.scrollIntoView({ block: "end", behavior: "smooth" });
  }, [live, transcript.length]);

  // Follow playback: highlight the line being heard.
  useEffect(() => {
    const el = audio.current;
    if (!el) return;
    const tick = () => setNowMs(el.paused && el.currentTime === 0 ? -1 : el.currentTime * 1000);
    el.addEventListener("timeupdate", tick);
    el.addEventListener("seeked", tick);
    return () => {
      el.removeEventListener("timeupdate", tick);
      el.removeEventListener("seeked", tick);
    };
  }, [audio, transcript.length]);

  const me = useApp((s) => s.profile?.name ?? null);
  const nameOf = useMemo(() => makeNameOf(speakers, transcript, me), [speakers, transcript, me]);
  const position = useMemo(() => new Map(speakers.map((s) => [s.id, s.position])), [speakers]);
  const active = activeSegmentIndex(transcript, nowMs);
  const shown = useMemo(() => {
    const q = query.trim().toLocaleLowerCase();
    return transcript
      .map((s, i) => ({ s, i }))
      .filter(
        ({ s }) =>
          !q ||
          s.text.toLocaleLowerCase().includes(q) ||
          (s.translatedText ?? "").toLocaleLowerCase().includes(q) ||
          (nameOf(s) ?? "").toLocaleLowerCase().includes(q),
      );
  }, [transcript, query, nameOf]);
  const languages = transcriptLanguages(transcript);
  const uncertain = transcript.filter(isLowConfidence).length;
  const overlaps = transcript.filter((s) => s.overlap).length;
  const modelId = transcript[0]?.modelRevision?.split("@")[0];
  const modelName = models?.find((m) => m.id === modelId)?.name;
  const channels = new Set(transcript.map((s) => s.channel));

  const playFrom = (ms: number) => {
    const el = audio.current;
    if (!el) return;
    el.currentTime = ms / 1000;
    el.play().catch(() => {});
  };

  const [flash, setFlash] = useState<string | null>(null);
  useEffect(() => {
    if (!focus) return;
    const seg = transcript.find((s) => s.id === focus.id);
    if (!seg) return;
    setQuery("");
    setFlash(seg.id);
    requestAnimationFrame(() => document.getElementById(`seg-${seg.id}`)?.scrollIntoView({ block: "center", behavior: "smooth" }));
    if (hasAudio && !live && focus.play !== false) playFrom(seg.startMs);
    const t = setTimeout(() => setFlash(null), 5000);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focus?.n]);

  const run = async () => {
    let replace = false;
    if (detail.transcriptEdited) {
      replace = await ask(
        "You corrected lines or named speakers in this transcript. Transcribing again replaces them with a new transcript.",
        { title: "Replace your edits?", kind: "warning", okLabel: "Replace" },
      );
      if (!replace) return;
    }
    try {
      await ipc.transcribeMeeting(meeting.id, replace);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const stop = async () => {
    try {
      await ipc.cancelTranscription(meeting.id);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const copy = async () => {
    await navigator.clipboard.writeText(transcriptToText(transcript, formatClock, nameOf));
    toast("Transcript copied", "info");
  };

  const save = async (kind: ExportKind) => {
    try {
      const info = await ipc.exportInfo(meeting.id);
      const item = { artifact: "transcript" as const, format: kind };
      const result = await ipc.exportMeeting(meeting.id, {
        items: [item],
        options: { timestamps: true, speakers: true },
        suggestedName: suggestedName(item, info),
        filterName: FORMAT_LABEL[kind],
        zip: false,
      });
      if (!result.cancelled) toast("Transcript exported", "info");
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  if (busy) {
    const pct = progress && progress.stage !== "loading" ? progress.percent : null;
    return (
      <div className="rounded-2xl bg-sunken/60 px-5 py-4" aria-live="polite">
        <div className="flex items-center gap-3">
          <Loader2 size={16} className="animate-spin text-accent" />
          <div className="flex-1 text-[13.5px]">
            {job?.status === "queued" ? "Waiting to transcribe…" : STAGE[progress?.stage ?? "loading"]}
            {progress?.channel && progress.stage !== "saving" && (
              <span className="ml-1.5 text-ink-3">{CHANNEL_LABEL[progress.channel] ?? progress.channel} audio</span>
            )}
          </div>
          {pct !== null && <span className="text-[12.5px] tabular-nums text-ink-2">{pct}%</span>}
          <Button size="sm" variant="ghost" onClick={stop}>
            Cancel
          </Button>
        </div>
        <div className="mt-3 h-1.5 overflow-hidden rounded-full bg-sunken">
          <div
            className={clsx("h-full rounded-full bg-accent transition-[width]", pct === null && "w-1/3 animate-pulse")}
            style={pct !== null ? { width: `${Math.max(3, pct)}%` } : undefined}
          />
        </div>
        <p className="mt-3 text-[12.5px] text-ink-3">
          Runs entirely on this computer in a separate process. You can keep working or close this window; Wisp keeps
          going in the background.
        </p>
      </div>
    );
  }

  if (transcript.length === 0) {
    if (live) {
      return (
        <EmptyState icon={<Radio size={28} />} title="Listening…">
          If “Show it during the meeting” is on (Settings → Transcripts), lines appear here every few seconds. A full transcript is
          made when you stop.
        </EmptyState>
      );
    }
    if (detail.recordings.length === 0) {
      return (
        <EmptyState icon={<AudioLines size={28} />} title="Nothing was recorded">
          This meeting has only your notes. To get a transcript, record the next one or use Upload transcript.
        </EmptyState>
      );
    }
    if (!hasAudio) {
      return (
        <EmptyState icon={<AudioLines size={28} />} title="No audio to transcribe">
          This meeting’s audio is no longer stored, so a transcript can’t be made.
        </EmptyState>
      );
    }
    if (!hasModel) {
      return (
        <EmptyState icon={<AudioLines size={28} />} title="Download a speech model to transcribe">
          <p>
            Wisp transcribes on this computer, so it needs a speech model once. It is a one-time download, checked for
            integrity.
          </p>
          <Button variant="primary" className="mt-4" onClick={() => navigate({ name: "settings", section: "models" })}>
            Choose a model
          </Button>
        </EmptyState>
      );
    }
    return (
      <div>
        {job?.status === "failed" && <Failure message={job.error} />}
        <EmptyState
          icon={<AudioLines size={28} />}
          title={job?.status === "succeeded" ? "No speech was found" : "No transcript yet"}
        >
          <p>
            {job?.status === "succeeded"
              ? "The recording seems to be silent or too quiet. Check your audio in Settings."
              : "Transcribe this recording on your computer. Nothing is uploaded."}
          </p>
          <Button variant="primary" className="mt-4" onClick={run}>
            {job ? <RotateCcw size={15} /> : <AudioLines size={15} />}
            {job ? "Try again" : "Transcribe"}
          </Button>
        </EmptyState>
      </div>
    );
  }

  return (
    <div>
      {job?.status === "failed" && <Failure message={job.error} />}
      {(live || isDraft) && (
        <div className="mb-3 flex items-center gap-2 rounded-lg bg-accent/[0.07] px-3 py-2 text-[12.5px] text-ink-2">
          <Radio size={13} className={clsx("shrink-0 text-accent", live && "animate-pulse")} />
          <span className="flex-1">
            {live
              ? "Live draft. A full, more accurate transcript with speaker labels is made when you stop."
              : "This is the live draft. Transcribe for the full version with speaker labels."}
          </span>
          {!live && (
            <Button size="sm" variant="ghost" onClick={run}>
              Transcribe
            </Button>
          )}
        </div>
      )}

      {!live && (
        <div className="mb-3 flex flex-wrap items-center gap-2">
          <label className="relative min-w-48 flex-1">
            <Search size={14} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-ink-3" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search transcript"
              aria-label="Search transcript"
              className="h-8 w-full rounded-lg border border-line bg-canvas pl-8 pr-7 text-[13px] text-ink placeholder:text-ink-3 focus:border-accent focus:outline-none"
            />
            {query && (
              <button
                aria-label="Clear search"
                onClick={() => setQuery("")}
                className="absolute right-2 top-1/2 -translate-y-1/2 text-ink-3 hover:text-ink"
              >
                <X size={14} />
              </button>
            )}
          </label>
          {speakers.length > 0 && (
            <Button
              size="sm"
              variant={showSpeakers ? "secondary" : "ghost"}
              onClick={() => setShowSpeakers(!showSpeakers)}
            >
              <Users size={14} /> Speakers
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={copy}>
            <Copy size={14} /> Copy
          </Button>
          <TranslateMenu detail={detail} disabled={transcript.length === 0} />
          <ExportMenu onPick={save} />
          <Button size="sm" variant="ghost" onClick={run} title="Transcribe again with the current model and settings">
            <RotateCcw size={14} /> Redo
          </Button>
        </div>
      )}

      {!live && <TranslationBar detail={detail} mode={detail.translationLanguage ? mode : "original"} onMode={setMode} />}

      {showSpeakers && !live && (
        <SpeakersPanel speakers={speakers} transcript={transcript} onDone={() => setShowSpeakers(false)} />
      )}

      {!live && (
        <div className="mb-4 flex flex-wrap gap-x-3 gap-y-1 text-[12px] text-ink-3">
          <span>{transcript.length} lines</span>
          {speakers.length > 0 && <span>{speakers.length === 1 ? "1 speaker" : `${speakers.length} speakers`}</span>}
          {channels.size > 1 && <span>You + Call</span>}
          {languages.length > 0 && <span>{languages.map(languageName).join(", ")}</span>}
          {uncertain > 0 && <span>{uncertain} uncertain (shown faded)</span>}
          {overlaps > 0 && <span>{overlaps} with overlapping voices</span>}
          {modelName && <span>{modelName}</span>}
          <span>Made on this device</span>
        </div>
      )}

      {shown.length === 0 ? (
        <p className="py-8 text-center text-[13px] text-ink-3">No lines match “{query}”.</p>
      ) : (
        <ol className="space-y-0.5">
          {shown.map(({ s, i }) => (
            <TranscriptLine
              key={s.id}
              seg={s}
              name={nameOf(s)}
              color={s.speakerId != null ? speakerColor(position.get(s.speakerId) ?? 0) : null}
              newTurn={query ? true : startsTurn(transcript, i, nameOf)}
              active={i === active}
              cited={flash === s.id}
              mode={detail.translationLanguage ? mode : "original"}
              canPlay={hasAudio && !live}
              canEdit={!live}
              editing={editing === s.id}
              speakers={speakers}
              onPlay={() => playFrom(s.startMs)}
              onEdit={() => setEditing(s.id)}
              onDone={() => setEditing(null)}
            />
          ))}
        </ol>
      )}
      <div ref={bottom} />
    </div>
  );
}

function TranscriptLine({
  seg,
  name,
  color,
  newTurn,
  active,
  cited,
  mode = "original",
  canPlay,
  canEdit,
  editing,
  speakers,
  onPlay,
  onEdit,
  onDone,
}: {
  seg: TranscriptSegment;
  name: string | null;
  color: string | null;
  newTurn: boolean;
  active: boolean;
  /** Shown because a summary item cites it. */
  cited?: boolean;
  /** Which text to show when the meeting has a translation. */
  mode?: TranscriptMode;
  canPlay: boolean;
  canEdit: boolean;
  editing: boolean;
  speakers: Speaker[];
  onPlay: () => void;
  onEdit: () => void;
  onDone: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const me = useApp((s) => s.profile?.name ?? null);
  const [text, setText] = useState(seg.text);
  const [speakerId, setSpeakerId] = useState(seg.speakerId);

  useEffect(() => {
    if (editing) {
      setText(seg.text);
      setSpeakerId(seg.speakerId);
    }
  }, [editing, seg.text, seg.speakerId]);

  const commit = async () => {
    try {
      if (text.trim() !== seg.text) await ipc.updateTranscriptSegment(seg.id, text);
      if (speakerId !== seg.speakerId) await ipc.setSegmentSpeaker(seg.id, speakerId);
      onDone();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const low = isLowConfidence(seg);
  return (
    <li id={`seg-${seg.id}`} className={clsx(newTurn && name && "pt-2")}>
      {newTurn && name && (
        <div className="flex items-center gap-1.5 pb-0.5 pl-[72px] text-[12px] font-medium text-ink-2">
          {color ? (
            <span className="h-2 w-2 rounded-full" style={{ background: color }} />
          ) : seg.channel === "system" ? (
            <Headphones size={11} />
          ) : (
            <Mic size={11} />
          )}
          {name}
          {color && <span className="font-normal text-ink-3">· {channelLabel(seg.channel, me)}</span>}
        </div>
      )}
      {editing ? (
        <div className="flex gap-4 rounded-lg bg-sunken px-2 py-2">
          <span className="w-12 shrink-0 pt-1.5 text-right text-[12px] tabular-nums text-ink-3">
            {formatClock(seg.startMs)}
          </span>
          <div className="min-w-0 flex-1">
            <textarea
              autoFocus
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  commit();
                } else if (e.key === "Escape") onDone();
              }}
              aria-label="Edit line"
              rows={2}
              className="w-full resize-none rounded-md border border-line bg-canvas px-2 py-1.5 text-[14.5px] leading-6 focus:border-accent focus:outline-none"
            />
            <div className="mt-1.5 flex flex-wrap items-center gap-2">
              {speakers.length > 0 && (
                <select
                  value={speakerId ?? ""}
                  onChange={(e) => setSpeakerId(e.target.value || null)}
                  aria-label="Speaker"
                  className="h-7 rounded-md border border-line bg-canvas px-1.5 text-[12.5px]"
                >
                  <option value="">Unknown speaker</option>
                  {speakers.map((sp) => (
                    <option key={sp.id} value={sp.id}>
                      {speakerName(sp)}
                    </option>
                  ))}
                </select>
              )}
              <span className="flex-1 text-[11.5px] text-ink-3">Enter to save · Esc to cancel</span>
              <Button size="sm" variant="ghost" onClick={onDone}>
                Cancel
              </Button>
              <Button size="sm" variant="primary" onClick={commit}>
                Save
              </Button>
            </div>
          </div>
        </div>
      ) : (
        <div
          className={clsx(
            "group flex items-start gap-4 rounded-lg px-2 py-1.5 transition-colors duration-700",
            active || cited ? "bg-accent/10" : "hover:bg-sunken",
            cited && "ring-1 ring-accent/60",
          )}
          aria-current={active ? "true" : undefined}
        >
          <button
            onClick={onPlay}
            disabled={!canPlay}
            title={canPlay ? "Play from here" : undefined}
            className="w-12 shrink-0 pt-0.5 text-right text-[12px] tabular-nums text-ink-3 enabled:hover:text-accent disabled:cursor-default"
          >
            {formatClock(seg.startMs)}
          </button>
          <span
            onClick={canPlay ? onPlay : undefined}
            title={low ? "Wisp is unsure about this line" : undefined}
            className={clsx(
              "min-w-0 flex-1 text-[14.5px] leading-6",
              low ? "italic text-ink-2" : "text-ink",
              canPlay && "cursor-pointer",
            )}
          >
            {mode === "translated" && seg.translatedText ? seg.translatedText : seg.text}
            {mode === "translated" && !seg.translatedText && (
              <span className="ml-1.5 align-middle text-[10.5px] not-italic text-ink-3" title="Wisp AI couldn’t translate this line reliably">
                not translated
              </span>
            )}
            {mode === "both" && seg.translatedText && (
              <span className="mt-0.5 block text-[13.5px] not-italic text-ink-2">
                {seg.translatedText}
              </span>
            )}
            {seg.overlap && (
              <span
                className="ml-1.5 rounded bg-sunken px-1 py-px align-middle text-[10.5px] not-italic text-ink-3"
                title="Several people spoke at once; who said this may be wrong"
              >
                overlap
              </span>
            )}
            {seg.edited && (
              <span className="ml-1.5 align-middle text-[10.5px] not-italic text-ink-3" title="You corrected this line">
                edited
              </span>
            )}
          </span>
          {canEdit && (
            <button
              onClick={onEdit}
              aria-label="Correct this line"
              title="Correct this line"
              className="mt-0.5 shrink-0 rounded p-1 text-ink-3 opacity-0 hover:bg-canvas hover:text-ink focus:opacity-100 group-hover:opacity-100"
            >
              <Pencil size={13} />
            </button>
          )}
        </div>
      )}
    </li>
  );
}

/** Name speakers (FR-06.11) and merge ones the detector split in two. */
function SpeakersPanel({
  speakers,
  transcript,
  onDone,
}: {
  speakers: Speaker[];
  transcript: TranscriptSegment[];
  onDone: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const me = useApp((s) => s.profile?.name ?? null);
  const counts = useMemo(() => {
    const m = new Map<string, number>();
    for (const s of transcript) if (s.speakerId) m.set(s.speakerId, (m.get(s.speakerId) ?? 0) + 1);
    return m;
  }, [transcript]);
  // People the call app showed, then the calendar invite: offered when typing a name.
  const meetingId = speakers[0]?.meetingId;
  const [hints, setHints] = useState<string[]>([]);
  useEffect(() => {
    if (!meetingId) return;
    ipc.calendarAttendeeHints(meetingId).then(setHints).catch(() => setHints([]));
  }, [meetingId]);
  const unused = hints.filter((h) => !speakers.some((sp) => sp.displayName?.trim().toLowerCase() === h.toLowerCase()));

  const rename = async (sp: Speaker, name: string) => {
    if (name.trim() === (sp.displayName ?? "")) return;
    try {
      await ipc.renameSpeaker(sp.id, name);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const merge = async (from: Speaker, intoId: string) => {
    const into = speakers.find((s) => s.id === intoId);
    if (!into) return;
    const ok = await ask(
      `Merge ${speakerName(from)} into ${speakerName(into)}? All their lines will be attributed to ${speakerName(into)}.`,
      { title: "Merge speakers", okLabel: "Merge" },
    );
    if (!ok) return;
    try {
      await ipc.mergeSpeakers(from.id, into.id);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  return (
    <div className="mb-4 rounded-xl border border-line bg-panel p-3">
      <div className="mb-2 flex items-center justify-between gap-3 px-1">
        <div className="text-[12.5px] text-ink-2">
          Speakers are estimated from voices. Wisp names them from who the call app showed talking, or from voices you
          named before. Correct any name, or merge two that are the same person.
        </div>
        <button aria-label="Close speakers" onClick={onDone} className="text-ink-3 hover:text-ink">
          <X size={14} />
        </button>
      </div>
      {unused.length > 0 && (
        <div className="mb-2 px-1 text-[12px] text-ink-3">In this meeting: {unused.join(", ")}</div>
      )}
      <datalist id="speaker-hints">
        {unused.map((h) => (
          <option key={h} value={h} />
        ))}
      </datalist>
      <ul className="space-y-1">
        {speakers.map((sp) => (
          <li key={sp.id} className="flex items-center gap-2 rounded-lg px-1 py-1">
            <span className="h-2.5 w-2.5 shrink-0 rounded-full" style={{ background: speakerColor(sp.position) }} />
            <input
              key={sp.displayName ?? ""}
              defaultValue={sp.displayName ?? ""}
              placeholder={sp.label}
              list={unused.length > 0 ? "speaker-hints" : undefined}
              aria-label={`Name for ${sp.label}`}
              onBlur={(e) => rename(sp, e.target.value)}
              onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
              className="h-8 min-w-0 flex-1 rounded-md border border-line bg-canvas px-2 text-[13px] placeholder:text-ink-3 focus:border-accent focus:outline-none"
            />
            {sp.recognized && sp.nameSource === "call" && (
              <span
                title="The call app showed this person talking during these lines. Type another name to correct it."
                className="inline-flex shrink-0 items-center gap-1 rounded-full bg-accent/10 px-2 py-0.5 text-[11.5px] text-accent"
              >
                <Video size={12} /> From the call
              </span>
            )}
            {sp.recognized && sp.nameSource !== "call" && (
              <span
                title="Wisp recognised this voice from a meeting where you named them. Type another name to correct it."
                className="inline-flex shrink-0 items-center gap-1 rounded-full bg-accent/10 px-2 py-0.5 text-[11.5px] text-accent"
              >
                <AudioLines size={12} /> Recognised
              </span>
            )}
            <span className="w-28 shrink-0 text-[12px] text-ink-3">
              {channelLabel(sp.channel, me)} · {counts.get(sp.id) ?? 0} lines
            </span>
            {speakers.length > 1 && (
              <select
                value=""
                onChange={(e) => merge(sp, e.target.value)}
                aria-label={`Merge ${speakerName(sp)} into`}
                className="h-8 w-32 shrink-0 rounded-md border border-line bg-canvas px-1.5 text-[12.5px] text-ink-2"
              >
                <option value="">Merge into…</option>
                {speakers
                  .filter((o) => o.id !== sp.id)
                  .map((o) => (
                    <option key={o.id} value={o.id}>
                      {speakerName(o)}
                    </option>
                  ))}
              </select>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}

function ExportMenu({ onPick }: { onPick: (kind: ExportKind) => void }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);
  const items: { kind: ExportKind; label: string }[] = [
    { kind: "pdf", label: "PDF (.pdf)" },
    { kind: "docx", label: "Word (.docx)" },
    { kind: "txt", label: "Text (.txt)" },
    { kind: "md", label: "Markdown (.md)" },
    { kind: "srt", label: "Subtitles (.srt)" },
    { kind: "vtt", label: "Web subtitles (.vtt)" },
  ];
  return (
    <div ref={ref} className="relative">
      <Button size="sm" variant="ghost" onClick={() => setOpen(!open)} aria-haspopup="menu" aria-expanded={open}>
        <Download size={14} /> Export <ChevronDown size={12} />
      </Button>
      {open && (
        <div role="menu" className="absolute right-0 z-10 mt-1 w-48 rounded-lg border border-line bg-canvas p-1 shadow-lg">
          {items.map((it) => (
            <button
              key={it.kind}
              role="menuitem"
              onClick={() => {
                setOpen(false);
                onPick(it.kind);
              }}
              className="block w-full rounded-md px-2.5 py-1.5 text-left text-[13px] hover:bg-sunken"
            >
              {it.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function Failure({ message }: { message: string | null }) {
  return (
    <div className="mb-4 flex items-start gap-2.5 rounded-xl border border-rec/30 bg-rec/5 px-4 py-3 text-[13px]">
      <AlertTriangle size={15} className="mt-0.5 shrink-0 text-rec" />
      <div>
        <div className="font-medium">Transcription didn’t finish</div>
        <div className="text-ink-2">{message ?? "Something went wrong."} Your recording is safe.</div>
      </div>
    </div>
  );
}
