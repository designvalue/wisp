import clsx from "clsx";
import { Brain, CheckSquare, ClipboardList, Home, Library, MessageCircleQuestion, Moon, Search, Settings, ShieldCheck, Star, Sun } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { events, ipc } from "../services/ipc";
import { dayLabel, timeLabel } from "../lib/format";
import { useApp, type Route } from "../stores/app";
import { useIsDark } from "../app/theme";

function NavItem({ icon, label, active, onClick, badge, hint }: { icon: ReactNode; label: string; active: boolean; onClick: () => void; badge?: number; hint?: string }) {
  return (
    <button
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={clsx(
        "flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-[13.5px] transition-colors",
        active ? "bg-sunken font-medium text-ink" : "text-ink-2 hover:bg-sunken/70 hover:text-ink",
      )}
    >
      <span className="text-ink-3">{icon}</span>
      <span className="flex-1 text-left">{label}</span>
      {!!badge && <span className="text-[11px] tabular-nums text-ink-3">{badge}</span>}
      {hint && <span className="text-[11px] text-ink-3">{hint}</span>}
    </button>
  );
}

/** How many memory suggestions wait for review. */
function useMemorySuggestions() {
  const [n, setN] = useState(0);
  useEffect(() => {
    const load = () =>
      ipc.memoryOverview().then(
        (o) => setN(o.entries.filter((e) => e.status === "suggested").length),
        () => setN(0),
      );
    load();
    const un = events.onMemoryChanged(load);
    return () => {
      un.then((f) => f());
    };
  }, []);
  return n;
}

export function Sidebar() {
  const { route, navigate, meetings, recording, setTheme } = useApp();
  const isDark = useIsDark();
  const openActions = meetings.reduce((n, m) => n + m.openActions, 0);
  const is = (name: Route["name"]) => route.name === name;
  const recent = meetings.slice(0, 8);
  const memorySuggestions = useMemorySuggestions();

  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-line bg-panel">
      {/* Space for the macOS traffic lights; also a window drag handle. */}
      <div data-tauri-drag-region className="h-12 shrink-0" />
      <div className="px-4 pb-4">
        <div className="text-[17px] font-semibold tracking-tight">Wisp</div>
      </div>

      <nav className="space-y-0.5 px-2" aria-label="Main">
        <NavItem icon={<Home size={16} />} label="Home" active={is("home")} onClick={() => navigate({ name: "home" })} />
        <NavItem
          icon={<Library size={16} />}
          label="Meetings"
          active={is("meetings")}
          onClick={() => navigate({ name: "meetings" })}
        />
        <NavItem icon={<Search size={16} />} label="Search" hint={/Mac/.test(navigator.platform) ? "⌘K" : "Ctrl K"} active={is("search")} onClick={() => navigate({ name: "search" })} />
        <NavItem icon={<MessageCircleQuestion size={16} />} label="Ask Wisp AI" active={is("ask")} onClick={() => navigate({ name: "ask" })} />
        <NavItem icon={<ClipboardList size={16} />} label="Prepare" active={is("prepare")} onClick={() => navigate({ name: "prepare" })} />
        <NavItem icon={<Brain size={16} />} label="Memory" badge={memorySuggestions} active={is("memory")} onClick={() => navigate({ name: "memory" })} />
        <NavItem
          icon={<CheckSquare size={16} />}
          label="Actions"
          badge={openActions}
          active={is("actions")}
          onClick={() => navigate({ name: "actions" })}
        />
        <NavItem
          icon={<Settings size={16} />}
          label="Settings"
          active={is("settings") || is("releases") || is("licenses")}
          onClick={() => navigate({ name: "settings" })}
        />
      </nav>

      <div className="mt-6 min-h-0 flex-1 overflow-y-auto px-2">
        {recent.length > 0 && (
          <>
            <div className="px-2.5 pb-1.5 text-[11px] font-medium uppercase tracking-wider text-ink-3">Recent</div>
            <ul className="space-y-0.5">
              {recent.map((m) => {
                const active = route.name === "meetings" && route.meetingId === m.id;
                return (
                  <li key={m.id}>
                    <button
                      onClick={() => navigate({ name: "meetings", meetingId: m.id })}
                      className={clsx(
                        "w-full rounded-lg px-2.5 py-1.5 text-left transition-colors",
                        active ? "bg-sunken" : "hover:bg-sunken/70",
                      )}
                    >
                      <div className="flex items-center gap-1.5 truncate text-[13px]">
                        {recording.meetingId === m.id && <span className="rec-dot h-1.5 w-1.5 shrink-0 rounded-full bg-rec" />}
                        {m.favorite && <Star size={11} className="shrink-0 fill-accent text-accent" />}
                        <span className="truncate">{m.title}</span>
                      </div>
                      <div className="text-[11.5px] text-ink-3">
                        {dayLabel(m.startedAt)} · {timeLabel(m.startedAt)}
                      </div>
                    </button>
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </div>

      <div className="flex items-center justify-between border-t border-line p-3">
        <div className="flex items-center gap-2 rounded-lg px-2 py-1.5 text-[12px] text-ink-2" title="Capture, storage and notes never leave this device.">
          <ShieldCheck size={14} className="text-ok" />
          <span>Local only · no cloud</span>
        </div>
        <button
          onClick={() => setTheme(isDark ? "light" : "dark")}
          aria-label={isDark ? "Switch to light theme" : "Switch to dark theme"}
          title={isDark ? "Switch to light theme" : "Switch to dark theme"}
          className="inline-flex h-7 w-7 items-center justify-center rounded-lg text-ink-3 transition-colors hover:bg-sunken hover:text-ink"
        >
          {isDark ? <Sun size={15} /> : <Moon size={15} />}
        </button>
      </div>
    </aside>
  );
}
