import { CalendarDays, Link2, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Section, Switch, inputCls } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { CalendarSource, CalendarStatus } from "../../types";

const KIND_LABEL: Record<CalendarSource["kind"], string> = {
  macos: "Mac Calendar",
  ics: "Calendar link",
  google: "Google Calendar",
  microsoft: "Microsoft 365 / Outlook",
};

function synced(s: CalendarSource): string {
  if (s.error) return s.error;
  if (!s.enabled) return "Off";
  if (!s.lastSync) return "Not synced yet";
  const mins = Math.round((Date.now() - new Date(s.lastSync).getTime()) / 60_000);
  const when = mins < 1 ? "just now" : mins < 60 ? `${mins} min ago` : new Date(s.lastSync).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return `${s.events} ${s.events === 1 ? "event" : "events"} · synced ${when}`;
}

/**
 * Calendars (FR-18.01): read-only, off until connected. Events show on Home,
 * name recordings, and offer attendee names when naming speakers.
 */
export function CalendarSettings() {
  const toast = useApp((s) => s.toast);
  const section = useApp((s) => (s.route.name === "settings" ? s.route.section : undefined));
  const [status, setStatus] = useState<CalendarStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");

  useEffect(() => {
    ipc.calendarStatus().then(setStatus).catch(() => setStatus(null));
    const un = events.onCalendarChanged(setStatus);
    return () => {
      un.then((f) => f());
    };
  }, []);

  useEffect(() => {
    if (section !== "calendars" || !status) return;
    requestAnimationFrame(() => document.getElementById("settings-calendars")?.scrollIntoView({ block: "start" }));
  }, [section, status]);

  const run = async (key: string, f: () => Promise<CalendarStatus>, done?: string) => {
    setBusy(key);
    try {
      setStatus(await f());
      if (done) toast(done, "info");
      return true;
    } catch (e) {
      toast(errorMessage(e));
      return false;
    } finally {
      setBusy(null);
    }
  };

  const addLink = async () => {
    if (await run("ics", () => ipc.calendarAddLink(name, url), "Calendar added")) {
      setAdding(false);
      setName("");
      setUrl("");
    }
  };

  if (!status) return null;
  const has = (kind: CalendarSource["kind"]) => status.sources.some((s) => s.kind === kind);

  return (
    <div id="settings-calendars">
      <Section
        title="Calendars"
        description="See upcoming meetings on Home, name recordings after the event, and get attendee names when naming speakers. Read only. Events are kept in Wisp’s encrypted database, and calendar details are never sent to cloud AI."
      >
        {status.sources.length > 0 && (
          <ul className="mb-4 divide-y divide-line rounded-xl border border-line">
            {status.sources.map((s) => (
              <li key={s.id} className="flex items-center gap-3 px-4 py-3">
                <CalendarDays size={16} className="shrink-0 text-ink-3" />
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[13.5px] font-medium">{s.name}</div>
                  <div className={`truncate text-[12px] ${s.error ? "text-rec" : "text-ink-3"}`}>
                    {s.kind !== "macos" && `${KIND_LABEL[s.kind]} · `}
                    {synced(s)}
                  </div>
                </div>
                <Switch
                  id={`cal-${s.id}`}
                  checked={s.enabled}
                  disabled={busy !== null}
                  onChange={(v) => run(s.id, () => ipc.calendarSetEnabled(s.id, v))}
                />
                <button
                  onClick={() => run(s.id, () => ipc.calendarRemove(s.id), "Calendar disconnected")}
                  disabled={busy !== null}
                  aria-label={`Disconnect ${s.name}`}
                  title="Disconnect"
                  className="rounded-md p-1.5 text-ink-3 hover:bg-sunken hover:text-rec"
                >
                  <Trash2 size={14} />
                </button>
              </li>
            ))}
          </ul>
        )}

        <div className="flex flex-wrap gap-2">
          {status.systemAvailable && !has("macos") && (
            <Button disabled={busy !== null} onClick={() => run("system", () => ipc.calendarConnect("system"), "Mac Calendar connected")}>
              <CalendarDays size={14} /> {busy === "system" ? "Waiting for macOS…" : "Use Mac Calendar"}
            </Button>
          )}
          {status.googleAvailable && (
            <Button disabled={busy !== null} onClick={() => run("google", () => ipc.calendarConnect("google"), "Google Calendar connected")}>
              {busy === "google" ? "Finish signing in in your browser…" : "Sign in with Google"}
            </Button>
          )}
          {status.microsoftAvailable && (
            <Button disabled={busy !== null} onClick={() => run("microsoft", () => ipc.calendarConnect("microsoft"), "Microsoft calendar connected")}>
              {busy === "microsoft" ? "Finish signing in in your browser…" : "Sign in with Microsoft"}
            </Button>
          )}
          {!adding && (
            <Button disabled={busy !== null} onClick={() => setAdding(true)}>
              <Link2 size={14} /> Add calendar link
            </Button>
          )}
          {status.sources.length > 0 && (
            <Button variant="ghost" disabled={busy !== null} onClick={() => run("sync", () => ipc.calendarSync())}>
              <RefreshCw size={14} className={busy === "sync" ? "animate-spin" : ""} /> Sync now
            </Button>
          )}
        </div>

        {status.systemAvailable && status.systemAccess === "denied" && !has("macos") && (
          <p className="mt-2 text-[12px] text-ink-3">
            Calendar access is off for Wisp. Turn it on in System Settings → Privacy &amp; Security → Calendars.
          </p>
        )}

        {adding && (
          <form
            className="mt-3 space-y-2 rounded-xl border border-line p-3"
            onSubmit={(e) => {
              e.preventDefault();
              addLink();
            }}
          >
            <input className={inputCls} placeholder="Name, e.g. Work" value={name} onChange={(e) => setName(e.target.value)} aria-label="Calendar name" />
            <input
              className={inputCls}
              placeholder="https://… or webcal://… (.ics)"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              aria-label="Calendar link"
              autoFocus
            />
            <p className="text-[12px] leading-relaxed text-ink-3">
              Copy the secret or private address (iCal / ICS) from your calendar’s settings. Anyone with this link can read the calendar, so Wisp keeps it in the system keychain.
            </p>
            <div className="flex justify-end gap-2">
              <Button type="button" variant="ghost" onClick={() => setAdding(false)}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={!url.trim() || busy !== null}>
                {busy === "ics" ? "Checking…" : "Add"}
              </Button>
            </div>
          </form>
        )}

        {!status.googleAvailable && !status.microsoftAvailable && (
          <p className="mt-3 text-[12px] leading-relaxed text-ink-3">
            Google and Microsoft calendars: add them to the Mac Calendar app (System Settings → Internet Accounts) and use Mac Calendar, or add their calendar link.
          </p>
        )}
      </Section>
    </div>
  );
}
