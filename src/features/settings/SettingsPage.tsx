import { AudioLines, Clock } from "lucide-react";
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
import { CloudSettings } from "./CloudSettings";
import { CalendarSettings } from "../calendar/CalendarSettings";
import { SETTINGS_NAV, useSettingsSection } from "./SettingsLayout";
import { DetectionSettings } from "./DetectionSettings";
import { TranscriptionSettings } from "./TranscriptionSettings";
import { McpPage } from "./McpPage";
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
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [settings, setSettings] = useState<Settings>({});
  useEffect(() => {
    Promise.all([ipc.getSettings(), ipc.systemInfo()])
      .then(([s, sys]) => {
        setRetention((s["audio.retentionDays"] as number | undefined) ?? null);
        setKeepAudio((s["audio.keepAfterTranscript"] as boolean | undefined) ?? true);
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

        {section === "calendars" && <CalendarSettings />}

        {section === "recording" && (
          <>
            <DetectionSettings settings={settings}>
            <Section plain title="Audio" description="Wisp records only when you record a meeting, and keeps the audio on this computer.">
              <AudioSetup />
            </Section>
            <Section title="Keeping recordings" description="Notes and transcripts are always kept. Deleted audio can’t be played again.">
              <SettingRow icon={<Clock size={17} />} title="Keep recordings for">
                <Segmented label="Keep recordings for" value={retention} options={RETENTION} onChange={chooseRetention} />
              </SettingRow>
              <SettingRow
                htmlFor="keep-audio"
                icon={<AudioLines size={17} />}
                title="Keep audio after the transcript is made"
                hint="On: each meeting asks whether to keep its recording once the transcript is ready. Off: recordings are deleted then."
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
          </>
        )}

        {section === "transcription" && (
          <TranscriptionSettings
            settings={settings}
            freeDisk={system?.freeDiskBytes ?? null}
            totalMemory={system?.totalMemoryBytes ?? null}
          />
        )}

        {section === "ai" && <AiSettings settings={settings} freeDisk={system?.freeDiskBytes ?? null} />}

        {section === "cloud" && <CloudSettings />}

        {section === "mcp" && <McpPage />}

        {section === "privacy" && <PrivacyPage />}

        {section === "storage" && <StoragePage />}

        {section === "updates" && <UpdatesPage />}

        {section === "about" && <AboutPage />}
      </div>
    </div>
  );
}
