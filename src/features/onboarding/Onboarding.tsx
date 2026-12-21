import clsx from "clsx";
import { ArrowLeft, ArrowRight, Check, Cpu, HardDrive, Lock, MemoryStick, Mic, ShieldCheck, Sparkles } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, Segmented, SettingRow, ShortcutKeys, Switch } from "../../components/ui";
import { formatBytes } from "../../lib/format";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AppLockStatus, SystemInfo } from "../../types";
import { AudioSetup } from "../audio/AudioSetup";
import { ProfileForm, skipProfile } from "../profile/ProfileForm";
import { AddonRow, ModelRow } from "../settings/ModelRows";
import { liveDefault } from "../settings/TranscriptionSettings";
import { useModels } from "../settings/useModels";

export const ONBOARDED_KEY = "app.onboarded";

const STEPS = ["Welcome", "You", "Sign-in", "This computer", "Audio", "Speech models", "Preferences"] as const;
const PROFILE_STEP = 1;
const SIGNIN_STEP = 2;

/** First-run setup (FR-02). Every step can be skipped and changed later in Settings. */
export function Onboarding() {
  const { toast, setOnboarded } = useApp();
  const [step, setStep] = useState(0);
  const [system, setSystem] = useState<SystemInfo | null>(null);
  // Sign-in step: ticked by default when this computer supports it.
  const [lock, setLock] = useState<AppLockStatus | null>(null);
  const [protect, setProtect] = useState(true);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    ipc.systemInfo().then(setSystem).catch((e) => toast(errorMessage(e)));
    ipc.appLockStatus().then(setLock).catch(() => setLock(null));
  }, [toast]);

  const next = async () => {
    if (step === SIGNIN_STEP && lock?.available && protect !== lock.enabled) {
      setBusy(true);
      try {
        setLock(await ipc.appLockSet(protect));
      } catch (e) {
        toast(`${errorMessage(e)} You can turn sign-in on later in Settings → General.`);
        setProtect(lock.enabled);
      } finally {
        setBusy(false);
      }
    }
    setStep(step + 1);
  };

  const finish = async () => {
    await ipc.stopAudioTest().catch(() => {});
    try {
      await ipc.setSetting(ONBOARDED_KEY, true);
    } catch (e) {
      toast(errorMessage(e));
    }
    setOnboarded(true);
  };

  const last = step === STEPS.length - 1;
  return (
    <div className="flex h-full flex-col bg-canvas">
      <div data-tauri-drag-region className="h-10 shrink-0" />
      <div className="min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-xl px-8 pb-10">
          <ol className="mb-8 flex items-center gap-2" aria-label="Setup steps">
            {STEPS.map((name, i) => (
              <li key={name} className="flex flex-1 flex-col gap-1.5" aria-current={i === step ? "step" : undefined}>
                <span className={clsx("h-1 rounded-full", i <= step ? "bg-accent" : "bg-line")} />
                <span className={clsx("text-[11px]", i === step ? "font-medium text-ink" : "text-ink-3")}>{name}</span>
              </li>
            ))}
          </ol>
          {step === 0 && <Welcome />}
          {step === PROFILE_STEP && <Profile onDone={() => setStep(step + 1)} />}
          {step === SIGNIN_STEP && <SignIn status={lock} protect={protect} onChange={setProtect} />}
          {step === 3 && <Computer system={system} />}
          {step === 4 && <Audio />}
          {step === 5 && <Models system={system} />}
          {step === 6 && <Preferences system={system} />}
        </div>
      </div>
      <div className="shrink-0 border-t border-line">
        <div className="mx-auto flex max-w-xl items-center justify-between px-8 py-4">
          <div>
            {step > 0 ? (
              <Button variant="ghost" onClick={() => setStep(step - 1)}>
                <ArrowLeft size={15} /> Back
              </Button>
            ) : (
              <Button variant="ghost" onClick={finish}>
                Skip setup
              </Button>
            )}
          </div>
          {/* The profile step has its own Continue and Skip. */}
          <Button variant="primary" className={clsx(step === PROFILE_STEP && "invisible")} disabled={busy} onClick={() => (last ? finish() : next())}>
            {last ? (
              <>
                <Check size={15} /> Start using Wisp
              </>
            ) : (
              <>
                Continue <ArrowRight size={15} />
              </>
            )}
          </Button>
        </div>
      </div>
    </div>
  );
}

function SignIn({ status, protect, onChange }: { status: AppLockStatus | null; protect: boolean; onChange: (v: boolean) => void }) {
  if (!status) return null;
  return (
    <>
      <Heading title="Keep your meetings private">
        Wisp can ask for {status.available ? status.method : "your computer’s password"} each time it opens, so someone using your
        computer can’t read your meetings. There’s no separate Wisp password to remember.
      </Heading>
      {status.available ? (
        <div className="rounded-xl border border-line px-4">
          <SettingRow title="Sign in when Wisp opens" hint="macOS asks for it when you continue. Recording still works from the menu bar while Wisp is locked.">
            <Switch checked={protect} label="Sign in when Wisp opens" onChange={onChange} />
          </SettingRow>
        </div>
      ) : (
        <p className="rounded-xl border border-line px-4 py-3 text-[13px] text-ink-2">
          Sign-in with the system password isn’t available on this computer yet. Your meetings are still encrypted.
        </p>
      )}
    </>
  );
}

