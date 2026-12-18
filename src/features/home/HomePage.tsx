import { CheckSquare, Mic, UserRound, X } from "lucide-react";
import { useState } from "react";
import { UpcomingList } from "../calendar/UpcomingList";
import { ProfileForm, skipProfile } from "../profile/ProfileForm";
import { Button, ShortcutKeys, StatusBadge, inputCls } from "../../components/ui";
import { formatDuration, timeLabel } from "../../lib/format";
import { useApp, useSpaceMeetings } from "../../stores/app";

function greeting(d = new Date()) {
  const h = d.getHours();
  return h < 12 ? "Good morning" : h < 17 ? "Good afternoon" : "Good evening";
}

export function HomePage() {
  const { recording, startRecording, navigate, profile } = useApp();
  const meetings = useSpaceMeetings();
  const [editing, setEditing] = useState(false);
  const firstName = profile?.name.trim().split(/\s+/)[0];
  const [title, setTitle] = useState("");
  const today = meetings.filter((m) => new Date(m.startedAt).toDateString() === new Date().toDateString());
  const openActions = meetings.reduce((n, m) => n + m.openActions, 0);

  const start = async () => {
    await startRecording(title);
    setTitle("");
  };

  return (
    <div className="mx-auto max-w-2xl px-8 py-10">
      <div className="text-[13px] text-ink-3">
        {new Date().toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "long" })}
      </div>
      <h1 className="mt-1 text-2xl font-semibold tracking-tight">
        {greeting()}
        {firstName ? `, ${firstName}` : ""}
      </h1>

      {profile && !profile.asked && (
        <div className="mt-6 rounded-2xl border border-line bg-panel p-4">
          {editing ? (
            <ProfileForm autoFocus onSaved={() => setEditing(false)} extraActions={<Button variant="ghost" type="button" onClick={() => setEditing(false)}>Cancel</Button>} />
          ) : (
            <div className="flex items-center gap-3">
              <UserRound size={18} className="shrink-0 text-accent" />
              <div className="min-w-0 flex-1 text-[13px]">
                <div className="font-medium">Add your profile</div>
                <div className="text-ink-2">Show your name instead of “You” on your own lines, and let Wisp AI assign your action items to you.</div>
              </div>
              <Button size="sm" variant="primary" onClick={() => setEditing(true)}>
                Add
              </Button>
              <button onClick={() => skipProfile()} aria-label="Not now" title="Not now" className="rounded-md p-1 text-ink-3 hover:bg-sunken hover:text-ink">
                <X size={14} />
              </button>
            </div>
          )}
        </div>
      )}

      <div className="mt-8 rounded-2xl border border-line bg-panel p-5">
        {recording.active ? (
          <div className="flex items-center justify-between gap-4">
            <div>
              <div className="font-medium">A recording is in progress</div>
              <div className="mt-0.5 text-[13px] text-ink-2">Use the bar above to pause or stop it.</div>
            </div>
            <Button onClick={() => recording.meetingId && navigate({ name: "meetings", meetingId: recording.meetingId })}>
              Open meeting
            </Button>
          </div>
        ) : (
          <>
            <div className="flex gap-2">
              <input
                className={inputCls}
                placeholder="Meeting title (optional)"
                value={title}
                onChange={(e) => setTitle(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && start()}
                aria-label="Meeting title"
              />
              <Button variant="record" onClick={start} className="shrink-0">
                <Mic size={15} /> Start recording
              </Button>
            </div>
            <p className="mt-3 text-[12.5px] leading-relaxed text-ink-2">
              Records your microphone to this device only. Let participants know you are recording.{" "}
              <span className="whitespace-nowrap">
                Shortcut <ShortcutKeys />
              </span>
            </p>
          </>
        )}
      </div>

      <UpcomingList />

      <div className="mt-8 grid grid-cols-2 gap-3">
        <button
          onClick={() => navigate({ name: "meetings" })}
          className="rounded-xl border border-line p-4 text-left transition-colors hover:bg-panel"
        >
          <div className="text-2xl font-semibold tabular-nums">{today.length}</div>
          <div className="text-[13px] text-ink-2">{today.length === 1 ? "meeting today" : "meetings today"}</div>
        </button>
        <button
          onClick={() => navigate({ name: "actions" })}
          className="rounded-xl border border-line p-4 text-left transition-colors hover:bg-panel"
        >
          <div className="text-2xl font-semibold tabular-nums">{openActions}</div>
          <div className="text-[13px] text-ink-2">open {openActions === 1 ? "action" : "actions"}</div>
        </button>
      </div>

      <h2 className="mt-10 mb-2 text-[13px] font-medium text-ink-2">Recent meetings</h2>
      {meetings.length === 0 ? (
        <p className="rounded-xl border border-dashed border-line px-4 py-6 text-center text-[13px] text-ink-3">
          Your meetings will appear here after your first recording.
        </p>
      ) : (
        <ul className="divide-y divide-line rounded-xl border border-line">
          {meetings.slice(0, 5).map((m) => (
            <li key={m.id}>
              <button
                onClick={() => navigate({ name: "meetings", meetingId: m.id })}
                className="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-panel"
              >
                <div className="min-w-0 flex-1">
                  <div className="truncate font-medium">{m.title}</div>
                  <div className="text-[12.5px] text-ink-3">
                    {new Date(m.startedAt).toLocaleDateString()} · {timeLabel(m.startedAt)}
                    {m.durationMs > 0 && ` · ${formatDuration(m.durationMs)}`}
                  </div>
                </div>
                {m.openActions > 0 && (
                  <span className="flex items-center gap-1 text-[12px] text-ink-2">
                    <CheckSquare size={13} /> {m.openActions}
                  </span>
                )}
                <StatusBadge status={m.status} />
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
