import { AudioLines, Check, Clock } from "lucide-react";
import { useEffect, useState } from "react";
import { MoreOptions, Section, Segmented, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { EncryptionStatus, Settings, SystemInfo } from "../../types";
import { AudioSetup } from "../audio/AudioSetup";
import { UpdatesPage } from "../updates/UpdatesPage";
import { AboutPage } from "./AboutPage";
import { GeneralSettings } from "./GeneralSettings";
import { StoragePage } from "./StoragePage";
import { AiSettings } from "./AiSettings";
import { CloudSettings } from "./CloudSettings";
import { CalendarSettings } from "../calendar/CalendarSettings";
import { SignInSetting } from "../signin/SignInSetting";
import { SETTINGS_NAV, useSettingsSection } from "./SettingsLayout";
import { DetectionSettings } from "./DetectionSettings";
import { TranscriptionSettings } from "./TranscriptionSettings";
import { VoiceSettings } from "./VoiceSettings";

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
  const [encryption, setEncryption] = useState<EncryptionStatus | null>(null);

  useEffect(() => {
    ipc.encryptionStatus().then(setEncryption).catch(() => setEncryption(null));
  }, []);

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
            <Section
              plain
              title="Audio"
              description="Wisp records only when you record a meeting, and keeps the audio on this computer."
            >
              <AudioSetup />
            </Section>
            <DetectionSettings settings={settings} />
            <Section
              title="Keeping recordings"
              description="Notes and transcripts are always kept. Deleted audio can't be played again."
            >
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

        {section === "privacy" && (
          <>
            <Section title="Your meetings stay on this computer">
              <ul className="space-y-2 py-3 text-[13px] leading-snug text-ink-2">
                {PRIVACY_POINTS.map((t) => (
                  <li key={t} className="flex gap-2.5">
                    <Check size={14} className="mt-0.5 shrink-0 text-accent" />
                    <span>{t}</span>
                  </li>
                ))}
              </ul>
            </Section>
            <Section title="Lock Wisp">
              <SignInSetting />
            </Section>
            <VoiceSettings />
            {encryption && (
              <MoreOptions label="Encryption and recovery key">
                <Section title="Encryption">
                  <EncryptionNote status={encryption} />
                </Section>
              </MoreOptions>
            )}
          </>
        )}

        {section === "storage" && <StoragePage />}

        {section === "updates" && <UpdatesPage />}

        {section === "about" && <AboutPage />}
      </div>
    </div>
  );
}

const PRIVACY_POINTS = [
  "Recordings, transcripts and notes are made and kept on this computer, encrypted",
  "No account, no tracking. Wisp goes online only for downloads you start, Online AI you turn on, and update checks",
  "Wisp never joins your calls; it only notices when a call app uses the microphone",
  "Tell people when you record, and follow local law and your organization’s rules",
];

function EncryptionNote({ status }: { status: EncryptionStatus }) {
  const where = status.keyStore === "keychain" ? "your system keychain" : "a private file in Wisp’s data folder (this computer has no keychain)";
  const allAudio = status.recordingsPlain === 0;
  return (
    <div className="py-4 text-[13px]">
      <p className="font-medium text-ink">
        {status.database && allAudio ? "Encrypted on this device" : "Encrypting your data…"}
      </p>
      <p className="mt-1 text-ink-2">
        Meetings, transcripts, notes, summaries, memory and search are kept in an encrypted database
        {status.recordingsSealed + status.recordingsPlain > 0 ? ", and recordings are encrypted files" : ""}. The key is kept in {where}.
        {!allAudio && ` ${status.recordingsPlain} earlier recording${status.recordingsPlain === 1 ? " is" : "s are"} still being encrypted.`}
      </p>
      <p className="mt-1 text-ink-3">Exports are ordinary files, not encrypted: keep them somewhere safe.</p>
      <RecoveryKey />
    </div>
  );
}

/**
 * The recovery key unlocks Wisp if the keychain is ever lost or reset.
 * Shown only on request, with a warning.
 */
function RecoveryKey() {
  const toast = useApp((s) => s.toast);
  const [key, setKey] = useState<string | null>(null);
  if (!key) {
    return (
      <div className="mt-3 border-t border-line pt-3">
        <p className="text-ink-2">
          If this computer’s keychain is ever reset, your meetings can only be opened with the recovery key. Save it
          somewhere safe, away from this computer — anyone with it and your files can read your meetings.
        </p>
        <button
          onClick={() => ipc.recoveryKey().then(setKey).catch((e) => toast(errorMessage(e)))}
          className="mt-2 rounded-lg border border-line px-3 py-1.5 text-[13px] hover:bg-panel"
        >
          Show recovery key
        </button>
      </div>
    );
  }
  return (
    <div className="mt-3 border-t border-line pt-3">
      <p className="text-ink-2">Your recovery key. Write it down or save it in a password manager.</p>
      <code className="mt-2 block select-all break-all rounded-lg bg-panel px-3 py-2 font-mono text-[12.5px] text-ink">{key}</code>
      <div className="mt-2 flex gap-2">
        <button
          onClick={() => navigator.clipboard.writeText(key).then(() => toast("Recovery key copied", "info"))}
          className="rounded-lg border border-line px-3 py-1.5 text-[13px] hover:bg-panel"
        >
          Copy
        </button>
        <button onClick={() => setKey(null)} className="rounded-lg border border-line px-3 py-1.5 text-[13px] hover:bg-panel">
          Hide
        </button>
      </div>
    </div>
  );
}
