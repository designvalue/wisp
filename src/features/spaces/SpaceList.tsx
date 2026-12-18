import { ask } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import { Layers, Pencil, Plus, Trash2, UserRound } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { ALL_SPACES, MY_SPACE } from "../../lib/spaces";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Space } from "../../types";

/** A stable hue per space, so "Client A" keeps its colour everywhere. */
export function spaceHue(id: string): number {
  let h = 0;
  for (const c of id) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return [28, 152, 205, 262, 330, 95, 180][h % 7];
}

/** The small square in front of a space's name. */
export function SpaceTile({ space, size = 22 }: { space: Pick<Space, "id" | "name">; size?: number }) {
  const style = { width: size, height: size };
  if (space.id === MY_SPACE) {
    return (
      <span style={style} className="inline-flex shrink-0 items-center justify-center rounded-md bg-sunken text-ink-2" aria-hidden>
        <UserRound size={Math.round(size * 0.6)} />
      </span>
    );
  }
  return (
    <span
      style={{ ...style, ["--h" as string]: spaceHue(space.id), fontSize: Math.round(size * 0.5) }}
      className="space-tile inline-flex shrink-0 items-center justify-center rounded-md font-semibold"
      aria-hidden
    >
      {space.name.trim().charAt(0).toUpperCase() || "·"}
    </span>
  );
}

/**
 * Spaces in the sidebar. Clicking one shows its meetings (and Home follows
 * it); new recordings go into the one picked. My Space is built in.
 */
