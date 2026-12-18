import { Fingerprint } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button } from "../../components/ui";
import { useThemeClass } from "../../app/theme";
import { errorMessage, ipc } from "../../services/ipc";
import type { AppLockStatus } from "../../types";

/**
 * Shown when sign-in is on (ADR 0011): Wisp opens only after Touch ID or the
 * Mac password. The system shows its own sheet; Wisp never sees the password.
 */
export function SignInScreen({ status, onUnlocked, askNow = true }: { status: AppLockStatus; onUnlocked: () => void; askNow?: boolean }) {
  useThemeClass();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const asked = useRef(false);

  const signIn = async () => {
    setBusy(true);
    setError(null);
    try {
      const s = await ipc.appUnlock();
      if (!s.locked) onUnlocked();
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  // Ask once right away, like other apps that use the system password.
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    // Not right after signing out: that would ask for the password at once.
    if (askNow) signIn();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div data-tauri-drag-region className="flex h-screen items-center justify-center bg-canvas p-8 text-ink">
      <div className="w-full max-w-sm text-center">
        <div className="mx-auto flex h-12 w-12 items-center justify-center rounded-full bg-accent/10 text-accent">
          <Fingerprint size={24} />
        </div>
        <h1 className="mt-4 text-xl font-semibold tracking-tight">{askNow ? "Wisp is locked" : "You’re signed out"}</h1>
        <p className="mt-2 text-[13.5px] leading-relaxed text-ink-2">Use {status.method} to open your meetings.</p>
        {error && (
          <p role="alert" className="mt-3 text-[13px] text-rec">
            {error}
          </p>
        )}
        <Button variant="primary" className="mt-6" disabled={busy} onClick={signIn}>
          {busy ? "Waiting…" : askNow ? "Unlock" : "Sign in"}
        </Button>
        <p className="mt-6 text-[12px] leading-relaxed text-ink-3">
          Recording still works from the menu bar and the shortcut while Wisp is locked.
        </p>
      </div>
    </div>
  );
}
