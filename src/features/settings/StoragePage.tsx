import clsx from "clsx";
import { ArrowRight, AudioLines, Box, Cpu, FileText, FolderOpen, HardDrive, MemoryStick, RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { formatBytes } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp, type SettingsSection } from "../../stores/app";
import type { DataLocation, MovePlan, SystemInfo } from "../../types";
import { MoveComputer } from "./MoveComputer";

/**
 * Settings → Storage: how much Wisp uses and on what, where it keeps it
 * (ADR 0012: moving restarts Wisp and happens before anything is opened),
 * and this computer.
 */
export function StoragePage() {
  const { toast, recording, navigate } = useApp();
  const [loc, setLoc] = useState<DataLocation | null>(null);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [plan, setPlan] = useState<MovePlan | null>(null);
  const [busy, setBusy] = useState<"choose" | "apply" | null>(null);

  useEffect(() => {
    ipc
      .dataLocation()
      .then((l) => {
        setLoc(l);
        if (l.justMoved) toast(`Your data is now in ${l.path}`, "info");
        if (l.justImported) toast("Your backup was imported.", "info");
        if (l.importError) toast(`The backup wasn’t imported: ${l.importError}`);
      })
      .catch((e) => toast(errorMessage(e)));
    ipc.systemInfo().then(setSystem).catch(() => {});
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

  const other = Math.max(0, loc.usedBytes - loc.recordingsBytes - loc.modelsBytes - loc.databaseBytes);
  const parts: { key: string; label: string; hint: string; bytes: number; color: string; icon: React.ReactNode; go?: SettingsSection; goLabel?: string }[] = [
    {
      key: "models",
      label: "AI models",
      hint: "Wisp Speech, Wisp AI and Wisp Search, downloaded once",
      bytes: loc.modelsBytes,
      color: "bg-accent",
      icon: <Box size={16} />,
      go: "ai",
      goLabel: "Manage models",
    },
    {
      key: "recordings",
      label: "Recordings",
      hint: "Meeting audio, encrypted",
      bytes: loc.recordingsBytes,
      color: "bg-ok",
      icon: <AudioLines size={16} />,
      go: "recording",
      goLabel: "Keep for…",
    },
    {
      key: "meetings",
      label: "Meetings",
      hint: "Transcripts, notes, summaries and search, encrypted",
      bytes: loc.databaseBytes + other,
      color: "bg-ink-2",
      icon: <FileText size={16} />,
    },
  ];

  return (
    <>
      <section className="rounded-3xl border border-line bg-panel p-6">
        <div className="flex items-end justify-between gap-4">
          <div>
            <div className="text-[13px] text-ink-3">Wisp uses</div>
            <div className="font-display text-[44px] leading-none tracking-tight">{formatBytes(loc.usedBytes)}</div>
          </div>
          {loc.freeBytes != null && (
            <div className="text-right text-[13px] text-ink-3">
              <span className="text-ink">{formatBytes(loc.freeBytes)}</span> free on this disk
            </div>
          )}
        </div>

        <div className="mt-5 flex h-3 gap-0.5 overflow-hidden rounded-full bg-sunken" aria-hidden>
          {parts.map((p) =>
            p.bytes > 0 ? <div key={p.key} className={clsx("h-full min-w-[3px]", p.color)} style={{ width: `${(p.bytes / Math.max(loc.usedBytes, 1)) * 100}%` }} /> : null,
          )}
        </div>

        <ul className="mt-5 divide-y divide-line border-t border-line">
          {parts.map((p) => (
            <li key={p.key} className="flex items-center gap-4 py-3.5">
              <span className={clsx("h-2.5 w-2.5 shrink-0 rounded-full", p.color)} />
              <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">{p.icon}</span>
              <span className="min-w-0 flex-1">
                <span className="block text-[14px]">{p.label}</span>
                <span className="block text-[12.5px] text-ink-3">{p.hint}</span>
              </span>
              <span className="text-[14px] tabular-nums">{formatBytes(p.bytes)}</span>
              {p.go ? (
                <button
                  onClick={() => navigate({ name: "settings", section: p.go })}
                  className="inline-flex w-[118px] items-center justify-end gap-1 text-[12.5px] text-ink-3 hover:text-ink"
                >
                  {p.goLabel} <ArrowRight size={13} />
                </button>
              ) : (
                <span className="w-[118px]" />
              )}
            </li>
          ))}
        </ul>
      </section>

      <section>
        <h2 className="text-[14px] font-medium text-ink-2">Where it’s kept</h2>
        <p className="mt-1 text-[13px] leading-relaxed text-ink-3">
          The default suits most people. Choose another folder to use a bigger or external drive; your data stays encrypted there.
        </p>
        <div className="mt-3 rounded-2xl border border-line bg-panel p-5">
          <div className="flex items-start gap-4">
            <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-sunken text-ink-2">
              <HardDrive size={18} />
            </span>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2 text-[14px]">
                {loc.isDefault ? "Default folder" : "Your folder"}
                {!loc.isDefault && <span className="rounded-full bg-accent/12 px-2 py-0.5 text-[11px] text-accent">Custom</span>}
              </div>
              <button
                onClick={() => ipc.revealDataFolder().catch((e) => toast(errorMessage(e)))}
                title="Show in Finder"
                className="mt-0.5 block max-w-full break-all text-left font-mono text-[12px] text-ink-3 hover:text-ink hover:underline"
              >
                {loc.path}
              </button>
            </div>
          </div>
          <div className="mt-4 flex flex-wrap gap-2 pl-14">
            <Button variant="secondary" disabled={!!busy || recording.active} onClick={() => choose(false)}>
              <FolderOpen size={14} /> {busy === "choose" ? "Choosing…" : "Change folder…"}
            </Button>
            {!loc.isDefault && (
              <Button variant="ghost" disabled={!!busy || recording.active} onClick={() => choose(true)}>
                <RotateCcw size={13} /> Back to the default folder
              </Button>
            )}
          </div>
          {recording.active && <p className="mt-2 pl-14 text-[12px] text-ink-3">Stop the recording to change where data is kept.</p>}
          {loc.lastError && (
            <p role="alert" className="mt-2 pl-14 text-[12.5px] text-rec">
              The last move didn’t happen: {loc.lastError}
            </p>
          )}

          {plan && (
            <div className="mt-4 rounded-xl border border-accent/40 bg-accent/5 p-4 text-[13px]">
              {plan.action === "use" ? (
                <>
                  <p className="font-medium">That folder already has Wisp data.</p>
                  <p className="mt-1 text-ink-2">
                    Wisp will restart and open the meetings in <span className="break-all font-mono text-[12px]">{plan.target}</span>. Your meetings in
                    the current folder stay where they are, and you can switch back any time.
                  </p>
                </>
              ) : (
                <>
                  <p className="font-medium">Move your meetings, recordings and models?</p>
                  <p className="mt-1 text-ink-2">
                    To <span className="break-all font-mono text-[12px]">{plan.target}</span>.{" "}
                    {plan.sameDisk
                      ? "It’s on the same disk, so this is quick."
                      : `Wisp copies ${formatBytes(plan.neededBytes)}, checks every file, and only then removes the old copy. This can take a few minutes.`}{" "}
                    Wisp restarts to do it. Recording isn’t possible until it’s done.
                  </p>
                  <p className="mt-1 text-[12px] text-ink-3">If it’s on an external drive, connect it before opening Wisp.</p>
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
      </section>

      <MoveComputer />

      {system && (
        <section>
          <h2 className="text-[14px] font-medium text-ink-2">This computer</h2>
          <p className="mt-1 text-[13px] leading-relaxed text-ink-3">Wisp uses this to suggest downloads that run well here.</p>
          <div className="mt-3 grid grid-cols-3 gap-3">
            {[
              { icon: <Cpu size={16} />, label: "Processor", value: system.cpu, sub: `${system.cpuCores} cores` },
              { icon: <MemoryStick size={16} />, label: "Memory", value: formatBytes(system.totalMemoryBytes), sub: system.arch },
              { icon: <HardDrive size={16} />, label: "System", value: `${system.os} ${system.osVersion}`, sub: system.freeDiskBytes != null ? `${formatBytes(system.freeDiskBytes)} free` : "" },
            ].map((c) => (
              <div key={c.label} className="rounded-2xl border border-line bg-panel p-4">
                <div className="flex items-center gap-2 text-[12px] text-ink-3">
                  {c.icon} {c.label}
                </div>
                <div className="mt-2 truncate text-[14px]" title={c.value}>
                  {c.value}
                </div>
                <div className="truncate text-[12px] text-ink-3">{c.sub}</div>
              </div>
            ))}
          </div>
        </section>
      )}
    </>
  );
}
