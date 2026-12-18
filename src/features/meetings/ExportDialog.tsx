import clsx from "clsx";
import { CheckCircle2, FolderOpen, Loader2, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Button, Segmented, Switch } from "../../components/ui";
import {
  EXPORT_ROWS,
  FORMAT_LABEL,
  choiceToItems,
  fileCount,
  suggestedName,
  TRANSLATABLE,
  type ExportChoice,
  type ExportRow,
  type TranscriptLanguage,
} from "../../lib/exports";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { ExportFormat, ExportInfo, ExportProgress, ExportResult } from "../../types";

type Mode = "complete" | "custom";
type Phase = { kind: "choose" } | { kind: "running"; progress: ExportProgress | null } | { kind: "done"; result: ExportResult };

const IS_MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
const REVEAL_LABEL = IS_MAC ? "Show in Finder" : "Show in folder";

/** FR-20 Export dialog: one meeting to files or a complete ZIP, made on this computer. */
export function ExportDialog({ meetingId, onClose }: { meetingId: string; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const [info, setInfo] = useState<ExportInfo | null>(null);
  const [mode, setMode] = useState<Mode>("complete");
  const [audio, setAudio] = useState<"flac" | "wav" | null>("flac");
  const [choice, setChoice] = useState<ExportChoice>({ rows: { transcript: "pdf" }, language: "original", separateTracks: false });
  const [timestamps, setTimestamps] = useState(true);
  const [speakers, setSpeakers] = useState(true);
  const [phase, setPhase] = useState<Phase>({ kind: "choose" });

  useEffect(() => {
    ipc.exportInfo(meetingId).then(
      (i) => {
        setInfo(i);
        if (!i.hasAudio) setAudio(null);
        if (!i.hasTranscript) setChoice((c) => ({ ...c, rows: {} }));
      },
      (e) => {
        toast(errorMessage(e));
        onClose();
      },
    );
  }, [meetingId, toast, onClose]);

  useEffect(() => {
    const un = events.onExportProgress((p) => {
      if (p.meetingId === meetingId) setPhase((ph) => (ph.kind === "running" ? { kind: "running", progress: p } : ph));
    });
    return () => {
      un.then((f) => f());
    };
  }, [meetingId]);

  const items = useMemo(() => (info ? choiceToItems(choice, info) : []), [choice, info]);
  const files = info ? fileCount(items, info) : 0;
  const running = phase.kind === "running";

  const close = () => {
    if (!running) onClose();
  };

  const start = async () => {
    if (!info) return;
    const asZip = mode === "complete" || files > 1;
    const name = asZip ? `${info.baseName}.zip` : suggestedName(items[0], info);
    setPhase({ kind: "running", progress: null });
    try {
      const result = await ipc.exportMeeting(meetingId, {
        items: mode === "complete" ? [] : items,
        options: { timestamps, speakers },
        suggestedName: name,
        filterName: asZip ? "ZIP archive" : FORMAT_LABEL[items[0].format],
        zip: asZip,
        complete: mode === "complete",
        audio: mode === "complete" ? audio : null,
      });
      setPhase(result.cancelled ? { kind: "choose" } : { kind: "done", result });
    } catch (e) {
      const msg = errorMessage(e);
      setPhase({ kind: "choose" });
      if (msg !== "Export cancelled") toast(msg);
    }
  };

  const setRow = (id: ExportRow["id"], format: ExportFormat | undefined) =>
    setChoice((c) => {
      const rows = { ...c.rows };
      if (format) rows[id] = format;
      else delete rows[id];
      return { ...c, rows };
    });

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6" onClick={close}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="export-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && close()}
        className="flex max-h-[85vh] w-full max-w-lg flex-col rounded-2xl border border-line bg-canvas shadow-xl"
      >
        <div className="flex items-center justify-between px-6 pt-5">
          <h1 id="export-title" className="text-[17px] font-semibold">
            Export meeting
          </h1>
          <button aria-label="Close" onClick={close} disabled={running} className="rounded-lg p-1 text-ink-3 hover:bg-sunken hover:text-ink disabled:opacity-40">
            <X size={16} />
          </button>
        </div>

        {!info ? (
          <div className="flex justify-center py-12">
            <Loader2 size={18} className="animate-spin text-ink-3" />
          </div>
        ) : phase.kind === "done" ? (
          <Done result={phase.result} onClose={onClose} />
        ) : (
          <>
            <div className="min-h-0 space-y-5 overflow-y-auto px-6 pb-2 pt-4">
              <Segmented<Mode>
                label="What to export"
                value={mode}
                onChange={setMode}
                options={[
                  { label: "Complete meeting", value: "complete" },
                  { label: "Choose files", value: "custom" },
                ]}
              />

              {mode === "complete" ? (
                <div className="space-y-3 text-[13.5px]">
                  <p className="text-ink-2">
                    One ZIP with everything Wisp has for this meeting: transcript (PDF, Markdown, JSON, subtitles)
                    {info.translationLanguage ? ` and its ${info.translationLanguage} translation` : ""}
                    {info.hasSummary ? ", summary, minutes and decisions" : ""}
                    {info.hasActions ? ", action items for Excel" : ""}
                    {info.hasIntelTranslation ? ` (summary and actions in ${info.translationLanguage} too)` : ""}
                    {info.hasNotes ? ", your notes" : ""}, and a metadata file.
                  </p>
                  {info.hasAudio ? (
                    <div className="flex items-center justify-between gap-4">
                      <span>Recording</span>
                      <Segmented<"flac" | "wav" | null>
                        label="Recording format"
                        value={audio}
                        onChange={setAudio}
                        options={[
                          { label: "FLAC", value: "flac" },
                          { label: "WAV", value: "wav" },
                          { label: "Leave out", value: null },
                        ]}
                      />
                    </div>
                  ) : (
                    <p className="text-[12.5px] text-ink-3">The audio for this meeting wasn’t kept, so the package has no recording.</p>
                  )}
                </div>
              ) : (
                <div className="divide-y divide-line rounded-xl border border-line">
                  {EXPORT_ROWS.map((row) => {
                    const ok = row.available(info);
                    const format = choice.rows[row.id];
                    return (
                      <div key={row.id} className={clsx("flex items-center gap-3 px-3.5 py-2.5", !ok && "opacity-50")}>
                        <input
                          id={`exp-${row.id}`}
                          type="checkbox"
                          disabled={!ok}
                          checked={ok && !!format}
                          onChange={(e) => setRow(row.id, e.target.checked ? row.formats[0] : undefined)}
                          className="h-4 w-4 accent-[var(--color-accent)]"
                        />
                        <label htmlFor={`exp-${row.id}`} className="min-w-0 flex-1">
                          <div className="text-[13.5px] font-medium">{row.label}</div>
                          <div className="truncate text-[12px] text-ink-3">{ok ? row.hint : row.missing}</div>
                        </label>
                        {ok && (
                          <select
                            aria-label={`${row.label} format`}
                            value={format ?? row.formats[0]}
                            onChange={(e) => setRow(row.id, e.target.value as ExportFormat)}
                            className="h-7 rounded-md border border-line bg-canvas px-1.5 text-[12.5px]"
                          >
                            {row.formats.map((f) => (
                              <option key={f} value={f}>
                                {FORMAT_LABEL[f]}
                              </option>
                            ))}
                          </select>
                        )}
                      </div>
                    );
                  })}
                </div>
              )}

              {mode === "custom" &&
                info.translationLanguage &&
                (choice.rows.transcript || (info.hasIntelTranslation && TRANSLATABLE.some((r) => r !== "transcript" && choice.rows[r as keyof typeof choice.rows]))) && (
                <div className="flex items-center justify-between gap-4 text-[13.5px]">
                  <span>
                    Language
                    <span className="block text-[12px] text-ink-3">
                      {info.hasIntelTranslation ? "Transcript, summary and actions" : "Transcript only; the summary isn't translated"}
                    </span>
                  </span>
                  <Segmented<TranscriptLanguage>
                    label="Language"
                    value={choice.language}
                    onChange={(language) => setChoice((c) => ({ ...c, language }))}
                    options={[
                      { label: "Original", value: "original" },
                      { label: info.translationLanguage, value: "translated" },
                      { label: "Both", value: "both" },
                    ]}
                  />
                </div>
              )}
              {mode === "custom" && choice.rows.audio && info.audioTracks > 1 && (
                <label className="flex items-center justify-between gap-4 text-[13.5px]">
                  <span>
                    Separate tracks
                    <span className="block text-[12px] text-ink-3">Your microphone and the call as two files, instead of one mix</span>
                  </span>
                  <Switch checked={choice.separateTracks} onChange={(separateTracks) => setChoice((c) => ({ ...c, separateTracks }))} label="Separate tracks" />
                </label>
              )}

              {info.hasTranscript && (
                <div className="space-y-1.5 border-t border-line pt-4 text-[13.5px]">
                  <label className="flex items-center justify-between">
                    <span>Timestamps in the transcript</span>
                    <Switch checked={timestamps} onChange={setTimestamps} label="Timestamps" />
                  </label>
                  <label className="flex items-center justify-between">
                    <span>Speaker names</span>
                    <Switch checked={speakers} onChange={setSpeakers} label="Speaker names" />
                  </label>
                </div>
              )}
            </div>

            <div className="flex items-center justify-between gap-3 border-t border-line px-6 py-3">
              {running ? (
                <>
                  <div className="min-w-0 flex-1" aria-live="polite">
                    <div className="truncate text-[12.5px] text-ink-2">{phase.progress?.label || "Preparing…"}</div>
                    <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-sunken">
                      <div
                        className="h-full rounded-full bg-accent transition-[width]"
                        style={{ width: `${phase.progress ? Math.round((phase.progress.done / Math.max(1, phase.progress.total)) * 100) : 4}%` }}
                      />
                    </div>
                  </div>
                  <Button variant="ghost" onClick={() => ipc.cancelExport()}>
                    Cancel
                  </Button>
                </>
              ) : (
                <>
                  <span className="text-[12.5px] text-ink-3">
                    {mode === "complete" ? "Saved as one ZIP" : files === 0 ? "Choose at least one" : files === 1 ? "1 file" : `${files} files, saved as one ZIP`}
                  </span>
                  <div className="flex gap-2">
                    <Button variant="ghost" onClick={onClose}>
                      Cancel
                    </Button>
                    <Button variant="primary" disabled={mode === "custom" && files === 0} onClick={start}>
                      Export…
                    </Button>
                  </div>
                </>
              )}
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function Done({ result, onClose }: { result: ExportResult; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const first = result.files[0];
  const name = first?.split(/[\\/]/).pop();
  return (
    <>
      <div className="space-y-3 px-6 pb-4 pt-5 text-[13.5px]">
        <div className="flex items-start gap-2.5">
          <CheckCircle2 size={18} className="mt-0.5 shrink-0 text-accent" />
          <div className="min-w-0">
            <div className="font-medium">Exported</div>
            <div className="truncate text-ink-3" title={first}>
              {result.files.length > 1 ? `${result.files.length} files, starting with ${name}` : name}
            </div>
          </div>
        </div>
        {result.skipped.length > 0 && (
          <ul className="list-disc space-y-0.5 pl-9 text-[12.5px] text-ink-3">
            {result.skipped.map((s) => (
              <li key={s}>{s}</li>
            ))}
          </ul>
        )}
      </div>
      <div className="flex justify-end gap-2 border-t border-line px-6 py-3">
        {first && (
          <Button variant="secondary" onClick={() => ipc.revealInFolder(first).catch((e) => toast(errorMessage(e)))}>
            <FolderOpen size={15} /> {REVEAL_LABEL}
          </Button>
        )}
        <Button variant="primary" onClick={onClose}>
          Done
        </Button>
      </div>
    </>
  );
}
