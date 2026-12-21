import clsx from "clsx";
import { ask } from "@tauri-apps/plugin-dialog";
import {
  Archive,
  ArchiveRestore,
  AudioLines,
  Bot,
  ChevronLeft,
  ClipboardList,
  ListChecks,
  MoreHorizontal,
  PenLine,
  Quote,
  Share,
  Sparkles,
  Star,
  Trash2,
} from "lucide-react";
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
import { AskDock } from "../ask/AskDock";
import { TranscriptView } from "./TranscriptView";

type Tab = "summary" | "notes" | "transcript" | "actions" | "ask";
// "ask" (from older links) opens the summary; asking happens in the dock.

export function MeetingDetailView({ id, tab: initialTab, lineId }: { id: string; tab?: Tab; lineId?: string }) {
  const { navigate, toast } = useApp();
  const liveTick = useApp((s) => s.liveTick);
  const [detail, setDetail] = useState<MeetingDetail | null>(null);
  const [missing, setMissing] = useState(false);
  const [tab, setTab] = useState<Tab>(lineId ? "transcript" : initialTab && initialTab !== "ask" ? initialTab : "summary");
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


  const pills: { id: Tab; label: string; icon: React.ReactNode; count?: number }[] = [
    { id: "summary", label: "Summary", icon: <Sparkles size={14} /> },
    { id: "notes", label: "Notes", icon: <PenLine size={14} /> },
    { id: "transcript", label: "Transcript", icon: <Quote size={14} /> },
    {
      id: "actions",
      label: "Actions",
      icon: <ListChecks size={14} />,
      count: actions.filter((a) => a.confirmed && a.status !== "completed" && a.status !== "cancelled").length,
    },
  ];
  const canAsk = detail.transcript.length > 0 && !isLive;
  const date = new Date(meeting.startedAt).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" });

  return (
    <div className="relative flex h-full flex-col">
      <div className="flex items-center justify-between px-5 pt-4">
        <IconButton label="Back to meetings" onClick={() => navigate({ name: "meetings" })}>
          <ChevronLeft size={17} />
        </IconButton>
        <div className="flex items-center gap-1">
          <MoveToSpace meeting={meeting} />
          <MoreMenu
            items={[
              {
                label: meeting.favorite ? "Remove from favorites" : "Add to favorites",
                icon: <Star size={14} className={clsx(meeting.favorite && "fill-accent text-accent")} />,
                onClick: () => patch({ favorite: !meeting.favorite }),
              },
              {
                label: "Prepare for the next one",
                icon: <ClipboardList size={14} />,
                onClick: () => navigate({ name: "prepare", meetingId: meeting.id, subject: meeting.title }),
                disabled: isLive,
              },
              ...(mcp?.settings.enabled && mcp.settings.scope === "shared"
                ? [
                    {
                      label: mcp.shared.includes(id) ? "Stop sharing with AI apps" : "Share with AI apps (MCP)",
                      icon: <Bot size={14} />,
                      onClick: () =>
                        ipc
                          .setMeetingShared(id, !mcp.shared.includes(id))
                          .then(setMcp)
                          .catch((e) => toast(errorMessage(e))),
                    },
                  ]
                : []),
              {
                label: meeting.archived ? "Unarchive" : "Archive",
                icon: meeting.archived ? <ArchiveRestore size={14} /> : <Archive size={14} />,
                onClick: () => patch({ archived: !meeting.archived }),
              },
              { label: "Delete meeting", icon: <Trash2 size={14} />, onClick: remove, disabled: isLive, danger: true },
            ]}
          />
          <button
            onClick={() => setExporting(true)}
            disabled={isLive}
            title={isLive ? "Stop the recording first" : "Export or share a copy"}
            className="inline-flex h-8 items-center gap-1.5 rounded-full border border-line bg-panel px-3.5 text-[13px] font-medium hover:bg-sunken disabled:opacity-50"
          >
            <Share size={13} /> Export
          </button>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[880px] px-10 pb-40 pt-6">
          {meeting.favorite && <Star size={14} className="mb-2 fill-accent text-accent" aria-label="Favorite" />}
          <textarea
            key={meeting.title}
            defaultValue={meeting.title}
            aria-label="Meeting title"
            rows={1}
            onBlur={(e) => {
              const t = e.target.value.replace(/\s+/g, " ").trim();
              if (t && t !== meeting.title) patch({ title: t });
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                (e.target as HTMLTextAreaElement).blur();
              }
            }}
            className="w-full resize-none bg-transparent font-display text-[32px] leading-[1.15] tracking-tight focus:outline-none"
            style={{ fieldSizing: "content" } as React.CSSProperties}
          />
          <div className="mt-1.5 flex flex-wrap items-center gap-x-2 text-[13px] text-ink-3">
            <span>
              {date}, {timeLabel(meeting.startedAt)}
              {meeting.durationMs > 0 && ` · ${formatDuration(meeting.durationMs)}`}
            </span>
            {meeting.status !== "completed" && <StatusBadge status={meeting.status} />}
            {meeting.status === "recovered" && <span>Recovered after Wisp closed unexpectedly</span>}
          </div>

          <div className="mt-5 flex flex-wrap items-center gap-1.5" role="tablist">
            {pills.map((t) => (
              <button
                key={t.id}
                role="tab"
                aria-selected={tab === t.id}
                onClick={() => setTab(t.id)}
                className={clsx(
                  "inline-flex h-8 items-center gap-1.5 rounded-full px-3 text-[13px] transition-colors",
                  tab === t.id ? "bg-sunken font-medium text-ink" : "text-ink-2 hover:bg-sunken/60 hover:text-ink",
                )}
              >
                {t.icon}
                {t.label}
                {!!t.count && <span className="text-[11.5px] text-ink-3">{t.count}</span>}
              </button>
            ))}
          </div>

          {!isLive &&
            meeting.source !== "import" &&
            meeting.audioChoice === null &&
            recordings.some((r) => r.retained) &&
            detail.transcript.some((s) => !s.modelRevision?.startsWith("live:")) && (
              <AudioChoice meetingId={id} onDone={load} />
            )}
          {exporting && <ExportDialog meetingId={id} onClose={closeExport} />}
          {/* Mounted on every tab so playback and the transcript's links keep working. */}
          {!isLive && (
            <div className={clsx(tab !== "transcript" && "hidden")}>
              <MeetingAudio recordings={recordings} masterRef={audioRef} />
            </div>
          )}

          <div className="pt-6">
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
            {tab === "actions" && (
              <div>
                <AddAction meetingId={id} onAdded={load} />
                {actions.some((a) => !a.confirmed) && (
                  <p className="mt-4 text-[12.5px] text-ink-3">
                    Wisp AI suggested {actions.filter((a) => !a.confirmed).length} more. Review them in the{" "}
                    <button className="text-accent hover:underline" onClick={() => setTab("summary")}>
                      Summary
                    </button>
                    .
                  </p>
                )}
                {actions.some((a) => a.confirmed) && (
                  <ul className="mt-4 divide-y divide-line">
                    {actions.filter((a) => a.confirmed).map((a) => (
                      <ActionRow key={`${a.id}-${a.updatedAt}`} action={a} onChanged={load} />
                    ))}
                  </ul>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {canAsk && <AskDock key={id} meetingId={id} />}
    </div>
  );
}

/** Once the transcript is ready: keep the recording, or delete it now. */
function AudioChoice({ meetingId, onDone }: { meetingId: string; onDone: () => void }) {
  const toast = useApp((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const choose = async (keep: boolean) => {
    if (!keep) {
      const ok = await ask(
        "Delete this meeting’s recording now? The transcript, summary and notes stay, but the audio can’t be played or transcribed again.",
        { title: "Delete recording", kind: "warning", okLabel: "Delete recording" },
      );
      if (!ok) return;
    }
    setBusy(true);
    try {
      await ipc.setAudioChoice(meetingId, keep);
      toast(keep ? "Recording kept" : "Recording deleted", "info");
      onDone();
    } catch (e) {
      toast(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <div className="mt-4 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-2xl bg-sunken/60 py-2 pl-4 pr-2 text-[13.5px]">
      <AudioLines size={15} className="text-ink-3" />
      <span className="flex-1">The transcript is ready. Keep the recording?</span>
      <button
        disabled={busy}
        onClick={() => choose(false)}
        className="h-8 rounded-full px-3 text-[13px] text-ink-2 hover:bg-canvas hover:text-rec disabled:opacity-50"
      >
        Delete recording
      </button>
      <button
        disabled={busy}
        onClick={() => choose(true)}
        className="h-8 rounded-full bg-ink px-3.5 text-[13px] font-medium text-canvas hover:opacity-90 disabled:opacity-50"
      >
        Keep
      </button>
    </div>
  );
}

type MenuItem = { label: string; icon: React.ReactNode; onClick: () => void; disabled?: boolean; danger?: boolean };

/** The "…" menu: everything you do to a meeting now and then. */
function MoreMenu({ items }: { items: MenuItem[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div ref={ref} className="relative">
      <IconButton label="More" onClick={() => setOpen(!open)} aria-haspopup="menu" aria-expanded={open}>
        <MoreHorizontal size={17} />
      </IconButton>
      {open && (
        <div role="menu" className="absolute right-0 z-20 mt-1 w-56 rounded-xl border border-line bg-canvas p-1 shadow-lg">
          {items.map((it) => (
            <button
              key={it.label}
              role="menuitem"
              disabled={it.disabled}
              onClick={() => {
                setOpen(false);
                it.onClick();
              }}
              className={clsx(
                "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[13px] hover:bg-sunken disabled:opacity-40",
                it.danger ? "text-rec" : "text-ink",
              )}
            >
              <span className={clsx(!it.danger && "text-ink-3")}>{it.icon}</span>
              {it.label}
            </button>
          ))}
        </div>
      )}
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
