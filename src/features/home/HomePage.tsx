import clsx from "clsx";
import { ArrowUp, CheckSquare, FileText, Sparkles, UserRound, X } from "lucide-react";
import { useRef, useState } from "react";
import { ComingUp } from "../calendar/ComingUp";
import { ProfileForm, skipProfile } from "../profile/ProfileForm";
import { Button, ShortcutKeys } from "../../components/ui";
import { formatDuration, groupByDay, shortDayLabel, timeLabel } from "../../lib/format";
import { useApp, useSpaceMeetings } from "../../stores/app";
import type { Meeting } from "../../types";

/** How many past meetings Home lists before "All meetings". */
const RECENT = 30;

export function HomePage() {
  const { recording, navigate, profile } = useApp();
  const meetings = useSpaceMeetings();
  const [editing, setEditing] = useState(false);
  const recent = meetings.slice(0, RECENT);
  const days = groupByDay(recent, (m) => m.startedAt);

  return (
    <div className="flex min-h-full flex-col">
      <div className="mx-auto w-full max-w-[760px] flex-1 px-8 pb-8 pt-2">
        <h1 className="font-display text-[34px] leading-tight tracking-tight">Coming up</h1>
        <ComingUp />

        {recording.active && recording.meetingId && (
          <button
            onClick={() => navigate({ name: "meetings", meetingId: recording.meetingId! })}
            className="mt-3 flex w-full items-center gap-3 rounded-2xl border border-rec/30 bg-rec/5 px-4 py-3 text-left text-[13.5px] hover:bg-rec/10"
          >
            <span className="rec-dot h-2 w-2 shrink-0 rounded-full bg-rec" aria-hidden />
            <span className="flex-1 font-medium">Recording now</span>
            <span className="text-ink-2">Open live transcript</span>
          </button>
        )}

        {profile && !profile.asked && (
          <div className="mt-3 rounded-2xl border border-line px-4 py-3">
            {editing ? (
              <ProfileForm autoFocus onSaved={() => setEditing(false)} extraActions={<Button variant="ghost" type="button" onClick={() => setEditing(false)}>Cancel</Button>} />
            ) : (
              <div className="flex items-center gap-3">
                <UserRound size={17} className="shrink-0 text-ink-3" />
                <div className="min-w-0 flex-1 text-[13.5px]">
                  <span className="font-medium">Add your name</span>
                  <span className="text-ink-2"> so your own lines and action items show it instead of “You”.</span>
                </div>
                <Button size="sm" onClick={() => setEditing(true)}>
                  Add
                </Button>
                <button onClick={() => skipProfile()} aria-label="Not now" title="Not now" className="rounded-md p-1 text-ink-3 hover:bg-sunken hover:text-ink">
                  <X size={14} />
                </button>
              </div>
            )}
          </div>
        )}

        {meetings.length === 0 ? (
          <div className="mt-12 text-center">
            <p className="text-[14px] text-ink-2">Your meetings will appear here after your first recording.</p>
            <p className="mt-1.5 text-[13px] text-ink-3">
              Press Record above, or <ShortcutKeys /> from anywhere. Let participants know you are recording.
            </p>
          </div>
        ) : (
          <div className="mt-8">
            {days.map(([day, list]) => (
              <section key={day} className="mt-5 first:mt-0">
                <h2 className="mb-1 px-3 text-[12.5px] text-ink-3">{shortDayLabel(list[0].startedAt)}</h2>
                <ul>
                  {list.map((m) => (
                    <MeetingRow key={m.id} meeting={m} live={recording.meetingId === m.id} />
                  ))}
                </ul>
              </section>
            ))}
            {meetings.length > RECENT && (
              <button onClick={() => navigate({ name: "meetings" })} className="mt-4 px-3 text-[13px] text-ink-2 hover:text-ink">
                All {meetings.length} meetings
              </button>
            )}
          </div>
        )}
      </div>
      <AskBar />
    </div>
  );
}