export function SpaceList() {
  const { spaces, currentSpace, setCurrentSpace, refreshMeetings, toast, meetings, navigate } = useApp();
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const [name, setName] = useState("");
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (adding || editing) input.current?.focus();
  }, [adding, editing]);

  const pick = (id: string) => {
    setCurrentSpace(id);
    navigate({ name: "meetings" });
  };

  const cancel = () => {
    setAdding(false);
    setEditing(null);
    setName("");
  };

  const save = async () => {
    try {
      if (editing) {
        await ipc.renameSpace(editing, name);
      } else {
        const s = await ipc.createSpace(name);
        setCurrentSpace(s.id);
        toast(`Created “${s.name}”. New recordings go here; move meetings in from their page.`, "info");
      }
      cancel();
      await refreshMeetings();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const remove = async (s: Space) => {
    const note = s.meetings ? ` Its ${s.meetings === 1 ? "meeting moves" : `${s.meetings} meetings move`} to My Space.` : "";
    const ok = await ask(`Delete the space “${s.name}”?${note} No meetings are deleted.`, {
      title: "Delete space",
      kind: "warning",
      okLabel: "Delete",
    });
    if (!ok) return;
    try {
      await ipc.deleteSpace(s.id);
      if (currentSpace === s.id) setCurrentSpace(ALL_SPACES);
      await refreshMeetings();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const all = meetings.filter((m) => !m.archived).length;

  return (
    <section aria-label="Spaces" className="mt-5">
      <div className="group/head flex h-7 items-center justify-between px-2.5">
        <h2 className="text-[12.5px] font-medium text-ink-3">Spaces</h2>
        <button
          onClick={() => (setAdding(true), setEditing(null), setName(""))}
          aria-label="New space"
          title="New space"
          className="inline-flex h-6 w-6 items-center justify-center rounded-md text-ink-3 opacity-0 transition-opacity hover:bg-sunken hover:text-ink focus-visible:opacity-100 group-hover/head:opacity-100"
        >
          <Plus size={14} />
        </button>
      </div>
      <ul className="space-y-px">
        <li>
          <Row
            icon={
              <span className="inline-flex h-[22px] w-[22px] shrink-0 items-center justify-center rounded-md text-ink-3" aria-hidden>
                <Layers size={14} />
              </span>
            }
            label="All spaces"
            count={all}
            active={currentSpace === ALL_SPACES}
            onClick={() => pick(ALL_SPACES)}
          />
        </li>
        {spaces.map((s) => (
          <li key={s.id}>
            {editing === s.id ? (
              <NameField inputRef={input} value={name} onChange={setName} onSave={save} onCancel={cancel} />
            ) : (
              <Row
                icon={<SpaceTile space={s} />}
                label={s.name}
                count={s.meetings}
                active={currentSpace === s.id}
                onClick={() => pick(s.id)}
                actions={
                  <>
                    <IconAction label={`Rename ${s.name}`} onClick={() => (setEditing(s.id), setAdding(false), setName(s.name))}>
                      <Pencil size={12} />
                    </IconAction>
                    {s.id !== MY_SPACE && (
                      <IconAction label={`Delete ${s.name}`} onClick={() => remove(s)}>
                        <Trash2 size={12} />
                      </IconAction>
                    )}
                  </>
                }
              />
            )}
          </li>
        ))}
        {adding && (
          <li>
            <NameField inputRef={input} value={name} placeholder="Name, e.g. Client A" onChange={setName} onSave={save} onCancel={cancel} />
          </li>
        )}
      </ul>
      {spaces.length <= 1 && !adding && (
        <button
          onClick={() => (setAdding(true), setName(""))}
          className="mt-1 flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-[13px] text-ink-3 hover:bg-sunken/70 hover:text-ink"
        >
          <span className="inline-flex h-[22px] w-[22px] items-center justify-center">
            <Plus size={14} />
          </span>
          New space
        </button>
      )}
    </section>
  );
}

function Row({
  icon,
  label,
  count,
  active,
  onClick,
  actions,
}: {
  icon: React.ReactNode;
  label: string;
  count: number;
  active: boolean;
  onClick: () => void;
  actions?: React.ReactNode;
}) {
  return (
    <div className={clsx("group flex h-8 items-center rounded-lg pr-1 transition-colors", active ? "bg-sunken" : "hover:bg-sunken/70")}>
      <button
        onClick={onClick}
        aria-current={active ? "true" : undefined}
        className={clsx("flex h-full min-w-0 flex-1 items-center gap-2.5 px-2.5 text-left text-[13.5px]", active ? "font-medium text-ink" : "text-ink-2 hover:text-ink")}
      >
        {icon}
        <span className="min-w-0 flex-1 truncate">{label}</span>
        <span className={clsx("text-[11px] tabular-nums text-ink-3", actions && "group-hover:hidden group-focus-within:hidden")}>{count || ""}</span>
      </button>
      {actions && <span className="hidden items-center group-hover:flex group-focus-within:flex">{actions}</span>}
    </div>
  );
}

function IconAction({ label, onClick, children }: { label: string; onClick: () => void; children: React.ReactNode }) {
  return (
    <button aria-label={label} title={label} onClick={onClick} className="inline-flex h-6 w-6 items-center justify-center rounded-md text-ink-3 hover:bg-canvas hover:text-ink">
      {children}
    </button>
  );
}

function NameField({
  inputRef,
  value,
  placeholder,
  onChange,
  onSave,
  onCancel,
}: {
  inputRef: React.RefObject<HTMLInputElement | null>;
  value: string;
  placeholder?: string;
  onChange: (v: string) => void;
  onSave: () => void;
  onCancel: () => void;
}) {
  return (
    <form
      className="flex items-center gap-1 px-1 py-0.5"
      onSubmit={(e) => {
        e.preventDefault();
        if (value.trim()) onSave();
      }}
    >
      <input
        ref={inputRef}
        value={value}
        maxLength={60}
        placeholder={placeholder}
        aria-label="Space name"
        onChange={(e) => onChange(e.target.value)}
        onBlur={() => !value.trim() && onCancel()}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onCancel();
          }
        }}
        className="h-7 min-w-0 flex-1 rounded-md border border-line bg-canvas px-2 text-[13px] focus:border-accent focus:outline-none"
      />
      <button type="submit" disabled={!value.trim()} className="h-7 rounded-md bg-ink px-2 text-[12px] font-medium text-canvas disabled:opacity-40">
        Save
      </button>
    </form>
  );
}
