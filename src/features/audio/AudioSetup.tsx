import clsx from "clsx";
import { Headphones, Mic, Settings2, Square } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Button, LevelMeter, Switch } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AudioSource, InputDevice, SystemAudioSupport } from "../../types";

export const CAPTURE_SYSTEM_KEY = "audio.captureSystem";
export const INPUT_DEVICE_KEY = "audio.inputDeviceId";

const isMac = navigator.userAgent.includes("Mac");

/** A level counts as "hearing something" above roughly -45 dBFS. */
const HEARD = 0.006;

interface TestState {
  source: AudioSource;
  device: string;
  heard: boolean;
  /** Seconds since the test started, to decide when to show tips. */
  elapsed: number;
}

/**
 * Microphone and call-audio setup with separate live tests (FR-02.05/02.06)
 * and plain-language fixes for permission problems (FR-02.08). Used in
 * onboarding and in Settings.
 */
export function AudioSetup() {
  const { toast, recording } = useApp();
  const selfName = useApp((s) => s.profile?.name.trim()) || "You";
  const [devices, setDevices] = useState<InputDevice[]>([]);
  const [deviceId, setDeviceId] = useState<string | null>(null);
  const [captureSystem, setCaptureSystem] = useState(true);
  const [support, setSupport] = useState<SystemAudioSupport | null>(null);
  const [test, setTest] = useState<TestState | null>(null);
  const [level, setLevel] = useState(0);
  const [failure, setFailure] = useState<{ source: AudioSource; message: string } | null>(null);
  const started = useRef(0);

  useEffect(() => {
    Promise.all([ipc.listInputDevices(), ipc.getSettings(), ipc.systemAudioSupport()])
      .then(([d, s, sup]) => {
        setDevices(d);
        setDeviceId((s[INPUT_DEVICE_KEY] as string | undefined) ?? null);
        setCaptureSystem((s[CAPTURE_SYSTEM_KEY] as boolean | undefined) ?? true);
        setSupport(sup);
      })
      .catch((e) => toast(errorMessage(e)));
  }, [toast]);

  const testing = test !== null;
  useEffect(() => {
    if (!testing) return;
    const un = events.onAudioTestLevel((l) => {
      setLevel(l.rms);
      setTest((t) =>
        t && t.source === l.source
          ? { ...t, heard: t.heard || l.rms > HEARD, elapsed: (Date.now() - started.current) / 1000 }
          : t,
      );
    });
    return () => {
      un.then((f) => f());
      setLevel(0);
    };
  }, [testing]);

  // Always release the device when leaving the screen.
  useEffect(() => () => void ipc.stopAudioTest().catch(() => {}), []);

  const startTest = async (source: AudioSource, id = deviceId) => {
    setFailure(null);
    try {
      const info = await ipc.startAudioTest(source, source === "microphone" ? id : null);
      started.current = Date.now();
      setTest({ source, device: info.deviceName, heard: false, elapsed: 0 });
    } catch (e) {
      setTest(null);
      setFailure({ source, message: errorMessage(e) });
    }
  };

  const stopTest = async () => {
    setTest(null);
    await ipc.stopAudioTest().catch(() => {});
  };

  const chooseDevice = async (id: string | null) => {
    setDeviceId(id);
    await ipc.setSetting(INPUT_DEVICE_KEY, id).catch((e) => toast(errorMessage(e)));
    if (test?.source === "microphone") await startTest("microphone", id);
  };

  const toggleSystem = async (on: boolean) => {
    setCaptureSystem(on);
    if (!on && test?.source === "system") await stopTest();
    await ipc.setSetting(CAPTURE_SYSTEM_KEY, on).catch((e) => toast(errorMessage(e)));
  };

  const defaultName = devices.find((d) => d.isDefault)?.name;
  // An older choice may be a device that's no longer offered (a call app's
  // sound-sharing device): recording uses the default then, so show that.
  const chosen = devices.find((d) => d.id === deviceId) ?? null;
  const busy = recording.active;

  return (
    <div className="space-y-3">
      {/* Microphone ------------------------------------------------------- */}
      <div className="rounded-2xl border border-line bg-panel p-5">
        <div className="flex items-center gap-2 text-[14px] font-medium">
          <Mic size={15} className="text-ink-2" /> Your microphone
          <span className="text-[12px] font-normal text-ink-3">· labelled “{selfName}” in transcripts</span>
        </div>
        <div className="mt-3 flex items-center gap-2">
          <select
            value={chosen?.id ?? ""}
            onChange={(e) => chooseDevice(e.target.value || null)}
            aria-label="Microphone"
            className="h-9 min-w-0 flex-1 rounded-lg border border-line bg-canvas px-2.5 text-sm"
          >
            <option value="">System default{defaultName ? ` (${defaultName})` : ""}</option>
            {devices.map((d) => (
              <option key={d.id} value={d.id}>
                {d.isVirtual ? `${d.name} (virtual)` : d.name}
              </option>
            ))}
          </select>
          <TestButton
            active={test?.source === "microphone"}
            disabled={busy}
            onStart={() => startTest("microphone")}
            onStop={stopTest}
            idleLabel="Test"
          />
        </div>
        {chosen?.isVirtual && (
          <p className="mt-2 text-[12.5px] leading-relaxed text-ink-2">
            “{chosen.name}” is made by another app, not a microphone. Wisp hears your voice only if that app passes it
            on. Use Test to check, or choose your Mac’s microphone.
          </p>
        )}
        {test?.source === "microphone" && (
          <TestReadout
            level={level}
            heard={test.heard}
            device={test.device}
            prompt="Say something…"
            ok="Wisp can hear you."
            tip={
              test.elapsed > 5 && !test.heard
                ? `Nothing yet. Check that ${test.device} is the microphone you speak into and that it isn’t muted.`
                : null
            }
          />
        )}
        {failure?.source === "microphone" && (
          <Problem message={failure.message} pane="microphone" onRetry={() => startTest("microphone")} />
        )}
      </div>

      {/* Call audio ------------------------------------------------------- */}
      <div className="rounded-2xl border border-line bg-panel p-5">
        <div className="flex items-center justify-between gap-4">
          <div className="min-w-0">
            <div className="flex items-center gap-2 text-[14px] font-medium">
              <Headphones size={15} className="text-ink-2" /> Call audio
              <span className="text-[12px] font-normal text-ink-3">· labelled “Call” in transcripts</span>
            </div>
            <p className="mt-1 text-[12.5px] leading-relaxed text-ink-2">
              Records what other people say in Zoom, Meet, Teams or any app, from the sound playing on this computer.
              No bot joins your call.
            </p>
          </div>
          <Switch
            checked={captureSystem}
            onChange={toggleSystem}
            label="Record call audio"
            disabled={support?.supported === false}
          />
        </div>
        {support?.supported === false ? (
          <p className="mt-3 rounded-lg bg-sunken px-3 py-2 text-[12.5px] text-ink-2">
            {support.reason ?? "This computer can’t share other apps’ audio with Wisp."} Wisp will record your microphone
            only.
          </p>
        ) : (
          captureSystem && (
            <>
              <div className="mt-3 flex items-center gap-2">
                <span className="min-w-0 flex-1 truncate text-[12.5px] text-ink-3">
                  {support?.deviceName ? `From ${support.deviceName}` : "From your current speakers or headphones"}
                </span>
                <TestButton
                  active={test?.source === "system"}
                  disabled={busy}
                  onStart={() => startTest("system")}
                  onStop={stopTest}
                  idleLabel="Test"
                />
              </div>
              {test?.source === "system" && (
                <TestReadout
                  level={level}
                  heard={test.heard}
                  device={test.device}
                  prompt="Play a video or some music…"
                  ok="Wisp can hear your computer’s audio."
                  tip={
                    test.elapsed > 6 && !test.heard
                      ? `Nothing yet. Make sure sound is playing through ${test.device}.${
                          isMac
                            ? " If you just allowed access, quit and reopen Wisp. Check System Settings → Privacy & Security → Screen & System Audio Recording."
                            : ""
                        }`
                      : null
                  }
                  pane={isMac && test.elapsed > 6 && !test.heard ? "systemAudio" : undefined}
                />
              )}
              {failure?.source === "system" && (
                <Problem message={failure.message} pane="systemAudio" onRetry={() => startTest("system")} />
              )}
              <p className="mt-3 text-[12px] leading-relaxed text-ink-3">
                No headphones? Your microphone also hears the call. When the recording stops, Wisp removes that echo from
                your track, so the meeting doesn’t play back twice.
              </p>
            </>
          )
        )}
      </div>
      {busy && <p className="text-[12px] text-ink-3">Stop the current recording to run a test.</p>}
    </div>
  );
}

