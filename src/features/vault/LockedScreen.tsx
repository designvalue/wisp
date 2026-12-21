import { KeyRound, Lock } from "lucide-react";
import { useState } from "react";
import { errorMessage, ipc } from "../../services/ipc";
import type { LockStatus } from "../../types";

/**
 * Shown instead of the app when Wisp can't open its encrypted data (the
 * keychain is unavailable, or the key is missing). Nothing has been changed
 * on disk; the recovery key from Settings → Privacy can unlock it.
 */
export function LockedScreen({ status }: { status: LockStatus }) {
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const unlock = async () => {
    setBusy(true);
    setError(null);
    try {
      await ipc.unlockWithRecoveryKey(key);
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };

  return (
    <div className="flex h-screen items-center justify-center bg-canvas p-8 text-ink">
      <div className="w-full max-w-md">
        <Lock size={28} className="text-ink-3" />
        <h1 className="mt-4 text-xl font-semibold tracking-tight">Wisp can’t open your meetings</h1>
        <p className="mt-2 text-[13.5px] leading-relaxed text-ink-2">{status.reason}</p>
        <p className="mt-2 text-[13.5px] leading-relaxed text-ink-2">
          Your meetings are encrypted on this computer and nothing has been changed.
        </p>
        {status.locationMissing && <MissingFolder />}
        {status.recoverable && (
          <form
            className="mt-6"
            onSubmit={(e) => {
              e.preventDefault();
              void unlock();
            }}
          >
            <label htmlFor="recovery" className="flex items-center gap-1.5 text-[13px] font-medium">
              <KeyRound size={14} /> Recovery key
            </label>
            <input
              id="recovery"
              value={key}
              onChange={(e) => setKey(e.target.value)}
              placeholder="XXXXXXXX-XXXXXXXX-…"
              autoComplete="off"
              spellCheck={false}
              className="mt-1.5 w-full rounded-lg border border-line bg-panel px-3 py-2 font-mono text-[12.5px] outline-none focus:border-accent"
            />
            <p className="mt-1.5 text-[12px] text-ink-3">The key you saved from Settings → Privacy → Encryption and recovery key.</p>
            {error && <p className="mt-2 text-[13px] text-rec">{error}</p>}
            <button
              type="submit"
              disabled={busy || key.trim().length < 64}
              className="mt-4 rounded-lg bg-ink px-4 py-2 text-[13px] font-medium text-canvas disabled:opacity-40"
            >
              {busy ? "Unlocking…" : "Unlock and restart"}
            </button>
          </form>
        )}
      </div>
    </div>
  );
}

/** The chosen data folder isn't there: try again, or go back to the default folder. */
function MissingFolder() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const reset = async () => {
    setBusy(true);
    setError(null);
    try {
      await ipc.dataLocationReset(); // Wisp restarts
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  };
  return (
    <div className="mt-6 space-y-3">
      <p className="text-[13px] leading-relaxed text-ink-2">
        Or use the default location instead. Wisp then opens with the meetings kept there (none, if they were all moved), and the folder
        that’s missing isn’t touched: choose it again in Settings → Storage once it’s back.
      </p>
      {error && <p className="text-[13px] text-rec">{error}</p>}
      <button onClick={reset} disabled={busy} className="rounded-lg border border-line px-4 py-2 text-[13px] font-medium disabled:opacity-40">
        {busy ? "Restarting…" : "Use the default location"}
      </button>
    </div>
  );
}
