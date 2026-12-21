import { AudioLines } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { Button, Section, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { RememberedVoice } from "../../types";

export const SETTING_RECOGNIZE_VOICES = "speakers.recognizeVoices";

/**
 * Settings → Privacy → Voices (ADR 0014): recognise people you named, and
 * the voices Wisp remembers. Voiceprints stay in the encrypted database.
 */
export function VoiceSettings() {
  const toast = useApp((s) => s.toast);
  const [on, setOn] = useState(true);
  const [voices, setVoices] = useState<RememberedVoice[]>([]);

  const load = useCallback(() => {
    ipc.getSettings().then((s) => setOn(s[SETTING_RECOGNIZE_VOICES] !== false));
    ipc.rememberedVoices().then(setVoices).catch(() => setVoices([]));
  }, []);
  useEffect(load, [load]);

  const toggle = async (v: boolean) => {
    setOn(v);
    try {
      await ipc.setSetting(SETTING_RECOGNIZE_VOICES, v);
    } catch (e) {
      setOn(!v);
      toast(errorMessage(e));
    }
  };

  const forget = async (voice: RememberedVoice | null) => {
    const ok = await ask(
      voice
        ? `Forget ${voice.name}’s voice? Wisp stops recognising them. Names already in your meetings stay.`
        : "Forget every voice Wisp remembers? Names already in your meetings stay.",
      { title: "Forget voices", okLabel: "Forget", kind: "warning" },
    );
    if (!ok) return;
    try {
      await ipc.forgetVoice(voice?.id ?? "");
      load();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  return (
    <Section
      title="Voices"
      description="When you name a speaker, Wisp keeps a voiceprint of them on this computer, encrypted with your meetings, and names them in later meetings. It never leaves this computer, and recognised names are marked so you can correct them."
    >
      <SettingRow
        icon={<AudioLines size={17} />}
        title="Recognise people you’ve named"
        hint="Off: Wisp neither remembers new voices nor names anyone by voice."
      >
        <Switch checked={on} onChange={toggle} label="Recognise people you’ve named" />
      </SettingRow>
      <SettingRow
        title={voices.length === 0 ? "No voices remembered yet" : `${voices.length} remembered ${voices.length === 1 ? "voice" : "voices"}`}
        hint={voices.length === 0 ? "Name a speaker in a meeting’s transcript (Speakers) to start." : undefined}
      >
        {voices.length > 1 && (
          <Button size="sm" variant="ghost" onClick={() => forget(null)}>
            Forget all
          </Button>
        )}
      </SettingRow>
      {voices.length > 0 && (
        <ul className="pb-2">
          {voices.map((v) => (
            <li key={v.id} className="flex items-center justify-between gap-3 py-1.5 pl-1 text-[13px]">
              <span className="min-w-0 truncate">
                {v.name}
                <span className="ml-2 text-[12px] text-ink-3">
                  named in {v.samples} {v.samples === 1 ? "meeting" : "meetings"}
                </span>
              </span>
              <Button size="sm" variant="ghost" onClick={() => forget(v)}>
                Forget
              </Button>
            </li>
          ))}
        </ul>
      )}
    </Section>
  );
}
