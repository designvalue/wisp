import { CalendarClock, Download, RefreshCw } from "lucide-react";
import { useEffect } from "react";
import { Button, SettingRow, Switch } from "../../components/ui";
import { useUpdates } from "./useUpdates";

function when(iso: string | null) {
  if (!iso) return "never";
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? "never" : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** Settings → About Wisp: daily checks, automatic installs, Check now. */
export function UpdateSettings() {
  const { status, start, check, install, setOptions } = useUpdates();
  useEffect(() => start(), [start]);
  if (!status) return null;

  const line = !status.supported
    ? "This is a development build; it doesn't update itself."
    : status.stage === "checking"
      ? "Checking…"
      : status.stage === "upToDate"
        ? `Wisp is up to date. Last checked ${when(status.lastCheck)}.`
        : status.version && ["available", "ready", "downloading", "installing"].includes(status.stage)
          ? `Wisp ${status.version} is available.`
          : status.stage === "error" && status.error
            ? status.error
            : `Last checked ${when(status.lastCheck)}.`;

  return (
    <>
      <div className="setting-row flex items-center gap-4 py-3.5 text-[14px]">
        <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">
          <RefreshCw size={17} />
        </span>
        <div className="min-w-0 flex-1 text-ink-2">{line}</div>
        {status.version && status.stage !== "upToDate" && status.stage !== "checking" ? (
          <Button size="sm" variant="primary" disabled={status.stage === "downloading" || status.stage === "installing"} onClick={() => install()}>
            Install and restart
          </Button>
        ) : (
          <Button size="sm" disabled={!status.supported || status.stage === "checking"} onClick={() => check()}>
            <RefreshCw size={13} /> Check now
          </Button>
        )}
      </div>
      <SettingRow
        htmlFor="update-daily"
        icon={<CalendarClock size={17} />}
        title="Check for updates daily"
        hint="Asks github.com once a day whether a newer Wisp exists. Only Wisp’s version and your system type are sent; nothing about your meetings."
      >
        <Switch id="update-daily" checked={status.checkDaily} onChange={(v) => setOptions({ checkDaily: v })} />
      </SettingRow>
      <SettingRow
        htmlFor="update-auto"
        icon={<Download size={17} />}
        title="Install updates automatically"
        hint="Downloads in the background and restarts Wisp when nothing is recording and you aren’t using the window. Off: Wisp asks first."
      >
        <Switch id="update-auto" checked={status.autoInstall} disabled={!status.checkDaily} onChange={(v) => setOptions({ autoInstall: v })} />
      </SettingRow>
    </>
  );
}
