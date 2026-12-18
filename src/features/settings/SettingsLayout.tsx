import clsx from "clsx";
import {
  AudioLines,
  CalendarDays,
  ChevronLeft,
  Cloud,
  HardDrive,
  Home,
  Info,
  LogOut,
  Mic,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  UserRound,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState } from "react";
import { ResizeHandle } from "../../components/Sidebar";
import { signOut } from "../../lib/signout";
import { errorMessage, ipc } from "../../services/ipc";
import { inSettings, useApp, type SettingsSection } from "../../stores/app";
import type { AppLockStatus } from "../../types";
import { Avatar } from "../profile/ProfileForm";

type NavItem = { id: SettingsSection; label: string; icon: LucideIcon };

/** Settings pages, in groups. The first group has no heading. */
export const SETTINGS_NAV: { group?: string; items: NavItem[] }[] = [
  {
    items: [
      { id: "general", label: "Preferences", icon: SlidersHorizontal },
      { id: "profile", label: "Profile", icon: UserRound },
      { id: "calendars", label: "Calendars", icon: CalendarDays },
    ],
  },
  {
    group: "Recording and AI",
    items: [
      { id: "recording", label: "Recording", icon: Mic },
      { id: "transcription", label: "Transcription", icon: AudioLines },
      { id: "ai", label: "Wisp AI", icon: Sparkles },
      { id: "cloud", label: "Cloud AI and apps", icon: Cloud },
    ],
  },
  {
    group: "Data",
    items: [
      { id: "privacy", label: "Privacy and security", icon: ShieldCheck },
      { id: "storage", label: "Storage", icon: HardDrive },
      { id: "about", label: "About Wisp", icon: Info },
    ],
  },
];

/** The page Settings is showing: release notes and licenses belong to About. */
export function useSettingsSection(): SettingsSection {
  return useApp((s) => (s.route.name === "settings" ? (s.route.section ?? "general") : "about"));
}

/** Settings' own sidebar: you at the top, the pages, and Sign out at the foot. */
export function SettingsSidebar() {
  const { navigate, profile, sidebarWidth, toast } = useApp();
  const active = useSettingsSection();
  const [lock, setLock] = useState<AppLockStatus | null>(null);
  useEffect(() => {
    ipc.appLockStatus().then(setLock, () => setLock(null));
  }, []);
  const name = profile?.name.trim();
  const sub = profile?.email?.trim() || [profile?.role, profile?.team].map((s) => s?.trim()).filter(Boolean).join(", ");

  return (
    <aside style={{ width: sidebarWidth }} className="relative flex shrink-0 flex-col border-r border-line bg-panel">
      <ResizeHandle />
      <div data-tauri-drag-region className="h-12 shrink-0" />

      <button
        onClick={() => navigate({ name: "settings", section: "profile" })}
        className="mx-2.5 flex flex-col items-center rounded-xl px-3 pb-4 pt-1 text-center transition-colors hover:bg-sunken/60"
      >
        <Avatar profile={profile} size={44} />
        <span className="mt-2 max-w-full truncate font-display text-[19px] leading-tight">{name || "Add your name"}</span>
        {sub && <span className="mt-0.5 max-w-full truncate text-[12.5px] text-ink-3">{sub}</span>}
      </button>

      <nav aria-label="Settings" className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
        {SETTINGS_NAV.map((g, i) => (
          <div key={g.group ?? i} className={i > 0 ? "mt-5" : undefined}>
            {g.group && <div className="px-2.5 pb-1 text-[12.5px] font-medium text-ink-3">{g.group}</div>}
            <ul className="space-y-px">
              {g.items.map(({ id, label, icon: Icon }) => {
                const on = active === id;
                return (
                  <li key={id}>
                    <button
                      onClick={() => navigate({ name: "settings", section: id })}
                      aria-current={on ? "page" : undefined}
                      className={clsx(
                        "flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-left text-[13.5px] transition-colors",
                        on ? "bg-sunken font-medium text-ink" : "text-ink-2 hover:bg-sunken/70 hover:text-ink",
                      )}
                    >
                      <Icon size={16} className={on ? "text-ink" : "text-ink-3"} />
                      <span className="truncate">{label}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </div>
        ))}
      </nav>

      {lock?.enabled && (
        <div className="p-2.5">
          <button
            onClick={() => signOut().catch((e) => toast(errorMessage(e)))}
            className="flex h-9 w-full items-center gap-2.5 rounded-lg px-2.5 text-[13.5px] text-rec hover:bg-rec/10"
          >
            <LogOut size={16} /> Sign out
          </button>
        </div>
      )}
    </aside>
  );
}

/** Above every Settings page: back to where you were, and the title. */
export function SettingsTopBar() {
  const { navigate, returnTo } = useApp();
  const back = inSettings(returnTo) ? { name: "home" as const } : returnTo;
  return (
    <div data-tauri-drag-region className="relative flex h-12 shrink-0 items-center px-3">
      <button
        onClick={() => navigate(back)}
        aria-label="Close Settings"
        title="Close Settings"
        className="inline-flex h-8 items-center gap-1 rounded-full border border-line px-2.5 text-ink-2 transition-colors hover:bg-panel hover:text-ink"
      >
        <ChevronLeft size={15} />
        <Home size={15} />
      </button>
      <div data-tauri-drag-region className="pointer-events-none absolute inset-x-0 text-center text-[13.5px] text-ink-2">
        Settings
      </div>
    </div>
  );
}
