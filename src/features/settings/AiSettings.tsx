import { Feather, Rocket, Scale, Sparkles, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, ChoiceCards, MoreOptions, Section, SettingRow, StatusStrip, Switch } from "../../components/ui";
import { LANGUAGE_HINTS } from "../../lib/transcript";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { AiInfo, Settings } from "../../types";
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
 * look like, when they're written, and performance. The models themselves
 * are on the AI Models page.
 * Everything runs on this computer.
 */
export function AiSettings({ settings }: { settings: Settings }) {
  const { toast, navigate } = useApp();
  const ctl = useModels(null);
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
  const threadOptions = info ? [0, ...[2, 4, 6, 8, 12, 16].filter((n) => n <= info.cpuThreads)] : [0];
  const missingEngine = info && !info.engineAvailable;

  return (
    <>
      <p className="-mt-4 max-w-xl text-[14px] leading-relaxed text-ink-2">
        Wisp AI turns each transcript into a summary, decisions and to-dos, on this computer.
      </p>

      <StatusStrip
        icon={missingEngine ? <TriangleAlert size={19} /> : <Sparkles size={19} />}
        tone={missingEngine ? "warn" : inUse ? "ok" : "neutral"}
        title={missingEngine ? "The AI engine is missing" : inUse ? inUse.name : "No AI model yet"}
        action={
          missingEngine ? undefined : (
            <Button size="sm" variant={inUse ? "secondary" : "primary"} onClick={() => navigate({ name: "settings", section: "models" })}>
              {inUse ? "Change model" : "Get Wisp AI"}
            </Button>
          )
        }
      >
        {missingEngine
          ? "It’s missing from this copy of Wisp. Reinstall Wisp to restore it."
          : inUse
            ? "Ready. Nothing is sent anywhere."
            : "Download it once in AI Models to get notes."}
      </StatusStrip>
      {info?.planError && <p className="-mt-7 text-[12.5px] text-rec">{info.planError}</p>}

      <Section title="The notes">
        <SettingRow
          htmlFor="ai-template"
          title="Default template"
          hint="What new notes focus on, for example a stand-up’s blockers or a sales call’s next steps. You can pick another on any meeting."
        >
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
        <SettingRow htmlFor="ai-language" title="Language of the notes" hint="Same as the meeting, or always one language.">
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
        <SettingRow htmlFor="ai-auto" title="Write notes automatically" hint="As soon as the transcript is ready. Otherwise use Summarize on a meeting.">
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
        <SettingRow
          htmlFor="ai-power"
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
                <SettingRow htmlFor="ai-gpu" title={`Use the graphics processor (${info.gpu})`} hint="Much faster. Turn off only if notes fail or the computer gets hot.">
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

    </>
  );
}