function TestButton({
  active,
  disabled,
  onStart,
  onStop,
  idleLabel,
}: {
  active: boolean;
  disabled: boolean;
  onStart: () => void;
  onStop: () => void;
  idleLabel: string;
}) {
  return active ? (
    <Button size="sm" onClick={onStop} className="shrink-0">
      <Square size={11} className="fill-current" /> Stop
    </Button>
  ) : (
    <Button size="sm" onClick={onStart} disabled={disabled} className="shrink-0">
      {idleLabel}
    </Button>
  );
}

function TestReadout({
  level,
  heard,
  device,
  prompt,
  ok,
  tip,
  pane,
}: {
  level: number;
  heard: boolean;
  device: string;
  prompt: string;
  ok: string;
  tip: string | null;
  pane?: "microphone" | "systemAudio";
}) {
  return (
    <div className="mt-3" aria-live="polite">
      <div className="flex items-center gap-3">
        <LevelMeter rms={level} className="flex-1" label={`${device} level`} />
        <span className={clsx("w-56 text-[12px]", heard ? "text-ok" : "text-ink-2")}>{heard ? ok : prompt}</span>
      </div>
      {tip && (
        <div className="mt-2 flex items-start justify-between gap-3 text-[12px] leading-relaxed text-ink-2">
          <span>{tip}</span>
          {pane && <OpenSettings pane={pane} />}
        </div>
      )}
    </div>
  );
}

function Problem({ message, pane, onRetry }: { message: string; pane: "microphone" | "systemAudio"; onRetry: () => void }) {
  const permission = /denied|permission|not allowed|isn’t allowed/i.test(message);
  return (
    <div className="mt-3 rounded-lg bg-rec/[0.07] px-3 py-2.5 text-[12.5px] leading-relaxed">
      <div className="text-ink">{message}</div>
      <div className="mt-2 flex gap-2">
        {permission && isMac && <OpenSettings pane={pane} />}
        <Button size="sm" variant="ghost" onClick={onRetry}>
          Try again
        </Button>
      </div>
    </div>
  );
}

function OpenSettings({ pane }: { pane: "microphone" | "systemAudio" }) {
  const toast = useApp((s) => s.toast);
  return (
    <Button
      size="sm"
      className="shrink-0"
      onClick={() => ipc.openPrivacySettings(pane).catch((e) => toast(errorMessage(e)))}
    >
      <Settings2 size={13} /> Open System Settings
    </Button>
  );
}
