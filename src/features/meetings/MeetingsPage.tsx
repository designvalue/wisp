import clsx from "clsx";
import { Library, Search, Star } from "lucide-react";
import { useEffect, useState } from "react";
import { EmptyState, StatusBadge } from "../../components/ui";
import { formatDuration, groupByDay, timeLabel } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import { ALL_SPACES, inSpace, spaceName } from "../../lib/spaces";
import type { Meeting } from "../../types";
import { MeetingDetailView } from "./MeetingDetail";

export function MeetingsPage({ meetingId, tab, lineId }: { meetingId?: string; tab?: "summary" | "notes" | "transcript" | "actions"; lineId?: string }) {
  return meetingId ? <MeetingDetailView key={`${meetingId}-${lineId ?? tab ?? ""}`} id={meetingId} tab={tab} lineId={lineId} /> : <MeetingList />;
}

function MeetingList() {
  const { navigate, toast, currentSpace, spaces } = useApp();
  const [search, setSearch] = useState("");
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [showArchived, setShowArchived] = useState(false);
  const [items, setItems] = useState<Meeting[]>([]);

  useEffect(() => {
    let cancelled = false;
    const load = () =>
      ipc
        .listMeetings({ search, favoritesOnly, includeArchived: showArchived })
        .then((m) => !cancelled && setItems(m))
        .catch((e) => toast(errorMessage(e)));
    const t = setTimeout(load, 150);
    const un = events.onMeetingsChanged(load);
    return () => {
      cancelled = true;
      clearTimeout(t);
      un.then((f) => f());
    };
  }, [search, favoritesOnly, showArchived, toast]);

  const shown = items.filter((m) => inSpace(m, currentSpace));

  const filterBtn = (active: boolean) =>
    clsx("h-8 rounded-lg px-2.5 text-[13px]", active ? "bg-sunken font-medium" : "text-ink-2 hover:bg-sunken/70");

  return (
    <div className="mx-auto max-w-3xl px-8 py-10">
      <h1 className="font-display text-[30px] leading-tight tracking-tight">Meetings</h1>
      <p className="mt-1 text-[13px] text-ink-3">
        {currentSpace === ALL_SPACES ? "Every space" : `In ${spaceName(currentSpace, spaces)}. Pick another space in the sidebar.`}
      </p>
      <div className="mt-6 flex items-center gap-2">
        <label className="flex h-9 flex-1 items-center gap-2 rounded-lg border border-line px-3 focus-within:border-accent">
          <Search size={15} className="text-ink-3" />
          <input
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search titles and notes"
            className="flex-1 bg-transparent text-sm focus:outline-none"
            aria-label="Search meetings"
          />
        </label>
        <button className={filterBtn(favoritesOnly)} onClick={() => setFavoritesOnly((v) => !v)} aria-pressed={favoritesOnly}>
          <Star size={13} className="mr-1 inline -translate-y-px" /> Favorites
        </button>
        <button className={filterBtn(showArchived)} onClick={() => setShowArchived((v) => !v)} aria-pressed={showArchived}>
          Archived
        </button>
      </div>

      {shown.length === 0 ? (
        <EmptyState icon={<Library size={28} />} title={search ? "No matches" : currentSpace === ALL_SPACES ? "No meetings yet" : "No meetings in this space"}>
          {search
            ? "Try a different word."
            : currentSpace === ALL_SPACES
              ? "Start a recording from Home, the tray menu, or the global shortcut."
              : "New recordings go here while this space is picked. To move a meeting in, open it and choose this space."}
        </EmptyState>
      ) : (
        groupByDay(shown, (m) => m.startedAt).map(([day, list]) => (
          <section key={day} className="mt-7">
            <h2 className="mb-2 text-[12px] font-medium uppercase tracking-wider text-ink-3">{day}</h2>
            <ul className="divide-y divide-line rounded-xl border border-line">
              {list.map((m) => (
                <li key={m.id}>
                  <button
                    onClick={() => navigate({ name: "meetings", meetingId: m.id })}
                    className="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-panel"
                  >
                    <div className="w-14 shrink-0 text-[12.5px] tabular-nums text-ink-3">{timeLabel(m.startedAt)}</div>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5 truncate font-medium">
                        {m.favorite && <Star size={12} className="shrink-0 fill-accent text-accent" />}
                        <span className="truncate">{m.title}</span>
                      </div>
                    </div>
                    <div className="text-[12.5px] text-ink-3">{m.durationMs > 0 ? formatDuration(m.durationMs) : ""}</div>
                    <StatusBadge status={m.status} />
                  </button>
                </li>
              ))}
            </ul>
          </section>
        ))
      )}
    </div>
  );
}
