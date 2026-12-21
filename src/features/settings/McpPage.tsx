import { Check, ClipboardPaste, Copy, FileText, ListChecks, Plug, Search, Share2, Users } from "lucide-react";
import { useEffect, useState } from "react";
import { ChoiceCards, PageHero, Section, Segmented, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { McpInfo } from "../../types";

type AppKind = "claude" | "claudeCode" | "cursor" | "other";

/** What a connected AI app can do (src-tauri/src/mcp.rs), in plain words. */
const CAN: { icon: React.ReactNode; text: string }[] = [
  { icon: <ListChecks size={15} />, text: "List and search the meetings it can see" },
  { icon: <FileText size={15} />, text: "Read their transcripts, notes, summaries and action items" },
  { icon: <Users size={15} />, text: "See the speakers and the names you gave them" },
];

/**
 * Settings → MCP & connectors: Wisp's MCP server for AI apps on this
 * computer (off by default; audio is never shared), how to connect one,
 * and the copy-and-paste route that needs no setup.
 */
export function McpPage() {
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
  const count = s.scope === "all" ? "every meeting that isn’t archived" : `${info.shared.length} shared meeting${info.shared.length === 1 ? "" : "s"}`;

  return (
    <>
      <PageHero
        icon={<Plug size={26} />}
        tone={s.enabled ? "accent" : "neutral"}
        title={s.enabled ? "AI apps can read your meetings" : "Connect AI apps to your meetings"}
        action={<Switch checked={s.enabled} onChange={(v) => save({ ...s, enabled: v })} label="Allow AI apps" />}
      >
        {s.enabled
          ? `Apps like Claude Desktop or Cursor can read ${count}${s.write ? " and suggest summaries" : ""}. Audio is never shared.`
          : "Let apps like Claude Desktop or Cursor read meetings you choose, through MCP. Off: nothing is shared."}
      </PageHero>

      {s.enabled && (
        <>
          <Section plain title="Which meetings">
            <ChoiceCards<"shared" | "all">
              label="Which meetings"
              value={s.scope}
              onChange={(v) => save({ ...s, scope: v })}
              options={[
                {
                  value: "shared",
                  label: "Meetings I share",
                  hint: `Choose “Share with AI apps” in a meeting’s … menu. ${info.shared.length} shared now.`,
                  icon: <Share2 size={16} />,
                },
                { value: "all", label: "All meetings", hint: "Every meeting that isn’t archived.", icon: <Search size={16} /> },
              ]}
            />
          </Section>

          <Section title="What apps can do">
            <ul className="py-2">
              {CAN.map((c) => (
                <li key={c.text} className="flex items-center gap-3 py-1.5 text-[13.5px] text-ink-2">
                  <span className="text-ink-3">{c.icon}</span>
                  {c.text}
                </li>
              ))}
            </ul>
            <SettingRow
              htmlFor="mcp-write"
              title="Let them save summaries"
              hint="Saved as suggestions you review. Wisp checks each one against the transcript and never replaces your edits."
            >
              <Switch id="mcp-write" checked={s.write} onChange={(v) => save({ ...s, write: v })} />
            </SettingRow>
          </Section>

          <Section plain title="Connect an app">
            <div className="rounded-2xl border border-line bg-panel p-5">
              <Segmented<AppKind>
                label="App"
                value={app}
                onChange={setApp}
                options={[
                  { label: "Claude Desktop", value: "claude" },
                  { label: "Claude Code", value: "claudeCode" },
                  { label: "Cursor", value: "cursor" },
                  { label: "Other", value: "other" },
                ]}
              />
              <p className="mt-4 text-[13px] text-ink-2">{steps[app].how}</p>
              <div className="relative mt-3">
                <pre className="overflow-x-auto whitespace-pre-wrap break-all rounded-xl bg-canvas px-4 py-3 pr-20 font-mono text-[12px] leading-relaxed text-ink">
                  {steps[app].code}
                </pre>
                <button
                  onClick={() => copy(steps[app].code)}
                  className="absolute right-2 top-2 inline-flex h-7 items-center gap-1 rounded-lg border border-line bg-panel px-2 text-[12px] hover:bg-sunken"
                >
                  {copied ? <Check size={12} /> : <Copy size={12} />} {copied ? "Copied" : "Copy"}
                </button>
              </div>
            </div>
          </Section>
        </>
      )}

      <Section plain title="Without setting anything up">
        <div className="flex items-start gap-4 rounded-2xl border border-line bg-panel p-5">
          <span className="inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl bg-sunken text-ink-2">
            <ClipboardPaste size={18} />
          </span>
          <div className="min-w-0 text-[13px]">
            <div className="text-[14px]">Any AI chat, by copy and paste</div>
            <p className="mt-1 leading-relaxed text-ink-3">
              In a meeting’s … menu, choose “Summarize with another AI tool”. Wisp copies a prompt with the transcript; paste it
              into any AI chat, then paste the answer back. Wisp checks it against the transcript before saving.
            </p>
          </div>
        </div>
      </Section>
    </>
  );
}
