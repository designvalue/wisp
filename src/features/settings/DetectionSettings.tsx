import clsx from "clsx";
import { Hand, ListChecks, MessageCircleQuestion, Mic, Radio } from "lucide-react";
import { useEffect, useState } from "react";
import { AppIcon } from "../../components/AppIcon";
import { Button, ChoiceCards, Section, Segmented, ShortcutKeys, StatusStrip } from "../../components/ui";
import { useCallAppIcons } from "../../lib/appIcons";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { CallApp, DetectionPolicy, DetectionStatus, Settings } from "../../types";

const POLICIES: { value: DetectionPolicy; label: string; hint: string; title: string; icon: React.ReactNode }[] = [
  {
    value: "ask",
    label: "Ask me",
    hint: "When a call starts, a small window asks whether to record.",
    title: "Wisp asks when a call starts",
    icon: <MessageCircleQuestion size={16} />,
  },
  {
    value: "approved",
    label: "Record apps I choose",
    hint: "Records calls in apps set to Record below, and asks for the rest.",
    title: "Wisp records the apps you choose",
    icon: <ListChecks size={16} />,
  },
  {
    value: "all",
    label: "Record every call",
    hint: "Records every call in a supported app. Make sure everyone knows.",
    title: "Wisp records every call",
    icon: <Radio size={16} />,
  },
  {
    value: "manual",
    label: "Only when I start it",
    hint: "Wisp doesn’t watch for calls. You start each recording.",
    title: "You start every recording",
    icon: <Hand size={16} />,
  },
];

const END_AFTER = [
  { value: 15, label: "15 seconds" },
  { value: 30, label: "30 seconds" },
  { value: 60, label: "1 minute" },
  { value: 120, label: "2 minutes" },
  { value: 300, label: "5 minutes" },
];

type Choice = "ask" | "record" | "ignore";

function statusLine(s: DetectionStatus | null): string | null {
  if (!s) return null;
  switch (s.state) {
    case "unsupported":
      return s.note;
    case "watching":
      return "Watching for calls now.";
    case "potential":
    case "asking":
      return s.app ? `${s.app.name} is in a call.` : null;
    case "recording":
      return s.app ? `Recording the ${s.app.name} call.` : null;
    default:
      return null;
  }
}

/**
 * Meeting detection (FR-04) and recording policy (FR-05.01–04): the top of
 * Settings → Recording. Wisp notices a call when a call app or browser starts
 * using the microphone; opening an app alone never counts.
 */
