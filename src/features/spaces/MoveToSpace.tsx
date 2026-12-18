import { Layers } from "lucide-react";
import { spaceOf } from "../../lib/spaces";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Meeting } from "../../types";

/** "Space: My Space ▾" on a meeting: moves it to another space. */
export function MoveToSpace({ meeting }: { meeting: Pick<Meeting, "id" | "spaceId"> }) {
  const { spaces, toast, refreshMeetings } = useApp();
  if (spaces.length < 2) return null;
  const current = spaceOf(meeting);
  return (
    <label className="inline-flex h-8 items-center gap-1.5 rounded-lg px-2 text-[12.5px] text-ink-2 hover:bg-sunken" title="Move to another space">
      <Layers size={14} className="text-ink-3" />
      <select
        aria-label="Space"
        value={current}
        onChange={async (e) => {
          const to = e.target.value;
          try {
            await ipc.moveToSpace([meeting.id], to);
            await refreshMeetings();
            toast(`Moved to ${spaces.find((s) => s.id === to)?.name ?? "the space"}`, "info");
          } catch (err) {
            toast(errorMessage(err));
          }
        }}
        className="max-w-[140px] cursor-pointer truncate bg-transparent focus:outline-none"
      >
        {spaces.map((s) => (
          <option key={s.id} value={s.id}>
            {s.name}
          </option>
        ))}
      </select>
    </label>
  );
}
