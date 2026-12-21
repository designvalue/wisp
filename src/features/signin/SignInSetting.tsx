import { Fingerprint } from "lucide-react";
import { useEffect, useState } from "react";
import { SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AppLockStatus } from "../../types";

/** The "Ask for your password when Wisp opens" switch (Settings → Privacy). */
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
    <div>
      <SettingRow
        htmlFor="require-login"
        icon={<Fingerprint size={17} />}
        title="Sign in when Wisp opens"
        hint={
          status.available
            ? `Asks for ${status.method} each time Wisp opens. Recording still works from the menu bar and the shortcut.`
            : "Not available on this computer yet."
        }
      >
        <Switch id="require-login" checked={status.enabled} disabled={busy || !status.available} onChange={change} />
      </SettingRow>
    </div>
  );
}
