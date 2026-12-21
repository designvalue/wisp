import clsx from "clsx";
import { ArrowDown, Check, CheckSquare, Plus, Search, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Button, IconButton, inputCls } from "../../components/ui";
import { isIsoDate } from "../../lib/summary";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import { ACTION_STATUSES, type ActionItem, type ActionPatch, type ActionStatus } from "../../types";
import { DateField, STATUS_LABEL, dueLabel } from "./ActionList";
import {
  EMPTY_FILTERS,
  NO_MEETING,
  NO_OWNER,
  choices,
  daysLeft,
  matches,
  narrowed,
  sortActions,
  type DueFilter,
  type Filters,
  type SortBy,
  type StatusFilter,
} from "./organize";

const STATUS: { id: StatusFilter; label: string }[] = [
  { id: "todo", label: "To do" },
  { id: "in_progress", label: "In progress" },
  { id: "blocked", label: "Blocked" },
  { id: "done", label: "Done" },
  { id: "all", label: "All" },
];
const DUE: { id: DueFilter; label: string }[] = [
  { id: "any", label: "Any date" },
  { id: "overdue", label: "Overdue" },
  { id: "today", label: "Due today" },
  { id: "week", label: "Due this week" },
  { id: "none", label: "No date" },
];
const SORT_KEY = "wisp.actions.sort";
/** The table's columns: tick, to-do, owner, due, (meeting), status, remove. */
const COLS = "grid grid-cols-[24px_minmax(0,1fr)_104px_96px_minmax(0,160px)_92px_28px] items-center gap-3";
const COLS_NO_MEETING = "grid grid-cols-[24px_minmax(0,1fr)_104px_96px_92px_28px] items-center gap-3";

