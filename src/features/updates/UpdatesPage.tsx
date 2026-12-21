import clsx from "clsx";
import { ArrowDownToLine, CalendarClock, ChevronRight, CircleCheck, Download, FileText, Loader2, RefreshCw, TriangleAlert } from "lucide-react";
import { useEffect } from "react";
import { Button, Section, SettingRow, Switch } from "../../components/ui";
import { useApp } from "../../stores/app";
import { RELEASES } from "../releases/ReleaseNotes";
import { useUpdates } from "./useUpdates";

function when(iso: string | null) {
  if (!iso) return null;
  const d = new Date(iso);
  return Number.isNaN(d.getTime()) ? null : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

/** Settings → Updates: where Wisp stands, Check now / Install, and how it updates itself. */
export function UpdatesPage() {
  const { navigate } = useApp();
  const { status, start, check, install, setOptions } = useUpdates();
  useEffect(() => start(), [start]);
  if (!status) return null;

  const available = !!status.version && ["available", "ready", "downloading", "installing"].includes(status.stage);
  const working = status.stage === "checking" || status.stage === "downloading" || status.stage === "installing";
  const failed = status.stage === "error" && !!status.error;
  const checked = when(status.lastCheck);

  const title = !status.supported
    ? "Development build"
    : available
      ? `Wisp ${status.version} is available`
      : status.stage === "checking"
        ? "Checking for updates…"
        : failed
          ? "Couldn’t check for updates"
          : "Wisp is up to date";
  const line = !status.supported
    ? "This copy of Wisp was built on this computer, so it doesn’t update itself."
    : status.stage === "downloading"
      ? `Downloading${status.progress != null ? ` · ${Math.round(status.progress)}%` : "…"}`
      : status.stage === "installing"
        ? "Installing. Wisp restarts when it’s done."
        : failed
          ? status.error
          : `You have Wisp ${status.current}.${checked ? ` Last checked ${checked}.` : ""}`;

  return (
    <>
      <section className="rounded-3xl border border-line bg-panel p-6">
        <div className="flex items-center gap-5">
          <span
            className={clsx(
              "inline-flex h-14 w-14 shrink-0 items-center justify-center rounded-2xl",
              available ? "bg-accent/15 text-accent" : failed ? "bg-rec/10 text-rec" : "bg-ok/12 text-ok",
            )}
          >
            {working ? (
              <Loader2 size={26} className="animate-spin" />
            ) : available ? (
              <ArrowDownToLine size={26} />
            ) : failed ? (
              <TriangleAlert size={26} />
            ) : (
              <CircleCheck size={26} />
            )}
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="font-display text-[24px] leading-tight tracking-tight">{title}</h2>
            <p className="mt-1 text-[13px] text-ink-2">{line}</p>
          </div>
          {available ? (
            <Button variant="primary" disabled={working} onClick={() => install()}>
              Install and restart
            </Button>
          ) : (
            <Button disabled={!status.supported || working} onClick={() => check()}>
              <RefreshCw size={13} /> Check now
            </Button>
          )}
        </div>
        {status.stage === "downloading" && status.progress != null && (
          <div className="mt-5 h-1.5 overflow-hidden rounded-full bg-sunken">
            <div className="h-full rounded-full bg-accent transition-[width]" style={{ width: `${status.progress}%` }} />
          </div>
        )}
        {available && status.notes && (
          <p className="mt-5 whitespace-pre-line border-t border-line pt-4 text-[13px] leading-relaxed text-ink-2">{status.notes}</p>
        )}
      </section>

      <Section title="How Wisp updates">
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
      </Section>

      <Section title="What’s new">
        <button onClick={() => navigate({ name: "releases" })} className="setting-row flex w-full items-center gap-4 py-3.5 text-left">
          <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">
            <FileText size={17} />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block text-[14px]">Release notes</span>
            <span className="block text-[12.5px] text-ink-3">
              {RELEASES[0] ? `Latest: ${RELEASES[0].version}` : "Every change, in plain words"}
            </span>
          </span>
          <ChevronRight size={16} className="text-ink-3" />
        </button>
      </Section>
    </>
  );
}
