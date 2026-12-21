import { useEffect, useState } from "react";
import { MoreOptions, Section, SettingRow, Switch } from "../../components/ui";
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
    <div className="space-y-10">
      <Section title="Transcripts" description="Wisp writes down what was said, on this computer.">
        <SettingRow
          htmlFor="tx-auto"
          title="Transcribe automatically"
          hint="As soon as a recording stops. Otherwise use Transcribe on a meeting."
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
          htmlFor="tx-language"
          title="Spoken language"
          hint="Automatic works for most meetings, even mixed languages."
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
          htmlFor="tx-speakers"
          title="Show who said what"
          hint={
            addonsReady
              ? "Tells voices apart as Speaker 1, Speaker 2… You can name them."
              : "Needs a one-time download under More options."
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
      </Section>
      <MoreOptions open={ctl.speech.length > 0 && (installed.length === 0 || !addonsReady)}>
        <Section
          plain
          title="Speech recognition"
          description="Download once; it runs on this computer. Larger is more accurate but slower."
        >
          <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
            {ctl.speech.map((m) => (
              <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && installed.length === 0} />
            ))}
            <AddonRow ctl={ctl} />
          </ul>

        </Section>
        <Section title="While recording">
        <SettingRow
          htmlFor="tx-live"
          title="Show the transcript during the meeting"
          hint="A rough draft while you talk; the final transcript is made when you stop. Uses more battery."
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
        </Section>
      </MoreOptions>
    </div>
  );
}
