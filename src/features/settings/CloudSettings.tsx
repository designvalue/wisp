import { Check, Copy, KeyRound, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Section, Segmented, SettingRow, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { ChatGptStatus, CloudSettings as Settings, CloudTask, CloudView, McpInfo, ProviderConfig } from "../../types";

const PROVIDER: Record<string, { name: string; keyHint: string; modelHint: string }> = {
  anthropic: { name: "Claude (Anthropic)", keyHint: "From console.anthropic.com → API keys", modelHint: "claude-opus-5-5" },
  openai: { name: "OpenAI", keyHint: "From platform.openai.com → API keys", modelHint: "gpt-6.3-astra" },
  gemini: { name: "Gemini (Google)", keyHint: "From aistudio.google.com → API keys", modelHint: "gemini-4-hydrogen" },
  compatible: { name: "OpenAI-compatible server", keyHint: "Only if the server needs one", modelHint: "model name" },
  chatgpt: { name: "ChatGPT plan", keyHint: "", modelHint: "chosen after sign-in" },
};

const TASKS: { task: CloudTask; label: string }[] = [
  { task: "summary", label: "Summaries" },
  { task: "translate", label: "Translation" },
  { task: "ask", label: "Ask AI" },
  { task: "memory", label: "Memory suggestions" },
];

/**
 * Optional cloud AI with the user's own keys, and the MCP server (PRD §27).
 * Everything here is off by default; Wisp AI on this computer stays the default.
 */
export function CloudSettings() {
  const toast = useApp((s) => s.toast);
  const [view, setView] = useState<CloudView | null>(null);
  const [mcp, setMcp] = useState<McpInfo | null>(null);

  useEffect(() => {
    ipc.cloudSettings().then(setView).catch((e) => toast(errorMessage(e)));
    ipc.mcpInfo().then(setMcp).catch((e) => toast(errorMessage(e)));
  }, [toast]);

  if (!view) return null;
  const s = view.settings;
  const save = (next: Settings) => {
    setView({ ...view, settings: next });
    ipc.saveCloudSettings(next).then(setView).catch((e) => {
      toast(errorMessage(e));
      ipc.cloudSettings().then(setView).catch(() => {});
    });
  };
  const usable = s.providers.filter((p) => view.keys.includes(p.id) || (p.kind === "compatible" && p.baseUrl.trim()));
  const updateProvider = (p: ProviderConfig) => save({ ...s, providers: s.providers.map((x) => (x.id === p.id ? p : x)) });

  return (
    <div id="settings-cloud" className="space-y-10">
      <Section
        title="Cloud AI (optional)"
        description="Use your own API key with Claude, OpenAI, Gemini or a compatible server for some tasks. Off by default. Only text is sent, never audio, and Wisp asks before each meeting goes to a provider for the first time."
      >
        <SettingRow title="Allow external connections" hint="When off, everything runs on this computer.">
          <Switch checked={s.enabled} onChange={(v) => save({ ...s, enabled: v })} label="Allow external connections" />
        </SettingRow>
        {s.enabled && (
          <>
            <div className="mt-2 space-y-2">
              {s.providers.filter((p) => p.id === "chatgpt").map((p) => (
                <ChatGptCard key={p.id} p={p} onChange={updateProvider} onSignedIn={() => ipc.cloudSettings().then(setView)} />
              ))}
              {s.providers.filter((p) => p.id !== "chatgpt").map((p) => (
                <ProviderCard key={p.id} p={p} hasKey={view.keys.includes(p.id)} onChange={updateProvider} onKeys={setView} />
              ))}
            </div>
            <div className="mt-5 pb-1 text-[12.5px] font-medium text-ink-3">Where each task runs</div>
            {TASKS.map(({ task, label }) => (
              <SettingRow key={task} title={label}>
                <select
                  aria-label={`${label} runs on`}
                  value={s.routes[task]}
                  onChange={(e) => save({ ...s, routes: { ...s.routes, [task]: e.target.value } })}
                  className="h-8 rounded-lg border border-line bg-canvas px-2 text-[13px]"
                >
                  <option value="local">Wisp AI on this computer</option>
                  {usable.map((p) => (
                    <option key={p.id} value={p.id}>
                      {PROVIDER[p.id].name}
                    </option>
                  ))}
                </select>
              </SettingRow>
            ))}
            <div className="mt-5 pb-1 text-[12.5px] font-medium text-ink-3">Hide before sending</div>
            <SettingRow title="Email addresses">
              <Switch checked={s.redact.emails} onChange={(v) => save({ ...s, redact: { ...s.redact, emails: v } })} label="Hide email addresses" />
            </SettingRow>
            <SettingRow title="Phone numbers">
              <Switch checked={s.redact.phones} onChange={(v) => save({ ...s, redact: { ...s.redact, phones: v } })} label="Hide phone numbers" />
            </SettingRow>
            <SettingRow title="Speaker names" hint="Names you gave speakers become “person 1”, “person 2”… and are put back in the answer.">
              <Switch checked={s.redact.names} onChange={(v) => save({ ...s, redact: { ...s.redact, names: v } })} label="Hide speaker names" />
            </SettingRow>
            <SettingRow title="Meeting approvals" hint="Wisp asks again before sending any meeting.">
              <Button
                size="sm"
                onClick={() =>
                  ipc
                    .cloudForgetApprovals()
                    .then((n) => toast(n ? `Forgot ${n} approval${n === 1 ? "" : "s"}` : "No approvals to forget", "info"))
                    .catch((e) => toast(errorMessage(e)))
                }
              >
                Forget all
              </Button>
            </SettingRow>
          </>
        )}
      </Section>
      {mcp && <McpSection info={mcp} onChange={setMcp} />}
    </div>
  );
}

/** "Use your ChatGPT plan" (OpenAI's sign-in for open-source local apps). */
function ChatGptCard({ p, onChange, onSignedIn }: { p: ProviderConfig; onChange: (p: ProviderConfig) => void; onSignedIn: () => void }) {
  const toast = useApp((s) => s.toast);
  const [status, setStatus] = useState<ChatGptStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [models, setModels] = useState<string[] | null>(null);
  const [welcome, setWelcome] = useState(false);
  useEffect(() => {
    ipc.chatgptStatus().then(setStatus).catch(() => setStatus(null));
  }, []);
  useEffect(() => {
    if (status?.signedIn) ipc.testProvider("chatgpt").then(setModels).catch(() => setModels(null));
  }, [status?.signedIn]);

  const signIn = async () => {
    setBusy(true);
    try {
      const s = await ipc.chatgptSignIn();
      setStatus(s);
      onSignedIn();
      if (!s.welcomed) setWelcome(true);
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const signOut = async () => {
    setBusy(true);
    try {
      const confirmed = await ipc.chatgptSignOut();
      toast(confirmed ? "Signed out of ChatGPT" : "Signed out here. ChatGPT didn't confirm; you can disconnect Wisp in ChatGPT settings.", "info");
      setStatus(await ipc.chatgptStatus());
      onSignedIn();
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const manage = () => ipc.chatgptManageUsage().catch((e) => toast(errorMessage(e)));

  return (
    <div className="rounded-xl border border-line px-4 py-3 text-[13px]">
      <div className="flex items-center gap-2">
        <span className="text-[13.5px] font-medium">Use your ChatGPT plan</span>
        <span className="ml-auto text-[12px] text-ink-3">{status?.signedIn ? status.email ?? "Signed in" : "Not signed in"}</span>
      </div>
      <p className="mt-1 text-ink-3">
        Complete AI tasks you send to ChatGPT with usage included in your ChatGPT plan or credits balance. Wisp has no charges of its own.
      </p>
      {status?.signedIn ? (
        <div className="mt-2 space-y-2">
          <label className="block">
            <span className="text-ink-3">Model</span>
            <select
              value={p.model}
              onChange={(e) => onChange({ ...p, model: e.target.value })}
              className="mt-1 h-8 w-full rounded-lg border border-line bg-canvas px-2"
            >
              {!p.model && <option value="">Choose a model</option>}
              {(models ?? (p.model ? [p.model] : [])).map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </select>
          </label>
          <div className="flex gap-2">
            <Button size="sm" onClick={manage}>
              Manage usage
            </Button>
            <Button size="sm" variant="ghost" onClick={signOut} disabled={busy}>
              Sign out
            </Button>
          </div>
        </div>
      ) : (
        <div className="mt-2 flex items-center gap-2">
          <Button size="sm" variant="primary" onClick={signIn} disabled={busy}>
            {busy && <Loader2 size={13} className="animate-spin" />} Continue with ChatGPT
          </Button>
          {busy && <span className="text-ink-3">Finish signing in in your browser…</span>}
        </div>
      )}
      {welcome && (
        <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6">
          <div role="dialog" aria-modal="true" aria-labelledby="chatgpt-welcome" className="w-full max-w-sm rounded-2xl border border-line bg-canvas p-6 shadow-xl">
            <h1 id="chatgpt-welcome" className="text-[17px] font-semibold">
              You're using your ChatGPT plan
            </h1>
            <p className="mt-2 text-[13px] leading-relaxed text-ink-2">
              AI tasks you send to ChatGPT from Wisp use your ChatGPT plan. You can manage this usage in ChatGPT settings. Wisp still asks before each meeting is sent.
            </p>
            <div className="mt-4 flex justify-end">
              <Button
                variant="primary"
                autoFocus
                onClick={() => {
                  setWelcome(false);
                  ipc.chatgptWelcomed().catch(() => {});
                }}
              >
                Got it
              </Button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function ProviderCard({
  p,
  hasKey,
  onChange,
  onKeys,
}: {
  p: ProviderConfig;
  hasKey: boolean;
  onChange: (p: ProviderConfig) => void;
  onKeys: (v: CloudView) => void;
}) {
  const toast = useApp((s) => s.toast);
  const info = PROVIDER[p.id];
  const [key, setKey] = useState("");
  const [model, setModel] = useState(p.model);
  const [url, setUrl] = useState(p.baseUrl);
  const [models, setModels] = useState<string[] | null>(null);
  const [testing, setTesting] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => {
    setModel(p.model);
    setUrl(p.baseUrl);
  }, [p.model, p.baseUrl]);

  const saveKey = (value: string) =>
    ipc
      .setProviderKey(p.id, value)
      .then((v) => {
        onKeys(v);
        setKey("");
        toast(value ? "Key saved in the system keychain" : "Key removed", "info");
      })
      .catch((e) => toast(errorMessage(e)));
  const test = async () => {
    setTesting(true);
    try {
      const list = await ipc.testProvider(p.id);
      setModels(list);
      toast(`Connected. ${list.length} model${list.length === 1 ? "" : "s"} available.`, "info");
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setTesting(false);
    }
  };
  const ready = hasKey || (p.kind === "compatible" && p.baseUrl.trim());

  return (
    <div className="rounded-xl border border-line px-4 py-3">
      <button className="flex w-full items-center gap-2 text-left text-[13.5px]" onClick={() => setOpen(!open)} aria-expanded={open}>
        <KeyRound size={14} className="text-ink-3" />
        <span className="font-medium">{info.name}</span>
        <span className="ml-auto text-[12px] text-ink-3">{ready ? (p.model || info.modelHint) : "Not set up"}</span>
      </button>
      {open && (
        <div className="mt-3 space-y-2 text-[13px]">
          {p.kind === "compatible" && (
            <label className="block">
              <span className="text-ink-3">Server address</span>
              <input
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                onBlur={() => url !== p.baseUrl && onChange({ ...p, baseUrl: url.trim() })}
                placeholder="https://example.com/v1 or http://localhost:11434/v1"
                className="mt-1 h-8 w-full rounded-lg border border-line bg-canvas px-2"
              />
            </label>
          )}
          <div>
            <span className="text-ink-3">API key {hasKey && "· saved in the keychain"}</span>
            <div className="mt-1 flex gap-2">
              <input
                type="password"
                autoComplete="off"
                value={key}
                onChange={(e) => setKey(e.target.value)}
                placeholder={hasKey ? "••••••••  (enter a new key to replace it)" : info.keyHint}
                className="h-8 min-w-0 flex-1 rounded-lg border border-line bg-canvas px-2"
              />
              <Button size="sm" disabled={!key.trim()} onClick={() => saveKey(key)}>
                Save
              </Button>
              {hasKey && (
                <Button size="sm" variant="danger" onClick={() => saveKey("")}>
                  Remove
                </Button>
              )}
            </div>
          </div>
          <label className="block">
            <span className="text-ink-3">Model</span>
            <div className="mt-1 flex gap-2">
              <input
                list={`models-${p.id}`}
                value={model}
                onChange={(e) => setModel(e.target.value)}
                onBlur={() => model !== p.model && onChange({ ...p, model: model.trim() })}
                placeholder={info.modelHint}
                className="h-8 min-w-0 flex-1 rounded-lg border border-line bg-canvas px-2"
              />
              <datalist id={`models-${p.id}`}>{models?.map((m) => <option key={m} value={m} />)}</datalist>
              <Button size="sm" disabled={!ready || testing} onClick={test}>
                {testing ? <Loader2 size={13} className="animate-spin" /> : <Check size={13} />} Check
              </Button>
            </div>
          </label>
          <div className="flex gap-2">
            {(["priceIn", "priceOut"] as const).map((f) => (
              <label key={f} className="block flex-1">
                <span className="text-ink-3">{f === "priceIn" ? "Price in" : "Price out"} (US$ / million tokens, optional)</span>
                <input
                  type="number"
                  min={0}
                  step="0.01"
                  defaultValue={p[f] ?? ""}
                  onBlur={(e) => onChange({ ...p, [f]: e.target.value === "" ? null : Number(e.target.value) })}
                  className="mt-1 h-8 w-full rounded-lg border border-line bg-canvas px-2"
                />
              </label>
            ))}
          </div>
          <p className="text-[12px] text-ink-3">“Check” lists the models your key can use; it sends no meeting data.</p>
        </div>
      )}
    </div>
  );
}

function McpSection({ info, onChange }: { info: McpInfo; onChange: (i: McpInfo) => void }) {
  const toast = useApp((s) => s.toast);
  const [copied, setCopied] = useState(false);
  const s = info.settings;
  const save = (next: McpInfo["settings"]) =>
    ipc
      .saveMcpSettings(next)
      .then(onChange)
      .catch((e) => toast(errorMessage(e)));
  const snippet = JSON.stringify({ mcpServers: { wisp: { command: info.command, args: info.args } } }, null, 2);

  return (
    <Section
      title="Let AI apps use your meetings (MCP)"
      description="AI apps you run on this computer, like Claude Desktop or Claude Code, can read meetings you share with them. Off by default; audio is never available."
    >
      <SettingRow title="Allow AI apps" hint="Each use is listed in Settings → Privacy.">
        <Switch checked={s.enabled} onChange={(v) => save({ ...s, enabled: v })} label="Allow AI apps" />
      </SettingRow>
      {s.enabled && (
        <>
          <SettingRow
            title="Which meetings"
            hint={s.scope === "shared" ? `Only meetings you share from the meeting page (${info.shared.length} now).` : "Every meeting that isn't archived."}
          >
            <Segmented<"shared" | "all">
              label="Which meetings"
              value={s.scope}
              onChange={(v) => save({ ...s, scope: v })}
              options={[
                { label: "Shared only", value: "shared" },
                { label: "All", value: "all" },
              ]}
            />
          </SettingRow>
          <SettingRow title="Let them save summaries" hint="Saved as suggestions you review; Wisp checks them against the transcript and never replaces your edits.">
            <Switch checked={s.write} onChange={(v) => save({ ...s, write: v })} label="Let AI apps save summaries" />
          </SettingRow>
          <div className="mt-3 text-[13px]">
            <div className="flex items-center justify-between">
              <span className="text-ink-3">Add this to the AI app’s MCP settings</span>
              <Button
                size="sm"
                variant="ghost"
                onClick={() =>
                  navigator.clipboard.writeText(snippet).then(() => {
                    setCopied(true);
                    setTimeout(() => setCopied(false), 1500);
                  })
                }
              >
                {copied ? <Check size={13} /> : <Copy size={13} />} Copy
              </Button>
            </div>
            <pre className="mt-1 overflow-x-auto rounded-lg bg-panel px-3 py-2 text-[12px] leading-snug">{snippet}</pre>
          </div>
        </>
      )}
    </Section>
  );
}
