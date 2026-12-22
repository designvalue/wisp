import { Headphones, Mic, MicOff, Pause, Play, RefreshCw, Square, Trash2 } from "lucide-react";
import { ask } from "@tauri-apps/plugin-dialog";
import { IconButton, LevelMeter } from "../../components/ui";
import { ipc } from "../../services/ipc";
import { formatClock } from "../../lib/format";
import { useApp } from "../../stores/app";

/** Persistent recording indicator and controls (FR-05.06, FR-05.07). */
export function RecordingBar() {
  const {
    recording,
    level,
    systemLevel,
    reconnecting,
    meetings,
    navigate,
    stopRecording,
    togglePause,
    toggleMicMuted,
    cancelRecording,
  } = useApp();
  if (!recording.active) return null;
  const meeting = meetings.find((m) => m.id === recording.meetingId);

  const onCancel = async () => {
    const ok = await ask("Discard this recording? The audio and the meeting will be deleted.", {
      title: "Discard recording",
      kind: "warning",
      okLabel: "Discard",
    });
    if (ok) await cancelRecording();
  };

  const micProblem = recording.deviceError ?? (reconnecting ? "Microphone disconnected" : null);

  return (
    <div role="status" aria-live="polite" className="shrink-0 border-b border-line bg-rec/[0.06]">
      <div className="flex h-12 items-center gap-4 px-5">
        <div className="flex items-center gap-2">
          <span
            className={recording.paused ? "h-2.5 w-2.5 rounded-full bg-ink-3" : "rec-dot h-2.5 w-2.5 rounded-full bg-rec"}
          />
          <span className="text-[13px] font-medium">{recording.paused ? "Paused" : "Recording"}</span>
          <span className="font-mono text-[13px] tabular-nums text-ink-2">{formatClock(recording.recordedMs)}</span>
        </div>
        <button
          className="min-w-0 flex-1 truncate text-left text-[13px] text-ink-2 hover:text-ink"
          onClick={() => recording.meetingId && navigate({ name: "meetings", meetingId: recording.meetingId })}
        >
          {meeting?.title}
        </button>
        <div className="flex items-center gap-3">
          <Channel
            icon={recording.micMuted ? <MicOff size={13} /> : <Mic size={13} />}
            label={recording.mutedInApp ? `You · muted in ${recording.mutedInApp}` : recording.micMuted ? "You · muted" : "You"}
            title={
              recording.mutedInApp
                ? `You're muted in ${recording.mutedInApp}, so your side is recorded as silence`
                : recording.micMuted
                ? "Your side is muted: it's recorded as silence"
                : recording.deviceName
                  ? `Microphone: ${recording.deviceName}`
                  : "Microphone"
            }
            rms={level}
            muted={recording.paused || recording.micMuted || !!micProblem}
          />
          {systemLevel !== null && (
            <Channel
              icon={<Headphones size={13} />}
              label="Call"
              title={recording.systemDeviceName ? `Call audio from ${recording.systemDeviceName}` : "Call audio"}
              rms={systemLevel}
              muted={recording.paused}
            />
          )}
        </div>
        <div className="flex items-center gap-1">
          <IconButton label={recording.micMuted ? "Unmute my side" : "Mute my side"} onClick={toggleMicMuted}>
            {recording.micMuted ? <MicOff size={16} className="text-rec" /> : <Mic size={16} />}
          </IconButton>
          <IconButton label={recording.paused ? "Resume" : "Pause"} onClick={togglePause}>
            {recording.paused ? <Play size={16} /> : <Pause size={16} />}
          </IconButton>
          <IconButton label="Discard recording" onClick={onCancel}>
            <Trash2 size={15} />
          </IconButton>
          <button
            onClick={stopRecording}
            className="ml-1 inline-flex h-8 items-center gap-1.5 rounded-lg bg-rec-solid px-3 text-[13px] font-medium text-white hover:opacity-90"
          >
            <Square size={12} className="fill-white" /> Stop
          </button>
        </div>
      </div>
      {(micProblem || recording.systemNote || recording.muteNote) && (
        <div className="flex flex-col gap-0.5 px-5 pb-2 text-[12px] leading-snug">
          {micProblem && (
            <span className="inline-flex items-center gap-1.5 text-rec">
              <RefreshCw size={12} className="animate-spin" />
              {micProblem}. Wisp is reconnecting; the timeline stays in sync and the gap is kept as silence.
            </span>
          )}
          {recording.systemNote && <span className="text-ink-2">{recording.systemNote}</span>}
          {recording.muteNote && (
            <span className="text-rec">
              {recording.muteNote}{" "}
              <button className="underline underline-offset-2" onClick={() => void ipc.openPrivacySettings("accessibility")}>
                Open Accessibility settings
              </button>
            </span>
          )}
        </div>
      )}
    </div>
  );
}

function Channel({
  icon,
  label,
  title,
  rms,
  muted,
}: {
  icon: React.ReactNode;
  label: string;
  title: string;
  rms: number;
  muted: boolean;
}) {
  return (
    <div className="flex items-center gap-1.5 text-[12px] text-ink-2" title={title}>
      {icon}
      <span className="w-7">{label}</span>
      <LevelMeter rms={rms} muted={muted} className="w-20" label={`${label} level`} />
    </div>
  );
}
