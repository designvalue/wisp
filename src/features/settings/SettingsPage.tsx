import { FollowMuteRow } from "../audio/FollowMute";
import { useEffect, useState } from "react";
import { Section, Segmented, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Settings, SystemInfo } from "../../types";
import { AudioSetup } from "../audio/AudioSetup";
import { UpdatesPage } from "../updates/UpdatesPage";
import { AboutPage } from "./AboutPage";
import { GeneralSettings } from "./GeneralSettings";
import { StoragePage } from "./StoragePage";
import { AiSettings } from "./AiSettings";
import { ModelsPage } from "./ModelsPage";
import { SETTINGS_NAV, useSettingsSection } from "./SettingsLayout";
import { DetectionSettings } from "./DetectionSettings";
import { TranscriptionSettings } from "./TranscriptionSettings";
import { ToolsPage } from "./ToolsPage";
import { PrivacyPage } from "./PrivacyPage";

const RETENTION: { label: string; value: number | null }[] = [
  { label: "Forever", value: null },
  { label: "90 days", value: 90 },
  { label: "30 days", value: 30 },
  { label: "7 days", value: 7 },
];

export function SettingsPage() {
  const { toast } = useApp();
  const section = useSettingsSection();
  const [retention, setRetention] = useState<number | null>(null);
  const [keepAudio, setKeepAudio] = useState(true);
  const [reduceNoise, setReduceNoise] = useState(true);
  const [followMute, setFollowMute] = useState(true);
  const [widget, setWidget] = useState(true);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [settings, setSettings] = useState<Settings>({});
  useEffect(() => {
    Promise.all([ipc.getSettings(), ipc.systemInfo()])
      .then(([s, sys]) => {
        setRetention((s["audio.retentionDays"] as number | undefined) ?? null);
        setKeepAudio((s["audio.keepAfterTranscript"] as boolean | undefined) ?? true);
        setReduceNoise((s["audio.reduceNoise"] as boolean | undefined) ?? true);
        setFollowMute((s["audio.followCallMute"] as boolean | undefined) ?? true);
        setWidget((s["audio.floatingWidget"] as boolean | undefined) ?? true);
        setSystem(sys);
        setSettings(s);
      })
      .catch((e) => toast(errorMessage(e)));
  }, [toast]);

  // Each page starts at the top.
  useEffect(() => {
    document.getElementById("settings-scroll")?.scrollTo({ top: 0 });
  }, [section]);

  const save = (key: string, value: unknown) => ipc.setSetting(key, value).catch((e) => toast(errorMessage(e)));

  const chooseRetention = (days: number | null) => {
    setRetention(days);
    save("audio.retentionDays", days);
  };

  const title = SETTINGS_NAV.flatMap((g) => g.items).find((i) => i.id === section)?.label ?? "Settings";

  return (
    <div className="mx-auto max-w-[720px] px-10 pb-16 pt-2">
      {section !== "about" && <h1 className="font-display text-[32px] leading-tight tracking-tight">{title}</h1>}
      <div className={section === "about" ? "space-y-10" : "mt-8 space-y-10"}>
        {section === "general" && <GeneralSettings />}

        {section === "recording" && (
          <DetectionSettings settings={settings}>
            <Section plain title="Audio" description="Recorded only when you record a meeting, and kept on this computer.">
              <AudioSetup />
            </Section>
            <Section title="Your sound">
              <FollowMuteRow initial={followMute} />
              <SettingRow
                htmlFor="reduce-noise"
                title="Remove background noise"
                hint="When a recording stops, steady sounds like fans, air conditioning and traffic are lowered in your track. People talking nearby are voices, so they may still be heard."
              >
                <Switch
                  id="reduce-noise"
                  checked={reduceNoise}
                  onChange={(v) => {
                    setReduceNoise(v);
                    save("audio.reduceNoise", v);
                  }}
                />
              </SettingRow>
            </Section>
            <Section title="While recording">
              <SettingRow
                htmlFor="floating-widget"
                title="Show a floating recording widget"
                hint="When you minimise or close Wisp while it records, a small widget stays on screen with the sound levels. Click it to open Wisp, or drag it anywhere."
              >
                <Switch
                  id="floating-widget"
                  checked={widget}
                  onChange={(v) => {
                    setWidget(v);
                    save("audio.floatingWidget", v);
                  }}
                />
              </SettingRow>
            </Section>
            <Section title="Keeping recordings" description="Transcripts and notes are always kept. Deleted audio can’t be played again.">
              <SettingRow title="Keep recordings for">
                <Segmented label="Keep recordings for" value={retention} options={RETENTION} onChange={chooseRetention} />
              </SettingRow>
              <SettingRow
                htmlFor="keep-audio"
                title="Keep audio after the transcript is made"
                hint="On: each meeting asks whether to keep its recording. Off: it’s deleted once the transcript is ready."
              >
                <Switch
                  id="keep-audio"
                  checked={keepAudio}
                  onChange={(v) => {
                    setKeepAudio(v);
                    save("audio.keepAfterTranscript", v);
                  }}
                />
              </SettingRow>
            </Section>
          </DetectionSettings>
        )}

        {section === "transcription" && <TranscriptionSettings settings={settings} totalMemory={system?.totalMemoryBytes ?? null} />}

        {section === "ai" && <AiSettings settings={settings} />}

        {section === "models" && <ModelsPage freeDisk={system?.freeDiskBytes ?? null} />}

        {section === "tools" && <ToolsPage />}

        {section === "privacy" && <PrivacyPage />}

        {section === "storage" && <StoragePage />}

        {section === "updates" && <UpdatesPage />}

        {section === "about" && <AboutPage />}
      </div>
    </div>
  );
}
