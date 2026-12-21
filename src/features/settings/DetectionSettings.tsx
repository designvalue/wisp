import { useEffect, useState } from "react";
import { Button, Section, SettingRow } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { CallApp, DetectionPolicy, DetectionStatus, Settings } from "../../types";

const POLICIES: { value: DetectionPolicy; label: string; hint: string }[] = [
  { value: "ask", label: "Ask me", hint: "When a call starts, Wisp asks before recording." },
  { value: "approved", label: "Record apps I choose", hint: "Records calls in apps set to Record and asks for the rest." },
  {
    value: "all",
    label: "Record every call",
    hint: "Records every call in a supported app. Make sure everyone in the call knows it’s being recorded.",
  },
  { value: "manual", label: "Only when I start it", hint: "Wisp doesn’t watch for calls. Start recording yourself." },
];

const END_AFTER = [
  { value: 15, label: "15 seconds" },
  { value: 30, label: "30 seconds" },
  { value: 60, label: "1 minute" },
  { value: 120, label: "2 minutes" },
  { value: 300, label: "5 minutes" },
];

type Choice = "ask" | "record" | "ignore";

const selectCls = "h-8 rounded-lg border border-line bg-canvas px-2 text-[13px]";

function statusLine(s: DetectionStatus | null): string | null {
  if (!s) return null;
  switch (s.state) {
    case "unsupported":
      return s.note;
    case "watching":
      return "Watching for calls.";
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
 * Meeting detection (FR-04) and recording policy (FR-05.01–04). Wisp notices
 * a call when a call app or browser starts using the microphone; opening an
 * app alone never counts.
 */
export function DetectionSettings({ settings }: { settings: Settings }) {
  const toast = useApp((s) => s.toast);
  const [policy, setPolicy] = useState<DetectionPolicy>("ask");
  const [endAfter, setEndAfter] = useState(60);
  const [allow, setAllow] = useState<string[]>([]);
  const [block, setBlock] = useState<string[]>([]);
  const [apps, setApps] = useState<CallApp[]>([]);
  const [status, setStatus] = useState<DetectionStatus | null>(null);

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
  const line = policy === "manual" ? null : statusLine(status);

  return (
    <Section
      title="Meeting detection"
      description="Wisp notices a call when Zoom, Teams, Slack, a browser or another call app starts using the microphone. Opening an app alone never starts a recording, and Wisp never joins the call."
    >
      <div>
        <SettingRow htmlFor="detect-policy" title="When a call starts" hint={POLICIES.find((p) => p.value === policy)?.hint}>
          <select
            id="detect-policy"
            className={selectCls}
            value={policy}
            onChange={(e) => {
              const v = e.target.value as DetectionPolicy;
              setPolicy(v);
              save("detection.policy", v);
            }}
          >
            {POLICIES.map((p) => (
              <option key={p.value} value={p.value}>
                {p.label}
              </option>
            ))}
          </select>
        </SettingRow>
        {policy !== "manual" && (
          <SettingRow
            htmlFor="detect-end"
            title="Stop when the call has been quiet for"
            hint="When the call app lets go of the microphone for this long, the recording of that call stops, even if you started it yourself. Shorter gaps, like rejoining, keep the same recording. Recordings with no call, like an in-person meeting, keep going."
          >
            <select
              id="detect-end"
              className={selectCls}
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
          </SettingRow>
        )}
        {policy === "ask" && (
          <SettingRow title="The question Wisp asks" hint="A small window at the top right that never takes focus from your call.">
            <Button size="sm" onClick={() => ipc.detectionPreview().catch((e) => toast(errorMessage(e)))}>
              Show a sample
            </Button>
          </SettingRow>
        )}
      </div>
      {line && <p className="mt-2 text-[12.5px] text-ink-3">{line}</p>}

      {policy !== "manual" && apps.length > 0 && (
        <div className="mt-4">
          <div className="mb-1.5 text-[13px] font-medium">Apps</div>
          <div className="grid grid-cols-2 gap-x-6">
            {apps.map((a) => (
              <label key={a.key} className="flex items-center justify-between gap-3 border-b border-line py-1.5 text-[13px]">
                <span>
                  {a.name}
                  {a.browser && <span className="ml-1.5 text-[11.5px] text-ink-3">browser</span>}
                </span>
                <select
                  aria-label={`${a.name}: when a call starts`}
                  className="h-7 rounded-md border border-line bg-canvas px-1.5 text-[12.5px]"
                  value={shown(a.key)}
                  onChange={(e) => choose(a.key, e.target.value as Choice)}
                >
                  {options.map((o) => (
                    <option key={o.value} value={o.value}>
                      {o.label}
                    </option>
                  ))}
                </select>
              </label>
            ))}
          </div>
        </div>
      )}
    </Section>
  );
}
