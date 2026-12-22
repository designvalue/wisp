import { AtSign, Brain, Check, ChevronDown, FileText, Gauge, Languages, Loader2, MessageCircle, Phone, Server, ShieldQuestion, UserRound } from "lucide-react";
import { useEffect, useState } from "react";
import clsx from "clsx";
import { BrandTile, type Brand } from "../../components/BrandLogo";
import { Button, Section, SettingRow, Switch } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { ChatGptStatus, CloudSettings as Settings, CloudTask, CloudView, ProviderConfig, SearchStatus } from "../../types";
import { AddonRow, ModelRow } from "./ModelRows";
import { useModels } from "./useModels";

const PROVIDER: Record<string, { name: string; brand: Brand | null; keyHint: string; modelHint: string }> = {
  anthropic: { name: "Claude", brand: "claude", keyHint: "From console.anthropic.com → API keys", modelHint: "claude-opus-5-5" },
  openai: { name: "OpenAI", brand: "openai", keyHint: "From platform.openai.com → API keys", modelHint: "gpt-6.3-astra" },
  gemini: { name: "Gemini", brand: "gemini", keyHint: "From aistudio.google.com → API keys", modelHint: "gemini-4-hydrogen" },
  compatible: { name: "Your own server", brand: null, keyHint: "Only if the server needs one", modelHint: "model name" },
  chatgpt: { name: "ChatGPT plan", brand: "openai", keyHint: "", modelHint: "chosen after sign-in" },
};

const TASKS: { task: CloudTask; label: string; icon: React.ReactNode }[] = [
  { task: "summary", label: "Summaries", icon: <FileText size={17} /> },
  { task: "translate", label: "Translation", icon: <Languages size={17} /> },
  { task: "ask", label: "Ask Wisp AI", icon: <MessageCircle size={17} /> },
  { task: "memory", label: "Suggesting what Wisp should know", icon: <Brain size={17} /> },
];

const fieldCls = "h-8 w-full rounded-lg border border-line bg-canvas px-2 text-[13px]";

/**
 * Settings → AI Models: the models on this computer (Wisp AI, Wisp Search)
 * and, optionally, online models with the user's own accounts (PRD §27).
 * Online models are off by default; Wisp AI on this computer stays the default.
 */
export function ModelsPage({ freeDisk }: { freeDisk: number | null }) {
  const ctl = useModels(freeDisk);
  const installed = ctl.llm.filter((m) => m.state.state === "installed");
  const speechInstalled = ctl.speech.some((m) => m.state.state === "installed");

  return (
    <>
      <p className="-mt-4 max-w-xl text-[14px] leading-relaxed text-ink-2">
        Every model Wisp uses, in one place. The ones on this computer send nothing anywhere; add an online model only if you
        want one for some tasks.
      </p>

      <Section plain title="Wisp Speech" description="Turns recordings into transcripts. Larger is more accurate but slower.">
        <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
          {ctl.speech.map((m) => (
            <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && !speechInstalled} />
          ))}
          <AddonRow ctl={ctl} />
        </ul>
      </Section>

      <Section plain title="Wisp AI" description="Writes notes and answers questions. Larger models write better notes but are slower and need more memory.">
        <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
          {ctl.llm.map((m) => (
            <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && installed.length === 0} />
          ))}
        </ul>
      </Section>

      <SearchModels ctl={ctl} />

      <OnlineModels />
    </>
  );
}

/** Wisp Search (FR-15.02): the small model behind search by meaning and Ask AI. */
function SearchModels({ ctl }: { ctl: ReturnType<typeof useModels> }) {
  const [status, setStatus] = useState<SearchStatus | null>(null);
  const key = ctl.search.map((m) => `${m.id}:${m.state.state}`).join();
  useEffect(() => {
    const load = () => ipc.searchStatus().then(setStatus).catch(() => {});
    load();
    const un = events.onSearchIndexed(load);
    const t = setInterval(load, 5000);
    return () => {
      clearInterval(t);
      un.then((f) => f());
    };
  }, [key]);
  if (!ctl.search.length) return null;
  return (
    <Section plain title="Wisp Search" description="Finds meetings by what was meant, not only exact words, and lets you ask Wisp AI about them.">
      <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
        {ctl.search.map((m) => (
          <ModelRow key={m.id} m={m} ctl={ctl} emphasize={false} selectable={false} />
        ))}
      </ul>
      {status?.model && (
        <p className="mt-2 flex items-center gap-1.5 text-[12.5px] text-ink-3" aria-live="polite">
          <Gauge size={13} />
          {status.pending > 0
            ? `Preparing search: ${status.indexedMeetings} meeting${status.indexedMeetings === 1 ? "" : "s"} ready, ${status.pending} to go.`
            : `${status.indexedMeetings} meeting${status.indexedMeetings === 1 ? "" : "s"} ready to search.`}
        </p>
      )}
    </Section>
  );
}

