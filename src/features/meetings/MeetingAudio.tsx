import clsx from "clsx";
import { Headphones, Mic, Pause, Play, Volume2, VolumeX } from "lucide-react";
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
    <div className="mt-5 space-y-2">
      {kept.length > 0 && (
        <div className="rounded-xl border border-line bg-panel px-4 py-3">
          <div className="flex items-center gap-3">
            <button
              onClick={toggle}
              aria-label={playing ? "Pause" : "Play"}
              className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full bg-ink text-canvas hover:opacity-90"
            >
              {playing ? <Pause size={14} className="fill-current" /> : <Play size={14} className="ml-0.5 fill-current" />}
            </button>
            <span className="w-12 text-right text-[12px] tabular-nums text-ink-2">{formatClock(time * 1000)}</span>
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
            <span className="w-12 text-[12px] tabular-nums text-ink-3">{formatClock(duration * 1000)}</span>
            <select
              aria-label="Playback speed"
              title="Playback speed"
              value={rate}
              onChange={(e) => {
                const m = masterRef.current;
                if (m) m.playbackRate = Number(e.target.value);
              }}
              className="h-7 rounded-md border border-line bg-canvas px-1 text-[12px] tabular-nums"
            >
              {SPEEDS.map((v) => (
                <option key={v} value={v}>
                  {v}×
                </option>
              ))}
            </select>
          </div>
          <div className="mt-2 flex flex-wrap items-center gap-2">
            {kept.map((r) => {
              const isMic = r.channel === "microphone";
              const off = !!muted[r.id];
              return (
                <button
                  key={r.id}
                  onClick={() => setMuted((cur) => ({ ...cur, [r.id]: !off }))}
                  aria-pressed={!off}
                  title={`${isMic ? "Your microphone" : "Call audio"}${r.deviceName ? ` · ${r.deviceName}` : ""} · ${(
                    r.sampleRate / 1000
                  ).toFixed(1)} kHz · ${formatBytes(r.bytes)}. Click to ${off ? "unmute" : "mute"}.`}
                  className={clsx(
                    "inline-flex h-7 items-center gap-1.5 rounded-md border px-2 text-[12px] transition-colors",
                    off ? "border-line text-ink-3 line-through" : "border-line bg-canvas text-ink-2 hover:text-ink",
                  )}
                >
                  {isMic ? <Mic size={12} /> : <Headphones size={12} />}
                  {isMic ? "You" : "Call"}
                  {off ? <VolumeX size={12} /> : <Volume2 size={12} />}
                </button>
              );
            })}
            {kept.length === 1 && kept[0].channel === "microphone" && (
              <span className="text-[12px] text-ink-3">Microphone only</span>
            )}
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
        <div className="rounded-xl border border-dashed border-line px-4 py-3 text-[13px] text-ink-2">
          {gone.length === recordings.length ? "Audio for this meeting is" : "Some of this meeting’s audio is"} no longer
          stored (deleted under your audio settings), so it can’t be played or downloaded.
        </div>
      )}
    </div>
  );
}
