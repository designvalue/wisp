import {
  AudioLines,
  Bell,
  Check,
  ChevronRight,
  Clock,
  Info,
  Palette,
  Power,
  Scale,
} from "lucide-react";
import { useEffect, useState } from "react";
import { Keys, MoreOptions, Section, Segmented, SettingRow, ShortcutKeys, Switch } from "../../components/ui";
import { formatBytes } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp, type Theme } from "../../stores/app";
import type { EncryptionStatus, Settings, SystemInfo } from "../../types";
import { AudioSetup } from "../audio/AudioSetup";
import { RELEASES } from "../releases/ReleaseNotes";
import { ProfileForm } from "../profile/ProfileForm";
import { UpdateSettings } from "../updates/UpdateSettings";
import { AiSettings } from "./AiSettings";
import { CloudSettings } from "./CloudSettings";
import { CalendarSettings } from "../calendar/CalendarSettings";
import { SignInSetting } from "../signin/SignInSetting";
import { DataLocationSettings } from "./DataLocationSettings";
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
  const { theme, setTheme, toast, navigate } = useApp();
  const section = useSettingsSection();
  const [retention, setRetention] = useState<number | null>(null);
  const [keepAudio, setKeepAudio] = useState(true);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  const [settings, setSettings] = useState<Settings>({});
  const [launchAtLogin, setLaunchAtLogin] = useState<boolean | null>(null);
  const [notifications, setNotifications] = useState(true);
  const [encryption, setEncryption] = useState<EncryptionStatus | null>(null);

  useEffect(() => {
    ipc.encryptionStatus().then(setEncryption).catch(() => setEncryption(null));
  }, []);

  useEffect(() => {
    Promise.all([ipc.getSettings(), ipc.systemInfo()])
      .then(([s, sys]) => {
        setRetention((s["audio.retentionDays"] as number | undefined) ?? null);
        setKeepAudio((s["audio.keepAfterTranscript"] as boolean | undefined) ?? true);
        setNotifications((s["notifications.enabled"] as boolean | undefined) ?? true);
        setSystem(sys);
        setSettings(s);
      })
      .catch((e) => toast(errorMessage(e)));
    ipc.getLaunchAtLogin().then(setLaunchAtLogin).catch(() => setLaunchAtLogin(null));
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

  const changeLaunch = async (v: boolean) => {
    try {
      setLaunchAtLogin(await ipc.setLaunchAtLogin(v));
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const title = SETTINGS_NAV.flatMap((g) => g.items).find((i) => i.id === section)?.label ?? "Settings";

  return (
    <div className="mx-auto max-w-[720px] px-10 pb-16 pt-8">
      <h1 className="font-display text-[32px] leading-tight tracking-tight">{title}</h1>
      <div className="mt-8 space-y-10">
        {section === "general" && (
          <>
            <Section title="General">
              <SettingRow
                htmlFor="launch-login"
                icon={<Power size={17} />}
                title="Open Wisp when you log in"
                hint="Waits quietly in the menu bar, ready to record."
              >
                <Switch id="launch-login" checked={!!launchAtLogin} disabled={launchAtLogin === null} onChange={changeLaunch} />
              </SettingRow>
              <SettingRow
                htmlFor="notifications"
                icon={<Bell size={17} />}
                title="Notifications"
                hint="For example when a recording is saved or notes are ready. Never shows what was said."
              >
                <Switch
                  id="notifications"
                  checked={notifications}
                  onChange={(v) => {
                    setNotifications(v);
                    save("notifications.enabled", v);
                  }}
                />
              </SettingRow>
            </Section>

            <Section title="Appearance">
              <SettingRow icon={<Palette size={17} />} title="Theme">
                <Segmented<Theme>
                  label="Theme"
                  value={theme}
                  onChange={setTheme}
                  options={[
                    { label: "System", value: "system" },
                    { label: "Light", value: "light" },
                    { label: "Dark", value: "dark" },
                  ]}
                />
              </SettingRow>
            </Section>

            <Section title="Shortcuts">
              <table className="w-full text-[13.5px]">
                <tbody className="[&>tr+tr]:border-t [&>tr+tr]:border-dashed [&>tr+tr]:border-line">
                  <tr>
                    <td className="py-2.5 pr-4">Start or stop recording, from anywhere</td>
                    <td className="py-2.5 text-right">
                      <ShortcutKeys />
                    </td>
                  </tr>
                  {SHORTCUTS.slice(0, 2).map(({ keys, what }) => (
                    <tr key={what}>
                      <td className="py-2.5 pr-4">{what}</td>
                      <td className="py-2.5 text-right">
                        {keys.length ? <Keys keys={keys} /> : <span className="text-[12.5px] text-ink-3">Double-click</span>}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <div className="border-t border-dashed border-line py-3">
                <MoreOptions label="All shortcuts">
                  <table className="-mt-6 w-full text-[13.5px]">
                    <tbody className="[&>tr+tr]:border-t [&>tr+tr]:border-dashed [&>tr+tr]:border-line">
                      {SHORTCUTS.slice(2).map(({ keys, what }) => (
                        <tr key={what}>
                          <td className="py-2.5 pr-4">{what}</td>
                          <td className="py-2.5 text-right">
                            {keys.length ? <Keys keys={keys} /> : <span className="text-[12.5px] text-ink-3">Double-click</span>}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </MoreOptions>
              </div>
            </Section>
          </>
        )}

        {section === "profile" && (
          <Section title="Your profile" description="Who you are in your meetings. Kept only on this computer.">
            <div className="py-4">
              <ProfileForm onSaved={() => toast("Profile saved", "info")} />
            </div>
          </Section>
        )}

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

        {section === "storage" && (
          <>
            <Section
              plain
              title="Data folder"
              description="Where Wisp keeps your meetings. The default suits most people; choose another folder to use a bigger or external drive."
            >
              <DataLocationSettings />
            </Section>
            {system && (
              <MoreOptions label="About this computer">
              <Section title="This computer" description="Used to recommend downloads that run well here.">
                <dl className="grid grid-cols-[140px_1fr] gap-y-2 py-4 text-[13px]">
                  <dt className="text-ink-3">System</dt>
                  <dd>
                    {system.os} {system.osVersion} ({system.arch})
                  </dd>
                  <dt className="text-ink-3">Processor</dt>
                  <dd>
                    {system.cpu} · {system.cpuCores} cores
                  </dd>
                  <dt className="text-ink-3">Memory</dt>
                  <dd>{formatBytes(system.totalMemoryBytes)}</dd>
                  <dt className="text-ink-3">Free disk</dt>
                  <dd>{system.freeDiskBytes != null ? formatBytes(system.freeDiskBytes) : "Unknown"}</dd>
                  <dt className="text-ink-3">Data folder</dt>
                  <dd className="break-all font-mono text-[12px]">{system.dataDir}</dd>
                </dl>
              </Section>
              </MoreOptions>
            )}
          </>
        )}

        {section === "about" && (
          <>
            <Section title="Version">
              <button onClick={() => navigate({ name: "releases" })} className="setting-row flex w-full items-center gap-4 py-3.5 text-left">
                <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">
                  <Info size={17} />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block text-[14px]">Wisp {system?.appVersion ?? "…"}</span>
                  <span className="block text-[12.5px] text-ink-3">
                    Release notes{RELEASES[0] ? `, latest ${RELEASES[0].version}` : ""}
                  </span>
                </span>
                <ChevronRight size={16} className="text-ink-3" />
              </button>
              <UpdateSettings />
            </Section>
            <MoreOptions label="Credits and licenses">
            <Section title="Credits">
              <p className="py-4 text-[12.5px] leading-relaxed text-ink-3">
                Wisp Speech is built on OpenAI Whisper model weights and the whisper.cpp engine, both under the MIT license.
                Copyright (c) 2022 OpenAI; Copyright (c) 2023–2024 The ggml authors. Voice detection uses the Silero VAD model
                (MIT). Speaker labels use sherpa-onnx (Apache-2.0), pyannote segmentation 3.0 (MIT, Copyright (c) 2022 CNRS)
                and the 3D-Speaker CAM++ model (Apache-2.0). Wisp AI runs Qwen3 models by the Qwen team, Alibaba Cloud
                (Apache-2.0), with the llama.cpp engine (MIT, Copyright (c) 2023–2024 The ggml authors). Wisp Search uses
                Qwen3-Embedding-0.6B by the Qwen team, Alibaba Cloud (Apache-2.0), and stores vectors with sqlite-vec by Alex
                Garcia (MIT/Apache-2.0) in SQLite (public domain). Your data is encrypted with SQLCipher (BSD-3-Clause, Copyright
                (c) Zetetic LLC).
              </p>
              <button onClick={() => navigate({ name: "licenses" })} className="setting-row flex w-full items-center gap-4 py-3.5 text-left text-[14px]">
                <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">
                  <Scale size={17} />
                </span>
                <span className="flex-1">Open-source licenses</span>
                <ChevronRight size={16} className="text-ink-3" />
              </button>
            </Section>
            </MoreOptions>
          </>
        )}
      </div>
    </div>
  );
}

const MAC = /Mac/.test(navigator.platform);
const MOD = MAC ? "⌘" : "Ctrl";
const RETURN = MAC ? "↩" : "Enter";
const SHIFT = MAC ? "⇧" : "Shift";

/** Every keyboard shortcut in Wisp besides the recording one (which can be unavailable). */
const SHORTCUTS: { keys: string[]; what: string }[] = [
  { keys: [MOD, "K"], what: "Search your meetings" },
  { keys: [MOD, ","], what: "Open Settings" },
  { keys: ["esc"], what: "Close a dialog or menu" },
  { keys: [RETURN], what: "Ask Wisp AI your question" },
  { keys: [SHIFT, RETURN], what: "New line in a question" },
  { keys: [RETURN], what: "Save a transcript line you’re editing" },
  { keys: ["esc"], what: "Stop editing a transcript line" },
  { keys: ["←", "→"], what: "Resize the sidebar (click the divider first)" },
  { keys: ["Home", "End"], what: "Narrowest or widest sidebar" },
  { keys: [], what: "Default sidebar width (on the divider)" },
];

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
