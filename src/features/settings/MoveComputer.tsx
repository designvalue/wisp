import clsx from "clsx";
import { Download, Eye, EyeOff, Upload, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, IconButton, inputCls } from "../../components/ui";
import { formatBytes } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { BackupFile, BackupOverview, BackupProgress, BackupUnlocked } from "../../types";

const MIN_PASSWORD = 8;
const IS_MAC = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);

const PLATFORM: Record<string, string> = { macos: "Mac", windows: "Windows", linux: "Linux" };

function madeOn(iso: string) {
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "" : d.toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });
}

/**
 * Settings → Storage → Move to a new computer: export everything to one
 * password-protected file, and import such a file (from a Mac, Windows or
 * Linux computer). Importing replaces the meetings here and restarts Wisp.
 */
export function MoveComputer() {
  const { toast, recording } = useApp();
  const [overview, setOverview] = useState<BackupOverview | null>(null);
  const [exporting, setExporting] = useState(false);
  const [importing, setImporting] = useState<BackupFile | null>(null);
  const [choosing, setChoosing] = useState(false);

  useEffect(() => {
    ipc.backupOverview().then(setOverview).catch(() => {});
  }, []);

  const chooseBackup = async () => {
    setChoosing(true);
    try {
      const file = await ipc.backupChoose();
      if (file) setImporting(file);
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setChoosing(false);
    }
  };

  return (
    <section>
      <h2 className="text-[14px] font-medium text-ink-2">Move to a new computer</h2>
      <p className="mt-1 text-[13px] leading-relaxed text-ink-3">
        Save everything in one file protected by a password, then import it in Wisp on your new Mac, Windows or Linux computer.
      </p>
      <div className="mt-3 divide-y divide-line rounded-2xl border border-line bg-panel">
        <Row
          icon={<Download size={18} />}
          title="Export all data"
          hint={
            overview
              ? `${overview.meetings} ${overview.meetings === 1 ? "meeting" : "meetings"} with recordings, notes, what Wisp knows and settings · about ${formatBytes(overview.dataBytes)}`
              : "Meetings, recordings, notes, what Wisp knows and settings"
          }
        >
          <Button variant="secondary" onClick={() => setExporting(true)}>
            Export…
          </Button>
        </Row>
        <Row
          icon={<Upload size={18} />}
          title="Import data"
          hint={recording.active ? "Stop the recording to import." : "Replaces the meetings on this computer with the ones in a backup."}
        >
          <Button variant="secondary" disabled={choosing || recording.active} onClick={chooseBackup}>
            {choosing ? "Choosing…" : "Import…"}
          </Button>
        </Row>
      </div>
      {exporting && <ExportDialog overview={overview} onClose={() => setExporting(false)} />}
      {importing && <ImportDialog file={importing} onClose={() => setImporting(null)} />}
    </section>
  );
}

function Row({ icon, title, hint, children }: { icon: ReactNode; title: string; hint: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-4 p-5">
      <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-sunken text-ink-2">{icon}</span>
      <div className="min-w-0 flex-1">
        <div className="text-[14px]">{title}</div>
        <div className="text-[12.5px] text-ink-3">{hint}</div>
      </div>
      {children}
    </div>
  );
}

function Dialog({ title, onClose, children }: { title: string; onClose?: () => void; children: ReactNode }) {
  return (
    <div className="fixed inset-0 z-40 flex items-start justify-center bg-black/30 p-6 pt-[14vh]" onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && onClose?.()}
        className="w-full max-w-md rounded-2xl border border-line bg-canvas p-5 shadow-xl"
      >
        <div className="flex items-center justify-between">
          <h1 className="text-[16px] font-semibold">{title}</h1>
          {onClose && (
            <IconButton label="Close" onClick={onClose}>
              <X size={16} />
            </IconButton>
          )}
        </div>
        {children}
      </div>
    </div>
  );
}

