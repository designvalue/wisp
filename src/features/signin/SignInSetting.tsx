import { Fingerprint } from "lucide-react";
import { useEffect, useState } from "react";
import { SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AppLockStatus } from "../../types";

/** The "Sign in when Wisp opens" switch (Settings → General). */
export function SignInSetting() {
  const toast = useApp((s) => s.toast);
  const [status, setStatus] = useState<AppLockStatus | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    ipc.appLockStatus().then(setStatus).catch(() => setStatus(null));
  }, []);

  if (!status) return null;

  const change = async (on: boolean) => {
    setBusy(true);
    try {
      setStatus(await ipc.appLockSet(on));
      toast(on ? "Wisp will ask for your password when it opens" : "Sign-in turned off", "info");
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <SettingRow
        htmlFor="require-login"
        icon={<Fingerprint size={17} />}
        title="Sign in when Wisp opens"
        hint={
          status.available
            ? status.enabled
              ? `On: Wisp asks for ${status.method} each time it opens. Recording still works from the menu bar and the shortcut.`
              : `Off: Wisp opens without asking. Turn on to ask for ${status.method} first.`
            : "Not available on this computer yet."
        }
      >
        <Switch id="require-login" checked={status.enabled} disabled={busy || !status.available} onChange={change} />
    </SettingRow>
  );
}
