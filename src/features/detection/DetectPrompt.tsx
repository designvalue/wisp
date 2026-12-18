import { Mic } from "lucide-react";
import { useEffect, useState } from "react";
import { useThemeClass } from "../../app/theme";
import { Button } from "../../components/ui";
import { events, ipc } from "../../services/ipc";
import type { DetectionAnswer, DetectionStatus } from "../../types";

/**
 * The small always-on-top "Record this call?" window (FR-05.01). It never
 * takes focus from the call; Wisp closes it when answered or when the call ends.
 */
export function DetectPrompt() {
  useThemeClass();
  const [status, setStatus] = useState<DetectionStatus | null>(null);
  const [sent, setSent] = useState(false);

  useEffect(() => {
    ipc.detectionStatus().then(setStatus);
    const un = events.onDetection(setStatus);
    return () => {
      un.then((f) => f());
    };
  }, []);

  const app = status?.app;
  if (!app) return null;
  const answer = (a: DetectionAnswer) => {
    setSent(true);
    ipc.answerDetection(a).catch(() => setSent(false));
  };

  return (
    <div data-tauri-drag-region className="flex h-screen select-none flex-col justify-between bg-canvas p-4 text-ink">
      <div data-tauri-drag-region className="flex items-start gap-3">
        <div className="mt-0.5 rounded-full bg-accent/10 p-1.5 text-accent">
          <Mic size={15} />
        </div>
        <div data-tauri-drag-region className="min-w-0">
          <div className="truncate text-[14px] font-semibold">{status?.event ?? (app.browser ? `Call in ${app.name}` : `${app.name} call`)}</div>
          <div className="text-[12.5px] leading-snug text-ink-2">
            {status?.event ? `${app.browser ? `Call in ${app.name}` : `${app.name} call`}. Record it with Wisp?` : "Record it with Wisp? Audio stays on this computer."}
          </div>
        </div>
      </div>
      <div className="flex items-end justify-between gap-2">
        <div className="flex flex-col items-start gap-0.5 whitespace-nowrap text-[11.5px] text-ink-3">
          <button disabled={sent} onClick={() => answer("alwaysRecord")} className="hover:text-ink hover:underline">
            {`Always record ${app.name}`}
          </button>
          <button disabled={sent} onClick={() => answer("never")} className="hover:text-ink hover:underline">
            {`Never for ${app.name}`}
          </button>
        </div>
        <div className="flex gap-2">
          <Button size="sm" variant="ghost" disabled={sent} onClick={() => answer("notNow")}>
            Not now
          </Button>
          <Button size="sm" variant="record" disabled={sent} onClick={() => answer("record")}>
            Record
          </Button>
        </div>
      </div>
    </div>
  );
}
