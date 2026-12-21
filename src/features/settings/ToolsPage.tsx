import clsx from "clsx";
import { Check, ClipboardPaste, Copy } from "lucide-react";
import { useEffect, useState } from "react";
import { BrandLogo, type Brand } from "../../components/BrandLogo";
import { Section, Segmented, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { McpInfo } from "../../types";
import { CalendarSettings } from "../calendar/CalendarSettings";

type AppKind = "claude" | "claudeCode" | "cursor" | "other";

const APPS: { value: AppKind; label: string; brand: Brand }[] = [
  { value: "claude", label: "Claude Desktop", brand: "claude" },
  { value: "claudeCode", label: "Claude Code", brand: "claudeCode" },
  { value: "cursor", label: "Cursor", brand: "cursor" },
  { value: "other", label: "Other apps", brand: "mcp" },
];

/**
 * Settings → Tools: what Wisp connects to. Calendars it reads, and AI apps
 * that may read Wisp's meetings through MCP.
 */
export function ToolsPage() {
  return (
    <>
      <p className="-mt-4 max-w-xl text-[14px] leading-relaxed text-ink-2">
        Connect your calendars so Wisp knows your meetings, and let AI apps on this computer read the meetings you choose.
      </p>
      <CalendarSettings />
      <AiApps />
    </>
  );
}

/** Wisp's MCP server for AI apps on this computer (off by default; audio is never shared). */
function AiApps() {
  const toast = useApp((s) => s.toast);
  const [info, setInfo] = useState<McpInfo | null>(null);
  const [app, setApp] = useState<AppKind>("claude");
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    ipc.mcpInfo().then(setInfo).catch((e) => toast(errorMessage(e)));
  }, [toast]);
  if (!info) return null;

  const s = info.settings;
  const save = (next: McpInfo["settings"]) => {
    setInfo({ ...info, settings: next });
    ipc
      .saveMcpSettings(next)
      .then(setInfo)
      .catch((e) => toast(errorMessage(e)));
  };
  const json = JSON.stringify({ mcpServers: { wisp: { command: info.command, args: info.args } } }, null, 2);
  const cli = `claude mcp add wisp -- "${info.command}" ${info.args.join(" ")}`;
  const steps: Record<AppKind, { how: string; code: string }> = {
    claude: { how: "In Claude Desktop, open Settings → Developer → Edit Config, add this, save, and restart Claude.", code: json },
    claudeCode: { how: "Run this once in a terminal.", code: cli },
    cursor: { how: "In Cursor, open Settings → MCP → Add new global MCP server, add this and save.", code: json },
    other: { how: "Any app that runs MCP servers on this computer (stdio) can start Wisp with this.", code: json },
  };
  const copy = (text: string) =>
    navigator.clipboard.writeText(text).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    });
  const shared = `${info.shared.length} shared meeting${info.shared.length === 1 ? "" : "s"}`;

  return (
    <>
      <Section
        plain
        title="AI apps"
        description={
          s.enabled
            ? `Apps like Claude or Cursor can read ${s.scope === "all" ? "every meeting that isn’t archived" : shared}${s.write ? " and suggest summaries" : ""}, through MCP. Audio is never shared.`
            : "Let apps like Claude or Cursor read meetings you choose, through MCP. Off: nothing is shared."
        }
        action={<Switch checked={s.enabled} onChange={(v) => save({ ...s, enabled: v })} label="Let AI apps read meetings" />}
      >
        {s.enabled && (
          <div className="space-y-3">
            <div className="settings-card rounded-2xl border border-line bg-panel px-5 py-2">
              <SettingRow
                title="Which meetings"
                hint={s.scope === "all" ? "Every meeting that isn’t archived." : `Choose “Share with AI apps” in a meeting’s … menu. ${shared} now.`}
              >
                <Segmented<"shared" | "all">
                  label="Which meetings"
                  value={s.scope}
                  onChange={(v) => save({ ...s, scope: v })}
                  options={[
                    { label: "Shared", value: "shared" },
                    { label: "All", value: "all" },
                  ]}
                />
              </SettingRow>
              <SettingRow htmlFor="mcp-write" title="Let them save summaries" hint="Saved as suggestions you review, checked against the transcript. Your edits are never replaced.">
                <Switch id="mcp-write" checked={s.write} onChange={(v) => save({ ...s, write: v })} />
              </SettingRow>
            </div>
            <p className="px-1 text-[12.5px] text-ink-3">
              Apps can list and search these meetings, read their transcripts, notes, summaries and action items, and see speaker names.
            </p>

            <div className="rounded-2xl border border-line bg-panel p-5">
              <div className="text-[14px] font-medium">Connect an app</div>
              <div role="radiogroup" aria-label="App" className="mt-3 grid grid-cols-4 gap-2">
                {APPS.map((a) => (
                  <button
                    key={a.value}
                    role="radio"
                    aria-checked={app === a.value}
                    onClick={() => setApp(a.value)}
                    className={clsx(
                      "flex flex-col items-center gap-2 rounded-xl border px-2 py-3 text-[12.5px] transition-colors",
                      app === a.value ? "border-ink/25 bg-canvas text-ink" : "border-transparent text-ink-2 hover:bg-sunken",
                    )}
                  >
                    <BrandLogo brand={a.brand} size={22} />
                    {a.label}
                  </button>
                ))}
              </div>
              <p className="mt-4 text-[13px] text-ink-2">{steps[app].how}</p>
              <div className="relative mt-3">
                <pre className="overflow-x-auto whitespace-pre-wrap break-all rounded-xl bg-canvas px-4 py-3 pr-20 font-mono text-[12px] leading-relaxed text-ink">{steps[app].code}</pre>
                <button
                  onClick={() => copy(steps[app].code)}
                  className="absolute right-2 top-2 inline-flex h-7 items-center gap-1 rounded-lg border border-line bg-panel px-2 text-[12px] hover:bg-sunken"
                >
                  {copied ? <Check size={12} /> : <Copy size={12} />} {copied ? "Copied" : "Copy"}
                </button>
              </div>
            </div>
          </div>
        )}
      </Section>

      <div className="flex items-start gap-3 rounded-2xl border border-dashed border-line px-4 py-3.5">
        <ClipboardPaste size={17} className="mt-0.5 shrink-0 text-ink-3" />
        <p className="text-[13px] leading-relaxed text-ink-3">
          <span className="text-ink-2">No app to connect?</span> In a meeting’s … menu, choose “Summarize with another AI tool”. Wisp copies a prompt with the
          transcript for any AI chat, and checks the answer you paste back before saving it.
        </p>
      </div>
    </>
  );
}
