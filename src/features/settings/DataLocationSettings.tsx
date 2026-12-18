import { FolderOpen, HardDrive } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { formatBytes } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { DataLocation, MovePlan } from "../../types";

/**
 * Settings → Storage: where Wisp keeps meetings, recordings and models
 * (ADR 0012). The default stays the app data folder. Moving restarts Wisp;
 * the move happens before anything is opened.
 */
export function DataLocationSettings() {
  const { toast, recording } = useApp();
  const [loc, setLoc] = useState<DataLocation | null>(null);
  const [plan, setPlan] = useState<MovePlan | null>(null);
  const [busy, setBusy] = useState<"choose" | "apply" | null>(null);

  useEffect(() => {
    ipc
      .dataLocation()
      .then((l) => {
        setLoc(l);
        if (l.justMoved) toast(`Your data is now in ${l.path}`, "info");
      })
      .catch((e) => toast(errorMessage(e)));
  }, [toast]);

  if (!loc) return null;

  const choose = async (useDefault: boolean) => {
    setBusy("choose");
    setPlan(null);
    try {
      setPlan(await ipc.dataLocationChoose(useDefault));
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setBusy(null);
    }
  };

  const apply = async () => {
    setBusy("apply");
    try {
      await ipc.dataLocationApply(); // Wisp restarts
    } catch (e) {
      toast(errorMessage(e));
      setBusy(null);
    }
  };

  return (
    <div className="space-y-3">
      <div className="rounded-2xl border border-line bg-panel p-5">
        <div className="flex items-start gap-3">
          <HardDrive size={16} className="mt-0.5 shrink-0 text-ink-3" />
          <div className="min-w-0 flex-1">
            <div className="text-[13.5px] font-medium">{loc.isDefault ? "Default location" : "Custom location"}</div>
            <div className="mt-0.5 break-all font-mono text-[12px] text-ink-2">{loc.path}</div>
            <div className="mt-1 text-[12px] text-ink-3">
              {formatBytes(loc.usedBytes)} used{loc.freeBytes != null && ` · ${formatBytes(loc.freeBytes)} free on this disk`}
            </div>
          </div>
        </div>
        <div className="mt-3 flex flex-wrap gap-2">
          <Button variant="secondary" disabled={!!busy || recording.active} onClick={() => choose(false)}>
            <FolderOpen size={14} /> {busy === "choose" ? "Choosing…" : "Change location…"}
          </Button>
          {!loc.isDefault && (
            <Button variant="ghost" disabled={!!busy || recording.active} onClick={() => choose(true)}>
              Move back to the default location
            </Button>
          )}
        </div>
        {recording.active && <p className="mt-2 text-[12px] text-ink-3">Stop the recording to change where data is kept.</p>}
        {loc.lastError && (
          <p role="alert" className="mt-2 text-[12.5px] text-rec">
            The last move didn't happen: {loc.lastError}
          </p>
        )}
      </div>

      {plan && (
        <div className="rounded-xl border border-accent/40 bg-accent/5 p-4 text-[13px]">
          {plan.action === "use" ? (
            <>
              <p className="font-medium">That folder already has Wisp data.</p>
              <p className="mt-1 text-ink-2">
                Wisp will restart and open the meetings in <span className="break-all font-mono text-[12px]">{plan.target}</span>. Your
                meetings in the current location stay where they are, and you can switch back any time.
              </p>
            </>
          ) : (
            <>
              <p className="font-medium">Move your meetings, recordings and models?</p>
              <p className="mt-1 text-ink-2">
                To <span className="break-all font-mono text-[12px]">{plan.target}</span>.{" "}
                {plan.sameDisk
                  ? "It's on the same disk, so this is quick."
                  : `Wisp copies ${formatBytes(plan.neededBytes)}, checks every file, and only then removes the old copy. This can take a few minutes.`}{" "}
                Wisp restarts to do it. Recording isn't possible until it's done.
              </p>
              <p className="mt-1 text-[12px] text-ink-3">
                Keep that folder available: if it's on an external drive, connect it before opening Wisp. Your data stays encrypted there.
              </p>
            </>
          )}
          <div className="mt-3 flex gap-2">
            <Button variant="primary" disabled={!!busy} onClick={apply}>
              {busy === "apply" ? "Restarting…" : plan.action === "use" ? "Use this folder and restart" : "Move and restart"}
            </Button>
            <Button variant="ghost" disabled={!!busy} onClick={() => setPlan(null)}>
              Cancel
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
