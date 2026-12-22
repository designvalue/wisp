import clsx from "clsx";
import { Brain, CheckSquare, ClipboardList, Home, Library, MessageCircle, PanelLeft, Search } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { events, ipc } from "../services/ipc";
import { SIDEBAR_DEFAULT, SIDEBAR_MAX, SIDEBAR_MIN } from "../lib/sidebar";
import { useApp, type Route } from "../stores/app";
import { ProfileMenu } from "../features/profile/ProfileMenu";
import { SpaceList } from "../features/spaces/SpaceList";

const searchHint = /Mac/.test(navigator.platform) ? "⌘K" : "Ctrl K";

/** The two buttons beside the window controls: hide/show the sidebar, and Search. */
export function WindowTools() {
  const { navigate, toggleSidebar, sidebarOpen } = useApp();
  const btn = "inline-flex h-7 w-7 items-center justify-center rounded-md text-ink-3 transition-colors hover:bg-sunken hover:text-ink";
  return (
    <div className="flex items-center gap-0.5">
      <button onClick={toggleSidebar} aria-label={sidebarOpen ? "Hide sidebar" : "Show sidebar"} title={sidebarOpen ? "Hide sidebar" : "Show sidebar"} className={btn}>
        <PanelLeft size={16} />
      </button>
      <button onClick={() => navigate({ name: "search" })} aria-label={`Search (${searchHint})`} title={`Search (${searchHint})`} className={btn}>
        <Search size={16} />
      </button>
    </div>
  );
}

function NavItem({ icon, label, active, onClick, badge }: { icon: ReactNode; label: string; active: boolean; onClick: () => void; badge?: number }) {
  return (
    <button
      onClick={onClick}
      aria-current={active ? "page" : undefined}
      className={clsx(
        "flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-[13.5px] transition-colors",
        active ? "bg-sunken font-medium text-ink" : "text-ink-2 hover:bg-sunken/70 hover:text-ink",
      )}
    >
      <span className={clsx("inline-flex w-[22px] justify-center", active ? "text-ink" : "text-ink-3")}>{icon}</span>
      <span className="flex-1 text-left">{label}</span>
      {!!badge && <span className="rounded-full bg-accent/12 px-1.5 text-[11px] font-medium tabular-nums text-accent">{badge}</span>}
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

/**
 * The divider between the sidebar and the page: drag to resize, double-click
 * for the default width, or focus it and use the arrow keys.
 */
export function ResizeHandle() {
  const { sidebarWidth, setSidebarWidth } = useApp();
  const [dragging, setDragging] = useState(false);

  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const startX = e.clientX;
    const startW = sidebarWidth;
    const el = e.currentTarget;
    el.setPointerCapture(e.pointerId);
    setDragging(true);
    document.body.style.cursor = "col-resize";
    const move = (ev: PointerEvent) => setSidebarWidth(startW + ev.clientX - startX);
    const up = (ev: PointerEvent) => {
      setSidebarWidth(startW + ev.clientX - startX, true);
      setDragging(false);
      document.body.style.cursor = "";
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  };

  const onKeyDown = (e: React.KeyboardEvent) => {
    const step = e.shiftKey ? 40 : 10;
    if (e.key === "ArrowLeft") setSidebarWidth(sidebarWidth - step, true);
    else if (e.key === "ArrowRight") setSidebarWidth(sidebarWidth + step, true);
    else if (e.key === "Home") setSidebarWidth(SIDEBAR_MIN, true);
    else if (e.key === "End") setSidebarWidth(SIDEBAR_MAX, true);
    else return;
    e.preventDefault();
  };

  return (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize sidebar"
      aria-valuemin={SIDEBAR_MIN}
      aria-valuemax={SIDEBAR_MAX}
      aria-valuenow={sidebarWidth}
      tabIndex={0}
      title="Drag to resize. Double-click to reset."
      onPointerDown={onPointerDown}
      onDoubleClick={() => setSidebarWidth(SIDEBAR_DEFAULT, true)}
      onKeyDown={onKeyDown}
      className="group absolute inset-y-0 -right-[4px] z-20 w-[8px] cursor-col-resize select-none focus-visible:outline-none"
    >
      <span
        aria-hidden
        className={clsx(
          "absolute inset-y-0 left-[3px] w-[2px] transition-colors",
          dragging ? "bg-accent" : "bg-transparent group-hover:bg-accent/50 group-focus-visible:bg-accent",
        )}
      />
    </div>
  );
}

export function Sidebar() {
  const { route, navigate, meetings } = useApp();
  const openActions = meetings.reduce((n, m) => n + m.openActions, 0);
  const is = (name: Route["name"]) => route.name === name;
  const memorySuggestions = useMemorySuggestions();
  const width = useApp((s) => s.sidebarWidth);

  return (
    <aside style={{ width }} className="relative flex shrink-0 flex-col border-r border-line bg-panel">
      <ResizeHandle />
      {/* Room for the macOS window controls; also a drag handle. */}
      <div data-tauri-drag-region className="flex h-12 shrink-0 items-center justify-end pl-[78px] pr-2.5">
        <WindowTools />
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto px-2.5 pb-3">
        <nav className="space-y-px" aria-label="Main">
          <NavItem icon={<Home size={16} />} label="Home" active={is("home")} onClick={() => navigate({ name: "home" })} />
          <NavItem icon={<MessageCircle size={16} />} label="Ask Wisp AI" active={is("ask")} onClick={() => navigate({ name: "ask" })} />
          <NavItem icon={<Library size={16} />} label="Meetings" active={is("meetings")} onClick={() => navigate({ name: "meetings" })} />
          <NavItem icon={<CheckSquare size={16} />} label="Actions" badge={openActions} active={is("actions")} onClick={() => navigate({ name: "actions" })} />
          <NavItem icon={<ClipboardList size={16} />} label="Prepare" active={is("prepare")} onClick={() => navigate({ name: "prepare" })} />
          <NavItem icon={<Brain size={16} />} label="What Wisp knows" badge={memorySuggestions} active={is("memory")} onClick={() => navigate({ name: "memory" })} />
        </nav>

        <SpaceList />
      </div>

      <div className="border-t border-line p-2.5">
        <ProfileMenu />
      </div>
    </aside>
  );
}