function MeetingRow({ meeting: m, live }: { meeting: Meeting; live: boolean }) {
  const navigate = useApp((s) => s.navigate);
  const note =
    m.status === "processing" ? "Writing transcript…" : m.status === "failed" ? "Couldn’t finish" : m.status === "recording" || m.status === "paused" ? "Recording" : null;
  return (
    <li>
      <button
        onClick={() => navigate({ name: "meetings", meetingId: m.id })}
        className="group flex w-full items-center gap-3.5 rounded-xl px-3 py-2.5 text-left transition-colors hover:bg-panel"
      >
        <span className="relative inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border border-line bg-panel text-ink-3 group-hover:bg-canvas">
          <FileText size={16} />
          {live && <span className="rec-dot absolute -right-0.5 -top-0.5 h-2.5 w-2.5 rounded-full border-2 border-canvas bg-rec" aria-label="Recording" />}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[14.5px]">{m.title}</span>
          <span className="flex items-center gap-2 text-[12.5px] text-ink-3">
            {note ? <span className={m.status === "failed" ? "text-rec" : "text-accent"}>{note}</span> : m.durationMs > 0 && <span>{formatDuration(m.durationMs)}</span>}
            {m.openActions > 0 && (
              <span className="inline-flex items-center gap-1">
                <CheckSquare size={12} /> {m.openActions} open
              </span>
            )}
            {m.suggestedActions > 0 && (
              <span className="inline-flex items-center gap-1" title="Suggested by Wisp AI. Confirm them on the meeting's Actions tab.">
                <Sparkles size={12} /> {m.suggestedActions} suggested
              </span>
            )}
          </span>
        </span>
        <span className="shrink-0 whitespace-nowrap text-[12.5px] tabular-nums text-ink-3">{timeLabel(m.startedAt)}</span>
      </button>
    </li>
  );
}

/** "Ask anything" floating at the foot of Home: a short pill that widens
 * when clicked; opens Ask Wisp AI with the question. */
function AskBar() {
  const { navigate, meetings } = useApp();
  const [q, setQ] = useState("");
  const [focused, setFocused] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const open = meetings.reduce((n, m) => n + m.openActions, 0);
  const wide = focused || !!q.trim();
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    if (q.trim()) navigate({ name: "ask", q: q.trim() });
  };
  if (meetings.length === 0) return null;
  return (
    <div
      className={clsx(
        "pointer-events-none sticky bottom-0 px-8 pb-5",
        wide ? "bg-gradient-to-t from-canvas via-canvas/90 to-transparent pt-8" : "pt-4",
      )}
    >
      <form
        onSubmit={submit}
        onClick={() => input.current?.focus()}
        onFocus={() => setFocused(true)}
        onBlur={(e) => {
          if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setFocused(false);
        }}
        className={clsx(
          "pointer-events-auto mx-auto flex cursor-text items-center gap-2 border border-line bg-panel transition-[max-width,border-radius,box-shadow] duration-200 ease-out",
          wide
            ? "max-w-[760px] rounded-2xl py-2 pl-5 pr-2 shadow-[0_18px_50px_-18px_rgb(0_0_0/0.4)]"
            : "max-w-[340px] rounded-full py-1 pl-4 pr-1.5 shadow-[0_8px_24px_-12px_rgb(0_0_0/0.25)]",
        )}
      >
        <input
          ref={input}
          value={q}
          onChange={(e) => setQ(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              setQ("");
              input.current?.blur();
            }
          }}
          placeholder={wide ? "Ask anything about your meetings" : "Ask anything"}
          aria-label="Ask Wisp AI"
          className={clsx(
            "min-w-0 flex-1 bg-transparent placeholder:text-ink-3 focus:outline-none",
            wide ? "h-9 text-[14.5px]" : "h-8 text-[14px]",
          )}
        />
        {q.trim() ? (
          <button type="submit" aria-label="Ask" className="inline-flex h-9 w-9 items-center justify-center rounded-xl bg-ink text-canvas hover:opacity-90">
            <ArrowUp size={16} />
          </button>
        ) : wide && open > 0 ? (
          <button
            type="button"
            onClick={() => navigate({ name: "actions" })}
            className="inline-flex h-9 items-center gap-2 rounded-xl border border-line bg-canvas px-3 text-[13px] text-ink-2 hover:text-ink"
          >
            <CheckSquare size={14} /> {open} open {open === 1 ? "action" : "actions"}
          </button>
        ) : (
          <span className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-ink text-canvas opacity-25">
            <ArrowUp size={15} />
          </span>
        )}
      </form>
    </div>
  );
}
