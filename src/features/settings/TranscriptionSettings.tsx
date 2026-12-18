import { useEffect, useState } from "react";
import { Section, SettingRow, Switch } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Settings } from "../../types";
import { AddonRow, ModelRow } from "./ModelRows";
import { useModels } from "./useModels";

/** Live transcription defaults on where there is memory to spare (mirrors transcription.rs). */
export const liveDefault = (totalMemoryBytes: number | null) => (totalMemoryBytes ?? 0) >= 15 * 1024 ** 3;

/**
 * Speech model manager (FR-07.05/07.17) and transcription preferences.
 * Downloads only start when the user clicks; each is verified by SHA-256.
 */
export function TranscriptionSettings({
  settings,
  freeDisk,
  totalMemory,
}: {
  settings: Settings;
  freeDisk: number | null;
  totalMemory: number | null;
}) {
  const toast = useApp((s) => s.toast);
  const ctl = useModels(freeDisk);
  const [language, setLanguage] = useState("auto");
  const [auto, setAuto] = useState(true);
  const [live, setLive] = useState(false);
  const [speakers, setSpeakers] = useState(true);

  useEffect(() => {
    setLanguage((settings["transcription.language"] as string) ?? "auto");
    setAuto((settings["transcription.auto"] as boolean | undefined) ?? true);
    setLive((settings["transcription.live"] as boolean | undefined) ?? liveDefault(totalMemory));
    setSpeakers((settings["transcription.speakers"] as boolean | undefined) ?? true);
  }, [settings, totalMemory]);

  const save = (key: string, value: unknown) => ipc.setSetting(key, value).catch((e) => toast(errorMessage(e)));
  const installed = ctl.speech.filter((m) => m.state.state === "installed");
  const addonsReady = ctl.addons.length > 0 && ctl.addons.every((m) => m.state.state === "installed");

  return (
    <Section
      plain
      title="Speech model"
      description="Wisp turns speech into text on this computer. Pick a model once; downloading it is the only time Wisp goes online, and only when you ask."
    >
      <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
        {ctl.speech.map((m) => (
          <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && installed.length === 0} />
        ))}
        <AddonRow ctl={ctl} />
      </ul>

      <div className="settings-card mt-4 rounded-2xl border border-line bg-panel px-5 py-2">
        <SettingRow
          htmlFor="tx-language"
          title="Spoken language"
          hint="Automatic works for mixed-language meetings. Pick one if detection guesses wrong."
        >
          <select
            id="tx-language"
            value={language}
            onChange={(e) => {
              setLanguage(e.target.value);
              save("transcription.language", e.target.value);
            }}
            className="h-9 rounded-lg border border-line bg-canvas px-2.5 text-sm"
          >
            {LANGUAGE_HINTS.map((l) => (
              <option key={l.code} value={l.code}>
                {l.label}
              </option>
            ))}
          </select>
        </SettingRow>
        <SettingRow
          htmlFor="tx-live"
          title="Live transcript while recording"
          hint="Shows a draft every few seconds during the meeting; a full, more accurate pass runs after you stop. Uses more memory and battery."
        >
          <Switch
            id="tx-live"
            checked={live}
            onChange={(v) => {
              setLive(v);
              save("transcription.live", v);
            }}
          />
        </SettingRow>
        <SettingRow
          htmlFor="tx-auto"
          title="Transcribe automatically"
          hint="Start as soon as a recording stops. Otherwise use the Transcribe button on a meeting."
        >
          <Switch
            id="tx-auto"
            checked={auto}
            onChange={(v) => {
              setAuto(v);
              save("transcription.auto", v);
            }}
          />
        </SettingRow>
        <SettingRow
          htmlFor="tx-speakers"
          title="Label speakers"
          hint={
            addonsReady
              ? "Tell voices apart as Speaker 1, Speaker 2… Labels are estimates; you can fix and name them."
              : "Needs the voice detection & speaker labels download above."
          }
        >
          <Switch
            id="tx-speakers"
            checked={speakers && addonsReady}
            disabled={!addonsReady}
            onChange={(v) => {
              setSpeakers(v);
              save("transcription.speakers", v);
            }}
          />
        </SettingRow>
      </div>
    </Section>
  );
}
