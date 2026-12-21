import { useEffect, useState } from "react";
import { MoreOptions, Section, Segmented, SettingRow, Switch } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AiInfo, SearchStatus, Settings } from "../../types";
import { ModelRow } from "./ModelRows";
import { useModels } from "./useModels";

type Profile = "efficient" | "balanced" | "maximum";

const PROFILE_HINT: Record<Profile, string> = {
  efficient: "Uses fewer cores and less memory; long meetings are split into more parts.",
  balanced: "A good mix of speed and quality for most computers.",
  maximum: "Uses every core and the largest working space for long meetings. Runs on battery too.",
};

/**
 * Wisp AI (FR-07/FR-08): model choice, hardware profile, battery behaviour,
 * output language and default meeting type. Everything runs on this computer.
 */
export function AiSettings({ settings, freeDisk }: { settings: Settings; freeDisk: number | null }) {
  const toast = useApp((s) => s.toast);
  const ctl = useModels(freeDisk);
  const [info, setInfo] = useState<AiInfo | null>(null);
  const [auto, setAuto] = useState(true);
  const [liveNotes, setLiveNotes] = useState<boolean | null>(null);
  const [profile, setProfile] = useState<Profile>("balanced");
  const [waitForPower, setWaitForPower] = useState(true);
  const [gpu, setGpu] = useState(true);
  const [threads, setThreads] = useState(0);
  const [language, setLanguage] = useState("auto");
  const [template, setTemplate] = useState("general");

  const refreshInfo = () => ipc.aiInfo().then(setInfo).catch(() => {});
  useEffect(() => {
    refreshInfo();
  }, [ctl.llm.map((m) => `${m.id}:${m.state.state}:${m.selected}`).join()]);

  useEffect(() => {
    const p = (settings["ai.profile"] as Profile | undefined) ?? "balanced";
    setAuto((settings["ai.auto"] as boolean | undefined) ?? true);
    setLiveNotes((settings["ai.liveNotes"] as boolean | undefined) ?? null);
    setProfile(p);
    setWaitForPower((settings["ai.waitForPower"] as boolean | undefined) ?? p !== "maximum");
    setGpu((settings["ai.gpu"] as boolean | undefined) ?? true);
    setThreads((settings["ai.threads"] as number | undefined) ?? 0);
    setLanguage((settings["ai.language"] as string | undefined) ?? "auto");
    setTemplate((settings["ai.template"] as string | undefined) ?? "general");
  }, [settings]);

  const save = (key: string, value: unknown) =>
    ipc
      .setSetting(key, value)
      .then(refreshInfo)
      .catch((e) => toast(errorMessage(e)));
  const installed = ctl.llm.filter((m) => m.state.state === "installed");
  const threadOptions = info ? [0, ...[2, 4, 6, 8, 12, 16].filter((n) => n <= info.cpuThreads)] : [0];

  return (
    <div id="settings-ai" className="space-y-10">
      <Section
        title="Meeting notes"
        description="Wisp AI writes a summary, the decisions and a to-do list from the transcript, on this computer. Nothing is sent anywhere."
      >
          <SettingRow
            htmlFor="ai-auto"
            title="Write notes automatically"
            hint="As soon as the transcript is ready. Otherwise use Summarize on a meeting."
          >
            <Switch
              id="ai-auto"
              checked={auto}
              onChange={(v) => {
                setAuto(v);
                save("ai.auto", v);
              }}
            />
          </SettingRow>
          <SettingRow
            htmlFor="ai-live"
            title="Take notes during the meeting"
            hint="Every few minutes while recording, from the live transcript. Uses more battery and memory."
          >
            <Switch
              id="ai-live"
              checked={liveNotes ?? info?.liveNotesDefault ?? false}
              onChange={(v) => {
                setLiveNotes(v);
                save("ai.liveNotes", v);
              }}
            />
          </SettingRow>
          <SettingRow htmlFor="ai-language" title="Language of the notes" hint="Same as the meeting, or always one language.">
            <select
              id="ai-language"
              value={language}
              onChange={(e) => {
                setLanguage(e.target.value);
                save("ai.language", e.target.value);
              }}
              className="h-9 rounded-lg border border-line bg-canvas px-2.5 text-sm"
            >
              {LANGUAGE_HINTS.map((l) => (
                <option key={l.code} value={l.code === "auto" ? "auto" : l.label}>
                  {l.code === "auto" ? "Same as the meeting" : l.label}
                </option>
              ))}
            </select>
          </SettingRow>
          <SettingRow htmlFor="ai-template" title="Usual kind of meeting" hint="What the notes focus on. You can change it on each meeting.">
            <select
              id="ai-template"
              value={template}
              onChange={(e) => {
                setTemplate(e.target.value);
                save("ai.template", e.target.value);
              }}
              className="h-9 rounded-lg border border-line bg-canvas px-2.5 text-sm"
            >
              {(info?.templates ?? [])
                .filter((t) => t.id !== "custom")
                .map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.name}
                  </option>
                ))}
            </select>
          </SettingRow>
      </Section>
      <MoreOptions open={ctl.llm.length > 0 && installed.length === 0}>
        <Section
          plain
          title="AI model"
          description="Download one once. Larger models write better notes but are slower and need more memory."
        >
        {info && !info.engineAvailable && (
          <p className="mb-3 rounded-lg bg-rec/5 px-3 py-2 text-[13px] text-rec">
            The AI engine is missing from this copy of Wisp. Reinstall Wisp to restore it.
          </p>
        )}
        <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
          {ctl.llm.map((m) => (
            <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && installed.length === 0} />
          ))}
        </ul>
        {info?.planError && <p className="mt-2 text-[12.5px] text-rec">{info.planError}</p>}

        </Section>
        <Section title="Speed and battery">
          <div className="py-2 text-[13.5px]">
            <div className="flex items-center justify-between gap-6">
              <span>Performance</span>
              <Segmented<Profile>
                label="Performance profile"
                value={profile}
                onChange={(p) => {
                  setProfile(p);
                  save("ai.profile", p);
                }}
                options={[
                  { label: "Efficient", value: "efficient" },
                  { label: "Balanced", value: "balanced" },
                  { label: "Maximum", value: "maximum" },
                ]}
              />
            </div>
            <p className="mt-1 text-[12px] text-ink-3">
              {PROFILE_HINT[profile]}
              
            </p>
          </div>
          <SettingRow
            htmlFor="ai-power"
            title="Wait until plugged in"
            hint={`Summaries made on battery wait for power; you can still run one now from the meeting.${info?.onBattery ? " This computer is on battery right now." : ""}`}
          >
            <Switch
              id="ai-power"
              checked={waitForPower}
              onChange={(v) => {
                setWaitForPower(v);
                save("ai.waitForPower", v);
              }}
            />
          </SettingRow>
          {info?.gpu && (
            <SettingRow htmlFor="ai-gpu" title={`Use the graphics processor (${info.gpu})`} hint="Much faster. Turn off only if summaries fail or the computer gets hot.">
              <Switch
                id="ai-gpu"
                checked={gpu}
                onChange={(v) => {
                  setGpu(v);
                  save("ai.gpu", v);
                }}
              />
            </SettingRow>
          )}
          <SettingRow htmlFor="ai-threads" title="Processor cores to use" hint="Automatic follows Performance.">
            <select
              id="ai-threads"
              value={threads}
              onChange={(e) => {
                const n = Number(e.target.value);
                setThreads(n);
                save("ai.threads", n);
              }}
              className="h-9 rounded-lg border border-line bg-canvas px-2.5 text-sm"
            >
              {threadOptions.map((n) => (
                <option key={n} value={n}>
                  {n === 0 ? "Automatic" : n}
                </option>
              ))}
            </select>
          </SettingRow>
        </Section>
        <SearchModelSection ctl={ctl} />
      </MoreOptions>
    </div>
  );
}

/** Wisp Search (FR-15.02): the small model behind search by meaning and Ask AI. */
function SearchModelSection({ ctl }: { ctl: ReturnType<typeof useModels> }) {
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
    <Section
      plain
      title="Smart search"
      description="Finds meetings by what was meant, not only exact words, and lets you ask Wisp AI about your meetings."
    >
      <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
        {ctl.search.map((m) => (
          <ModelRow key={m.id} m={m} ctl={ctl} emphasize={false} selectable={false} />
        ))}
      </ul>
      {status?.model && (
        <p className="mt-2 text-[12.5px] text-ink-3" aria-live="polite">
          {status.pending > 0
            ? `Preparing search: ${status.indexedMeetings} meeting${status.indexedMeetings === 1 ? "" : "s"} ready, ${status.pending} to go.`
            : `${status.indexedMeetings} meeting${status.indexedMeetings === 1 ? "" : "s"} ready to search.`}
        </p>
      )}
    </Section>
  );
}