/** A filter as a quiet pill that fills in when it's set. */
function Pick({ label, value, active, onChange, children }: { label: string; value: string; active: boolean; onChange: (v: string) => void; children: React.ReactNode }) {
  return (
    <select
      aria-label={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      className={clsx(
        "h-8 max-w-[12rem] truncate rounded-lg border px-2.5 text-[13px] transition-colors",
        active ? "border-accent/50 bg-accent/10 text-accent" : "border-line bg-canvas text-ink-2 hover:border-ink-3/50",
      )}
    >
      {children}
    </select>
  );
}

/** A column title; the sortable ones sort the table when clicked. */
function Head({ label, by, sort, onSort }: { label: string; by: SortBy; sort: SortBy; onSort: (s: SortBy) => void }) {
  return (
    <button
      onClick={() => onSort(by)}
      aria-pressed={sort === by}
      className={clsx("flex items-center gap-1 text-left hover:text-ink", sort === by && "text-ink")}
    >
      {label}
      {sort === by && <ArrowDown size={11} />}
    </button>
  );
}

/** One to-do on one line. Every cell edits in place. */
function Row({ action, onChanged, showMeeting = true }: { action: ActionItem; onChanged: () => void; showMeeting?: boolean }) {
  const { toast, navigate } = useApp();
  const done = action.status === "completed";
  const closed = done || action.status === "cancelled";
  const days = daysLeft(action, new Date());
  const late = !closed && days !== null && days < 0;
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
    <li className={clsx(showMeeting ? COLS : COLS_NO_MEETING, "group h-11 border-b border-line px-3 text-[13px] hover:bg-panel focus-within:bg-panel")}>
      <button
        role="checkbox"
        aria-checked={done}
        aria-label={done ? "Mark as not done" : "Mark as done"}
        onClick={() => patch({ status: done ? "open" : "completed" })}
        className={clsx(
          "group/check flex h-[18px] w-[18px] items-center justify-center rounded-full border-[1.5px] transition-colors",
          done ? "border-ok bg-ok text-white" : late ? "border-rec/70" : "border-ink-3/70 hover:border-ok",
        )}
      >
        <Check size={11} strokeWidth={3} className={done ? "" : "text-ok opacity-0 group-hover/check:opacity-70"} />
      </button>

      <div className="flex min-w-0 items-center gap-1.5">
        <input
          defaultValue={action.title}
          aria-label="To-do"
          title={action.title}
          onBlur={(e) => e.target.value.trim() && e.target.value !== action.title && patch({ title: e.target.value })}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
          className={clsx("min-w-0 flex-1 truncate bg-transparent text-[14px] focus:outline-none", closed && "text-ink-3 line-through decoration-ink-3/50")}
        />
      </div>

      <input
        defaultValue={action.owner ?? ""}
        placeholder="—"
        aria-label="Owner"
        onBlur={(e) => e.target.value !== (action.owner ?? "") && patch({ owner: e.target.value || null })}
        onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        className="min-w-0 truncate bg-transparent text-ink-2 placeholder:text-ink-3 focus:outline-none"
      />

      <div className={clsx("min-w-0 truncate", late ? "font-medium text-rec" : "text-ink-2")}>
        {spokenDue ? (
          <DateField value="" empty={`“${spokenDue}”`} onPick={(v) => patch({ dueDate: v || null })} />
        ) : (
          <DateField value={action.dueDate ?? ""} label={dueLabel(days, closed)} empty="—" onPick={(v) => patch({ dueDate: v || null })} />
        )}
      </div>

      {!showMeeting ? null : action.meetingId ? (
        <button
          onClick={() => navigate({ name: "meetings", meetingId: action.meetingId!, tab: "actions" })}
          title={action.meetingTitle ?? undefined}
          className="min-w-0 truncate text-left text-ink-3 hover:text-ink hover:underline"
        >
          {action.meetingTitle}
        </button>
      ) : (
        <span className="text-ink-3">—</span>
      )}

      <select
        value={action.status}
        aria-label="Status"
        onChange={(e) => patch({ status: e.target.value as ActionStatus })}
        className={clsx(
          "h-7 w-full min-w-0 cursor-pointer appearance-none rounded-md bg-transparent px-1 text-[12.5px] hover:bg-sunken focus:bg-sunken",
          action.status === "blocked" ? "text-rec" : action.status === "in_progress" ? "text-accent" : "text-ink-3",
        )}
      >
        {ACTION_STATUSES.map((s) => (
          <option key={s} value={s}>
            {STATUS_LABEL[s]}
          </option>
        ))}
      </select>

      <IconButton
        label="Remove to-do"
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

/** The "Add to-do" popup (FR-12.08). Owner and date stay empty unless typed. */
export function AddDialog({ meetingId, onClose, onAdded }: { meetingId?: string; onClose: () => void; onAdded: () => void }) {
  const toast = useApp((s) => s.toast);
  const [title, setTitle] = useState("");
  const [owner, setOwner] = useState("");
  const [due, setDue] = useState("");
  const [saving, setSaving] = useState(false);
  const first = useRef<HTMLInputElement>(null);

  const save = async (again: boolean) => {
    if (!title.trim() || saving) return;
    setSaving(true);
    try {
      await ipc.createAction({ meetingId: meetingId ?? null, title: title.trim(), owner: owner.trim() || null, dueDate: due || null });
      onAdded();
      if (again) {
        setTitle("");
        setOwner("");
        setDue("");
        first.current?.focus();
      } else onClose();
    } catch (e) {
      toast(errorMessage(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-40 flex items-start justify-center bg-black/30 p-6 pt-[18vh]" onClick={onClose}>
      <form
        role="dialog"
        aria-modal="true"
        aria-labelledby="add-todo-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
        onSubmit={(e) => {
          e.preventDefault();
          save(false);
        }}
        className="w-full max-w-md rounded-2xl border border-line bg-canvas p-5 shadow-xl"
      >
        <div className="flex items-center justify-between">
          <h1 id="add-todo-title" className="text-[16px] font-semibold">
            Add a to-do
          </h1>
          <IconButton label="Close" onClick={onClose}>
            <X size={16} />
          </IconButton>
        </div>
        <label className="mt-4 block text-[12.5px] text-ink-2">
          What needs doing
          <input ref={first} autoFocus className={clsx(inputCls, "mt-1")} value={title} onChange={(e) => setTitle(e.target.value)} />
        </label>
        <div className="mt-3 grid grid-cols-2 gap-3">
          <label className="block text-[12.5px] text-ink-2">
            Owner <span className="text-ink-3">(optional)</span>
            <input className={clsx(inputCls, "mt-1")} value={owner} onChange={(e) => setOwner(e.target.value)} />
          </label>
          <label className="block text-[12.5px] text-ink-2">
            Due <span className="text-ink-3">(optional)</span>
            <div className={clsx(inputCls, "mt-1 flex items-center")}>
              <DateField key={due || "empty"} value={due} empty="No date" onPick={setDue} className="w-full text-left text-ink" />
            </div>
          </label>
        </div>
        <div className="mt-5 flex justify-end gap-2">
          <Button type="button" onClick={() => save(true)} disabled={!title.trim() || saving}>
            Add another
          </Button>
          <Button type="submit" variant="primary" disabled={!title.trim() || saving}>
            Add to-do
          </Button>
        </div>
      </form>
    </div>
  );
}

/** A meeting's to-dos (its Actions tab): the same one-line rows, and the same Add button. */
export function MeetingTodos({ meetingId, actions, onChanged }: { meetingId: string; actions: ActionItem[]; onChanged: () => void }) {
  const [adding, setAdding] = useState(false);
  const rows = sortActions(actions, "due", new Date());
  return (
    <div>
      <div className="flex items-center justify-between">
        <p className="text-[13px] text-ink-3">{rows.length === 0 ? "No to-dos from this meeting yet." : `${rows.length} to-do${rows.length === 1 ? "" : "s"}`}</p>
        <Button onClick={() => setAdding(true)}>
          <Plus size={15} /> Add to-do
        </Button>
      </div>
      {rows.length > 0 && (
        <div className="mt-3">
          <div className={clsx(COLS_NO_MEETING, "h-8 border-b border-line px-3 text-[12px] text-ink-3")}>
            <span />
            <span>To-do</span>
            <span>Owner</span>
            <span>Due</span>
            <span>Status</span>
            <span />
          </div>
          <ul>
            {rows.map((a) => (
              <Row key={`${a.id}-${a.updatedAt}`} action={a} onChanged={onChanged} showMeeting={false} />
            ))}
          </ul>
        </div>
      )}
      {adding && <AddDialog meetingId={meetingId} onClose={() => setAdding(false)} onAdded={onChanged} />}
    </div>
  );
}

/** Actions (FR-12): every to-do, from Wisp AI and the user, as one simple list. */
export function ActionsPage() {
  const toast = useApp((s) => s.toast);
  const [actions, setActions] = useState<ActionItem[]>([]);
  const [filters, setFilters] = useState<Filters>(EMPTY_FILTERS);
  const [sort, setSort] = useState<SortBy>(() => (localStorage.getItem(SORT_KEY) as SortBy) || "due");
  const [adding, setAdding] = useState(false);
  const search = useRef<HTMLInputElement>(null);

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

  // "/" jumps to search.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement;
      if (e.key === "/" && !["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName) && !t.isContentEditable) {
        e.preventDefault();
        search.current?.focus();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const now = new Date();
  const set = (p: Partial<Filters>) => setFilters((f) => ({ ...f, ...p }));
  const sortBy = (s: SortBy) => {
    setSort(s);
    localStorage.setItem(SORT_KEY, s);
  };
  const rows = sortActions(
    actions.filter((a) => matches(a, filters, now)),
    sort,
    now,
  );
  const opts = useMemo(() => choices(actions), [actions]);
  const open = actions.filter((a) => matches(a, EMPTY_FILTERS, now)).length;
  const overdue = actions.filter((a) => matches(a, { ...EMPTY_FILTERS, due: "overdue" }, now)).length;
  const isNarrowed = narrowed(filters) || filters.status !== "todo";

  return (
    <div className="mx-auto max-w-5xl px-8 pb-16 pt-2">
      <div className="flex items-center justify-between gap-4">
        <div>
          <h1 className="font-display text-[30px] leading-tight tracking-tight">Actions</h1>
          <p className="mt-0.5 text-[13px] text-ink-3">
            {open} to do
            {overdue > 0 && (
              <>
                {", "}
                <button className="text-rec hover:underline" onClick={() => set({ status: "todo", due: "overdue" })}>
                  {overdue} overdue
                </button>
              </>
            )}
          </p>
        </div>
        <Button variant="primary" onClick={() => setAdding(true)}>
          <Plus size={15} /> Add to-do
        </Button>
      </div>

      <div className="mt-6 flex flex-wrap items-center gap-2">
        <label className="flex h-8 min-w-[12rem] flex-1 items-center gap-2 rounded-lg border border-line bg-canvas px-2.5 focus-within:border-accent">
          <Search size={14} className="text-ink-3" />
          <input
            ref={search}
            value={filters.q}
            onChange={(e) => set({ q: e.target.value })}
            onKeyDown={(e) => e.key === "Escape" && set({ q: "" })}
            placeholder="Search"
            aria-label="Search to-dos"
            className="min-w-0 flex-1 bg-transparent text-[13px] placeholder:text-ink-3 focus:outline-none"
          />
          {filters.q && (
            <button aria-label="Clear search" onClick={() => set({ q: "" })} className="text-ink-3 hover:text-ink">
              <X size={13} />
            </button>
          )}
        </label>
        <Pick label="Status" value={filters.status} active={filters.status !== "todo"} onChange={(v) => set({ status: v as StatusFilter })}>
          {STATUS.map((s) => (
            <option key={s.id} value={s.id}>
              {s.label}
            </option>
          ))}
        </Pick>
        <Pick label="Owner" value={filters.owner} active={!!filters.owner} onChange={(v) => set({ owner: v })}>
          <option value="">Any owner</option>
          {opts.owners.map((o) => (
            <option key={o.id} value={o.id}>
              {o.label}
            </option>
          ))}
          {opts.noOwner > 0 && <option value={NO_OWNER}>No owner</option>}
        </Pick>
        <Pick label="Meeting" value={filters.meeting} active={!!filters.meeting} onChange={(v) => set({ meeting: v })}>
          <option value="">Any meeting</option>
          {opts.meetings.map((m) => (
            <option key={m.id} value={m.id}>
              {m.label}
            </option>
          ))}
          {opts.noMeeting > 0 && <option value={NO_MEETING}>Added by you</option>}
        </Pick>
        <Pick label="Due" value={filters.due} active={filters.due !== "any"} onChange={(v) => set({ due: v as DueFilter })}>
          {DUE.map((d) => (
            <option key={d.id} value={d.id}>
              {d.label}
            </option>
          ))}
        </Pick>
        {isNarrowed && (
          <button className="px-1 text-[13px] text-accent hover:underline" onClick={() => setFilters(EMPTY_FILTERS)}>
            Reset
          </button>
        )}
      </div>

      <div className="mt-4">
        <div className={clsx(COLS, "h-8 border-b border-line px-3 text-[12px] text-ink-3")}>
          <span />
          <Head label="To-do" by="newest" sort={sort} onSort={sortBy} />
          <Head label="Owner" by="owner" sort={sort} onSort={sortBy} />
          <Head label="Due" by="due" sort={sort} onSort={sortBy} />
          <Head label="Meeting" by="meeting" sort={sort} onSort={sortBy} />
          <span>Status</span>
          <span />
        </div>
        {rows.length === 0 ? (
          <div className="flex flex-col items-center py-16 text-center">
            <CheckSquare size={26} className="text-ink-3" />
            <p className="mt-3 text-[14px] font-medium">{isNarrowed ? "Nothing matches" : "All clear"}</p>
            <p className="mt-1 text-[13px] text-ink-3">
              {isNarrowed ? "Try other words or reset the filters." : "Wisp AI adds the to-dos it hears in your meetings. You can add your own too."}
            </p>
          </div>
        ) : (
          <ul>
            {rows.map((a) => (
              <Row key={`${a.id}-${a.updatedAt}`} action={a} onChanged={load} />
            ))}
          </ul>
        )}
      </div>

      {adding && <AddDialog onClose={() => setAdding(false)} onAdded={load} />}
    </div>
  );
}