function PasswordField({ label, value, onChange, autoFocus }: { label: string; value: string; onChange: (v: string) => void; autoFocus?: boolean }) {
  const [shown, setShown] = useState(false);
  return (
    <label className="mt-3 block text-[12.5px] text-ink-2">
      {label}
      <div className="relative mt-1">
        <input
          type={shown ? "text" : "password"}
          autoFocus={autoFocus}
          autoComplete="new-password"
          spellCheck={false}
          className={clsx(inputCls, "pr-9")}
          value={value}
          onChange={(e) => onChange(e.target.value)}
        />
        <button
          type="button"
          onClick={() => setShown(!shown)}
          aria-label={shown ? "Hide password" : "Show password"}
          className="absolute inset-y-0 right-0 flex w-9 items-center justify-center text-ink-3 hover:text-ink"
        >
          {shown ? <EyeOff size={14} /> : <Eye size={14} />}
        </button>
      </div>
    </label>
  );
}

function ProgressBar({ progress, label }: { progress: BackupProgress | null; label: string }) {
  const pct = progress && progress.total > 0 ? Math.min(100, Math.round((progress.done / progress.total) * 100)) : 0;
  return (
    <div className="mt-4">
      <div className="flex justify-between text-[12.5px] text-ink-2">
        <span>{label}</span>
        <span className="tabular-nums text-ink-3">
          {progress && progress.total > 1 ? `${formatBytes(progress.done)} of ${formatBytes(progress.total)}` : ""}
        </span>
      </div>
      <div className="mt-2 h-2 overflow-hidden rounded-full bg-sunken" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}>
        <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}

function useBackupProgress(step: BackupProgress["step"]) {
  const [progress, setProgress] = useState<BackupProgress | null>(null);
  useEffect(() => {
    const off = events.onBackupProgress((p) => p.step === step && setProgress(p));
    return () => {
      off.then((f) => f());
    };
  }, [step]);
  return [progress, setProgress] as const;
}

