import { ask } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import { AlertTriangle, Brain, Check, EyeOff, Eye, Pencil, Plus, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Button, IconButton, Switch, inputCls } from "../../components/ui";
import { dayLabel } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { MemoryEntry, MemoryKind, MemoryOverview } from "../../types";

const KINDS: { id: MemoryKind; label: string; plural: string; hint: string }[] = [
  { id: "person", label: "Person", plural: "People", hint: "Who people are: role, team, what they look after" },
  { id: "organization", label: "Organisation", plural: "Organisations", hint: "Companies, banks, clients and partners: who they are to you" },
  { id: "project", label: "Project", plural: "Projects", hint: "Projects and how far along they are" },
  { id: "topic", label: "Topic", plural: "Topics and blockers", hint: "Recurring topics and where they stand" },
  { id: "term", label: "Term", plural: "Terms", hint: "Acronyms, code names and tickets" },
  { id: "preference", label: "Preference", plural: "Your preferences", hint: "How you like things, written by you" },
];
const kindLabel = (k: MemoryKind) => KINDS.find((x) => x.id === k)?.label ?? k;

/**
 * Persistent memory (FR-17): what Wisp remembers across meetings. Wisp AI
 * only suggests; nothing is used until the user approves it, and every entry
 * can be edited, turned off or deleted.
 */
export function MemoryPage() {
  const [data, setData] = useState<MemoryOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);

  const load = useCallback(() => {
    ipc.memoryOverview().then(setData, (e) => setError(errorMessage(e)));
  }, []);
  useEffect(() => {
    load();
    const un = events.onMemoryChanged(load);
    return () => {
      un.then((f) => f());
    };
  }, [load]);

  const run = async (p: Promise<unknown>) => {
    try {
      await p;
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
    load();
  };

  if (!data) return <div className="p-10 text-[13px] text-ink-3">{error ?? "Loading…"}</div>;
  const suggested = data.entries.filter((e) => e.status === "suggested");
  const kept = data.entries.filter((e) => e.status === "active" || e.status === "disabled");

  return (
    <div className="mx-auto max-w-3xl px-10 pb-10 pt-2">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h1 className="font-display text-[30px] leading-tight tracking-tight">Memory</h1>
          <p className="mt-1 max-w-xl text-[13px] leading-relaxed text-ink-2">
            What Wisp remembers across meetings, for briefs and answers. Wisp AI only suggests; nothing is used until you approve it. Stays on this
            computer.
          </p>
        </div>
        <Button size="sm" onClick={() => setAdding(true)}>
          <Plus size={14} /> Add
        </Button>
      </div>

      <label className="mt-5 flex items-center justify-between gap-4 rounded-xl border border-line px-4 py-3">
        <span>
          <span className="block text-[13.5px] font-medium">Suggest memories after each summary</span>
          <span className="block text-[12px] text-ink-3">Wisp AI looks for people, organisations, projects, topics and terms worth remembering.</span>
        </span>
        <Switch checked={data.suggest} label="Suggest memories" onChange={(v) => run(ipc.setSetting("memory.suggest", v))} />
      </label>

      {error && (
        <p className="mt-4 rounded-lg bg-rec/5 px-3 py-2 text-[13px] text-rec" role="alert">
          {error}
        </p>
      )}

      {adding && (
        <EntryForm
          onCancel={() => setAdding(false)}
          onSave={(v) => run(ipc.createMemory(v)).then(() => setAdding(false))}
        />
      )}

      {suggested.length > 0 && (
        <section className="mt-8">
          <div className="flex items-center justify-between">
            <h2 className="text-[15px] font-semibold">Suggested by Wisp AI · {suggested.length}</h2>
            <Button size="sm" variant="ghost" onClick={() => run(Promise.all(suggested.map((e) => ipc.updateMemory(e.id, { status: "active" }))))}>
              Approve all
            </Button>
          </div>
          <p className="mt-1 text-[12.5px] text-ink-3">Check each one against its meeting. Dismissed suggestions aren't offered again.</p>
          <ul className="mt-3 space-y-2">
            {suggested.map((e) => (
              <Entry key={e.id} entry={e} run={run} />
            ))}
          </ul>
        </section>
      )}

      {KINDS.map((k) => {
        const list = kept.filter((e) => e.kind === k.id);
        if (list.length === 0) return null;
        return (
          <section key={k.id} className="mt-8">
            <h2 className="text-[15px] font-semibold">{k.plural}</h2>
            <ul className="mt-3 space-y-2">
              {list.map((e) => (
                <Entry key={e.id} entry={e} run={run} />
              ))}
            </ul>
          </section>
        );
      })}

      {data.entries.length === 0 && !adding && (
        <div className="mt-10 flex flex-col items-center text-center">
          <Brain size={22} className="text-ink-3" />
          <p className="mt-2 text-[14px] font-medium">Nothing remembered yet</p>
          <p className="mt-1 max-w-sm text-[13px] text-ink-2">
            Suggestions appear here after meetings are summarized. You can also add what you want Wisp to know.
          </p>
        </div>
      )}

      <Decisions data={data} />

      {data.entries.length > 0 && (
        <div className="mt-10 border-t border-line pt-4">
          <Button
            size="sm"
            variant="danger"
            onClick={async () => {
              const ok = await ask(`Delete all ${data.entries.length} memory entries? Your meetings are not affected.`, {
                title: "Delete all memory",
                kind: "warning",
                okLabel: "Delete",
                cancelLabel: "Keep",
              });
              if (ok) run(ipc.clearMemory());
            }}
          >
            <Trash2 size={14} /> Delete all memory
          </Button>
        </div>
      )}
    </div>
  );
}