function Heading({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="mb-6">
      <h1 className="text-2xl font-semibold tracking-tight">{title}</h1>
      {children && <p className="mt-2 text-[14px] leading-relaxed text-ink-2">{children}</p>}
    </div>
  );
}

function Point({ icon, title, children }: { icon: ReactNode; title: string; children: ReactNode }) {
  return (
    <li className="flex gap-3">
      <span className="mt-0.5 text-accent">{icon}</span>
      <div>
        <div className="text-[14px] font-medium">{title}</div>
        <div className="text-[13px] leading-relaxed text-ink-2">{children}</div>
      </div>
    </li>
  );
}

function Profile({ onDone }: { onDone: () => void }) {
  return (
    <>
      <Heading title="About you">
        Your name replaces “You” on your own lines and lets Wisp AI name you as the owner of your action items. Everything here is optional.
      </Heading>
      <ProfileForm
        autoFocus
        submitLabel="Continue"
        onSaved={onDone}
        extraActions={
          <Button variant="ghost" type="button" onClick={() => skipProfile().then((ok) => ok && onDone())}>
            Skip
          </Button>
        }
      />
    </>
  );
}

function Welcome() {
  return (
    <>
      <Heading title="Welcome to Wisp">
        Wisp records your meetings and turns them into searchable transcripts, right on this computer.
      </Heading>
      <ul className="space-y-4">
        <Point icon={<Mic size={17} />} title="No bot in your call">
          Wisp listens to your microphone and the sound of the call on this computer. Nobody new joins the meeting.
        </Point>
        <Point icon={<Lock size={17} />} title="Stays on this device">
          Recording, transcription and storage happen locally. No account, no telemetry, no cloud. Wisp only goes online
          to download a model when you ask it to.
        </Point>
        <Point icon={<ShieldCheck size={17} />} title="You are in control">
          Wisp records only when you say so: start it yourself, or choose Record when Wisp notices a call. The menu bar always shows when it is recording. Start or stop from
          anywhere with <ShortcutKeys />.
        </Point>
      </ul>
      <p className="mt-6 rounded-xl bg-sunken px-4 py-3 text-[12.5px] leading-relaxed text-ink-2">
        Bot-free doesn’t mean secret. Tell people when you record, and follow local law and your organization’s
        policy.
      </p>
    </>
  );
}

function Computer({ system }: { system: SystemInfo | null }) {
  if (!system) return <Heading title="Checking this computer…" />;
  const gb = system.totalMemoryBytes / 1024 ** 3;
  const fit =
    gb >= 30
      ? "plenty of room for the most accurate model and a live transcript while you record."
      : gb >= 15
        ? "room for the balanced model and a live transcript while you record."
        : "the fast model works well here. Transcripts are made after each meeting.";
  return (
    <>
      <Heading title="This computer">Wisp picks settings that run smoothly on your hardware, with {fit}</Heading>
      <dl className="divide-y divide-line rounded-xl border border-line text-[13.5px]">
        <Spec icon={<Cpu size={15} />} label="Processor" value={`${system.cpu} · ${system.cpuCores} cores`} />
        <Spec icon={<MemoryStick size={15} />} label="Memory" value={formatBytes(system.totalMemoryBytes)} />
        <Spec
          icon={<HardDrive size={15} />}
          label="Free disk"
          value={system.freeDiskBytes != null ? formatBytes(system.freeDiskBytes) : "Unknown"}
        />
      </dl>
      <p className="mt-4 text-[12.5px] leading-relaxed text-ink-3">
        An hour of meeting audio takes about 330 MB per channel. You can have Wisp delete audio after a while, or as soon
        as the transcript is ready.
      </p>
    </>
  );
}

function Spec({ icon, label, value }: { icon: ReactNode; label: string; value: string }) {
  return (
    <div className="flex items-center gap-3 px-4 py-3">
      <span className="text-ink-3">{icon}</span>
      <dt className="w-24 text-ink-2">{label}</dt>
      <dd className="min-w-0 flex-1 truncate">{value}</dd>
    </div>
  );
}

function Audio() {
  return (
    <>
      <Heading title="Check your audio">
        Test each source on its own. The first time, your computer asks whether Wisp may use the microphone and hear
        other apps — allow both for the best transcripts.
      </Heading>
      <AudioSetup />
    </>
  );
}

