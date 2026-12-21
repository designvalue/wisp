import clsx from "clsx";
import { Bell, Camera, Check, Power, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Keys, MoreOptions, Section, SettingRow, ShortcutKeys, Switch } from "../../components/ui";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp, type Theme } from "../../stores/app";
import type { UserProfile } from "../../types";
import { Avatar, EMPTY_PROFILE, resizePicture } from "../profile/ProfileForm";
import { SignInSetting } from "../signin/SignInSetting";

/**
 * Settings → General: you (name, role, team, email, picture), how Wisp
 * starts (and whether it asks you to sign in) and tells you things, how it looks, and its shortcuts.
 */
export function GeneralSettings() {
  const { toast } = useApp();
  const [launchAtLogin, setLaunchAtLogin] = useState<boolean | null>(null);
  const [notifications, setNotifications] = useState(true);

  useEffect(() => {
    ipc.getLaunchAtLogin().then(setLaunchAtLogin).catch(() => setLaunchAtLogin(null));
    ipc
      .getSettings()
      .then((s) => setNotifications((s["notifications.enabled"] as boolean | undefined) ?? true))
      .catch((e) => toast(errorMessage(e)));
  }, [toast]);

  const changeLaunch = async (v: boolean) => {
    try {
      setLaunchAtLogin(await ipc.setLaunchAtLogin(v));
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  return (
    <>
      <ProfileCard />

      <Section title="Wisp on this computer">
        <SettingRow htmlFor="launch-login" icon={<Power size={17} />} title="Open Wisp when you log in" hint="Waits quietly in the menu bar, ready to record.">
          <Switch id="launch-login" checked={!!launchAtLogin} disabled={launchAtLogin === null} onChange={changeLaunch} />
        </SettingRow>
        <SignInSetting />
        <SettingRow
          htmlFor="notifications"
          icon={<Bell size={17} />}
          title="Notifications"
          hint="For example when a recording is saved or notes are ready. Never shows what was said."
        >
          <Switch
            id="notifications"
            checked={notifications}
            onChange={(v) => {
              setNotifications(v);
              ipc.setSetting("notifications.enabled", v).catch((e) => toast(errorMessage(e)));
            }}
          />
        </SettingRow>
      </Section>

      <ThemePicker />

      <Section title="Shortcuts">
        <ShortcutTable rows={[{ keys: null, what: "Start or stop recording, from anywhere" }, ...SHORTCUTS.slice(0, 2)]} />
        <div className="border-t border-dashed border-line py-3">
          <MoreOptions label="All shortcuts">
            <div className="-mt-6">
              <ShortcutTable rows={SHORTCUTS.slice(2)} />
            </div>
          </MoreOptions>
        </div>
      </Section>
    </>
  );
}

const FIELD =
  "w-full rounded-lg border border-transparent bg-transparent px-2 py-1 outline-none transition-colors placeholder:text-ink-3 hover:border-line focus:border-accent focus:bg-canvas";

/** You, as a card you edit in place. Changes save when you leave a field. */
function ProfileCard() {
  const { profile, saveProfile, toast } = useApp();
  const [draft, setDraft] = useState<UserProfile>(profile ?? EMPTY_PROFILE);
  const [saved, setSaved] = useState(false);
  const file = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (profile) setDraft(profile);
  }, [profile]);

  const save = async (next: UserProfile) => {
    const current = profile ?? EMPTY_PROFILE;
    if (["name", "role", "team", "email", "avatar"].every((k) => next[k as keyof UserProfile] === current[k as keyof UserProfile])) return;
    if (await saveProfile({ ...next, asked: true })) {
      setSaved(true);
      window.setTimeout(() => setSaved(false), 1800);
    }
  };
  const field = (k: "name" | "role" | "team" | "email") => ({
    value: draft[k],
    onChange: (e: React.ChangeEvent<HTMLInputElement>) => setDraft({ ...draft, [k]: e.target.value }),
    onBlur: () => save(draft),
    onKeyDown: (e: React.KeyboardEvent<HTMLInputElement>) => e.key === "Enter" && e.currentTarget.blur(),
  });
  const pick = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = "";
    if (!f) return;
    try {
      const next = { ...draft, avatar: await resizePicture(f) };
      setDraft(next);
      save(next);
    } catch (err) {
      toast(err instanceof Error ? err.message : "This picture couldn't be read");
    }
  };

  return (
    <section aria-label="Your profile" className="rounded-3xl border border-line bg-panel p-6">
      <div className="flex items-start gap-6">
        <div className="flex shrink-0 flex-col items-center gap-2">
          <button
            type="button"
            onClick={() => file.current?.click()}
            className="group relative rounded-full"
            aria-label={draft.avatar ? "Change picture" : "Add a picture"}
            title={draft.avatar ? "Change picture" : "Add a picture"}
          >
            <Avatar profile={draft} size={84} />
            <span className="absolute inset-0 hidden items-center justify-center rounded-full bg-black/40 text-white group-hover:flex">
              <Camera size={20} />
            </span>
          </button>
          <input ref={file} type="file" accept="image/png,image/jpeg,image/webp,image/heic" className="hidden" onChange={pick} />
          {draft.avatar && (
            <button
              type="button"
              onClick={() => {
                const next = { ...draft, avatar: null };
                setDraft(next);
                save(next);
              }}
              className="inline-flex items-center gap-1 text-[11.5px] text-ink-3 hover:text-rec"
            >
              <Trash2 size={11} /> Remove
            </button>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <input
            {...field("name")}
            maxLength={60}
            placeholder="Your name"
            aria-label="Your name"
            className={clsx(FIELD, "-ml-2 font-display text-[28px] leading-tight tracking-tight")}
          />
          <div className="-ml-2 mt-1 grid grid-cols-2 gap-x-2 text-[14px]">
            <input {...field("role")} maxLength={80} placeholder="Role" aria-label="Role" className={clsx(FIELD, "text-ink-2")} />
            <input {...field("team")} maxLength={80} placeholder="Team" aria-label="Team" className={clsx(FIELD, "text-ink-2")} />
          </div>
          <input
            {...field("email")}
            type="email"
            maxLength={120}
            placeholder="Email"
            aria-label="Email"
            className={clsx(FIELD, "-ml-2 mt-0.5 text-[14px] text-ink-2")}
          />
        </div>
        <span aria-live="polite" className={clsx("inline-flex items-center gap-1 text-[12px] text-ok transition-opacity", saved ? "opacity-100" : "opacity-0")}>
          <Check size={13} /> Saved
        </span>
      </div>
      <p className="mt-5 border-t border-line pt-4 text-[12.5px] leading-relaxed text-ink-3">
        Your name replaces “You” on your own lines and is used for your action items. Role and team help Wisp AI; your email
        appears only in exports you make. All of it stays on this computer, encrypted.
      </p>
    </section>
  );
}

/** System, light or dark, each drawn as a small window. */
function ThemePicker() {
  const { theme, setTheme } = useApp();
  const options: { value: Theme; label: string }[] = [
    { value: "system", label: "Match system" },
    { value: "light", label: "Light" },
    { value: "dark", label: "Dark" },
  ];
  return (
    <Section title="Appearance" plain>
      <div role="radiogroup" aria-label="Theme" className="grid grid-cols-3 gap-3">
        {options.map((o) => {
          const on = theme === o.value;
          return (
            <button
              key={o.value}
              role="radio"
              aria-checked={on}
              onClick={() => setTheme(o.value)}
              className={clsx(
                "rounded-2xl border bg-panel p-2.5 text-left transition-colors",
                on ? "border-accent ring-2 ring-accent/25" : "border-line hover:border-ink-3",
              )}
            >
              <ThemePreview kind={o.value} />
              <span className="mt-2.5 flex items-center justify-between px-1 text-[13px]">
                <span className={on ? "font-medium" : "text-ink-2"}>{o.label}</span>
                {on && <Check size={14} className="text-accent" />}
              </span>
            </button>
          );
        })}
      </div>
    </Section>
  );
}

const LIGHT = { canvas: "#fbfaf7", panel: "#f3f1ec", line: "#dfdad1", ink: "#1d1c21" };
const DARK = { canvas: "#17161b", panel: "#1e1d23", line: "#2e2d35", ink: "#eeebe6" };

function MiniWindow({ c }: { c: typeof LIGHT }) {
  return (
    <div className="flex h-full w-full" style={{ background: c.canvas }}>
      <div className="h-full w-[30%] space-y-1 p-1.5" style={{ background: c.panel, borderRight: `1px solid ${c.line}` }}>
        {[70, 55, 62].map((w) => (
          <div key={w} className="h-1 rounded-full" style={{ width: `${w}%`, background: c.ink, opacity: 0.25 }} />
        ))}
      </div>
      <div className="flex-1 space-y-1.5 p-2">
        <div className="h-1.5 w-1/2 rounded-full" style={{ background: c.ink, opacity: 0.7 }} />
        {[90, 75, 82].map((w) => (
          <div key={w} className="h-1 rounded-full" style={{ width: `${w}%`, background: c.ink, opacity: 0.2 }} />
        ))}
      </div>
    </div>
  );
}

function ThemePreview({ kind }: { kind: Theme }) {
  return (
    <div className="relative h-[72px] overflow-hidden rounded-xl border border-line">
      {kind === "dark" ? (
        <MiniWindow c={DARK} />
      ) : kind === "light" ? (
        <MiniWindow c={LIGHT} />
      ) : (
        <>
          <MiniWindow c={LIGHT} />
          <div className="absolute inset-0" style={{ clipPath: "polygon(55% 0, 100% 0, 100% 100%, 45% 100%)" }}>
            <MiniWindow c={DARK} />
          </div>
        </>
      )}
    </div>
  );
}

function ShortcutTable({ rows }: { rows: { keys: string[] | null; what: string }[] }) {
  return (
    <table className="w-full text-[13.5px]">
      <tbody className="[&>tr+tr]:border-t [&>tr+tr]:border-dashed [&>tr+tr]:border-line">
        {rows.map(({ keys, what }) => (
          <tr key={what}>
            <td className="py-2.5 pr-4">{what}</td>
            <td className="py-2.5 text-right">
              {keys === null ? <ShortcutKeys /> : keys.length ? <Keys keys={keys} /> : <span className="text-[12.5px] text-ink-3">Double-click</span>}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

const MAC = /Mac/.test(navigator.platform);
const MOD = MAC ? "⌘" : "Ctrl";
const RETURN = MAC ? "↩" : "Enter";
const SHIFT = MAC ? "⇧" : "Shift";

/** Every keyboard shortcut in Wisp besides the recording one (which can be unavailable). */
const SHORTCUTS: { keys: string[]; what: string }[] = [
  { keys: [MOD, "K"], what: "Search your meetings" },
  { keys: [MOD, ","], what: "Open Settings" },
  { keys: ["esc"], what: "Close a dialog or menu" },
  { keys: [RETURN], what: "Ask Wisp AI your question" },
  { keys: [SHIFT, RETURN], what: "New line in a question" },
  { keys: [RETURN], what: "Save a transcript line you’re editing" },
  { keys: ["esc"], what: "Stop editing a transcript line" },
  { keys: ["←", "→"], what: "Resize the sidebar (click the divider first)" },
  { keys: ["Home", "End"], what: "Narrowest or widest sidebar" },
  { keys: [], what: "Default sidebar width (on the divider)" },
];
