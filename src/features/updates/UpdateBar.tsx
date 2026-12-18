import { ArrowDownCircle, ChevronDown, ChevronUp, X } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { useApp } from "../../stores/app";
import { useUpdates } from "./useUpdates";

/** "Update available" across the top of the window, with the release notes and Install. */
export function UpdateBar() {
  const { status, later, start, install, dismiss } = useUpdates();
  const recording = useApp((s) => s.recording.active);
  const [notes, setNotes] = useState(false);
  useEffect(() => start(), [start]);

  if (!status?.version) return null;
  const busy = status.stage === "downloading" || status.stage === "installing";
  const show = ["available", "ready", "downloading", "installing"].includes(status.stage);
  if (!show || (later === status.version && !busy)) return null;

  return (
    <div className="mx-4 mb-2 rounded-xl border border-accent/30 bg-accent/10 px-4 py-2.5 text-[13px]">
      <div className="flex items-center gap-3">
        <ArrowDownCircle size={16} className="shrink-0 text-accent" />
        <div className="min-w-0 flex-1">
          <span className="font-medium">Wisp {status.version} is available</span>
          <span className="text-ink-2">
            {" "}
            · you have {status.current}
            {status.stage === "downloading" && status.progress != null && ` · downloading ${status.progress}%`}
            {status.stage === "installing" && " · installing…"}
            {status.stage === "ready" && " · downloaded"}
          </span>
        </div>
        {status.notes && (
          <button onClick={() => setNotes(!notes)} className="inline-flex items-center gap-1 text-ink-2 hover:text-ink">
            What’s new {notes ? <ChevronUp size={13} /> : <ChevronDown size={13} />}
          </button>
        )}
        <Button
          size="sm"
          variant="primary"
          disabled={busy || recording}
          title={recording ? "Stop the recording first; Wisp restarts to finish the update" : undefined}
          onClick={() => install()}
        >
          {busy ? "Updating…" : "Install and restart"}
        </Button>
        {!busy && (
          <button onClick={dismiss} aria-label="Later" title="Later" className="rounded-md p-1 text-ink-3 hover:bg-sunken hover:text-ink">
            <X size={14} />
          </button>
        )}
      </div>
      {notes && status.notes && (
        <pre className="mt-2 max-h-48 overflow-y-auto whitespace-pre-wrap border-t border-line pt-2 font-sans text-[12.5px] leading-relaxed text-ink-2">
          {status.notes}
        </pre>
      )}
    </div>
  );
}
