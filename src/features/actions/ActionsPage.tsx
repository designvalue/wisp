import clsx from "clsx";
import { CheckSquare, Sparkles } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { EmptyState } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { ActionItem } from "../../types";
import { ActionRow, AddAction } from "./ActionList";

type Filter = "pending" | "completed" | "all";

export function ActionsPage() {
  const toast = useApp((s) => s.toast);
  const navigate = useApp((s) => s.navigate);
  const meetings = useApp((s) => s.meetings);
  const waiting = meetings.filter((m) => m.suggestedActions > 0);
  const suggested = waiting.reduce((n, m) => n + m.suggestedActions, 0);
  const [actions, setActions] = useState<ActionItem[]>([]);
  const [filter, setFilter] = useState<Filter>("pending");

  const load = useCallback(async () => {
    try {
      setActions(await ipc.listActions());
    } catch (e) {
      toast(errorMessage(e));
    }
  }, [toast]);

  useEffect(() => {
    load();
    const un = events.onMeetingsChanged(load);
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  const visible = actions.filter((a) =>
    filter === "all" ? true : filter === "completed" ? a.status === "completed" : !["completed", "cancelled"].includes(a.status),
  );

  return (
    <div className="mx-auto max-w-3xl px-8 pb-10 pt-2">
      <h1 className="font-display text-[30px] leading-tight tracking-tight">Actions</h1>
      <p className="mt-1 text-[13px] text-ink-2">Commitments from your meetings, plus anything you add yourself.</p>

      <div className="mt-6">
        <AddAction onAdded={load} />
      </div>

      {suggested > 0 && (
        <div className="mt-4 flex items-start gap-3 rounded-xl border border-line bg-panel px-4 py-3 text-[13px]">
          <Sparkles size={15} className="mt-0.5 shrink-0 text-accent" />
          <div className="min-w-0">
            <p className="text-ink-2">
              Wisp AI suggested {suggested} action{suggested === 1 ? "" : "s"}. Confirm the real ones under Action items in the meeting’s summary and they’ll appear here.
            </p>
            <ul className="mt-1.5 space-y-0.5">
              {waiting.map((m) => (
                <li key={m.id}>
                  <button
                    onClick={() => navigate({ name: "meetings", meetingId: m.id, tab: "summary" })}
                    className="text-left text-accent hover:underline"
                  >
                    Review {m.suggestedActions} in {m.title}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        </div>
      )}

      <div className="mt-6 flex gap-1" role="tablist">
        {(["pending", "completed", "all"] as Filter[]).map((f) => (
          <button
            key={f}
            role="tab"
            aria-selected={filter === f}
            onClick={() => setFilter(f)}
            className={clsx(
              "h-7 rounded-md px-2.5 text-[13px] capitalize",
              filter === f ? "bg-sunken font-medium" : "text-ink-2 hover:bg-sunken/70",
            )}
          >
            {f}
          </button>
        ))}
      </div>

      <div className="mt-3 rounded-xl border border-line">
        {visible.length === 0 ? (
          <EmptyState icon={<CheckSquare size={28} />} title={filter === "completed" ? "Nothing completed yet" : "All clear"}>
            Add an action above, or from a meeting’s Actions tab.
          </EmptyState>
        ) : (
          <ul className="divide-y divide-line">
            {visible.map((a) => (
              <ActionRow key={`${a.id}-${a.updatedAt}`} action={a} showMeeting onChanged={load} />
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
