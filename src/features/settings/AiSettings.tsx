import { BatteryCharging, Cpu, Download, Feather, FileText, Gauge, Languages, MonitorCog, Radio, Rocket, Scale, Sparkles, TriangleAlert, Zap } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, ChoiceCards, MoreOptions, PageHero, Section, SettingRow, Switch } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AiInfo, SearchStatus, Settings } from "../../types";
import { ModelRow } from "./ModelRows";
import { useModels } from "./useModels";

type Profile = "efficient" | "balanced" | "maximum";

const PROFILES: { value: Profile; label: string; hint: string; icon: React.ReactNode }[] = [
  { value: "efficient", label: "Efficient", hint: "Fewer cores and less memory; long meetings are split into more parts.", icon: <Feather size={16} /> },
  { value: "balanced", label: "Balanced", hint: "A good mix of speed and quality for most computers.", icon: <Scale size={16} /> },
  { value: "maximum", label: "Maximum", hint: "Every core and the most working space. Runs on battery too.", icon: <Rocket size={16} /> },
];

const selectCls = "h-9 max-w-[220px] rounded-lg border border-line bg-canvas px-2.5 text-sm";

/**
 * Settings → AI notes (FR-07/FR-08): where Wisp AI stands, what the notes
 * look like, when they're written, performance, and the models.
 * Everything runs on this computer.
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
  const inUse = installed.find((m) => m.selected) ?? installed[0] ?? null;
  const recommended = ctl.llm.find((m) => m.recommended) ?? ctl.llm[0] ?? null;
  const threadOptions = info ? [0, ...[2, 4, 6, 8, 12, 16].filter((n) => n <= info.cpuThreads)] : [0];
  const missingEngine = info && !info.engineAvailable;

  return (
    <>
      <PageHero
        icon={missingEngine ? <TriangleAlert size={26} /> : <Sparkles size={26} />}
        tone={missingEngine ? "warn" : inUse ? "ok" : "accent"}
        title={missingEngine ? "The AI engine is missing" : inUse ? "Wisp AI writes your notes" : "Download Wisp AI to get notes"}
        action={
          !missingEngine && !inUse && recommended ? (
            <Button variant="primary" onClick={() => ctl.download([recommended])}>
              <Download size={14} /> Download
            </Button>
          ) : undefined
        }
      >
        {missingEngine
          ? "It’s missing from this copy of Wisp. Reinstall Wisp to restore it."
          : inUse
            ? `A summary, decisions and to-dos from each transcript, using ${inUse.name} on this computer. Nothing is sent anywhere.`
            : "A summary, decisions and to-dos from each transcript, written on this computer. A one-time download."}
      </PageHero>
      {info?.planError && <p className="-mt-6 text-[12.5px] text-rec">{info.planError}</p>}

      <Section title="The notes">
        <SettingRow htmlFor="ai-template" icon={<FileText size={17} />} title="Usual kind of meeting" hint="What the notes focus on. You can change it on each meeting.">
          <select
            id="ai-template"
            value={template}
            onChange={(e) => {
              setTemplate(e.target.value);
              save("ai.template", e.target.value);
            }}
            className={selectCls}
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
        <SettingRow htmlFor="ai-language" icon={<Languages size={17} />} title="Language of the notes" hint="Same as the meeting, or always one language.">
          <select
            id="ai-language"
            value={language}
            onChange={(e) => {
              setLanguage(e.target.value);
              save("ai.language", e.target.value);
            }}
            className={selectCls}
          >
            {LANGUAGE_HINTS.map((l) => (
              <option key={l.code} value={l.code === "auto" ? "auto" : l.label}>
                {l.code === "auto" ? "Same as the meeting" : l.label}
              </option>
            ))}
          </select>
        </SettingRow>
      </Section>

      <Section title="When notes are written">
        <SettingRow htmlFor="ai-auto" icon={<Zap size={17} />} title="Write notes automatically" hint="As soon as the transcript is ready. Otherwise use Summarize on a meeting.">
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
          icon={<Radio size={17} />}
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
        <SettingRow
          htmlFor="ai-power"
          icon={<BatteryCharging size={17} />}
          title="Wait until plugged in"
          hint={`Notes made on battery wait for power; you can still run one now from the meeting.${info?.onBattery ? " On battery right now." : ""}`}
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
      </Section>

      <Section plain title="Performance" description="How much of this computer Wisp AI may use while it writes.">
        <ChoiceCards<Profile>
          label="Performance"
          columns={3}
          value={profile}
          onChange={(p) => {
            setProfile(p);
            save("ai.profile", p);
          }}
          options={PROFILES}
        />
        <div className="mt-3">
          <MoreOptions label="Graphics and cores">
            <div className="settings-card -mt-1 rounded-2xl border border-line bg-panel px-5 py-1">
              {info?.gpu && (
                <SettingRow htmlFor="ai-gpu" icon={<MonitorCog size={17} />} title={`Use the graphics processor (${info.gpu})`} hint="Much faster. Turn off only if notes fail or the computer gets hot.">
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
              <SettingRow htmlFor="ai-threads" icon={<Cpu size={17} />} title="Processor cores to use" hint="Automatic follows Performance.">
                <select
                  id="ai-threads"
                  value={threads}
                  onChange={(e) => {
                    const n = Number(e.target.value);
                    setThreads(n);
                    save("ai.threads", n);
                  }}
                  className={selectCls}
                >
                  {threadOptions.map((n) => (
                    <option key={n} value={n}>
                      {n === 0 ? "Automatic" : n}
                    </option>
                  ))}
                </select>
              </SettingRow>
            </div>
          </MoreOptions>
        </div>
      </Section>

      <Section plain title="AI models" description="Download one once. Larger models write better notes but are slower and need more memory.">
        <ul className="divide-y divide-line rounded-2xl border border-line bg-panel">
          {ctl.llm.map((m) => (
            <ModelRow key={m.id} m={m} ctl={ctl} emphasize={m.recommended && installed.length === 0} />
          ))}
        </ul>
      </Section>

      <SearchModelSection ctl={ctl} />
    </>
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
    <Section plain title="Smart search" description="Finds meetings by what was meant, not only exact words, and lets you ask Wisp AI about your meetings.">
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
