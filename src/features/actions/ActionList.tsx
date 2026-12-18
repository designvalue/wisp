import clsx from "clsx";
import { Calendar, Check, Plus, Trash2, User } from "lucide-react";
import { useState } from "react";
import { Button, IconButton, inputCls } from "../../components/ui";
import { isOverdue } from "../../lib/format";
import { isIsoDate } from "../../lib/summary";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import { ACTION_STATUSES, type ActionItem, type ActionPatch, type ActionStatus } from "../../types";

const STATUS_LABEL: Record<ActionStatus, string> = {
  open: "Open",
  in_progress: "In progress",
  completed: "Completed",
  blocked: "Blocked",
  cancelled: "Cancelled",
};

export function ActionRow({
  action,
  showMeeting,
  onChanged,
}: {
  action: ActionItem;
  showMeeting?: boolean;
  onChanged: () => void;
}) {
  const { toast, navigate } = useApp();
  const done = action.status === "completed";
  const overdue = isOverdue(action.dueDate, action.status);
  // Deadlines from Wisp AI are kept as said ("Friday") until the user picks a date.
  const spokenDue = action.dueDate && !isIsoDate(action.dueDate) ? action.dueDate : null;

  const patch = async (p: ActionPatch) => {
    try {
      await ipc.updateAction(action.id, p);
      onChanged();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  return (
    <li className="group flex items-start gap-3 px-4 py-3">
      <button
        role="checkbox"
        aria-checked={done}
        aria-label={done ? "Mark as open" : "Mark as completed"}
        onClick={() => patch({ status: done ? "open" : "completed" })}
        className={clsx(
          "mt-0.5 flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-md border transition-colors",
          done ? "border-ok bg-ok text-white" : "border-ink-3 hover:border-ink",
        )}
      >
        {done && <Check size={12} strokeWidth={3} />}
      </button>
      <div className="min-w-0 flex-1">
        <input
          defaultValue={action.title}
          aria-label="Action title"
          onBlur={(e) => e.target.value.trim() && e.target.value !== action.title && patch({ title: e.target.value })}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          className={clsx(
            "w-full bg-transparent text-[14px] focus:outline-none",
            done && "text-ink-3 line-through",
          )}
        />
        <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] text-ink-3">
          <label className="flex items-center gap-1">
            <User size={12} />
            <input
              defaultValue={action.owner ?? ""}
              placeholder="No owner"
              aria-label="Owner"
              onBlur={(e) => e.target.value !== (action.owner ?? "") && patch({ owner: e.target.value || null })}
              className="w-24 bg-transparent placeholder:text-ink-3 focus:text-ink focus:outline-none"
            />
          </label>
          <label className={clsx("flex items-center gap-1", overdue && "text-rec")}>
            <Calendar size={12} />
            {spokenDue && (
              <span className="text-ink-2" title="As said in the meeting. Pick a date to replace it.">
                “{spokenDue}”
              </span>
            )}
            <input
              type="date"
              defaultValue={spokenDue ? "" : (action.dueDate ?? "")}
              aria-label="Due date"
              onChange={(e) => patch({ dueDate: e.target.value || null })}
              className="bg-transparent focus:outline-none"
            />
            {overdue && <span>Overdue</span>}
          </label>
          {showMeeting && action.meetingId && (
            <button
              className="truncate hover:text-ink"
              onClick={() => navigate({ name: "meetings", meetingId: action.meetingId! })}
            >
              {action.meetingTitle}
            </button>
          )}
        </div>
      </div>
      <select
        value={action.status}
        aria-label="Status"
        onChange={(e) => patch({ status: e.target.value as ActionStatus })}
        className="h-7 rounded-md border border-line bg-canvas px-1.5 text-[12px] text-ink-2"
      >
        {ACTION_STATUSES.map((s) => (
          <option key={s} value={s}>
            {STATUS_LABEL[s]}
          </option>
        ))}
      </select>
      <IconButton
        label="Delete action"
        className="opacity-0 group-focus-within:opacity-100 group-hover:opacity-100"
        onClick={async () => {
          try {
            await ipc.deleteAction(action.id);
            onChanged();
          } catch (e) {
            toast(errorMessage(e));
          }
        }}
      >
        <Trash2 size={14} />
      </IconButton>
    </li>
  );
}

/** Inline form to add a manual action (FR-12.08). Owner and deadline stay empty unless typed. */
export function AddAction({ meetingId, onAdded }: { meetingId?: string; onAdded: () => void }) {
  const toast = useApp((s) => s.toast);
  const [title, setTitle] = useState("");
  const [owner, setOwner] = useState("");
  const [due, setDue] = useState("");

  const submit = async () => {
    if (!title.trim()) return;
    try {
      await ipc.createAction({ meetingId: meetingId ?? null, title, owner: owner || null, dueDate: due || null });
      setTitle("");
      setOwner("");
      setDue("");
      onAdded();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  return (
    <form
      className="flex gap-2"
      onSubmit={(e) => {
        e.preventDefault();
        submit();
      }}
    >
      <input className={inputCls} placeholder="Add an action…" value={title} onChange={(e) => setTitle(e.target.value)} aria-label="New action" />
      <input className={clsx(inputCls, "w-32")} placeholder="Owner" value={owner} onChange={(e) => setOwner(e.target.value)} aria-label="New action owner" />
      <input type="date" className={clsx(inputCls, "w-36")} value={due} onChange={(e) => setDue(e.target.value)} aria-label="New action due date" />
      <Button type="submit" variant="primary" disabled={!title.trim()} className="shrink-0">
        <Plus size={15} /> Add
      </Button>
    </form>
  );
}
