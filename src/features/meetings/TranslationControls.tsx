import { ask } from "@tauri-apps/plugin-dialog";
import { Languages, Loader2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, Segmented } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { MeetingDetail, TranslationProgress } from "../../types";
import { PROVIDER_NAMES, useCloud } from "../cloud/useCloud";

export type TranscriptMode = "original" | "translated" | "both";

const TARGETS = LANGUAGE_HINTS.filter((l) => l.code !== "auto").map((l) => l.label);

/** "Translate" menu for the transcript toolbar (ML-05). */
export function TranslateMenu({ detail, disabled }: { detail: MeetingDetail; disabled?: boolean }) {
  const where = useCloud().route("translate");
  const toast = useApp((s) => s.toast);
  const [open, setOpen] = useState(false);
  const [language, setLanguage] = useState(detail.translationLanguage ?? "English");
  const ref = useRef<HTMLDivElement>(null);
  const job = detail.translationJob;
  const busy = job?.status === "queued" || job?.status === "running";

  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", close);
    return () => document.removeEventListener("mousedown", close);
  }, [open]);

  const start = async () => {
    if (detail.translationLanguage && detail.translationLanguage !== language) {
      const ok = await ask(`Replace the ${detail.translationLanguage} translation with ${language}? The original transcript is not changed.`, {
        title: "Translate transcript",
        kind: "info",
        okLabel: "Translate",
      });
      if (!ok) return;
    }
    try {
      await ipc.translateMeeting(detail.meeting.id, language);
      setOpen(false);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const remove = async () => {
    try {
      await ipc.clearTranslation(detail.meeting.id);
      setOpen(false);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  return (
    <div ref={ref} className="relative">
      <Button size="sm" variant="ghost" disabled={disabled || busy} onClick={() => setOpen(!open)} aria-haspopup="dialog" aria-expanded={open}>
        <Languages size={14} /> Translate
      </Button>
      {open && (
        <div role="dialog" aria-label="Translate transcript" className="absolute right-0 z-10 mt-1 w-64 rounded-lg border border-line bg-canvas p-3 shadow-lg">
          <label className="block text-[12.5px] text-ink-2" htmlFor="translate-lang">
            Translate into
          </label>
          <select
            id="translate-lang"
            value={language}
            onChange={(e) => setLanguage(e.target.value)}
            className="mt-1 h-8 w-full rounded-md border border-line bg-canvas px-2 text-[13px]"
          >
            {TARGETS.map((l) => (
              <option key={l}>{l}</option>
            ))}
          </select>
          <p className="mt-2 text-[11.5px] leading-snug text-ink-3">
            {where === "local" ? "Wisp AI translates the transcript, summary and action items on this computer." : `${PROVIDER_NAMES[where] ?? where} translates the transcript, summary and action items after you approve sending them.`} Numbers, days and months are kept as said; anything it can’t check stays in the original.
          </p>
          <div className="mt-3 flex items-center justify-between">
            {detail.translationLanguage ? (
              <button onClick={remove} className="text-[12px] text-ink-3 hover:text-rec">
                Remove translation
              </button>
            ) : (
              <span />
            )}
            <Button size="sm" variant="primary" onClick={start}>
              Translate
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}

/** Progress, waiting and failure for a translation job, and the view switch. */
export function TranslationBar({
  detail,
  mode,
  onMode,
}: {
  detail: MeetingDetail;
  mode: TranscriptMode;
  onMode: (m: TranscriptMode) => void;
}) {
  const toast = useApp((s) => s.toast);
  const [progress, setProgress] = useState<TranslationProgress | null>(null);
  const { meeting, translationJob: job, translationLanguage: lang, transcript } = detail;
  const busy = job?.status === "queued" || job?.status === "running";

  useEffect(() => {
    const un = events.onTranslationProgress((p) => p.meetingId === meeting.id && setProgress(p));
    return () => {
      un.then((f) => f());
    };
  }, [meeting.id]);
  useEffect(() => {
    if (!busy) setProgress(null);
  }, [busy]);

  const target = busy ? (progress?.language ?? safeLanguage(job?.options)) : lang;
  const translated = transcript.filter((s) => s.translatedText).length;

  return (
    <>
      {busy && (
        <div className="mb-3 flex items-center gap-3 rounded-xl border border-line bg-panel px-4 py-2.5 text-[13px]" aria-live="polite">
          <Loader2 size={15} className="animate-spin text-accent" />
          <div className="min-w-0 flex-1">
            {job?.status === "queued" ? (
              <>Waiting to translate into {target}. Wisp AI waits while recording, and on battery if you chose that.</>
            ) : progress?.stage === "translating" ? (
              <>
                Translating into {target}… {progress.percent}%
              </>
            ) : (
              <>Loading Wisp AI…</>
            )}
            {progress?.stage === "translating" && (
              <div className="mt-1.5 h-1 overflow-hidden rounded-full bg-sunken">
                <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${progress.percent}%` }} />
              </div>
            )}
          </div>
          {job?.status === "queued" && target && (
            <Button size="sm" variant="ghost" onClick={() => ipc.translateMeeting(meeting.id, target, true).catch((e) => toast(errorMessage(e)))}>
              Run now
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => ipc.cancelTranslation(meeting.id).catch((e) => toast(errorMessage(e)))}>
            Cancel
          </Button>
        </div>
      )}
      {job?.status === "failed" && !busy && (
        <div className="mb-3 rounded-xl border border-rec/30 bg-rec/5 px-4 py-2.5 text-[13px]">
          <span className="font-medium">Translation didn’t finish.</span> <span className="text-ink-2">{job.error}</span>
        </div>
      )}
      {lang && translated > 0 && (
        <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
          <Segmented<TranscriptMode>
            label="Transcript language"
            value={mode}
            onChange={onMode}
            options={[
              { label: "Original", value: "original" },
              { label: lang, value: "translated" },
              { label: "Both", value: "both" },
            ]}
          />
          {mode !== "original" && (
            <span className="text-[11.5px] text-ink-3">
              Machine translation by Wisp AI · {translated} of {transcript.length} lines · check important details against the original
            </span>
          )}
        </div>
      )}
    </>
  );
}

function safeLanguage(options?: string): string | undefined {
  try {
    return options ? (JSON.parse(options).language as string) : undefined;
  } catch {
    return undefined;
  }
}