function Models({ system }: { system: SystemInfo | null }) {
  const ctl = useModels(system?.freeDiskBytes ?? null);
  const recommended = ctl.speech.find((m) => m.recommended);
  const others = ctl.speech.filter((m) => m !== recommended);
  const [showAll, setShowAll] = useState(false);
  const anyInstalled = ctl.speech.some((m) => m.state.state === "installed");
  const ai = ctl.llm.find((m) => m.recommended);
  return (
    <>
      <Heading title="Download a speech model">
        Wisp needs a speech model to make transcripts. This is a one-time download; everything after that works
        offline. You can keep going while it downloads.
      </Heading>
      <ul className="divide-y divide-line rounded-xl border border-line">
        {recommended && <ModelRow m={recommended} ctl={ctl} emphasize={!anyInstalled} />}
        <AddonRow ctl={ctl} />
        {showAll && others.map((m) => <ModelRow key={m.id} m={m} ctl={ctl} emphasize={false} />)}
      </ul>
      {!showAll && others.length > 0 && (
        <button onClick={() => setShowAll(true)} className="mt-3 text-[13px] text-accent hover:underline">
          Show other models
        </button>
      )}
      {ai && (
        <>
          <h3 className="mb-2 mt-6 text-[13px] font-semibold text-ink-2">Optional: summaries and action items</h3>
          <ul className="divide-y divide-line rounded-xl border border-line">
            <ModelRow m={ai} ctl={ctl} emphasize={false} />
          </ul>
          <p className="mt-1.5 text-[12px] text-ink-3">
            Wisp AI writes summaries, decisions and suggested actions from each transcript, on this computer. You can
            add it later in Settings → AI Models.
          </p>
        </>
      )}
      <p className="mt-4 text-[12.5px] leading-relaxed text-ink-3">
        Models come from a pinned source and are checked against a known fingerprint before Wisp uses them. You can
        download or remove models any time in Settings.
      </p>
    </>
  );
}

function Preferences({ system }: { system: SystemInfo | null }) {
  const toast = useApp((s) => s.toast);
  const [auto, setAuto] = useState(true);
  const [live, setLive] = useState(liveDefault(system?.totalMemoryBytes ?? null));
  const [retention, setRetention] = useState<number | null>(null);
  const [keepAudio, setKeepAudio] = useState(true);
  const [launch, setLaunch] = useState<boolean | null>(null);

  useEffect(() => {
    ipc
      .getSettings()
      .then((s) => {
        setAuto((s["transcription.auto"] as boolean | undefined) ?? true);
        setLive((s["transcription.live"] as boolean | undefined) ?? liveDefault(system?.totalMemoryBytes ?? null));
        setRetention((s["audio.retentionDays"] as number | undefined) ?? null);
        setKeepAudio((s["audio.keepAfterTranscript"] as boolean | undefined) ?? true);
      })
      .catch(() => {});
    ipc.getLaunchAtLogin().then(setLaunch).catch(() => setLaunch(null));
  }, [system]);

  const save = (key: string, value: unknown) => ipc.setSetting(key, value).catch((e) => toast(errorMessage(e)));

  return (
    <>
      <Heading title="A few preferences">Sensible defaults are already set. Change anything later in Settings.</Heading>
      <div className="divide-y divide-line rounded-xl border border-line px-4">
        <SettingRow title="Transcribe automatically" hint="As soon as a recording stops.">
          <Switch
            checked={auto}
            label="Transcribe automatically"
            onChange={(v) => {
              setAuto(v);
              save("transcription.auto", v);
            }}
          />
        </SettingRow>
        <SettingRow title="Live transcript while recording" hint="A draft during the meeting; uses more memory.">
          <Switch
            checked={live}
            label="Live transcript while recording"
            onChange={(v) => {
              setLive(v);
              save("transcription.live", v);
            }}
          />
        </SettingRow>
        <SettingRow title="Keep audio after the transcript is ready" hint="Off deletes each recording once it’s transcribed.">
          <Switch
            checked={keepAudio}
            label="Keep audio after the transcript is ready"
            onChange={(v) => {
              setKeepAudio(v);
              save("audio.keepAfterTranscript", v);
            }}
          />
        </SettingRow>
        <div className="py-3">
          <div className="mb-2 text-[13.5px]">Delete audio older than</div>
          <Segmented
            label="Audio retention"
            value={retention}
            onChange={(v) => {
              setRetention(v);
              save("audio.retentionDays", v);
            }}
            options={[
              { label: "Never", value: null },
              { label: "90 days", value: 90 },
              { label: "30 days", value: 30 },
              { label: "7 days", value: 7 },
            ]}
          />
        </div>
        <SettingRow title="Open Wisp when you log in" hint="Waits quietly in the menu bar. Never records on its own.">
          <Switch
            checked={!!launch}
            disabled={launch === null}
            label="Open Wisp when you log in"
            onChange={async (v) => {
              try {
                setLaunch(await ipc.setLaunchAtLogin(v));
              } catch (e) {
                toast(errorMessage(e));
              }
            }}
          />
        </SettingRow>
      </div>
      <p className="mt-5 flex items-center gap-2 text-[13px] text-ink-2">
        <Sparkles size={14} className="text-accent" /> Press <ShortcutKeys /> any time to start recording.
      </p>
    </>
  );
}
