import { Check, Copy, ExternalLink } from "lucide-react";
import { useState, type ReactNode } from "react";
import { Button, inputCls } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";

type Provider = "google" | "microsoft";

/** A value to type exactly, with a copy button. */
function Value({ children }: { children: string }) {
  const [copied, setCopied] = useState(false);
  return (
    <span className="inline-flex max-w-full items-center gap-1 rounded-md border border-line bg-canvas py-0.5 pl-1.5 pr-0.5 align-middle font-mono text-[12px] text-ink">
      <span className="truncate">{children}</span>
      <button
        type="button"
        aria-label={`Copy ${children}`}
        title="Copy"
        onClick={() =>
          navigator.clipboard.writeText(children).then(() => {
            setCopied(true);
            setTimeout(() => setCopied(false), 1500);
          })
        }
        className="inline-flex h-5 w-5 shrink-0 items-center justify-center rounded text-ink-3 hover:bg-sunken hover:text-ink"
      >
        {copied ? <Check size={12} /> : <Copy size={12} />}
      </button>
    </span>
  );
}

/** A name on the provider's screen, to find and click. */
const UI = ({ children }: { children: ReactNode }) => <span className="font-medium text-ink">{children}</span>;

const STEPS: Record<Provider, { console: string; steps: ReactNode[]; note?: ReactNode }> = {
  google: {
    console: "Open Google Cloud",
    steps: [
      <>
        Create a project named <Value>Wisp</Value> in Google Cloud.
      </>,
      <>
        In <UI>APIs &amp; Services → Library</UI>, find <UI>Google Calendar API</UI> and click <UI>Enable</UI>.
      </>,
      <>
        In <UI>Google Auth Platform → Get started</UI>, name the app Wisp, use your email for both contacts, and choose audience{" "}
        <UI>External</UI>.
      </>,
      <>
        In <UI>Data access → Add or remove scopes</UI>, add <Value>https://www.googleapis.com/auth/calendar.readonly</Value> and save.
      </>,
      <>
        In <UI>Audience → Test users</UI>, add each Google account you’ll connect.
      </>,
      <>
        In <UI>Clients → Create client</UI>, choose <UI>Desktop app</UI>, name it Wisp and create it. Copy the client ID and client
        secret into the fields below.
      </>,
    ],
    note: (
      <>
        When you sign in, Google says it hasn’t verified the app. It’s your own app, so choose <UI>Continue</UI>. While the app is in
        testing, Google asks you to sign in again every 7 days.
      </>
    ),
  },
  microsoft: {
    console: "Open Microsoft Entra",
    steps: [
      <>
        In Microsoft Entra, open <UI>App registrations → New registration</UI>. A free personal Microsoft account works.
      </>,
      <>
        Name it <Value>Wisp</Value>. Under <UI>Supported account types</UI>, choose{" "}
        <UI>Accounts in any organizational directory and personal Microsoft accounts</UI>.
      </>,
      <>
        Under <UI>Redirect URI</UI>, choose <UI>Public client/native (mobile &amp; desktop)</UI>, enter <Value>http://localhost</Value>{" "}
        exactly, and click <UI>Register</UI>.
      </>,
      <>
        In <UI>API permissions → Add a permission → Microsoft Graph → Delegated permissions</UI>, add <Value>Calendars.Read</Value>.
      </>,
      <>
        In <UI>Authentication</UI>, set <UI>Allow public client flows</UI> to <UI>Yes</UI> and save.
      </>,
      <>
        On <UI>Overview</UI>, copy the <UI>Application (client) ID</UI> into the field below.
      </>,
    ],
    note: <>Work or school accounts may need an administrator to approve the app.</>,
  },
};

/**
 * Creating your own Google or Microsoft sign-in app, step by step, with the
 * exact values to copy, then the fields to paste the result into.
 */
export function ProviderSetup({
  provider,
  label,
  clientId,
  clientSecret,
  onClientId,
  onClientSecret,
  onSave,
  onCancel,
  saving,
}: {
  provider: Provider;
  label: string;
  clientId: string;
  clientSecret: string;
  onClientId: (v: string) => void;
  onClientSecret: (v: string) => void;
  onSave: () => void;
  onCancel: () => void;
  saving: boolean;
}) {
  const toast = useApp((s) => s.toast);
  const open = (page: "guide" | Provider) => ipc.calendarOpenGuide(page).catch((e) => toast(errorMessage(e)));
  const guide = STEPS[provider];
  const google = provider === "google";

  return (
    <form
      className="mt-3 rounded-2xl border border-line bg-panel"
      onSubmit={(e) => {
        e.preventDefault();
        onSave();
      }}
    >
      <div className="flex items-start justify-between gap-4 px-5 pb-3 pt-4">
        <div>
          <div className="text-[14px] font-medium">Set up {label} sign-in</div>
          <p className="mt-0.5 max-w-md text-[12.5px] leading-snug text-ink-3">
            This copy of Wisp needs its own {label} sign-in app. It’s free and takes about 5 minutes, once.
          </p>
        </div>
        <Button type="button" size="sm" onClick={() => open(provider)}>
          {guide.console} <ExternalLink size={13} />
        </Button>
      </div>

      <ol className="space-y-2.5 border-t border-dashed border-line px-5 py-4">
        {guide.steps.map((step, i) => (
          <li key={i} className="flex gap-3 text-[13px] leading-relaxed text-ink-2">
            <span className="mt-0.5 inline-flex h-5 w-5 shrink-0 items-center justify-center rounded-full bg-sunken text-[11px] font-medium tabular-nums text-ink-2">
              {i + 1}
            </span>
            <span className="min-w-0">{step}</span>
          </li>
        ))}
      </ol>
      {guide.note && <p className="px-5 pb-4 text-[12px] leading-snug text-ink-3">{guide.note}</p>}

      <div className="space-y-2 border-t border-dashed border-line px-5 py-4">
        <label className="block text-[12.5px] font-medium text-ink-2" htmlFor="cal-client-id">
          {google ? "Client ID" : "Application (client) ID"}
        </label>
        <input
          id="cal-client-id"
          className={inputCls}
          placeholder={google ? "…apps.googleusercontent.com" : "00000000-0000-0000-0000-000000000000"}
          value={clientId}
          onChange={(e) => onClientId(e.target.value)}
          autoFocus
          spellCheck={false}
        />
        {google && (
          <>
            <label className="block pt-1 text-[12.5px] font-medium text-ink-2" htmlFor="cal-client-secret">
              Client secret
            </label>
            <input
              id="cal-client-secret"
              className={inputCls}
              type="password"
              value={clientSecret}
              onChange={(e) => onClientSecret(e.target.value)}
              spellCheck={false}
            />
          </>
        )}
        <p className="text-[12px] text-ink-3">Kept in the system keychain on this computer.</p>
        <div className="flex items-center justify-between gap-2 pt-1">
          <button type="button" onClick={() => open("guide")} className="text-[12.5px] text-ink-3 hover:text-ink hover:underline">
            Full guide and troubleshooting
          </button>
          <div className="flex gap-2">
            <Button type="button" variant="ghost" onClick={onCancel}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!clientId.trim() || (google && !clientSecret.trim()) || saving}>
              Save and sign in
            </Button>
          </div>
        </div>
      </div>
    </form>
  );
}
