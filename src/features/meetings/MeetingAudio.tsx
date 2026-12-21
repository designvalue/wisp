import clsx from "clsx";
import { Headphones, Mic, Pause, Play, VolumeX } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { formatBytes, formatClock } from "../../lib/format";
import { audioSrc } from "../../services/ipc";
import type { MeetingDetail } from "../../types";

const DRIFT_S = 0.12;

/** PRD §26.3: playback speed 0.5×–3× (the browser keeps the pitch). */
const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2, 2.5, 3];

/**
 * Plays a meeting's channels together (your microphone and the call), kept
 * in sync, with a mute toggle per channel. `masterRef` is the element the
 * transcript seeks and follows.
 */
export function MeetingAudio({
  recordings,
  masterRef,
}: {
  recordings: MeetingDetail["recordings"];
  masterRef: React.RefObject<HTMLAudioElement | null>;
}) {
  const kept = recordings
    .filter((r) => r.retained)
    .sort((a, b) => Number(a.channel !== "microphone") - Number(b.channel !== "microphone"));
  const gone = recordings.filter((r) => !r.retained);
  const followers = useRef<Map<string, HTMLAudioElement>>(new Map());
  const [playing, setPlaying] = useState(false);
  const [time, setTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [muted, setMuted] = useState<Record<string, boolean>>({});
  const [rate, setRate] = useState(1);

  useEffect(() => {
    const m = masterRef.current;
    if (!m) return;
    const each = (fn: (f: HTMLAudioElement) => void) => followers.current.forEach(fn);
    const sync = () =>
      each((f) => {
        if (Math.abs(f.currentTime - m.currentTime) > DRIFT_S) f.currentTime = m.currentTime;
      });
    const onPlay = () => {
      setPlaying(true);
      sync();
      each((f) => void f.play().catch(() => {}));
    };
    const onPause = () => {
      setPlaying(false);
      each((f) => f.pause());
    };
    const onTime = () => {
      setTime(m.currentTime);
      if (!m.paused) sync();
    };
    const onSeek = () => {
      setTime(m.currentTime);
      each((f) => (f.currentTime = m.currentTime));
    };
    const onMeta = () => setDuration(Number.isFinite(m.duration) ? m.duration : 0);
    const onRate = () => {
      setRate(m.playbackRate);
      each((f) => (f.playbackRate = m.playbackRate));
    };
    m.addEventListener("play", onPlay);
    m.addEventListener("pause", onPause);
    m.addEventListener("ended", onPause);
    m.addEventListener("timeupdate", onTime);
    m.addEventListener("seeking", onSeek);
    m.addEventListener("loadedmetadata", onMeta);
    m.addEventListener("ratechange", onRate);
    onMeta();
    return () => {
      m.removeEventListener("play", onPlay);
      m.removeEventListener("pause", onPause);
      m.removeEventListener("ended", onPause);
      m.removeEventListener("timeupdate", onTime);
      m.removeEventListener("seeking", onSeek);
      m.removeEventListener("loadedmetadata", onMeta);
      m.removeEventListener("ratechange", onRate);
    };
  }, [masterRef, kept.length]);

  if (recordings.length === 0) return null;

  const toggle = () => {
    const m = masterRef.current;
    if (!m) return;
    if (m.paused) m.play().catch(() => {});
    else m.pause();
  };

  const seek = (s: number) => {
    const m = masterRef.current;
    if (m) m.currentTime = s;
  };

  return (
    <div className="mt-4 space-y-2">
      {kept.length > 0 && (
        <div className="rounded-full bg-sunken/60 py-1.5 pl-1.5 pr-3">
          <div className="flex items-center gap-2.5">
            <button
              onClick={toggle}
              aria-label={playing ? "Pause" : "Play"}
              className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-ink text-canvas hover:opacity-90"
            >
              {playing ? <Pause size={14} className="fill-current" /> : <Play size={14} className="ml-0.5 fill-current" />}
            </button>
            <span className="w-11 text-right text-[12px] tabular-nums text-ink-2">{formatClock(time * 1000)}</span>
            <input
              type="range"
              min={0}
              max={duration || 0}
              step={0.1}
              value={Math.min(time, duration || 0)}
              onChange={(e) => seek(Number(e.target.value))}
              aria-label="Position"
              className="h-1 flex-1 accent-[var(--color-accent)]"
            />
            <span className="w-11 text-[12px] tabular-nums text-ink-3">{formatClock(duration * 1000)}</span>
            <div className="flex items-center gap-0.5">
              {kept.map((r) => {
                const isMic = r.channel === "microphone";
                const off = !!muted[r.id];
                return (
                  <button
                    key={r.id}
                    onClick={() => setMuted((cur) => ({ ...cur, [r.id]: !off }))}
                    aria-pressed={!off}
                    aria-label={`${isMic ? "Your microphone" : "Call audio"}: ${off ? "muted" : "on"}`}
                    title={`${isMic ? "Your microphone" : "Call audio"}${r.deviceName ? ` · ${r.deviceName}` : ""} · ${(
                      r.sampleRate / 1000
                    ).toFixed(1)} kHz · ${formatBytes(r.bytes)}. Click to ${off ? "unmute" : "mute"}.`}
                    className={clsx(
                      "relative inline-flex h-7 w-7 items-center justify-center rounded-full transition-colors hover:bg-canvas",
                      off ? "text-ink-3" : "text-ink-2",
                    )}
                  >
                    {isMic ? <Mic size={13} /> : <Headphones size={13} />}
                    {off && <VolumeX size={9} className="absolute bottom-1 right-0.5" />}
                  </button>
                );
              })}
            </div>
            <select
              aria-label="Playback speed"
              title="Playback speed"
              value={rate}
              onChange={(e) => {
                const m = masterRef.current;
                if (m) m.playbackRate = Number(e.target.value);
              }}
              className="h-7 cursor-pointer appearance-none rounded-full bg-transparent px-2 text-center text-[12px] tabular-nums text-ink-2 hover:bg-canvas"
            >
              {SPEEDS.map((v) => (
                <option key={v} value={v}>
                  {v}×
                </option>
              ))}
            </select>
          </div>
          {kept.map((r, i) => (
            <audio
              key={r.id}
              ref={(el) => {
                if (i === 0) {
                  (masterRef as React.MutableRefObject<HTMLAudioElement | null>).current = el;
                } else if (el) {
                  followers.current.set(r.id, el);
                } else {
                  followers.current.delete(r.id);
                }
              }}
              muted={!!muted[r.id]}
              preload="metadata"
              src={audioSrc(r.id)}
              className="hidden"
            />
          ))}
        </div>
      )}
      {gone.length > 0 && (
        <div className="text-[12.5px] text-ink-3">
          {gone.length === recordings.length ? "Audio for this meeting is" : "Some of this meeting’s audio is"} no longer
          stored (deleted under your audio settings), so it can’t be played or downloaded.
        </div>
      )}
    </div>
  );
}
