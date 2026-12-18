import { ChevronRight } from "lucide-react";
import { useEffect, useState } from "react";
import { Section, Segmented, SettingRow, ShortcutKeys, Switch } from "../../components/ui";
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
  const section = useApp((s) => (s.route.name === "settings" ? s.route.section : undefined));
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

  // Opened from "Choose an AI model" or "Set up sign-in": scroll to that section once it renders.
  useEffect(() => {
    if (!section || !system) return;
    requestAnimationFrame(() => document.getElementById(`settings-${section}`)?.scrollIntoView({ block: "start" }));
  }, [section, system]);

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

  return (
    <div className="mx-auto max-w-2xl px-8 py-10">
      <h1 className="font-display text-[30px] leading-tight tracking-tight">Settings</h1>

      <Section title="Profile" description="Who you are in your meetings. Kept only on this computer.">
        <div className="mt-4 max-w-md">
          <ProfileForm onSaved={() => toast("Profile saved", "info")} />
        </div>
      </Section>

      <Section
        title="Audio"
        description="Wisp records only while you are recording a meeting. Audio is written to this device and nowhere else."
      >
        <AudioSetup />
      </Section>

      <CalendarSettings />

      <DetectionSettings settings={settings} />

      <TranscriptionSettings
        settings={settings}
        freeDisk={system?.freeDiskBytes ?? null}
        totalMemory={system?.totalMemoryBytes ?? null}
      />

      <AiSettings settings={settings} freeDisk={system?.freeDiskBytes ?? null} />
      <CloudSettings />

      <Section
        title="Audio retention"
        description="How long to keep recordings. Notes, actions and meeting history are kept either way. Deleted audio cannot be played or downloaded."
      >
        <Segmented label="Audio retention" value={retention} options={RETENTION} onChange={chooseRetention} />
        <div className="mt-3">
          <SettingRow
            htmlFor="keep-audio"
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
        </div>
      </Section>

      <Section title="General">
        <div className="divide-y divide-line">
          <SettingRow
            htmlFor="launch-login"
            title="Open Wisp when you log in"
            hint="Starts quietly in the menu bar, ready to record. It records a call on its own only if you choose that under Meeting detection."
          >
            <Switch
              id="launch-login"
              checked={!!launchAtLogin}
              disabled={launchAtLogin === null}
              onChange={changeLaunch}
            />
          </SettingRow>
          <SettingRow
            htmlFor="notifications"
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
        </div>
      </Section>

      <Section title="Appearance">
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
      </Section>

      <Section title="About Wisp">
        <button
          onClick={() => navigate({ name: "releases" })}
          className="flex w-full items-center justify-between rounded-xl border border-line px-4 py-3 text-left hover:bg-panel"
        >
          <div>
            <div className="text-[14px] font-medium">Version {system?.appVersion ?? "…"}</div>
            <div className="text-[12.5px] text-ink-2">
              Release notes{RELEASES[0] ? ` · latest ${RELEASES[0].version}` : ""}
            </div>
          </div>
          <ChevronRight size={16} className="text-ink-3" />
        </button>
        <UpdateSettings />
        <p className="mt-3 text-[12px] leading-relaxed text-ink-3">
          Wisp Speech is built on OpenAI Whisper model weights and the whisper.cpp engine, both under the MIT license.
          Copyright (c) 2022 OpenAI; Copyright (c) 2023–2024 The ggml authors. Voice detection uses the Silero VAD model
          (MIT). Speaker labels use sherpa-onnx (Apache-2.0), pyannote segmentation 3.0 (MIT, Copyright (c) 2022 CNRS)
          and the 3D-Speaker CAM++ model (Apache-2.0). Wisp AI runs Qwen3 models by the Qwen team, Alibaba Cloud
          (Apache-2.0), with the llama.cpp engine (MIT, Copyright (c) 2023–2024 The ggml authors). Wisp Search uses
          Qwen3-Embedding-0.6B by the Qwen team, Alibaba Cloud (Apache-2.0), and stores vectors with sqlite-vec by Alex
          Garcia (MIT/Apache-2.0) in SQLite (public domain). Your data is encrypted with SQLCipher (BSD-3-Clause, Copyright
          (c) Zetetic LLC).
        </p>
        <button
          onClick={() => navigate({ name: "licenses" })}
          className="mt-3 flex w-full items-center justify-between rounded-xl border border-line px-4 py-3 text-left text-[13.5px] hover:bg-panel"
        >
          Open-source licenses
          <ChevronRight size={16} className="text-ink-3" />
        </button>
      </Section>

      <Section title="Shortcuts">
        <div className="flex items-center justify-between text-[13.5px]">
          <span>Start or stop recording from anywhere</span>
          <ShortcutKeys />
        </div>
      </Section>

      <Section
        id="settings-privacy"
        title="Privacy"
        description="Wisp has no account, no telemetry and no cloud processing. Wisp goes online only for model downloads you start, cloud AI you set up, and the daily update check (which you can turn off under About Wisp)."
      >
        <SignInSetting />
        {encryption && <EncryptionNote status={encryption} />}
        <ul className="space-y-1.5 text-[13px] text-ink-2">
          <li>• Recording, transcription, speaker labels, summaries, translation, storage and notes: on this device only</li>
          <li>• Spoken words are treated as data: nothing said in a meeting can make Wisp take an action</li>
          <li>• Meeting detection only checks which app is using the microphone; it never joins or reads the call</li>
          <li>• Exports (PDF, Word, Excel, ZIP and more) are made on this device and saved only where you choose</li>
          <li>• Models come from a pinned source and are checked against a known SHA-256 before use</li>
          <li>• Closing the window keeps Wisp in the menu bar; the tray always shows when it is recording</li>
          <li>• Bot-free is not undisclosed: tell participants when you record and follow local law and your organization’s policy</li>
        </ul>
      </Section>

      <Section
        title="Storage"
        description="Where Wisp keeps your meetings, recordings and models. The default is fine for most people; pick another folder to use a bigger disk or an external drive."
      >
        <DataLocationSettings />
      </Section>

      {system && (
        <Section title="This computer" description="Used to recommend speech and AI models that run well here.">
          <dl className="grid grid-cols-[140px_1fr] gap-y-1.5 text-[13px]">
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
    </div>
  );
}

function EncryptionNote({ status }: { status: EncryptionStatus }) {
  const where = status.keyStore === "keychain" ? "your system keychain" : "a private file in Wisp’s data folder (this computer has no keychain)";
  const allAudio = status.recordingsPlain === 0;
  return (
    <div className="mb-3 rounded-xl border border-line bg-sunken px-4 py-3 text-[13px]">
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