function ExportDialog({ overview, onClose }: { overview: BackupOverview | null; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const [password, setPassword] = useState("");
  const [again, setAgain] = useState("");
  const [models, setModels] = useState(false);
  const [running, setRunning] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [progress, setProgress] = useBackupProgress("export");

  const tooShort = password.length > 0 && password.length < MIN_PASSWORD;
  const mismatch = again.length > 0 && again !== password;
  const ready = password.length >= MIN_PASSWORD && again === password;
  const size = (overview?.dataBytes ?? 0) + (models ? overview?.modelBytes ?? 0 : 0);

  const run = async () => {
    if (!ready || running) return;
    setRunning(true);
    setProgress(null);
    try {
      const r = await ipc.backupExport(password, models);
      if (r.path) setSaved(r.path);
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setRunning(false);
    }
  };

  if (saved) {
    const name = saved.split(/[\\/]/).pop();
    return (
      <Dialog title="Backup saved" onClose={onClose}>
        <p className="mt-3 text-[13px] leading-relaxed text-ink-2">
          Copy <span className="font-medium text-ink">{name}</span> to your new computer, open Wisp there, and choose Settings → Storage → Import data. You’ll
          need the password you just chose.
        </p>
        <div className="mt-5 flex justify-end gap-2">
          <Button onClick={() => ipc.revealInFolder(saved).catch((e) => toast(errorMessage(e)))}>{IS_MAC ? "Show in Finder" : "Show in folder"}</Button>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </div>
      </Dialog>
    );
  }

  return (
    <Dialog title="Export all data" onClose={running ? undefined : onClose}>
      <form
        onSubmit={(e) => {
          e.preventDefault();
          run();
        }}
      >
        <p className="mt-2 text-[13px] leading-relaxed text-ink-3">
          Choose a password for the backup. Anyone with the file and the password can read your meetings, and Wisp can’t recover a forgotten password.
        </p>
        <fieldset disabled={running}>
          <PasswordField label="Password" value={password} onChange={setPassword} autoFocus />
          {tooShort && <p className="mt-1 text-[12px] text-ink-3">Use at least {MIN_PASSWORD} characters.</p>}
          <PasswordField label="Type it again" value={again} onChange={setAgain} />
          {mismatch && <p className="mt-1 text-[12px] text-rec">The passwords don’t match.</p>}
          {overview && overview.modelBytes > 0 && (
            <label className="mt-4 flex cursor-pointer items-start gap-2.5 text-[13px]">
              <input type="checkbox" className="mt-0.5 accent-[var(--color-accent)]" checked={models} onChange={(e) => setModels(e.target.checked)} />
              <span>
                Include AI models ({formatBytes(overview.modelBytes)})
                <span className="block text-[12px] text-ink-3">The new computer won’t need to download them again.</span>
              </span>
            </label>
          )}
        </fieldset>
        {running ? (
          <ProgressBar progress={progress} label="Exporting…" />
        ) : (
          <p className="mt-4 text-[12px] leading-relaxed text-ink-3">
            {size > 0 && <>About {formatBytes(size)}. </>}Sign-ins to calendars and online AI aren’t included; sign in again on the new computer.
          </p>
        )}
        <div className="mt-5 flex justify-end gap-2">
          {running ? (
            <Button type="button" onClick={() => ipc.backupCancel()}>
              Cancel
            </Button>
          ) : (
            <>
              <Button type="button" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={!ready}>
                Export…
              </Button>
            </>
          )}
        </div>
      </form>
    </Dialog>
  );
}

function ImportDialog({ file, onClose }: { file: BackupFile; onClose: () => void }) {
  const toast = useApp((s) => s.toast);
  const [password, setPassword] = useState("");
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [opened, setOpened] = useState<BackupUnlocked | null>(null);
  const [running, setRunning] = useState(false);
  const [progress] = useBackupProgress("import");

  const close = () => {
    ipc.backupDiscard().catch(() => {});
    onClose();
  };

  const unlock = async () => {
    if (!password || checking) return;
    setChecking(true);
    setError(null);
    try {
      setOpened(await ipc.backupUnlock(password));
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setChecking(false);
    }
  };

  const run = async () => {
    setRunning(true);
    try {
      await ipc.backupImport(); // Wisp restarts
    } catch (e) {
      toast(errorMessage(e));
      setRunning(false);
    }
  };

  const from = [madeOn(file.createdAt) && `Made ${madeOn(file.createdAt)}`, PLATFORM[file.platform] && `on ${PLATFORM[file.platform]}`].filter(Boolean).join(" ");
  const details = [
    `${file.recordings} ${file.recordings === 1 ? "recording" : "recordings"}`,
    file.includesModels ? "AI models included" : null,
    formatBytes(file.sizeBytes),
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <Dialog title="Import data" onClose={running ? undefined : close}>
      <div className="mt-3 rounded-xl border border-line bg-panel p-3.5">
        <div className="truncate text-[13.5px]" title={file.fileName}>
          {file.fileName}
        </div>
        <div className="mt-0.5 text-[12px] text-ink-3">
          {from}
          {from && <br />}
          {details}
        </div>
      </div>

      {!opened ? (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            unlock();
          }}
        >
          <PasswordField label="The backup’s password" value={password} onChange={setPassword} autoFocus />
          {error && (
            <p role="alert" className="mt-1.5 text-[12.5px] text-rec">
              {error}
            </p>
          )}
          <div className="mt-5 flex justify-end gap-2">
            <Button type="button" onClick={close}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!password || checking}>
              {checking ? "Checking…" : "Continue"}
            </Button>
          </div>
        </form>
      ) : (
        <>
          <p className="mt-4 text-[13px] leading-relaxed text-ink-2">
            This backup has{" "}
            <span className="font-medium text-ink">
              {opened.meetings} {opened.meetings === 1 ? "meeting" : "meetings"}
            </span>
            . Wisp restarts to finish importing it.
          </p>
          {opened.currentMeetings > 0 && (
            <p role="alert" className="mt-2 rounded-lg bg-rec/8 p-3 text-[12.5px] leading-relaxed text-rec">
              It replaces the {opened.currentMeetings} {opened.currentMeetings === 1 ? "meeting" : "meetings"} on this computer, which will be deleted. Export
              them first if you want to keep them.
            </p>
          )}
          {running && <ProgressBar progress={progress} label="Importing…" />}
          <div className="mt-5 flex justify-end gap-2">
            {!running && <Button onClick={close}>Cancel</Button>}
            <Button variant={opened.currentMeetings > 0 ? "record" : "primary"} disabled={running} onClick={run}>
              {running ? "Importing…" : opened.currentMeetings > 0 ? "Replace and restart" : "Import and restart"}
            </Button>
          </div>
        </>
      )}
    </Dialog>
  );
}
