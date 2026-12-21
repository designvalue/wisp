import { Link2, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { BrandTile, type Brand } from "../../components/BrandLogo";
import { Button, Section, Switch, inputCls } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import { ProviderSetup } from "./ProviderSetup";
import type { CalendarSource, CalendarStatus } from "../../types";

type Provider = "google" | "microsoft";
const PROVIDER_LABEL: Record<Provider, string> = { google: "Google", microsoft: "Microsoft" };

const KIND: Record<CalendarSource["kind"], { label: string; brand: Brand | null }> = {
  macos: { label: "Mac Calendar", brand: "apple" },
  ics: { label: "Calendar link", brand: null },
  google: { label: "Google Calendar", brand: "googleCalendar" },
  microsoft: { label: "Outlook / Microsoft 365", brand: "microsoft" },
};

function synced(s: CalendarSource): string {
  if (s.error) return s.error;
  if (!s.enabled) return "Off";
  if (!s.lastSync) return "Not synced yet";
  const mins = Math.round((Date.now() - new Date(s.lastSync).getTime()) / 60_000);
  const when = mins < 1 ? "just now" : mins < 60 ? `${mins} min ago` : new Date(s.lastSync).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return `${s.events} ${s.events === 1 ? "event" : "events"} · synced ${when}`;
}

function Tile({ brand }: { brand: Brand | null }) {
  return brand ? (
    <BrandTile brand={brand} />
  ) : (
    <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-line bg-canvas text-ink-2">
      <Link2 size={17} />
    </span>
  );
}

/** One calendar service in the list: logo, name, one line, and its control. */
function Row({ brand, name, line, error, children }: { brand: Brand | null; name: string; line: string; error?: boolean; children: React.ReactNode }) {
  return (
    <li className="flex items-center gap-3 px-4 py-3">
      <Tile brand={brand} />
      <div className="min-w-0 flex-1">
        <div className="truncate text-[14px] font-medium">{name}</div>
        <div title={line} className={`truncate text-[12.5px] ${error ? "text-rec" : "text-ink-3"}`}>
          {line}
        </div>
      </div>
      {children}
    </li>
  );
}

/**
 * Settings → Tools → Calendars (FR-18.01): read-only, off until connected.
 * Events show on Home, name recordings, and offer attendee names when
 * naming speakers.
 */
export function CalendarSettings() {
  const toast = useApp((s) => s.toast);
  const section = useApp((s) => (s.route.name === "settings" ? s.route.section : undefined));
  const [status, setStatus] = useState<CalendarStatus | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [url, setUrl] = useState("");
  // Setting up a sign-in app (builds without one built in).
  const [setupFor, setSetupFor] = useState<Provider | null>(null);
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");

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

  const signIn = (p: Provider) => {
    const setup = p === "google" ? status?.googleSetup : status?.microsoftSetup;
    if (setup === "none") {
      setSetupFor(p);
      return;
    }
    run(p, () => ipc.calendarConnect(p), `${PROVIDER_LABEL[p]} calendar connected`);
  };

  const saveApp = async () => {
    if (!setupFor) return;
    const p = setupFor;
    const saved = await run(`app-${p}`, () => ipc.calendarSetApp(p, clientId, p === "google" ? clientSecret : undefined));
    if (!saved) return;
    setSetupFor(null);
    setClientId("");
    setClientSecret("");
    run(p, () => ipc.calendarConnect(p), `${PROVIDER_LABEL[p]} calendar connected`);
  };

  if (!status) return null;
  const own = (["google", "microsoft"] as Provider[]).filter((p) => (p === "google" ? status.googleSetup : status.microsoftSetup) === "own");
  const has = (kind: CalendarSource["kind"]) => status.sources.some((s) => s.kind === kind);
  const connectSystem = () => run("system", () => ipc.calendarConnect("system"), "Mac Calendar connected");
  const waiting = busy === "google" || busy === "microsoft";

  return (
    <div id="settings-calendars" className="scroll-mt-6">
      <Section
        plain
        title="Calendars"
        description="See what’s coming up on Home, name recordings after the event, and get attendee names for speakers. Read only, and never sent to online models."
        action={
          status.sources.length > 0 && (
            <Button size="sm" variant="ghost" disabled={busy !== null} onClick={() => run("sync", () => ipc.calendarSync())}>
              <RefreshCw size={14} className={busy === "sync" ? "animate-spin" : ""} /> Sync now
            </Button>
          )
        }
      >
        <div className="space-y-3">
          {status.sources.length > 0 && (
            <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
              {status.sources.map((s) => (
                <Row key={s.id} brand={KIND[s.kind].brand} name={s.name} line={`${s.kind !== "macos" ? `${KIND[s.kind].label} · ` : ""}${synced(s)}`} error={!!s.error}>
                  {s.kind === "macos" && s.error && status.systemAccess !== "granted" && (
                    <Button size="sm" disabled={busy !== null} onClick={connectSystem}>
                      {busy === "system" ? "Waiting for macOS…" : "Reconnect"}
                    </Button>
                  )}
                  <Switch id={`cal-${s.id}`} checked={s.enabled} disabled={busy !== null} onChange={(v) => run(s.id, () => ipc.calendarSetEnabled(s.id, v))} label={`Use ${s.name}`} />
                  <button
                    onClick={() => run(s.id, () => ipc.calendarRemove(s.id), "Calendar disconnected")}
                    disabled={busy !== null}
                    aria-label={`Disconnect ${s.name}`}
                    title="Disconnect"
                    className="rounded-md p-1.5 text-ink-3 hover:bg-sunken hover:text-rec"
                  >
                    <Trash2 size={14} />
                  </button>
                </Row>
              ))}
            </ul>
          )}

          <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
            <Row brand="googleCalendar" name="Google Calendar" line={busy === "google" ? "Finish signing in in your browser…" : "Sign in with your Google account"}>
              <Button size="sm" disabled={busy !== null} onClick={() => signIn("google")}>
                {has("google") ? "Add another" : "Connect"}
              </Button>
            </Row>
            <Row brand="microsoft" name="Outlook / Microsoft 365" line={busy === "microsoft" ? "Finish signing in in your browser…" : "Sign in with your work or personal account"}>
              <Button size="sm" disabled={busy !== null} onClick={() => signIn("microsoft")}>
                {has("microsoft") ? "Add another" : "Connect"}
              </Button>
            </Row>
            {status.systemAvailable && !has("macos") && (
              <Row
                brand="apple"
                name="Mac Calendar"
                line={status.systemAccess === "denied" ? "Access is off. Turn it on in System Settings → Privacy & Security → Calendars." : "Every calendar already on this Mac"}
              >
                <Button size="sm" disabled={busy !== null} onClick={connectSystem}>
                  {busy === "system" ? "Waiting for macOS…" : "Connect"}
                </Button>
              </Row>
            )}
            <li className="px-4 py-3">
              <div className="flex items-center gap-3">
                <Tile brand={null} />
                <div className="min-w-0 flex-1">
                  <div className="text-[14px] font-medium">Calendar link</div>
                  <div className="truncate text-[12.5px] text-ink-3">Any calendar with a private iCal (.ics) address</div>
                </div>
                {!adding && (
                  <Button size="sm" disabled={busy !== null} onClick={() => setAdding(true)}>
                    Add
                  </Button>
                )}
              </div>
              {adding && (
                <form
                  className="mt-3 space-y-2 pl-12"
                  onSubmit={(e) => {
                    e.preventDefault();
                    addLink();
                  }}
                >
                  <input className={inputCls} placeholder="Name, e.g. Work" value={name} onChange={(e) => setName(e.target.value)} aria-label="Calendar name" />
                  <input className={inputCls} placeholder="https://… or webcal://… (.ics)" value={url} onChange={(e) => setUrl(e.target.value)} aria-label="Calendar link" autoFocus />
                  <p className="text-[12px] leading-relaxed text-ink-3">
                    Copy the secret or private address from your calendar’s settings. Anyone with this link can read the calendar, so Wisp keeps it in the system keychain.
                  </p>
                  <div className="flex justify-end gap-2">
                    <Button type="button" variant="ghost" size="sm" onClick={() => setAdding(false)}>
                      Cancel
                    </Button>
                    <Button type="submit" variant="primary" size="sm" disabled={!url.trim() || busy !== null}>
                      {busy === "ics" ? "Checking…" : "Add"}
                    </Button>
                  </div>
                </form>
              )}
            </li>
          </ul>
        </div>

        {waiting && <p className="mt-2 text-[12px] text-ink-3">A browser tab opened. Sign in there and allow read-only calendar access; Wisp waits up to 5 minutes.</p>}

        {setupFor && (
          <ProviderSetup
            provider={setupFor}
            label={PROVIDER_LABEL[setupFor]}
            clientId={clientId}
            clientSecret={clientSecret}
            onClientId={setClientId}
            onClientSecret={setClientSecret}
            onSave={saveApp}
            onCancel={() => setSetupFor(null)}
            saving={busy !== null}
          />
        )}

        {own.length > 0 && !setupFor && (
          <p className="mt-3 text-[12px] text-ink-3">
            {own.map((p, i) => (
              <span key={p}>
                {i > 0 && " · "}
                {PROVIDER_LABEL[p]} sign-in uses your own app.{" "}
                <button className="text-ink-2 hover:text-ink hover:underline" onClick={() => run(`app-${p}`, () => ipc.calendarClearApp(p), `${PROVIDER_LABEL[p]} app removed`)}>
                  Remove
                </button>
              </span>
            ))}
          </p>
        )}
      </Section>
    </div>
  );
}
