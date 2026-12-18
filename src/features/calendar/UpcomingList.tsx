import { CalendarDays, FileText, Mic, Video } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { timeLabel } from "../../lib/format";
import { useApp } from "../../stores/app";
import type { CalendarStatus, UpcomingEvent } from "../../types";
import { groupByDay, peopleLabel, soonLabel } from "./upcoming";

/** Today's and tomorrow's meetings from connected calendars (Home). */
export function UpcomingList() {
  const { recording, startRecording, navigate, profile, toast } = useApp();
  const [status, setStatus] = useState<CalendarStatus | null>(null);
  const [list, setList] = useState<UpcomingEvent[]>([]);
  const [, tick] = useState(0);

  useEffect(() => {
    const load = () => {
      ipc.calendarStatus().then(setStatus).catch(() => setStatus(null));
      ipc.calendarUpcoming(2).then(setList).catch(() => setList([]));
    };
    load();
    const un = events.onCalendarChanged(load);
    // Keep "Now" and "in 5 min" current, and drop events that ended.
    const t = window.setInterval(() => {
      tick((n) => n + 1);
      ipc.calendarUpcoming(2).then(setList).catch(() => {});
    }, 60_000);
    return () => {
      window.clearInterval(t);
      un.then((f) => f());
    };
  }, []);

  if (!status) return null;
  if (status.sources.length === 0) {
    return (
      <button
        onClick={() => navigate({ name: "settings", section: "calendars" })}
        className="mt-8 flex w-full items-center gap-3 rounded-xl border border-dashed border-line px-4 py-3 text-left text-[13px] hover:bg-panel"
      >
        <CalendarDays size={16} className="shrink-0 text-accent" />
        <span className="min-w-0 flex-1">
          <span className="font-medium">Connect your calendar</span>
          <span className="text-ink-2"> to see upcoming meetings here and name recordings after them.</span>
        </span>
      </button>
    );
  }

  const record = async (e: UpcomingEvent) => {
    try {
      await startRecording(e.title);
    } catch (err) {
      toast(errorMessage(err));
    }
  };
  const join = (e: UpcomingEvent) => ipc.calendarJoin(e.id).catch((err) => toast(errorMessage(err)));
  const me = { name: profile?.name, email: profile?.email };
  const groups = groupByDay(list);

  return (
    <section className="mt-8">
      <h2 className="mb-2 flex items-center justify-between text-[13px] font-medium text-ink-2">
        <span>Upcoming</span>
        <button onClick={() => navigate({ name: "settings", section: "calendars" })} className="text-[12px] font-normal text-ink-3 hover:text-ink">
          Calendars
        </button>
      </h2>
      {groups.length === 0 ? (
        <p className="rounded-xl border border-dashed border-line px-4 py-5 text-center text-[13px] text-ink-3">
          Nothing on your calendar today or tomorrow.
        </p>
      ) : (
        <div className="space-y-4">
          {groups.map((g) => (
            <div key={g.day}>
              <div className="mb-1.5 text-[12px] text-ink-3">{g.day}</div>
              <ul className="divide-y divide-line rounded-xl border border-line">
                {g.events.map((e) => {
                  const soon = soonLabel(e);
                  const people = peopleLabel(e, me);
                  return (
                    <li key={e.id} className="group flex items-center gap-3 px-4 py-2.5">
                      <div className="w-16 shrink-0 text-[12.5px] tabular-nums text-ink-2">{e.allDay ? "All day" : timeLabel(e.startsAt)}</div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="truncate font-medium">{e.title}</span>
                          {soon && <span className="shrink-0 rounded-full bg-accent/10 px-1.5 text-[11px] font-medium text-accent">{soon}</span>}
                        </div>
                        {(people || e.calendar) && (
                          <div className="truncate text-[12px] text-ink-3">{[people, e.calendar].filter(Boolean).join(" · ")}</div>
                        )}
                      </div>
                      {!e.allDay && (
                        <div className="flex shrink-0 items-center gap-1">
                          {e.joinUrl && (
                            <Button size="sm" variant="ghost" onClick={() => join(e)} title="Open the meeting link in your browser">
                              <Video size={14} /> Join
                            </Button>
                          )}
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() => navigate({ name: "prepare", subject: e.title })}
                            title="Prepare a brief from past meetings"
                          >
                            <FileText size={14} /> Prepare
                          </Button>
                          <Button size="sm" variant="ghost" disabled={recording.active} onClick={() => record(e)} title="Record this meeting">
                            <Mic size={14} /> Record
                          </Button>
                        </div>
                      )}
                    </li>
                  );
                })}
              </ul>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}