export function DetectionSettings({ settings, children }: { settings: Settings; children?: React.ReactNode }) {
  const toast = useApp((s) => s.toast);
  const [policy, setPolicy] = useState<DetectionPolicy>("ask");
  const [endAfter, setEndAfter] = useState(60);
  const [allow, setAllow] = useState<string[]>([]);
  const [block, setBlock] = useState<string[]>([]);
  const [apps, setApps] = useState<CallApp[]>([]);
  const [status, setStatus] = useState<DetectionStatus | null>(null);
  const icons = useCallAppIcons();

  useEffect(() => {
    setPolicy((settings["detection.policy"] as DetectionPolicy | undefined) ?? "ask");
    setEndAfter((settings["detection.endAfterSecs"] as number | undefined) ?? 60);
    setAllow((settings["detection.allow"] as string[] | undefined) ?? []);
    setBlock((settings["detection.block"] as string[] | undefined) ?? []);
  }, [settings]);

  useEffect(() => {
    ipc.detectionApps().then(setApps).catch(() => {});
    ipc.detectionStatus().then(setStatus).catch(() => {});
    const un = events.onDetection(setStatus);
    return () => {
      un.then((f) => f());
    };
  }, []);

  const save = async (key: string, value: unknown) => {
    try {
      await ipc.setSetting(key, value);
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const choiceOf = (key: string): Choice => (block.includes(key) ? "ignore" : allow.includes(key) ? "record" : "ask");
  const choose = (key: string, c: Choice) => {
    const nextAllow = allow.filter((k) => k !== key).concat(c === "record" ? [key] : []);
    const nextBlock = block.filter((k) => k !== key).concat(c === "ignore" ? [key] : []);
    setAllow(nextAllow);
    setBlock(nextBlock);
    save("detection.allow", nextAllow);
    save("detection.block", nextBlock);
  };

  const options: { value: Choice; label: string }[] =
    policy === "approved"
      ? [
          { value: "ask", label: "Ask" },
          { value: "record", label: "Record" },
          { value: "ignore", label: "Ignore" },
        ]
      : policy === "all"
        ? [
            { value: "record", label: "Record" },
            { value: "ignore", label: "Ignore" },
          ]
        : [
            { value: "ask", label: "Ask" },
            { value: "ignore", label: "Ignore" },
          ];
  // Under "Record every call" an app is recorded unless ignored.
  const shown = (key: string): Choice => {
    const c = choiceOf(key);
    if (policy === "all") return c === "ignore" ? "ignore" : "record";
    if (policy === "ask" && c === "record") return "ask";
    return c;
  };
  const current = POLICIES.find((p) => p.value === policy) ?? POLICIES[0];
  const line = policy === "manual" ? null : statusLine(status);
  const watching = policy !== "manual" && !!status && ["watching", "potential", "asking", "recording"].includes(status.state);

  return (
    <>
      <StatusStrip
        icon={<Mic size={19} />}
        tone={watching ? "ok" : "neutral"}
        title={current.title}
        action={
          policy === "ask" ? (
            <Button size="sm" onClick={() => ipc.detectionPreview().catch((e) => toast(errorMessage(e)))}>
              Show the question
            </Button>
          ) : undefined
        }
      >
        <span className="inline-flex flex-wrap items-center gap-x-1.5 gap-y-1">
          {line && <span className="text-ink-2">{line}</span>}
          <span>Start or stop any time with</span>
          <ShortcutKeys />
        </span>
      </StatusStrip>

      <Section plain title="When a call starts" description="Wisp notices when a call app starts using the microphone. It never joins the call.">
        <ChoiceCards<DetectionPolicy>
          label="When a call starts"
          value={policy}
          onChange={(v) => {
            setPolicy(v);
            save("detection.policy", v);
          }}
          options={POLICIES.map((p) => ({ value: p.value, label: p.label, hint: p.hint, icon: p.icon }))}
        />
      </Section>

      {policy !== "manual" && apps.length > 0 && (
        <Section plain title="Call apps" description="Choose for each app. A browser counts when a call page uses the microphone.">
          <div className="rounded-2xl border border-line bg-panel">
            <ul className="grid grid-cols-2">
              {apps.map((a, i) => {
                const off = shown(a.key) === "ignore";
                return (
                  <li
                    key={a.key}
                    className={clsx(
                      "flex items-center gap-3 px-4 py-2.5 text-[13.5px]",
                      i % 2 === 0 && "border-r border-line",
                      i >= 2 && "border-t border-line",
                    )}
                  >
                    <AppIcon appKey={a.key} name={a.name} src={icons[a.key]} dim={off} />
                    <span title={a.browser ? `${a.name} (browser)` : a.name} className={clsx("min-w-0 flex-1 truncate", off && "text-ink-3")}>
                      {a.name}
                    </span>
                    <Segmented<Choice> label={`${a.name}: when a call starts`} value={shown(a.key)} options={options} onChange={(c) => choose(a.key, c)} />
                  </li>
                );
              })}
            </ul>
            <div className="flex items-center gap-4 border-t border-line px-4 py-3">
              <label htmlFor="detect-end" className="min-w-0 flex-1 text-[13.5px]">
                Stop when the call has been quiet for
                <span className="block text-[12px] text-ink-3">In-person meetings keep recording until you stop.</span>
              </label>
              <select
                id="detect-end"
                className="h-8 rounded-lg border border-line bg-canvas px-2 text-[13px]"
                value={endAfter}
                onChange={(e) => {
                  const v = Number(e.target.value);
                  setEndAfter(v);
                  save("detection.endAfterSecs", v);
                }}
              >
                {END_AFTER.map((o) => (
                  <option key={o.value} value={o.value}>
                    {o.label}
                  </option>
                ))}
              </select>
            </div>
          </div>
        </Section>
      )}

      {children}
    </>
  );
}
