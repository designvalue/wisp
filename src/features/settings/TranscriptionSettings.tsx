import { AudioLines, Download, Languages, Radio, Users, Zap } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, PageHero, Section, SettingRow, Switch } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Settings } from "../../types";
import { AddonRow, ModelRow } from "./ModelRows";
import { useModels } from "./useModels";

/** Live transcription defaults on where there is memory to spare (mirrors transcription.rs). */
export const liveDefault = (totalMemoryBytes: number | null) => (totalMemoryBytes ?? 0) >= 15 * 1024 ** 3;

/**
 * Settings → Transcripts: where things stand, how transcripts are made, and
 * the speech models (FR-07.05/07.17). Downloads only start when the user
 * clicks; each is verified by SHA-256.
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
  const inUse = installed.find((m) => m.selected) ?? installed[0] ?? null;
  const recommended = ctl.speech.find((m) => m.recommended) ?? ctl.speech[0] ?? null;
  const addonsReady = ctl.addons.length > 0 && ctl.addons.every((m) => m.state.state === "installed");
  const select = (id: string, value: string, onChange: (v: string) => void) => (
    <select id={id} value={value} onChange={(e) => onChange(e.target.value)} className="h-9 rounded-lg border border-line bg-canvas px-2.5 text-sm">
      {LANGUAGE_HINTS.map((l) => (
        <option key={l.code} value={l.code}>
          {l.label}
        </option>
      ))}
    </select>
  );

  return (
    <>
      <PageHero
        icon={<AudioLines size={26} />}
        tone={inUse ? "ok" : "accent"}
        title={inUse ? "Wisp Speech is ready" : "Download Wisp Speech to get transcripts"}
        action={
          !inUse && recommended ? (
            <Button variant="primary" onClick={() => ctl.download([recommended])}>
              <Download size={14} /> Download
            </Button>
          ) : undefined
        }
      >
        {inUse
          ? `Using ${inUse.name}, on this computer. ${addonsReady && speakers ? "Speakers are told apart." : "Speakers aren’t told apart yet."}`
          : "It writes down what was said, on this computer. A one-time download; nothing is sent anywhere."}
      </PageHero>

      <Section title="How transcripts are made">
        <SettingRow htmlFor="tx-auto" icon={<Zap size={17} />} title="Transcribe automatically" hint="As soon as a recording stops. Otherwise use Transcribe on a meeting.">
          <Switch
            id="tx-auto"
            checked={auto}
            onChange={(v) => {
              setAuto(v);
              save("transcription.auto", v);
            }}
          />
        </SettingRow>
        <SettingRow htmlFor="tx-language" icon={<Languages size={17} />} title="Spoken language" hint="Automatic works for most meetings, even mixed languages.">
          {select("tx-language", language, (v) => {
            setLanguage(v);
            save("transcription.language", v);
          })}
        </SettingRow>
        <SettingRow
          htmlFor="tx-speakers"
          icon={<Users size={17} />}
          title="Show who said what"
          hint={addonsReady ? "Tells voices apart as Speaker 1, Speaker 2… You can name them." : "Needs the speaker labels download below."}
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
        <SettingRow
          htmlFor="tx-live"
          icon={<Radio size={17} />}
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

      <Section plain title="Speech models" description="Download once; they run on this computer. Larger is more accurate but slower.">
        <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
          {ctl.speech.map((m) => (
            <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && installed.length === 0} />
          ))}
          <AddonRow ctl={ctl} />
        </ul>
      </Section>
    </>
  );
}
