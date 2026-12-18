import clsx from "clsx";
import { CheckSquare } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { EmptyState } from "../../components/ui";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { ActionItem } from "../../types";
import { ActionRow, AddAction } from "./ActionList";

type Filter = "pending" | "completed" | "all";

export function ActionsPage() {
  const toast = useApp((s) => s.toast);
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
    <div className="mx-auto max-w-3xl px-8 py-10">
      <h1 className="font-display text-[30px] leading-tight tracking-tight">Actions</h1>
      <p className="mt-1 text-[13px] text-ink-2">Commitments from your meetings, plus anything you add yourself.</p>

      <div className="mt-6">
        <AddAction onAdded={load} />
      </div>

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