function Entry({ entry: e, run }: { entry: MemoryEntry; run: (p: Promise<unknown>) => Promise<void> }) {
  const { navigate } = useApp();
  const [editing, setEditing] = useState(false);
  if (editing) {
    return (
      <li>
        <EntryForm
          initial={e}
          onCancel={() => setEditing(false)}
          onSave={(v) => run(ipc.updateMemory(e.id, { ...v, status: e.status === "suggested" ? "active" : e.status })).then(() => setEditing(false))}
        />
      </li>
    );
  }
  const off = e.status === "disabled";
  return (
    <li className={clsx("group rounded-xl border border-line px-4 py-3", off && "opacity-60")}>
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[14px] font-medium">{e.subject}</span>
            {e.status === "suggested" && <span className="rounded-full bg-sunken px-2 py-0.5 text-[11px] text-ink-2">{kindLabel(e.kind)}</span>}
            {off && <span className="rounded-full bg-sunken px-2 py-0.5 text-[11px] text-ink-3">Turned off</span>}
          </div>
          <p className="mt-0.5 text-[13.5px] text-ink-2">{e.detail}</p>
          {e.invalidated && (
            <p className="mt-1.5 flex items-center gap-1.5 text-[12px] text-accent">
              <AlertTriangle size={12} />
              {e.sources.length === 0 ? "The meeting this came from was deleted." : "One of the meetings this came from was deleted."} Edit it to keep it,
              or delete it.
            </p>
          )}
          {e.sources.length > 0 && (
            <div className="mt-1.5 flex flex-wrap gap-x-3 gap-y-1 text-[12px] text-ink-3">
              <span>From</span>
              {e.sources.slice(0, 3).map((s) => (
                <button
                  key={s.meetingId}
                  className="truncate underline decoration-line underline-offset-2 hover:text-ink"
                  onClick={() =>
                    navigate(s.segmentIds[0] ? { name: "meetings", meetingId: s.meetingId, lineId: s.segmentIds[0] } : { name: "meetings", meetingId: s.meetingId })
                  }
                >
                  {s.meetingTitle} · {dayLabel(s.startedAt)}
                </button>
              ))}
              {e.sources.length > 3 && <span>and {e.sources.length - 3} more</span>}
            </div>
          )}
          {e.origin === "user" && <div className="mt-1.5 text-[12px] text-ink-3">Written by you</div>}
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          {e.status === "suggested" ? (
            <>
              <Button size="sm" variant="primary" onClick={() => run(ipc.updateMemory(e.id, { status: "active" }))}>
                <Check size={14} /> Approve
              </Button>
              <IconButton label="Edit, then approve" onClick={() => setEditing(true)}>
                <Pencil size={14} />
              </IconButton>
              <IconButton label="Dismiss" onClick={() => run(ipc.updateMemory(e.id, { status: "dismissed" }))}>
                <X size={15} />
              </IconButton>
            </>
          ) : (
            <>
              <IconButton label="Edit" onClick={() => setEditing(true)}>
                <Pencil size={14} />
              </IconButton>
              <IconButton label={off ? "Turn on" : "Turn off (keep, but don't use)"} onClick={() => run(ipc.updateMemory(e.id, { status: off ? "active" : "disabled" }))}>
                {off ? <Eye size={14} /> : <EyeOff size={14} />}
              </IconButton>
              <IconButton label="Delete" onClick={() => run(ipc.deleteMemory(e.id))}>
                <Trash2 size={14} />
              </IconButton>
            </>
          )}
        </div>
      </div>
    </li>
  );
}

