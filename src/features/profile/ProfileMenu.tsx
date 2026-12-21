import clsx from "clsx";
import { ChevronLeft, ChevronRight, ChevronsUpDown, LockKeyhole, LogOut, Monitor, Moon, Settings, Sun } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { signOut } from "../../lib/signout";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp, type Theme } from "../../stores/app";
import type { AppLockStatus } from "../../types";
import { Avatar, ProfileForm } from "./ProfileForm";

const mod = /Mac/.test(navigator.platform) ? "⌘" : "Ctrl+";

/**
 * You, at the foot of the sidebar. A short menu: your profile, Settings,
 * theme and Sign Out. Everything else lives in Settings; Quit is in the
 * menu bar and the Wisp menu (⌘Q).
 */
export function ProfileMenu() {
  const { profile, navigate, theme, setTheme, toast, recording } = useApp();
  const [open, setOpen] = useState(false);
  const [editing, setEditing] = useState(false);
  const [lock, setLock] = useState<AppLockStatus | null>(null);

  useEffect(() => {
    if (!open) return;
    ipc.appLockStatus().then(setLock, () => setLock(null));
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  const close = () => {
    setOpen(false);
    setEditing(false);
  };
  const then = (fn: () => unknown) => async () => {
    close();
    try {
      await fn();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const name = profile?.name.trim();
  const sub = profile?.email?.trim() || [profile?.role, profile?.team].map((s) => s?.trim()).filter(Boolean).join(", ") || "On this computer only";

  return (
    <div className="relative">
      <button
        onClick={() => (open ? close() : setOpen(true))}
        aria-expanded={open}
        aria-haspopup="menu"
        className={clsx(
          "flex w-full min-w-0 items-center gap-2.5 rounded-lg px-2 py-1.5 text-left transition-colors",
          open ? "bg-sunken" : "hover:bg-sunken/70",
        )}
      >
        <Avatar profile={profile} size={26} />
        <span className="min-w-0 flex-1 truncate text-[13.5px] font-medium">{name || "Your profile"}</span>
        <ChevronsUpDown size={14} className="shrink-0 text-ink-3" />
      </button>

      {open && (
        <>
          <div className="fixed inset-0 z-30" onClick={close} aria-hidden />
          <div
            role={editing ? "dialog" : "menu"}
            aria-label={editing ? "Your profile" : "Account"}
            className={clsx(
              "menu-in absolute bottom-full left-0 z-40 mb-2 origin-bottom-left rounded-2xl border border-line bg-panel p-1 shadow-[0_12px_32px_-8px_rgb(0_0_0/0.35)]",
              editing ? "w-[320px]" : "w-[264px]",
            )}
          >
            {editing ? (
              <div>
                <button onClick={() => setEditing(false)} className="flex h-8 items-center gap-1 rounded-lg px-2 text-[13px] text-ink-2 hover:text-ink">
                  <ChevronLeft size={15} /> Profile
                </button>
                <div className="px-2.5 pb-2.5 pt-1">
                  <ProfileForm compact autoFocus={!name} onSaved={close} />
                </div>
              </div>
            ) : (
              <>
                <button
                  role="menuitem"
                  onClick={() => setEditing(true)}
                  className="group flex w-full items-center gap-3 rounded-xl px-2.5 py-2 text-left hover:bg-sunken"
                >
                  <Avatar profile={profile} size={32} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-[13.5px] font-medium">{name || "Add your name"}</span>
                    <span className="block truncate text-[12px] text-ink-3">{sub}</span>
                  </span>
                  <ChevronRight size={14} className="shrink-0 text-ink-3 opacity-0 transition-opacity group-hover:opacity-100" />
                </button>

                <Rule />
                <Item icon={<Settings size={15} />} label="Settings" hint={`${mod},`} onClick={then(() => navigate({ name: "settings" }))} />
                <div className="flex h-9 items-center gap-2.5 px-2.5 text-[13.5px]">
                  <span className="text-ink-3">{themeIcon(theme)}</span>
                  <span className="flex-1">Theme</span>
                  <ThemeToggle value={theme} onChange={setTheme} />
                </div>

                <Rule />
                {lock?.enabled ? (
                  <Item
                    icon={<LogOut size={15} />}
                    label="Sign Out"
                    danger
                    title={recording.active ? "Recording continues in the menu bar" : "Locks Wisp until you sign in"}
                    onClick={then(signOut)}
                  />
                ) : lock?.available ? (
                  <Item icon={<LockKeyhole size={15} />} label="Set up sign-in" onClick={then(() => navigate({ name: "settings", section: "privacy" }))} />
                ) : null}
              </>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function themeIcon(t: Theme) {
  return t === "light" ? <Sun size={15} /> : t === "dark" ? <Moon size={15} /> : <Monitor size={15} />;
}

/** Three small icon buttons: follow the system, light, dark. */
function ThemeToggle({ value, onChange }: { value: Theme; onChange: (t: Theme) => void }) {
  const options: { v: Theme; label: string }[] = [
    { v: "system", label: "Match system" },
    { v: "light", label: "Light" },
    { v: "dark", label: "Dark" },
  ];
  return (
    <div role="radiogroup" aria-label="Theme" className="flex items-center rounded-lg bg-sunken p-0.5">
      {options.map((o) => (
        <button
          key={o.v}
          role="radio"
          aria-checked={value === o.v}
          aria-label={o.label}
          title={o.label}
          onClick={() => onChange(o.v)}
          className={clsx(
            "inline-flex h-6 w-7 items-center justify-center rounded-md transition-colors",
            value === o.v ? "bg-canvas text-ink shadow-sm" : "text-ink-3 hover:text-ink",
          )}
        >
          {o.v === "system" ? <Monitor size={13} /> : o.v === "light" ? <Sun size={13} /> : <Moon size={13} />}
        </button>
      ))}
    </div>
  );
}

function Rule() {
  return <div className="mx-2.5 my-1 h-px bg-line" />;
}

function Item({
  icon,
  label,
  hint,
  title,
  danger,
  onClick,
}: {
  icon: ReactNode;
  label: string;
  hint?: string;
  title?: string;
  /** Drawn in red, e.g. Sign Out. */
  danger?: boolean;
  onClick: () => void;
}) {
  return (
    <button
      role="menuitem"
      title={title}
      onClick={onClick}
      className={`flex h-9 w-full items-center gap-2.5 rounded-xl px-2.5 text-left text-[13.5px] ${danger ? "text-rec hover:bg-rec/10" : "text-ink hover:bg-sunken"}`}
    >
      <span className={danger ? "text-rec" : "text-ink-3"}>{icon}</span>
      <span className="flex-1">{label}</span>
      {hint && <span className="text-[12px] tabular-nums text-ink-3">{hint}</span>}
    </button>
  );
}
