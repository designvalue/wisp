import clsx from "clsx";
import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { useIsDark, useSystemDark } from "../../app/theme";
import wispIcon from "../../assets/wisp-icon.png";
import { events, ipc } from "../../services/ipc";
import { useCallAppIcons } from "../../lib/appIcons";
import { AppIcon, hasAppIcon } from "../../components/AppIcon";
import type { DetectionAnswer, DetectionStatus } from "../../types";

/** Shown by Settings → Recording → "Show a sample" (the window opens with `?preview`). */
const SAMPLE: Pick<DetectionStatus, "app" | "event"> = {
  app: { key: "zoom", name: "Zoom", browser: false },
  event: "Weekly design review",
};

const params = new URLSearchParams(window.location.search);
/** Opened by "Show a sample". */
const PREVIEW = params.has("preview");
/** macOS draws the window as a rounded glass card (ADR 0013); the page stays see-through. */
const GLASS = params.has("glass");

/**
 * The small always-on-top "Record this call?" window (FR-05.01), laid out
 * like a macOS notification: app icon, what's happening, and two stacked
 * buttons on the right. It never takes focus from the call; Wisp closes it
 * when answered or when the call ends.
 */
export function DetectPrompt() {
  // The glass follows the Mac's appearance, so the text must too.
  const systemDark = useSystemDark();
  const appDark = useIsDark();
  const dark = GLASS ? systemDark : appDark;
  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
  }, [dark]);
  useEffect(() => {
    if (!GLASS) return;
    for (const el of [document.documentElement, document.body, document.getElementById("root")]) {
      if (el) el.style.background = "transparent";
    }
  }, []);

  const [status, setStatus] = useState<DetectionStatus | null>(null);
  const [sent, setSent] = useState(false);
  const [options, setOptions] = useState(false);

  useEffect(() => {
    ipc.detectionStatus().then(setStatus);
    const un = events.onDetection(setStatus);
    return () => {
      un.then((f) => f());
    };
  }, []);

  // A real call always wins over the sample.
  const icons = useCallAppIcons();
  const shown = status?.app ? status : PREVIEW ? SAMPLE : null;
  const app = shown?.app;
  if (!app) return null;

  const answer = (a: DetectionAnswer) => {
    setSent(true);
    ipc.answerDetection(a).catch(() => setSent(false));
  };
  const call = app.browser ? `Call in ${app.name}` : `${app.name} call`;
  const sample = PREVIEW && !status?.app;

  return (
    <div
      data-tauri-drag-region
      className={clsx(
        "group relative flex h-screen select-none items-stretch text-ink",
        !GLASS && "border border-line bg-panel",
      )}
    >
      {/* Like a macOS notification: the close button shows on hover. */}
      <button
        disabled={sent}
        onClick={() => answer("notNow")}
        aria-label="Not now"
        title="Not now"
        className="absolute left-1.5 top-1.5 z-10 inline-flex h-[18px] w-[18px] items-center justify-center rounded-full border border-black/10 bg-white/90 text-black/60 opacity-0 shadow-sm transition-opacity hover:text-black focus-visible:opacity-100 group-hover:opacity-100 dark:border-white/15 dark:bg-neutral-700/90 dark:text-white/70 dark:hover:text-white"
      >
        <X size={10} strokeWidth={2.5} />
      </button>

      <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center gap-3 pl-3.5 pr-3">
        <span className="pointer-events-none relative shrink-0">
          <img src={wispIcon} alt="" draggable={false} className="h-[38px] w-[38px] drop-shadow-sm" />
          {/* The call app's own icon, as a badge. */}
          {hasAppIcon(app.key, icons[app.key]) && (
            <span className="absolute -bottom-1 -right-1.5 drop-shadow">
              <AppIcon appKey={app.key} name={app.name} src={icons[app.key]} size={20} />
            </span>
          )}
        </span>
        <div data-tauri-drag-region className="min-w-0 flex-1">
          <div data-tauri-drag-region className="flex items-baseline gap-2">
            <span className="truncate text-[13px] font-semibold leading-tight">{options ? `Every ${call}` : (shown.event ?? call)}</span>
            <span className="ml-auto shrink-0 text-[11px] text-black/50 dark:text-white/55">{sample ? "sample" : "now"}</span>
          </div>
          <p className="mt-0.5 line-clamp-2 text-[12.5px] leading-snug text-black/75 dark:text-white/80">
            {options
              ? `Should Wisp always record ${app.name} calls, or never ask again?`
              : `${shown.event ? `${call} started. ` : "Just started. "}Record it with Wisp?`}
          </p>
        </div>
      </div>

      <div className="flex w-[116px] shrink-0 flex-col border-l border-black/10 dark:border-white/10">
        {options ? (
          <>
            <Action disabled={sent} onClick={() => answer("alwaysRecord")} strong>
              Always record
            </Action>
            <Action disabled={sent} onClick={() => answer("never")}>
              Never record
            </Action>
          </>
        ) : (
          <>
            <Action disabled={sent} onClick={() => answer("record")} strong>
              Record
            </Action>
            <Action disabled={sent} onClick={() => setOptions(true)}>
              Options
            </Action>
          </>
        )}
      </div>
    </div>
  );
}

/** One of the stacked buttons on the right, as in a macOS alert notification. */
function Action({ children, onClick, disabled, strong }: { children: string; onClick: () => void; disabled?: boolean; strong?: boolean }) {
  return (
    <button
      disabled={disabled}
      onClick={onClick}
      className={clsx(
        "flex-1 whitespace-nowrap px-2 text-[12.5px] transition-colors first:border-b first:border-black/10 hover:bg-black/5 disabled:opacity-50 dark:first:border-white/10 dark:hover:bg-white/10",
        strong ? "font-semibold text-rec" : "font-medium text-ink",
      )}
    >
      {children}
    </button>
  );
}
