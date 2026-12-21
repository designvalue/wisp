import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useRef, useState } from "react";
import { meterLevel } from "../../lib/format";
import { events, ipc } from "../../services/ipc";

/** Shapes of the three bars: the middle one reaches highest. */
const BARS = [0.62, 1, 0.78];

/**
 * The floating recording widget (its own small window, see widget.rs): the
 * Wisp mark and three bars that move with the sound while Wisp records and
 * its window is minimised. Click to open Wisp; drag to move it.
 */
export function RecordingWidget() {
  const [level, setLevel] = useState(0);
  const [paused, setPaused] = useState(false);
  const down = useRef<{ x: number; y: number } | null>(null);
  const reduced = typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  useEffect(() => {
    document.documentElement.style.background = "transparent";
    document.body.style.background = "transparent";
    ipc
      .recordingStatus()
      .then((s) => setPaused(s.paused))
      .catch(() => {});
    const offs = [
      events.onRecordingLevel((l) => {
        const loudest = Math.max(l.rms, l.system?.rms ?? 0);
        setLevel(meterLevel(loudest));
        setPaused(l.paused);
      }),
      events.onRecordingState((s) => setPaused(s.paused)),
    ];
    return () => {
      offs.forEach((o) => o.then((f) => f()));
    };
  }, []);

  const open = () => invoke("widget_open").catch(() => {});

  return (
    <div className="flex h-screen w-screen select-none items-center justify-center">
      <div
        role="button"
        tabIndex={0}
        aria-label={paused ? "Wisp recording is paused. Open Wisp" : "Wisp is recording. Open Wisp"}
        title={paused ? "Recording paused · click to open Wisp" : "Recording · click to open Wisp"}
        onMouseDown={(e) => {
          down.current = { x: e.screenX, y: e.screenY };
        }}
        onMouseMove={(e) => {
          const d = down.current;
          if (d && Math.hypot(e.screenX - d.x, e.screenY - d.y) > 3) {
            down.current = null;
            getCurrentWindow()
              .startDragging()
              .catch(() => {});
          }
        }}
        onMouseUp={() => {
          if (down.current) open();
          down.current = null;
        }}
        onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && open()}
        className="flex h-[104px] w-[48px] cursor-pointer flex-col items-center justify-between rounded-full border border-white/12 bg-[#1d1d1f] py-4 shadow-[0_6px_20px_rgba(0,0,0,0.35)] outline-none"
      >
        <svg width="26" height="16" viewBox="0 0 26 16" aria-hidden>
          <path d="M2.5 11.5C5.2 11.5 6 4.5 9.5 4.5S13.2 12 16.4 12c2.6 0 3.3-4.6 4.6-6.4" fill="none" stroke="#f4f1ea" strokeWidth="2.4" strokeLinecap="round" />
          <circle cx="22.6" cy="4.4" r="2.2" fill="#f2a23a" />
        </svg>
        <div className="flex h-6 items-center gap-[4px]" aria-hidden>
          {BARS.map((shape, i) => {
            const wobble = reduced ? 1 : 0.75 + 0.25 * Math.abs(Math.sin(Date.now() / 140 + i * 1.7));
            const h = paused ? 0.22 : Math.max(0.24, Math.min(1, level * 1.35 * shape * wobble));
            return (
              <span
                key={i}
                className="w-[4px] rounded-full transition-[height] duration-100"
                style={{ height: `${Math.round(h * 24)}px`, background: paused ? "#8a8a8e" : "#7bc742" }}
              />
            );
          })}
        </div>
      </div>
    </div>
  );
}
