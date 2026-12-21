import { AudioLines } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Section, SettingRow, StatusStrip, Switch } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { CallMuteAccess, Settings } from "../../types";
import { useModels } from "./useModels";

/** Live transcription defaults on where there is memory to spare (mirrors transcription.rs). */
export const liveDefault = (totalMemoryBytes: number | null) => (totalMemoryBytes ?? 0) >= 15 * 1024 ** 3;

/**
 * Settings → Transcripts (FR-07): how transcripts are made. The speech
 * models themselves are on the AI Models page.
 */
export function TranscriptionSettings({ settings, totalMemory }: { settings: Settings; totalMemory: number | null }) {
  const { toast, navigate } = useApp();
  const ctl = useModels(null);
  const [language, setLanguage] = useState("auto");
  const [auto, setAuto] = useState(true);
  const [live, setLive] = useState(false);
  const [speakers, setSpeakers] = useState(true);
  const [callNames, setCallNames] = useState(true);
  const [access, setAccess] = useState<CallMuteAccess | null>(null);

  useEffect(() => {
    const check = () => ipc.callMuteAccess().then(setAccess).catch(() => {});
    check();
    // Picks up the permission after it's given in System Settings.
    window.addEventListener("focus", check);
    return () => window.removeEventListener("focus", check);
  }, []);
  const allow = async () => {
    try {
      const a = await ipc.allowCallMute();
      setAccess(a);
      if (!a.allowed) await ipc.openPrivacySettings("accessibility");
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  useEffect(() => {
    setLanguage((settings["transcription.language"] as string) ?? "auto");
    setAuto((settings["transcription.auto"] as boolean | undefined) ?? true);
    setLive((settings["transcription.live"] as boolean | undefined) ?? liveDefault(totalMemory));
    setSpeakers((settings["transcription.speakers"] as boolean | undefined) ?? true);
    setCallNames((settings["transcripts.callNames"] as boolean | undefined) ?? true);
  }, [settings, totalMemory]);

  const save = (key: string, value: unknown) => ipc.setSetting(key, value).catch((e) => toast(errorMessage(e)));
  const installed = ctl.speech.filter((m) => m.state.state === "installed");
  const inUse = installed.find((m) => m.selected) ?? installed[0] ?? null;
  const addonsReady = ctl.addons.length > 0 && ctl.addons.every((m) => m.state.state === "installed");
  const models = () => navigate({ name: "settings", section: "models" });

  return (
    <>
      <p className="-mt-4 max-w-xl text-[14px] leading-relaxed text-ink-2">Wisp Speech writes down what was said, on this computer.</p>

      <StatusStrip
        icon={<AudioLines size={19} />}
        tone={inUse ? "ok" : "neutral"}
        title={inUse ? inUse.name : "No speech model yet"}
        action={
          <Button size="sm" variant={inUse ? "secondary" : "primary"} onClick={models}>
            {inUse ? "Change model" : "Get Wisp Speech"}
          </Button>
        }
      >
        {inUse
          ? addonsReady && speakers
            ? "Ready. Speakers are told apart."
            : "Ready. Speakers aren’t told apart yet."
          : "Download it once in AI Models to get transcripts."}
      </StatusStrip>

      <Section title="Transcribing">
        <SettingRow htmlFor="tx-auto" title="Transcribe automatically" hint="As soon as a recording stops. Otherwise use Transcribe on a meeting.">
          <Switch
            id="tx-auto"
            checked={auto}
            onChange={(v) => {
              setAuto(v);
              save("transcription.auto", v);
            }}
          />
        </SettingRow>
        <SettingRow htmlFor="tx-language" title="Spoken language" hint="Automatic works for most meetings, even mixed languages.">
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
      </Section>

      <Section title="In the transcript">
        <SettingRow
          htmlFor="tx-speakers"
          title="Show who said what"
          hint={
            addonsReady ? (
              "Tells voices apart as Speaker 1, Speaker 2… You can name them."
            ) : (
              <>
                Needs voice detection & speaker labels.{" "}
                <button className="text-ink-2 underline underline-offset-2 hover:text-ink" onClick={models}>
                  Get it in AI Models
                </button>
              </>
            )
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
        {access?.supported && (
          <SettingRow
            htmlFor="tx-call-names"
            title="Names from the call app"
            hint={
              callNames && !access.allowed ? (
                <>
                  Needs permission to read who Teams, Zoom or another call app shows in the call. Turn on Wisp in System
                  Settings → Privacy & Security → Accessibility.{" "}
                  <Button size="sm" variant="primary" className="ml-1 mt-1" onClick={allow}>
                    Allow
                  </Button>
                </>
              ) : (
                "Names the people on the call from who the call app showed talking. Wisp reads only names, not messages, and keeps them on this computer."
              )
            }
          >
            <Switch
              id="tx-call-names"
              checked={callNames}
              onChange={(v) => {
                setCallNames(v);
                save("transcripts.callNames", v);
              }}
            />
          </SettingRow>
        )}
        <SettingRow htmlFor="tx-live" title="Show it during the meeting" hint="A rough draft while you talk; the final one is made when you stop. Uses more battery.">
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
    </>
  );
}
