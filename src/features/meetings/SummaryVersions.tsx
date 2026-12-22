import clsx from "clsx";
import { RotateCcw, X } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, IconButton } from "../../components/ui";
import { summaryToMarkdown } from "../../lib/summary";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Summary, SummaryVersion, TranscriptSegment } from "../../types";
import { PROVIDER_NAMES } from "../cloud/useCloud";

/**
 * Every summary a meeting has had, newest first. Pick one to read it;
 * Restore makes it current again (the one it replaces stays here too).
 */
export function SummaryVersions({
  meetingId,
  meetingTitle,
  transcript,
  templates,
  onRestored,
  onClose,
}: {
  meetingId: string;
  meetingTitle: string;
  transcript: Pick<TranscriptSegment, "id" | "startMs">[];
  templates: { id: string; name: string }[];
  onRestored: () => void;
  onClose: () => void;
}) {
  const toast = useApp((s) => s.toast);
  const [versions, setVersions] = useState<SummaryVersion[] | null>(null);
  const [picked, setPicked] = useState<string | null>(null);
  const [shown, setShown] = useState<Summary | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    ipc
      .summaryVersions(meetingId)
      .then((v) => {
        setVersions(v);
        setPicked(v[0]?.id ?? null);
      })
      .catch((e) => toast(errorMessage(e)));
  }, [meetingId, toast]);

  useEffect(() => {
    if (!picked) return;
    setShown(null);
    ipc.summaryVersion(picked).then(setShown).catch((e) => toast(errorMessage(e)));
  }, [picked, toast]);

  const version = versions?.find((v) => v.id === picked) ?? null;
  const typeName = (id: string | null) => templates.find((t) => t.id === id)?.name ?? (id ? id : "General");
  const byWhom = (v: SummaryVersion) => (v.provider === "local" ? "Wisp AI" : (PROVIDER_NAMES[v.provider] ?? v.provider));

  const restore = async () => {
    if (!version) return;
    setBusy(true);
    try {
      await ipc.restoreSummary(version.id);
      toast("Version restored. The one it replaced is kept in Versions.", "info");
      onRestored();
      onClose();
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  const text = shown
    ? shown.payload.edited && shown.payload.document
      ? shown.payload.document
      : summaryToMarkdown(meetingTitle, shown.payload, transcript)
    : "";

  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6" onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="versions-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
        className="flex h-[min(640px,85vh)] w-full max-w-3xl flex-col rounded-2xl border border-line bg-canvas shadow-xl"
      >
        <div className="flex items-center gap-3 border-b border-line px-5 py-3.5">
          <h1 id="versions-title" className="flex-1 text-[16px] font-semibold">
            Summary versions
          </h1>
          <IconButton label="Close" onClick={onClose} autoFocus>
            <X size={16} />
          </IconButton>
        </div>

        <div className="flex min-h-0 flex-1">
          <ol className="w-60 shrink-0 overflow-y-auto border-r border-line p-2" aria-label="Versions">
            {versions?.map((v) => (
              <li key={v.id}>
                <button
                  onClick={() => setPicked(v.id)}
                  aria-current={v.id === picked ? "true" : undefined}
                  className={clsx(
                    "w-full rounded-lg px-3 py-2 text-left",
                    v.id === picked ? "bg-accent/10" : "hover:bg-sunken",
                  )}
                >
                  <div className="flex items-center gap-1.5 text-[13px] font-medium">
                    {when(v.createdAt)}
                    {v.current && <span className="rounded-full bg-accent/15 px-1.5 text-[10.5px] font-medium text-accent">Current</span>}
                  </div>
                  <div className="truncate text-[12px] text-ink-3">
                    {[typeName(v.template), byWhom(v), v.edited ? "edited" : "", v.restoredFrom ? `restored from ${when(v.restoredFrom)}` : ""]
                      .filter(Boolean)
                      .join(" · ")}
                  </div>
                </button>
              </li>
            ))}
          </ol>

          <div className="min-w-0 flex-1 overflow-y-auto px-6 py-4">
            {shown ? <Markdownish text={text} /> : <p className="text-[13px] text-ink-3">{versions?.length === 0 ? "No summaries yet." : "Loading…"}</p>}
          </div>
        </div>

        <div className="flex items-center gap-2 border-t border-line px-5 py-3">
          <p className="flex-1 text-[12px] text-ink-3">
            {version?.current
              ? "This is the summary shown now."
              : "Restore makes this the summary again, with its decisions. Your to-dos and notes stay as they are."}
          </p>
          <Button variant="ghost" onClick={onClose}>
            Close
          </Button>
          <Button variant="primary" disabled={!version || version.current || busy} onClick={restore}>
            <RotateCcw size={13} /> Restore
          </Button>
        </div>
      </div>
    </div>
  );
}

function when(iso: string): string {
  const d = new Date(iso);
  return `${d.toLocaleDateString(undefined, { day: "numeric", month: "short" })}, ${d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}`;
}

/** Headings, bullets and paragraphs from a summary's Markdown, read-only. */
function Markdownish({ text }: { text: string }) {
  const clean = (s: string) =>
    s
      .replace(/\*\*(.+?)\*\*/g, "$1")
      .replace(/(^|\s)_(.+?)_(?=\s|$|[.,;:])/g, "$1$2")
      .replace(/\[([^\]]+)\]\([^)]*\)/g, "$1");
  return (
    <div className="space-y-1.5 text-[13.5px] leading-relaxed">
      {text.split("\n").map((line, i) => {
        const t = line.trimEnd();
        if (!t.trim() || /^-{3,}$/.test(t.trim())) return null;
        if (/^#\s/.test(t)) return <h2 key={i} className="pb-1 font-display text-[19px]">{clean(t.replace(/^#\s+/, ""))}</h2>;
        if (/^#{2,}\s/.test(t)) return <h3 key={i} className="pt-2.5 text-[13px] font-semibold">{clean(t.replace(/^#+\s+/, ""))}</h3>;
        if (/^\s*([-*]|\d+\.)\s/.test(t))
          return (
            <div key={i} className="flex gap-2 pl-1 text-ink-2">
              <span className="text-ink-3">•</span>
              <span>{clean(t.replace(/^\s*([-*]|\d+\.)\s+(\[[ x]\]\s+)?/, ""))}</span>
            </div>
          );
        return (
          <p key={i} className="text-ink-2">
            {clean(t)}
          </p>
        );
      })}
    </div>
  );
}