function OnlineModels() {
  const toast = useApp((s) => s.toast);
  const [view, setView] = useState<CloudView | null>(null);

  useEffect(() => {
    ipc.cloudSettings().then(setView).catch((e) => toast(errorMessage(e)));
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
  const online = TASKS.filter(({ task }) => s.routes[task] !== "local").length;
  // ChatGPT first, then the API-key accounts.
  const providers = [...s.providers].sort((a, b) => Number(b.id === "chatgpt") - Number(a.id === "chatgpt"));

  return (
    <>
      <Section
        plain
        title="Online models"
        description={
          s.enabled
            ? `${online === 0 ? "No task uses them yet." : `${online} of ${TASKS.length} tasks use them.`} Only text is sent, never audio, and Wisp asks before sending each meeting. Keys stay in the system keychain.`
            : "Use your own ChatGPT, Claude, OpenAI or Gemini account for some tasks. Off: everything runs on this computer."
        }
        action={<Switch checked={s.enabled} onChange={(v) => save({ ...s, enabled: v })} label="Use online models" />}
      >
        {s.enabled && (
          <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
            {providers.map((p) =>
              p.id === "chatgpt" ? (
                <ChatGptRow key={p.id} p={p} onChange={updateProvider} onSignedIn={() => ipc.cloudSettings().then(setView)} />
              ) : (
                <ProviderRow key={p.id} p={p} hasKey={view.keys.includes(p.id)} onChange={updateProvider} onKeys={setView} />
              ),
            )}
          </ul>
        )}
      </Section>

      {s.enabled && (
        <>
          <Section title="Where each task runs" description="Anything left on Wisp AI never leaves this computer.">
            {TASKS.map(({ task, label, icon }) => (
              <SettingRow key={task} icon={icon} title={label}>
                <select
                  aria-label={`${label} runs on`}
                  value={s.routes[task]}
                  onChange={(e) => save({ ...s, routes: { ...s.routes, [task]: e.target.value } })}
                  className="h-9 max-w-[240px] rounded-lg border border-line bg-canvas px-2.5 text-[13px]"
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
          </Section>

          <Section title="Hide before sending" description="Wisp replaces these in the text it sends and puts them back in the answer.">
            <SettingRow icon={<AtSign size={17} />} title="Email addresses">
              <Switch checked={s.redact.emails} onChange={(v) => save({ ...s, redact: { ...s.redact, emails: v } })} label="Hide email addresses" />
            </SettingRow>
            <SettingRow icon={<Phone size={17} />} title="Phone numbers">
              <Switch checked={s.redact.phones} onChange={(v) => save({ ...s, redact: { ...s.redact, phones: v } })} label="Hide phone numbers" />
            </SettingRow>
            <SettingRow icon={<UserRound size={17} />} title="Speaker names" hint="Names you gave speakers become “person 1”, “person 2”…">
              <Switch checked={s.redact.names} onChange={(v) => save({ ...s, redact: { ...s.redact, names: v } })} label="Hide speaker names" />
            </SettingRow>
            <SettingRow icon={<ShieldQuestion size={17} />} title="Meeting approvals" hint="Wisp asks again before sending any meeting.">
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
          </Section>
        </>
      )}
    </>
  );
}

/** One account in the list: logo, name, one line of status, and a control on the right. */
function AccountRow({
  brand,
  name,
  status,
  on,
  right,
  open,
  children,
  after,
}: {
  brand: Brand | null;
  name: string;
  status: string;
  on: boolean;
  right: React.ReactNode;
  /** Shows the settings in `children` under the row. */
  open: boolean;
  children?: React.ReactNode;
  after?: React.ReactNode;
}) {
  return (
    <li className="px-4 py-3">
      <div className="flex items-center gap-3">
        {brand ? (
          <BrandTile brand={brand} />
        ) : (
          <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-line bg-canvas text-ink-2">
            <Server size={17} />
          </span>
        )}
        <div className="min-w-0 flex-1">
          <div className="text-[14px] font-medium">{name}</div>
          <div className={clsx("flex min-w-0 items-center gap-1.5 text-[12.5px]", on ? "text-ok" : "text-ink-3")}>
            {on && <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-ok" />}
            <span className="truncate">{status}</span>
          </div>
        </div>
        {right}
      </div>
      {open && <div className="mt-3 space-y-2 pl-12 text-[13px]">{children}</div>}
      {after}
    </li>
  );
}

function Toggle({ open, onClick, label }: { open: boolean; onClick: () => void; label: string }) {
  return (
    <Button size="sm" variant="ghost" onClick={onClick} aria-expanded={open}>
      {label} <ChevronDown size={14} className={clsx("transition-transform", open && "rotate-180")} />
    </Button>
  );
}

/** "Use your ChatGPT plan" (OpenAI's sign-in for open-source local apps). */
function ChatGptRow({ p, onChange, onSignedIn }: { p: ProviderConfig; onChange: (p: ProviderConfig) => void; onSignedIn: () => void }) {
  const toast = useApp((s) => s.toast);
  const [status, setStatus] = useState<ChatGptStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [models, setModels] = useState<string[] | null>(null);
  const [welcome, setWelcome] = useState(false);
  const [open, setOpen] = useState(false);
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
      setOpen(false);
      onSignedIn();
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setBusy(false);
    }
  };
  const manage = () => ipc.chatgptManageUsage().catch((e) => toast(errorMessage(e)));
  const signedIn = !!status?.signedIn;

  return (
    <AccountRow
      brand="openai"
      name="ChatGPT plan"
      on={signedIn}
      open={signedIn && open}
      status={
        signedIn
          ? `${status?.email ?? "Signed in"}${p.model ? ` · ${p.model}` : ""}`
          : busy
            ? "Finish signing in in your browser…"
            : "Uses the usage included in your plan"
      }
      right={
        signedIn ? (
          <Toggle open={open} onClick={() => setOpen(!open)} label="Edit" />
        ) : (
          <Button size="sm" variant="primary" onClick={signIn} disabled={busy}>
            {busy && <Loader2 size={13} className="animate-spin" />} Continue with ChatGPT
          </Button>
        )
      }
      after={
        welcome && (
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
        )
      }
    >
      <>
          <label className="block">
            <span className="text-ink-3">Model</span>
            <select value={p.model} onChange={(e) => onChange({ ...p, model: e.target.value })} className={clsx(fieldCls, "mt-1")}>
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
            <Button size="sm" variant="danger" onClick={signOut} disabled={busy}>
              Sign Out
            </Button>
          </div>
      </>
    </AccountRow>
  );
}

function ProviderRow({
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
  const ready = !!(hasKey || (p.kind === "compatible" && p.baseUrl.trim()));
  const status = ready
    ? `Connected · ${p.model || info.modelHint}`
    : p.kind === "compatible"
      ? "Any server that speaks the OpenAI API, such as Ollama or LM Studio"
      : "Add your API key";

  return (
    <AccountRow
      brand={info.brand}
      name={info.name}
      on={ready}
      open={open}
      status={status}
      right={<Toggle open={open} onClick={() => setOpen(!open)} label={ready ? "Edit" : "Set up"} />}
    >
      <>
          {p.kind === "compatible" && (
            <label className="block">
              <span className="text-ink-3">Server address</span>
              <input
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                onBlur={() => url !== p.baseUrl && onChange({ ...p, baseUrl: url.trim() })}
                placeholder="https://example.com/v1 or http://localhost:11434/v1"
                className={clsx(fieldCls, "mt-1")}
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
                className={clsx(fieldCls, "min-w-0 flex-1")}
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
                className={clsx(fieldCls, "min-w-0 flex-1")}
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
                  className={clsx(fieldCls, "mt-1")}
                />
              </label>
            ))}
          </div>
          <p className="text-[12px] text-ink-3">“Check” lists the models your key can use; it sends no meeting data.</p>
      </>
    </AccountRow>
  );
}
