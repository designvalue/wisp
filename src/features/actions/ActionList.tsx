/** Shared parts of the to-do lists: status names and the due-date field. */
import clsx from "clsx";
import { useEffect, useRef, useState } from "react";
import type { ActionStatus } from "../../types";

export const STATUS_LABEL: Record<ActionStatus, string> = {
  open: "To do",
  in_progress: "In progress",
  completed: "Done",
  blocked: "Blocked",
  cancelled: "Cancelled",
};

/**
 * A date that shows as words until clicked. An empty date input on macOS
 * draws today's date in grey, which reads as "due today", so the input only
 * appears while picking.
 */
export function DateField({
  value,
  label,
  empty,
  onPick,
  className,
}: {
  value: string;
  /** What to show instead of the date (e.g. "In 3 days"); the date itself otherwise. */
  label?: string | null;
  empty: string;
  onPick: (v: string) => void;
  className?: string;
}) {
  const [editing, setEditing] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!editing) return;
    input.current?.focus();
    try {
      input.current?.showPicker?.();
    } catch {
      /* the field itself still works */
    }
  }, [editing]);
  if (editing) {
    return (
      <input
        ref={input}
        type="date"
        defaultValue={value}
        aria-label="Due date"
        onChange={(e) => onPick(e.target.value)}
        onBlur={() => setEditing(false)}
        onKeyDown={(e) => (e.key === "Enter" || e.key === "Escape") && setEditing(false)}
        className={clsx("bg-transparent focus:outline-none", className)}
      />
    );
  }
  const shown = label ?? (value ? new Date(`${value}T00:00`).toLocaleDateString(undefined, { day: "numeric", month: "short" }) : null);
  return (
    <button type="button" onClick={() => setEditing(true)} aria-label="Due date" className={shown ? className : "text-ink-3"}>
      {shown ?? empty}
    </button>
  );
}

/** "Today", "Tomorrow", "In 4 days", "2 days late"… for a picked date. */
export function dueLabel(days: number | null, done: boolean): string | null {
  if (days === null) return null;
  if (days === 0) return "Today";
  if (days === 1) return "Tomorrow";
  if (days === -1) return done ? "Yesterday" : "1 day late";
  if (days < 0) return done ? `${-days} days ago` : `${-days} days late`;
  if (days < 7) return `In ${days} days`;
  return null;
}
