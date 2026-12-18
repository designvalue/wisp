import clsx from "clsx";
import { ask } from "@tauri-apps/plugin-dialog";
import { Archive, ArchiveRestore, ArrowLeft, AudioLines, Bot, ClipboardList, Share, Star, Trash2 } from "lucide-react";
import { MoveToSpace } from "../spaces/MoveToSpace";
import { useCallback, useEffect, useRef, useState } from "react";
import { EmptyState, IconButton, StatusBadge } from "../../components/ui";
import { formatDuration, timeLabel } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { McpInfo, MeetingDetail } from "../../types";
import { ActionRow, AddAction } from "../actions/ActionList";
import { ExportDialog } from "./ExportDialog";
import { MeetingAudio } from "./MeetingAudio";
import { SummaryView } from "./SummaryView";
import { AskView } from "../ask/AskView";
import { TranscriptView } from "./TranscriptView";

type Tab = "summary" | "notes" | "transcript" | "actions" | "ask";

export function MeetingDetailView({ id, tab: initialTab, lineId }: { id: string; tab?: Tab; lineId?: string }) {
  const { navigate, toast } = useApp();
  const liveTick = useApp((s) => s.liveTick);
  const [detail, setDetail] = useState<MeetingDetail | null>(null);
  const [missing, setMissing] = useState(false);
  const [tab, setTab] = useState<Tab>(lineId ? "transcript" : (initialTab ?? "summary"));
  /** A transcript line to show (and play, for a summary's evidence). */
  const [focus, setFocus] = useState<{ id: string; n: number; play?: boolean } | null>(lineId ? { id: lineId, n: 1, play: false } : null);
  const audioRef = useRef<HTMLAudioElement>(null);
  const [exporting, setExporting] = useState(false);
  const [mcp, setMcp] = useState<McpInfo | null>(null);
  useEffect(() => {
    ipc.mcpInfo().then(setMcp).catch(() => setMcp(null));
  }, []);
  const closeExport = useCallback(() => setExporting(false), []);

  const load = useCallback(async () => {
    try {
      setDetail(await ipc.getMeeting(id));
    } catch (e) {
      if (errorMessage(e).startsWith("not found")) setMissing(true);
      else toast(errorMessage(e));
    }
  }, [id, toast]);

  useEffect(() => {
    load();
    const un = events.onMeetingsChanged(load);
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  // Live transcript lines arrive while recording.
  useEffect(() => {
    if (liveTick > 0) load();
  }, [liveTick, load]);

  if (missing) {
    return (
      <EmptyState icon={<AudioLines size={28} />} title="This meeting was deleted">
        <button className="text-accent hover:underline" onClick={() => navigate({ name: "meetings" })}>
          Back to meetings
        </button>
      </EmptyState>
    );
  }
  if (!detail) return null;
  const { meeting, recordings, actions } = detail;
  const isLive = meeting.status === "recording" || meeting.status === "paused";

  const patch = async (p: Parameters<typeof ipc.updateMeeting>[1]) => {
    try {
      await ipc.updateMeeting(id, p);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const remove = async () => {
    const ok = await ask(
      `Delete “${meeting.title}”? Its notes, actions and audio will be permanently removed from this device.`,
      { title: "Delete meeting", kind: "warning", okLabel: "Delete" },
    );
    if (!ok) return;
    try {
      await ipc.deleteMeeting(id);
      navigate({ name: "meetings" });
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const tabs: { id: Tab; label: string; count?: number }[] = [
    { id: "summary", label: "Summary", count: actions.filter((a) => a.origin === "ai" && !a.confirmed).length },
    { id: "notes", label: "Notes" },
    { id: "transcript", label: "Transcript" },
    {
      id: "actions",
      label: "Actions",
      count: actions.filter((a) => a.confirmed && a.status !== "completed" && a.status !== "cancelled").length,
    },
    ...(detail.transcript.length > 0 && !isLive ? [{ id: "ask" as Tab, label: "Ask" }] : []),
  ];

  return (
    <div className="mx-auto flex h-full max-w-3xl flex-col px-8 pt-6">
      <div className="flex items-center justify-between">
        <button
          onClick={() => navigate({ name: "meetings" })}
          className="-ml-2 inline-flex h-8 items-center gap-1 rounded-lg px-2 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
        >
          <ArrowLeft size={15} /> Meetings
        </button>
        <div className="flex items-center gap-0.5">
          <IconButton
            label="Prepare for the next meeting like this"
            onClick={() => navigate({ name: "prepare", meetingId: meeting.id, subject: meeting.title })}
            disabled={isLive}
          >
            <ClipboardList size={16} />
          </IconButton>
          <IconButton label={isLive ? "Export (stop the recording first)" : "Export"} onClick={() => setExporting(true)} disabled={isLive}>
            <Share size={16} />
          </IconButton>
          {mcp?.settings.enabled && mcp.settings.scope === "shared" && (
            <IconButton
              label={mcp.shared.includes(id) ? "Stop sharing with AI apps" : "Share with AI apps (MCP)"}
              onClick={() =>
                ipc
                  .setMeetingShared(id, !mcp.shared.includes(id))
                  .then(setMcp)
                  .catch((e) => toast(errorMessage(e)))
              }
            >
              <Bot size={16} className={clsx(mcp.shared.includes(id) && "text-accent")} />
            </IconButton>
          )}
          <MoveToSpace meeting={meeting} />
          <IconButton label={meeting.favorite ? "Remove from favorites" : "Add to favorites"} onClick={() => patch({ favorite: !meeting.favorite })}>
            <Star size={16} className={clsx(meeting.favorite && "fill-accent text-accent")} />
          </IconButton>
          <IconButton label={meeting.archived ? "Unarchive" : "Archive"} onClick={() => patch({ archived: !meeting.archived })}>
            {meeting.archived ? <ArchiveRestore size={16} /> : <Archive size={16} />}
          </IconButton>
          <IconButton label="Delete meeting" onClick={remove} disabled={isLive}>
            <Trash2 size={16} />
          </IconButton>
        </div>
      </div>

      <input
        key={meeting.title}
        defaultValue={meeting.title}
        aria-label="Meeting title"
        onBlur={(e) => e.target.value.trim() && e.target.value !== meeting.title && patch({ title: e.target.value })}
        onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        className="mt-3 w-full bg-transparent text-[26px] font-semibold tracking-tight focus:outline-none"
      />
      <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[13px] text-ink-3">
        <span>
          {new Date(meeting.startedAt).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", year: "numeric" })} ·{" "}
          {timeLabel(meeting.startedAt)}
        </span>
        {meeting.durationMs > 0 && <span>{formatDuration(meeting.durationMs)}</span>}
        <StatusBadge status={meeting.status} />
        {meeting.status === "recovered" && <span>Recovered after Wisp closed unexpectedly</span>}
      </div>

      {exporting && <ExportDialog meetingId={id} onClose={closeExport} />}
      {!isLive && <MeetingAudio recordings={recordings} masterRef={audioRef} />}

      <div className="mt-6 flex gap-5 border-b border-line" role="tablist">
        {tabs.map((t) => (
          <button
            key={t.id}
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={clsx(
              "-mb-px border-b-2 pb-2.5 text-[13.5px] transition-colors",
              tab === t.id ? "border-ink font-medium text-ink" : "border-transparent text-ink-2 hover:text-ink",
            )}
          >
            {t.label}
            {!!t.count && <span className="ml-1.5 text-[11.5px] text-ink-3">{t.count}</span>}
          </button>
        ))}
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto pb-10 pt-5">
        {tab === "summary" && (
          <SummaryView
            detail={detail}
            onChanged={load}
            onEvidence={(segId) => {
              setFocus((f) => ({ id: segId, n: (f?.n ?? 0) + 1 }));
              setTab("transcript");
            }}
          />
        )}
        {tab === "notes" && <NotesEditor meetingId={id} initial={detail.notes.bodyMd} />}
        {tab === "transcript" && <TranscriptView detail={detail} audio={audioRef} live={isLive} focus={focus} />}
        {tab === "ask" && <AskView meetingId={id} />}
        {tab === "actions" && (
          <div>
            <AddAction meetingId={id} onAdded={load} />
            {actions.some((a) => !a.confirmed) && (
              <p className="mt-4 text-[12.5px] text-ink-3">
                Wisp AI suggested {actions.filter((a) => !a.confirmed).length} more — review them on the{" "}
                <button className="text-accent hover:underline" onClick={() => setTab("summary")}>
                  Summary
                </button>{" "}
                tab.
              </p>
            )}
            {actions.some((a) => a.confirmed) && (
              <ul className="mt-4 divide-y divide-line rounded-xl border border-line">
                {actions.filter((a) => a.confirmed).map((a) => (
                  <ActionRow key={`${a.id}-${a.updatedAt}`} action={a} onChanged={load} />
                ))}
              </ul>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

/** Markdown notes with autosave (FR-13.01/13.02). User notes are never overwritten by generated content. */
function NotesEditor({ meetingId, initial }: { meetingId: string; initial: string }) {
  const toast = useApp((s) => s.toast);
  const [body, setBody] = useState(initial);
  const [state, setState] = useState<"saved" | "dirty" | "saving">("saved");
  const pending = useRef<string | null>(null);

  const flush = useCallback(async () => {
    if (pending.current === null) return;
    const text = pending.current;
    pending.current = null;
    setState("saving");
    try {
      await ipc.saveNotes(meetingId, text);
      setState(pending.current === null ? "saved" : "dirty");
    } catch (e) {
      toast(errorMessage(e));
      setState("dirty");
    }
  }, [meetingId, toast]);

  useEffect(() => {
    if (state !== "dirty") return;
    const t = setTimeout(flush, 600);
    return () => clearTimeout(t);
  }, [body, state, flush]);

  // Save anything outstanding when leaving the meeting.
  useEffect(() => () => void flush(), [flush]);

  return (
    <div className="relative">
      <textarea
        value={body}
        onChange={(e) => {
          setBody(e.target.value);
          pending.current = e.target.value;
          setState("dirty");
        }}
        placeholder={"Write notes in Markdown…\n\n# Agenda\n- [ ] Item"}
        aria-label="Meeting notes"
        className="min-h-[360px] w-full resize-none bg-transparent text-[15px] leading-7 placeholder:text-ink-3 focus:outline-none"
        style={{ fieldSizing: "content" } as React.CSSProperties}
      />
      <div className="pointer-events-none fixed bottom-4 right-6 text-[11.5px] text-ink-3" aria-live="polite">
        {state === "saved" ? "Saved" : state === "saving" ? "Saving…" : "Editing"}
      </div>
    </div>
  );
}
