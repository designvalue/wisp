import { ask } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import { Check, ChevronsUpDown, Layers, Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { ALL_SPACES, MY_SPACE, spaceName } from "../../lib/spaces";
import { errorMessage, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { Space } from "../../types";

/**
 * The space picker at the top of the sidebar. A space groups meetings
 * ("Client A", "Personal"); My Space is built in. Picking one filters the
 * Meetings list, Home and Recent, and new recordings go into it.
 */
export function SpaceSwitcher() {
  const { spaces, currentSpace, setCurrentSpace, refreshMeetings, toast, meetings } = useApp();
  const [open, setOpen] = useState(false);
  const [adding, setAdding] = useState(false);
  const [editing, setEditing] = useState<string | null>(null);
  const [name, setName] = useState("");
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open]);

  useEffect(() => {
    if (adding || editing) input.current?.focus();
  }, [adding, editing]);

  const close = () => {
    setOpen(false);
    setAdding(false);
    setEditing(null);
    setName("");
  };

  const pick = (id: string) => {
    setCurrentSpace(id);
    close();
  };

  const save = async () => {
    try {
      if (editing) {
        await ipc.renameSpace(editing, name);
        setEditing(null);
      } else {
        const s = await ipc.createSpace(name);
        setCurrentSpace(s.id);
        setAdding(false);
        toast(`Created “${s.name}”. New recordings go here; move meetings in from their page.`, "info");
      }
      setName("");
      await refreshMeetings();
    } catch (e) {
      toast(errorMessage(e));
    }
  };

  const remove = async (s: Space) => {
    const note = s.meetings ? ` Its ${s.meetings === 1 ? "meeting moves" : `${s.meetings} meetings move`} to My Space.` : "";
    close();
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
    <div className="relative px-2 pb-3">
      <button
        onClick={() => (open ? close() : setOpen(true))}
        aria-haspopup="menu"
        aria-expanded={open}
        className="flex h-9 w-full items-center gap-2 rounded-lg border border-line bg-canvas px-2.5 text-left text-[13px] transition-colors hover:bg-sunken/70"
      >
        <Layers size={14} className="shrink-0 text-ink-3" />
        <span className="min-w-0 flex-1 truncate font-medium">{spaceName(currentSpace, spaces)}</span>
        <ChevronsUpDown size={13} className="shrink-0 text-ink-3" />
      </button>
      {open && (
        <>
          <div className="fixed inset-0 z-30" onClick={close} aria-hidden />
          <div role="menu" aria-label="Spaces" className="absolute left-2 right-2 top-full z-40 mt-1 rounded-xl border border-line bg-panel p-1 shadow-xl">
            <Row label="All spaces" count={all} active={currentSpace === ALL_SPACES} onClick={() => pick(ALL_SPACES)} />
            <div className="my-1 h-px bg-line" />
            {spaces.map((s) =>
              editing === s.id ? (
                <NameField key={s.id} inputRef={input} value={name} onChange={setName} onSave={save} onCancel={() => setEditing(null)} />
              ) : (
                <Row
                  key={s.id}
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
              ),
            )}
            <div className="my-1 h-px bg-line" />
            {adding ? (
              <NameField inputRef={input} value={name} placeholder="Space name, e.g. Client A" onChange={setName} onSave={save} onCancel={() => setAdding(false)} />
            ) : (
              <button
                role="menuitem"
                onClick={() => (setAdding(true), setEditing(null), setName(""))}
                className="flex h-8 w-full items-center gap-2 rounded-lg px-2 text-[13px] text-ink-2 hover:bg-sunken hover:text-ink"
              >
                <Plus size={14} /> New space
              </button>
            )}
          </div>
        </>
      )}
    </div>
  );
}

function Row({ label, count, active, onClick, actions }: { label: string; count: number; active: boolean; onClick: () => void; actions?: React.ReactNode }) {
  return (
    <div className={clsx("group flex h-8 items-center rounded-lg pr-1", active ? "bg-sunken" : "hover:bg-sunken/70")}>
      <button role="menuitemradio" aria-checked={active} onClick={onClick} className="flex h-full min-w-0 flex-1 items-center gap-2 px-2 text-left text-[13px]">
        <span className="w-3.5 shrink-0">{active && <Check size={13} className="text-accent" />}</span>
        <span className="min-w-0 flex-1 truncate">{label}</span>
        <span className="text-[11px] tabular-nums text-ink-3 group-hover:hidden">{count}</span>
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
      className="flex items-center gap-1 p-1"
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
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            onCancel();
          }
        }}
        className="h-7 min-w-0 flex-1 rounded-md border border-line bg-canvas px-2 text-[13px] focus:border-accent focus:outline-none"
      />
      <button type="submit" disabled={!value.trim()} className="h-7 rounded-md bg-accent px-2 text-[12px] font-medium text-white disabled:opacity-40">
        Save
      </button>
    </form>
  );
}
