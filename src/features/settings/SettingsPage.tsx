import { AudioLines, Bell, Check, ChevronRight, Clock, Info, Keyboard, Palette, Power, Scale } from "lucide-react";
import { useEffect, useState } from "react";
import { Kbd, Section, Segmented, SettingRow, ShortcutKeys, Switch } from "../../components/ui";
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
                hint="Starts quietly in the menu bar, ready to record. It records a call on its own only if you choose that under Recording → Meeting detection."
              >
                <Switch id="launch-login" checked={!!launchAtLogin} disabled={launchAtLogin === null} onChange={changeLaunch} />
              </SettingRow>
              <SettingRow
                htmlFor="notifications"
                icon={<Bell size={17} />}
                title="Notifications"
                hint="When Wisp is in the background: recording started or saved, transcript ready, low disk space. Never includes what was said."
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
              <SettingRow icon={<Palette size={17} />} title="Theme" hint="Choose how Wisp looks.">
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
              <SettingRow icon={<Keyboard size={17} />} title="Start or stop recording" hint="Works from anywhere, even when Wisp is in the background.">
                <ShortcutKeys />
              </SettingRow>
              {SHORTCUTS.map((g) => (
                <div key={g.group} className="setting-row py-3.5">
                  <div className="pb-1.5 text-[12.5px] font-medium text-ink-3">{g.group}</div>
                  <dl className="space-y-1.5">
                    {g.keys.map(([keys, what]) => (
                      <div key={what} className="flex items-center justify-between gap-6 text-[13.5px]">
                        <dt className="text-ink-2">{what}</dt>
                        <dd className="flex shrink-0 gap-1">
                          {keys.map((k) => (
                            <Kbd key={k}>{k}</Kbd>
                          ))}
                        </dd>
                      </div>
                    ))}
                  </dl>
                </div>
              ))}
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
              description="Wisp records only while you are recording a meeting. Audio is written to this device and nowhere else."
            >
              <AudioSetup />
            </Section>
            <DetectionSettings settings={settings} />
            <Section
              title="Audio retention"
              description="How long to keep recordings. Notes, actions and meeting history are kept either way. Deleted audio cannot be played or downloaded."
            >
              <SettingRow icon={<Clock size={17} />} title="Keep recordings for">
                <Segmented label="Audio retention" value={retention} options={RETENTION} onChange={chooseRetention} />
              </SettingRow>
              <SettingRow
                htmlFor="keep-audio"
                icon={<AudioLines size={17} />}
                title="Keep audio after the transcript is ready"
                hint="Turn off to delete each recording as soon as its transcript is saved. You won’t be able to play it back or re-transcribe it."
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
            <Section title="Sign-in">
              <SignInSetting />
            </Section>
            {encryption && (
              <Section title="Encryption">
                <EncryptionNote status={encryption} />
              </Section>
            )}
            <Section
              title="How Wisp handles your data"
              description="Wisp has no account, no telemetry and no cloud processing. It goes online only for model downloads you start, cloud AI you set up, and the daily update check (which you can turn off under About Wisp)."
            >
              <ul className="space-y-2 py-3 text-[13px] leading-snug text-ink-2">
                {PRIVACY_POINTS.map((t) => (
                  <li key={t} className="flex gap-2.5">
                    <Check size={14} className="mt-0.5 shrink-0 text-accent" />
                    <span>{t}</span>
                  </li>
                ))}
              </ul>
            </Section>
          </>
        )}

        {section === "storage" && (
          <>
            <Section
              plain
              title="Data folder"
              description="Where Wisp keeps your meetings, recordings and models. The default is fine for most people; pick another folder to use a bigger disk or an external drive."
            >
              <DataLocationSettings />
            </Section>
            {system && (
              <Section title="This computer" description="Used to recommend speech and AI models that run well here.">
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
          </>
        )}
      </div>
    </div>
  );
}

const MOD = /Mac/.test(navigator.platform) ? "⌘" : "Ctrl+";

/** Every keyboard shortcut in Wisp besides the recording one (which can be unavailable). */
const SHORTCUTS: { group: string; keys: [string[], string][] }[] = [
  {
    group: "In Wisp",
    keys: [
      [[`${MOD}K`], "Search your meetings"],
      [[`${MOD},`], "Open Settings"],
      [["Esc"], "Close a dialog or menu"],
    ],
  },
  {
    group: "When typing",
    keys: [
      [["Return"], "Ask Wisp AI your question"],
      [["Shift", "Return"], "New line in a question"],
      [["Return"], "Save a transcript line you are editing"],
      [["Esc"], "Cancel editing a transcript line"],
    ],
  },
  {
    group: "Sidebar divider (click it first)",
    keys: [
      [["←", "→"], "Make the sidebar narrower or wider"],
      [["Home", "End"], "Narrowest or widest sidebar"],
      [["Double-click"], "Default width"],
    ],
  },
];

const PRIVACY_POINTS = [
  "Recording, transcription, speaker labels, summaries, translation, storage and notes stay on this device",
  "Spoken words are treated as data: nothing said in a meeting can make Wisp take an action",
  "Meeting detection only checks which app is using the microphone; it never joins or reads the call",
  "Exports (PDF, Word, Excel, ZIP and more) are made on this device and saved only where you choose",
  "Models come from a pinned source and are checked against a known SHA-256 before use",
  "Closing the window keeps Wisp in the menu bar; the tray always shows when it is recording",
  "Bot-free is not undisclosed: tell participants when you record and follow local law and your organization’s policy",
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