function EntryForm({
  initial,
  onSave,
  onCancel,
}: {
  initial?: MemoryEntry;
  onSave: (v: { kind: MemoryKind; subject: string; detail: string }) => void;
  onCancel: () => void;
}) {
  const [kind, setKind] = useState<MemoryKind>(initial?.kind ?? "preference");
  const [subject, setSubject] = useState(initial?.subject ?? "");
  const [detail, setDetail] = useState(initial?.detail ?? "");
  const ok = subject.trim() && detail.trim();
  return (
    <form
      className="mt-4 space-y-2 rounded-xl border border-accent/50 px-4 py-3"
      onSubmit={(ev) => {
        ev.preventDefault();
        if (ok) onSave({ kind, subject: subject.trim(), detail: detail.trim() });
      }}
    >
      <div className="flex gap-2">
        <select value={kind} onChange={(e) => setKind(e.target.value as MemoryKind)} aria-label="Kind" className={clsx(inputCls, "w-36")}>
          {KINDS.map((k) => (
            <option key={k.id} value={k.id}>
              {k.label}
            </option>
          ))}
        </select>
        <input
          autoFocus
          value={subject}
          maxLength={120}
          onChange={(e) => setSubject(e.target.value)}
          placeholder={kind === "preference" ? "About, e.g. Briefs" : "Name, e.g. Priya"}
          aria-label="Subject"
          className={inputCls}
        />
      </div>
      <textarea
        value={detail}
        maxLength={600}
        rows={2}
        onChange={(e) => setDetail(e.target.value)}
        placeholder={KINDS.find((k) => k.id === kind)?.hint}
        aria-label="Detail"
        className={clsx(inputCls, "h-auto py-2")}
      />
      <div className="flex justify-end gap-2">
        <Button size="sm" variant="ghost" type="button" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" variant="primary" type="submit" disabled={!ok}>
          {initial?.status === "suggested" ? "Save and approve" : "Save"}
        </Button>
      </div>
    </form>
  );
}

/** Decisions and commitments (FR-17.03), read live from the meetings. */
function Decisions({ data }: { data: MemoryOverview }) {
  const { navigate } = useApp();
  if (data.decisions.length === 0 && data.commitments.length === 0) return null;
  return (
    <section className="mt-10">
      <h2 className="text-[15px] font-semibold">Decisions and commitments</h2>
      <p className="mt-1 text-[12.5px] text-ink-3">From your meetings, kept up to date as you edit them.</p>
      <div className="mt-3 grid gap-6 md:grid-cols-2">
        <ul className="space-y-1.5">
          {data.decisions.slice(0, 10).map((d) => (
            <li key={d.id}>
              <button className="w-full rounded-lg px-2 py-1.5 text-left hover:bg-sunken" onClick={() => navigate({ name: "meetings", meetingId: d.meetingId, tab: "summary" })}>
                <span className="block text-[13px]">
                  {d.description}
                  {d.status !== "confirmed" && <span className="ml-1.5 text-[11.5px] text-ink-3">(proposed)</span>}
                </span>
                <span className="block truncate text-[11.5px] text-ink-3">
                  {d.meetingTitle} · {dayLabel(d.startedAt)}
                </span>
              </button>
            </li>
          ))}
          {data.decisions.length === 0 && <li className="px-2 text-[12.5px] text-ink-3">No decisions yet.</li>}
        </ul>
        <ul className="space-y-1.5">
          {data.commitments.slice(0, 10).map((a) => (
            <li key={a.id}>
              <button
                className="w-full rounded-lg px-2 py-1.5 text-left hover:bg-sunken"
                onClick={() => (a.meetingId ? navigate({ name: "meetings", meetingId: a.meetingId, tab: "actions" }) : navigate({ name: "actions" }))}
              >
                <span className="block text-[13px]">{a.title}</span>
                <span className="block truncate text-[11.5px] text-ink-3">
                  {a.owner ?? "No owner"}
                  {a.dueDate ? ` · due ${a.dueDate}` : ""}
                  {a.meetingTitle ? ` · ${a.meetingTitle}` : ""}
                </span>
              </button>
            </li>
          ))}
          {data.commitments.length === 0 && <li className="px-2 text-[12.5px] text-ink-3">No open commitments.</li>}
        </ul>
      </div>
    </section>
  );
}
