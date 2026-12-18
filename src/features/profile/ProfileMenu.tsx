import clsx from "clsx";
import { ChevronsUpDown, FileText, LockKeyhole, LogOut, Power, Settings, ShieldCheck, UserRound } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Button, Segmented } from "../../components/ui";
import { signOut } from "../../lib/signout";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp, type Theme } from "../../stores/app";
import type { AppLockStatus } from "../../types";
import { Avatar, ProfileForm } from "./ProfileForm";

const isMac = /Mac/.test(navigator.platform);
const mod = isMac ? "⌘" : "Ctrl ";

/**
 * You, at the foot of the sidebar. The menu holds everything about you and
 * the app: your profile, Settings, appearance, sign out and quit.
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
  const go = (fn: () => void) => () => {
    close();
    fn();
  };

  const name = profile?.name.trim();
  const detail = [profile?.role, profile?.team].map((s) => s?.trim()).filter(Boolean).join(", ");

  const doSignOut = async () => {
    close();
    try {
      await signOut();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const quit = async () => {
    close();
    try {
      await ipc.quitApp();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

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
            aria-label={editing ? "Your profile" : "Profile and app"}
            className="absolute bottom-full left-0 z-40 mb-2 w-[300px] rounded-xl border border-line bg-panel p-1.5 shadow-xl"
          >
            {editing ? (
              <div className="p-2.5">
                <div className="mb-3 text-[14px] font-semibold">Your profile</div>
                <ProfileForm autoFocus={!name} onSaved={close} extraActions={<Button variant="ghost" type="button" onClick={() => setEditing(false)}>Back</Button>} />
              </div>
            ) : (
              <>
                <div className="flex items-center gap-3 px-2.5 pb-2.5 pt-2">
                  <Avatar profile={profile} size={36} />
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[14px] font-medium">{name || "Add your name"}</div>
                    <div className="flex items-center gap-1 truncate text-[12px] text-ink-3">
                      {detail || (
                        <>
                          <ShieldCheck size={12} className="shrink-0 text-ok" /> Kept on this computer only
                        </>
                      )}
                    </div>
                  </div>
                </div>
                <Button variant="secondary" size="sm" className="mx-1 mb-1.5 w-[calc(100%-0.5rem)]" onClick={() => setEditing(true)}>
                  <UserRound size={14} /> {name ? "Edit profile" : "Add your profile"}
                </Button>

                <Divider />
                <Item icon={<Settings size={15} />} label="Settings" hint={`${mod},`} onClick={go(() => navigate({ name: "settings" }))} />
                <Item icon={<FileText size={15} />} label="Release notes" onClick={go(() => navigate({ name: "releases" }))} />
                <div className="flex h-10 items-center justify-between gap-2 px-2.5 text-[13.5px] text-ink-2">
                  <span>Appearance</span>
                  <Segmented<Theme>
                    label="Appearance"
                    value={theme}
                    onChange={setTheme}
                    options={[
                      { label: "Auto", value: "system" },
                      { label: "Light", value: "light" },
                      { label: "Dark", value: "dark" },
                    ]}
                  />
                </div>

                <Divider />
                {lock?.enabled ? (
                  <Item
                    icon={<LogOut size={15} />}
                    label="Sign out"
                    detail={recording.active ? "Recording continues in the menu bar" : "Locks Wisp until you sign in"}
                    onClick={doSignOut}
                  />
                ) : lock?.available ? (
                  <Item
                    icon={<LockKeyhole size={15} />}
                    label="Set up sign-in"
                    detail={`Ask for ${lock.method} when Wisp opens`}
                    onClick={go(() => navigate({ name: "settings", section: "privacy" }))}
                  />
                ) : null}
                <Item
                  icon={<Power size={15} />}
                  label="Quit Wisp"
                  detail={recording.active ? "Stops and saves the recording first" : undefined}
                  hint={`${mod}Q`}
                  onClick={quit}
                />
              </>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function Divider() {
  return <div className="mx-1 my-1 h-px bg-line" />;
}

function Item({ icon, label, detail, hint, onClick }: { icon: ReactNode; label: string; detail?: string; hint?: string; onClick: () => void }) {
  return (
    <button role="menuitem" onClick={onClick} className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-[13.5px] text-ink hover:bg-sunken">
      <span className="text-ink-3">{icon}</span>
      <span className="min-w-0 flex-1">
        <span className="block">{label}</span>
        {detail && <span className="block truncate text-[12px] text-ink-3">{detail}</span>}
      </span>
      {hint && <span className="text-[12px] text-ink-3">{hint}</span>}
    </button>
  );
}
