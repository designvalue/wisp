import { useEffect, useState } from "react";
import { Button, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { CallMuteAccess } from "../../types";

export const FOLLOW_MUTE_KEY = "audio.followCallMute";

/**
 * Settings → Recording: follow the call app's mute button. While you're
 * muted in Teams, Zoom and other call apps, your side is recorded as silence.
 * Needs macOS Accessibility, which only lets Wisp read the mute button.
 */
export function FollowMuteRow({ initial }: { initial: boolean }) {
  const toast = useApp((s) => s.toast);
  const [on, setOn] = useState(initial);
  const [access, setAccess] = useState<CallMuteAccess | null>(null);

  useEffect(() => setOn(initial), [initial]);
  useEffect(() => {
    const check = () => ipc.callMuteAccess().then(setAccess).catch(() => {});
    check();
    // Picks up the permission after it's given in System Settings.
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);

  if (access && !access.supported) return null;

  const allow = async () => {
    try {
      const a = await ipc.allowCallMute();
      setAccess(a);
      if (!a.allowed) await ipc.openPrivacySettings("accessibility");
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const needsAccess = on && access !== null && !access.allowed;

  return (
    <SettingRow
      htmlFor="follow-mute"
      title="Mute with the call app"
      hint={
        needsAccess ? (
          <>
            Needs permission to read the mute button in Teams, Zoom and other call apps. Turn on Wisp in System Settings →
            Privacy & Security → Accessibility.{" "}
            <Button size="sm" variant="primary" className="ml-1 mt-1" onClick={allow}>
              Allow
            </Button>
          </>
        ) : (
          "While you're muted in Teams, Zoom or another call app, your side is recorded as silence, so side conversations in the room stay private. Wisp reads only the mute button."
        )
      }
    >
      <Switch
        id="follow-mute"
        checked={on}
        onChange={(v) => {
          setOn(v);
          ipc.setSetting(FOLLOW_MUTE_KEY, v).catch((e) => toast(errorMessage(e)));
        }}
      />
    </SettingRow>
  );
}
