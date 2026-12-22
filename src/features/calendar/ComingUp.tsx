import clsx from "clsx";
import { CalendarClock, FileText, Mic, Video } from "lucide-react";
import { useEffect, useState } from "react";
import { Button } from "../../components/ui";
import { timeLabel } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { CalendarStatus, UpcomingEvent } from "../../types";
import { InviteDialog } from "./InviteDialog";
import { groupByDay, peopleLabel, soonLabel } from "./upcoming";

/** Most events shown on Home; the rest wait until these pass. */
const SHOWN = 5;

/**
 * Home's "Coming up" card: today's date on the left, the next meetings
 * from your calendars on the right (or a way to connect one).
 */
export function ComingUp() {
  const { navigate } = useApp();
  const [status, setStatus] = useState<CalendarStatus | null | undefined>(undefined);
  const [list, setList] = useState<UpcomingEvent[]>([]);
  const [now, setNow] = useState(() => new Date());

  useEffect(() => {
    const load = () => {
      ipc.calendarStatus().then(setStatus).catch(() => setStatus(null));
      ipc.calendarUpcoming(2).then(setList).catch(() => setList([]));
    };
    load();
    const un = events.onCalendarChanged(load);
    // Keep "Now" and "in 5 min" current, drop events that ended, and turn the date over at midnight.
    const t = window.setInterval(() => {
      setNow(new Date());
      ipc.calendarUpcoming(2).then(setList).catch(() => {});
    }, 60_000);
    return () => {
      window.clearInterval(t);
      un.then((f) => f());
    };
  }, []);

  const connected = !!status && status.sources.length > 0;
  const groups = groupByDay(list.slice(0, SHOWN), now);

  return (
    <div className="mt-5 flex min-h-[176px] rounded-2xl border border-line bg-panel">
      <DateBlock now={now} />
      <div className="min-w-0 flex-1 p-2">
        {status === undefined ? null : !connected ? (
          <div className="flex h-full flex-col items-center justify-center rounded-xl border border-dashed border-line px-6 py-6 text-center">
            <CalendarClock size={22} className="text-ink-3" />
            <div className="mt-2 text-[14px] font-medium">Connect your calendar</div>
            <p className="mt-0.5 max-w-xs text-[13px] leading-relaxed text-ink-2">See today’s meetings here and name recordings after them.</p>
            <Button size="sm" className="mt-3 rounded-full px-3.5" onClick={() => navigate({ name: "settings", section: "tools" })}>
              Connect calendar
            </Button>
          </div>
        ) : groups.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center px-6 text-center">
            <p className="text-[13.5px] text-ink-2">Nothing else on your calendar today or tomorrow.</p>
            <button onClick={() => navigate({ name: "settings", section: "tools" })} className="mt-1 text-[12.5px] text-ink-3 underline-offset-2 hover:text-ink hover:underline">
              Calendar settings
            </button>
          </div>
        ) : (
          <div className="space-y-1 py-1">
            {groups.map((g, i) => (
              <div key={g.day}>
                {(i > 0 || g.day !== "Today") && <div className="px-3 pb-1 pt-2 text-[12px] text-ink-3">{g.day}</div>}
                <ul>
                  {g.events.map((e) => (
                    <EventRow key={e.id} event={e} now={now} />
                  ))}
                </ul>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

function DateBlock({ now }: { now: Date }) {
  return (
    <div className="w-[168px] shrink-0 px-6 py-5">
      <div className="flex items-start gap-2.5">
        <span className="font-display text-[44px] leading-[0.9] tracking-tight tabular-nums">{now.getDate()}</span>
        <span className="pt-0.5 text-[13px] leading-tight">
          <span className="flex items-center gap-1.5 font-medium">
            {now.toLocaleDateString(undefined, { month: "long" })}
            <span className="h-1.5 w-1.5 rounded-full bg-rec" aria-label="Today" />
          </span>
          <span className="text-ink-3">{now.toLocaleDateString(undefined, { weekday: "short" })}</span>
        </span>
      </div>
    </div>
  );
}

function EventRow({ event: e, now }: { event: UpcomingEvent; now: Date }) {
  const { recording, startRecording, navigate, profile, toast } = useApp();
  const soon = soonLabel(e, now);
  const people = peopleLabel(e, { name: profile?.name, email: profile?.email });
  const join = () => ipc.calendarJoin(e.id).catch((err) => toast(errorMessage(err)));
  const [open, setOpen] = useState(false);
  const isMe = (a: { name: string | null; email: string | null }) =>
    (!!profile?.email && a.email?.toLowerCase() === profile.email.toLowerCase()) ||
    (!!profile?.name && a.name?.trim().toLowerCase() === profile.name.trim().toLowerCase());
  const when = e.allDay
    ? "All day"
    : `${new Date(e.startsAt).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short" })}, ${timeLabel(e.startsAt)} – ${timeLabel(e.endsAt)}`;
  return (
    <li className="group flex items-center gap-3 rounded-xl px-3 py-2 hover:bg-sunken/60">
      <span className={clsx("h-8 w-[3px] shrink-0 rounded-full", soon === "Now" ? "bg-rec" : "bg-accent/70")} aria-hidden />
      <button className="min-w-0 flex-1 text-left" onClick={() => setOpen(true)} title="Who's invited and the agenda">
        <div className="flex items-center gap-2">
          <span className="truncate text-[14px] font-medium">{e.title}</span>
          {soon && <span className={clsx("shrink-0 text-[12px] font-medium", soon === "Now" ? "text-rec" : "text-accent")}>{soon}</span>}
        </div>
        <div className="truncate text-[12.5px] text-ink-3">
          {e.allDay ? "All day" : `${timeLabel(e.startsAt)} – ${timeLabel(e.endsAt)}`}
          {people && `, ${people}`}
        </div>
      </button>
      {open && (
        <InviteDialog
          title={e.title}
          subtitle={[when, e.location, e.calendar].filter(Boolean).join(" · ")}
          people={e.attendees.map((a, i) => ({
            key: a.email ?? `${a.name}-${i}`,
            name: a.name?.trim() || a.email?.split("@")[0] || "Someone",
            email: a.email,
            tags: a.organizer ? ["Organizer"] : [],
            you: isMe(a),
          }))}
          agenda={e.agenda}
          empty="This calendar didn’t share who’s invited or an agenda. A link published from Outlook often leaves them out; Mac Calendar includes them."
          onClose={() => setOpen(false)}
          actions={
            !e.allDay && (
              <>
                {e.joinUrl && (
                  <Button size="sm" variant="ghost" onClick={join}>
                    <Video size={14} /> Join
                  </Button>
                )}
                <Button
                  size="sm"
                  variant="primary"
                  disabled={recording.active}
                  onClick={() => {
                    setOpen(false);
                    startRecording(e.title);
                  }}
                >
                  <Mic size={14} /> Record
                </Button>
              </>
            )
          }
        />
      )}
      {!e.allDay && (
        <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
          {e.joinUrl && (
            <Button size="sm" variant="ghost" onClick={join} title="Open the meeting link in your browser">
              <Video size={14} /> Join
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => navigate({ name: "prepare", subject: e.title })} title="Prepare a brief from past meetings">
            <FileText size={14} /> Prepare
          </Button>
          <Button size="sm" variant="ghost" disabled={recording.active} onClick={() => startRecording(e.title)} title="Record this meeting">
            <Mic size={14} /> Record
          </Button>
        </div>
      )}
    </li>
  );
}
