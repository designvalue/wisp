import { ask } from "@tauri-apps/plugin-dialog";
import clsx from "clsx";
import {
  AlertTriangle,
  BookA,
  Building2,
  Check,
  CircleDot,
  Eye,
  EyeOff,
  Hash,
  Pencil,
  Plus,
  Sparkles,
  ToggleLeft,
  ToggleRight,
  Trash2,
  UserRound,
  X,
} from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { MoreMenu } from "../../components/MoreMenu";
import { Button, IconButton, inputCls } from "../../components/ui";
import { dayLabel } from "../../lib/format";
import { errorMessage, events, ipc } from "../../services/ipc";
import { useApp } from "../../stores/app";
import type { MemoryEntry, MemoryKind, MemoryOverview } from "../../types";

/** Plain names for each kind of thing Wisp knows. */
const KINDS: { id: MemoryKind; label: string; plural: string; hint: string; icon: ReactNode }[] = [
  { id: "person", label: "Person", plural: "People", hint: "Who they are: role, team, what they look after", icon: <UserRound size={14} /> },
  { id: "organization", label: "Company", plural: "Companies", hint: "Clients, partners, banks: who they are to you", icon: <Building2 size={14} /> },
  { id: "project", label: "Project", plural: "Projects", hint: "What it is and how far along it is", icon: <CircleDot size={14} /> },
  { id: "topic", label: "Topic", plural: "Topics", hint: "Something that keeps coming up, and where it stands", icon: <Hash size={14} /> },
  { id: "term", label: "Word", plural: "Words", hint: "What a short form, code name or ticket means", icon: <BookA size={14} /> },
  { id: "preference", label: "About you", plural: "About you", hint: "How you like things done", icon: <Sparkles size={14} /> },
];
const kindOf = (k: MemoryKind) => KINDS.find((x) => x.id === k) ?? KINDS[3];

type Filter = MemoryKind | "all" | "decisions";

/**
 * What Wisp knows (FR-17): people, companies, projects and words from your
 * meetings, so briefs and answers make sense. Wisp AI only suggests; nothing
 * is used until you keep it, and every item can be edited, paused or forgotten.
 */
export function MemoryPage() {
  const [data, setData] = useState<MemoryOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");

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
  const hasDecisions = data.decisions.length > 0 || data.commitments.length > 0;
  const chips: { id: Filter; label: string; count?: number }[] = [
    { id: "all", label: "All", count: kept.length },
    ...KINDS.map((k) => ({ id: k.id as Filter, label: k.plural, count: kept.filter((e) => e.kind === k.id).length })).filter((c) => c.count > 0),
    ...(hasDecisions ? [{ id: "decisions" as Filter, label: "Decisions" }] : []),
  ];
  const shownFilter = chips.some((c) => c.id === filter) ? filter : "all";

  const menu = () => [
    {
      label: data.suggest ? "Stop suggesting new things" : "Suggest new things after meetings",
      icon: data.suggest ? <ToggleRight size={14} /> : <ToggleLeft size={14} />,
      onClick: () => run(ipc.setSetting("memory.suggest", !data.suggest)),
    },
    {
      label: "Forget everything…",
      icon: <Trash2 size={14} />,
      danger: true,
      separator: true,
      disabled: data.entries.length === 0,
      onClick: async () => {
        const ok = await ask(`Wisp forgets all ${data.entries.length} things it knows. Your meetings are not affected.`, {
          title: "Forget everything",
          kind: "warning",
          okLabel: "Forget",
          cancelLabel: "Keep",
        });
        if (ok) run(ipc.clearMemory());
      },
    },
  ];

  return (
    <div className="mx-auto max-w-3xl px-10 pb-12 pt-2">
      <header className="flex items-start gap-3">
        <div className="min-w-0 flex-1">
          <h1 className="font-display text-[30px] leading-tight tracking-tight">What Wisp knows</h1>
          <p className="mt-1 max-w-lg text-[13px] leading-relaxed text-ink-2">
            People, companies and words from your meetings, so briefs and answers make sense. Only what you keep is used, and it stays on this computer.
          </p>
        </div>
        <Button size="sm" onClick={() => setAdding(true)}>
          <Plus size={14} /> Teach Wisp
        </Button>
        <MoreMenu items={menu} />
      </header>

      {error && (
        <p className="mt-4 rounded-lg bg-rec/5 px-3 py-2 text-[13px] text-rec" role="alert">
          {error}
        </p>
      )}

      {adding && <EntryForm onCancel={() => setAdding(false)} onSave={(v) => run(ipc.createMemory(v)).then(() => setAdding(false))} />}

      {suggested.length > 0 && (
        <section className="mt-7 rounded-2xl bg-accent/[0.07] p-1.5" aria-labelledby="noticed">
          <div className="flex items-center gap-2 px-3 pb-2 pt-2">
            <Sparkles size={14} className="text-accent" />
            <h2 id="noticed" className="flex-1 text-[13.5px] font-semibold">
              Wisp noticed {suggested.length === 1 ? "something new" : `${suggested.length} new things`}
            </h2>
            {suggested.length > 1 && (
              <Button size="sm" variant="ghost" onClick={() => run(Promise.all(suggested.map((e) => ipc.updateMemory(e.id, { status: "active" }))))}>
                Keep all
              </Button>
            )}
          </div>
          <ul className="space-y-1.5">
            {suggested.map((e) => (
              <Entry key={e.id} entry={e} run={run} />
            ))}
          </ul>
        </section>
      )}

      {kept.length > 0 || hasDecisions ? (
        <>
          <div className="mt-8 flex flex-wrap gap-1.5" role="tablist" aria-label="Show">
            {chips.map((c) => (
              <button
                key={c.id}
                role="tab"
                aria-selected={shownFilter === c.id}
                onClick={() => setFilter(c.id)}
                className={clsx(
                  "h-7 rounded-full px-3 text-[12.5px] transition-colors",
                  shownFilter === c.id ? "bg-ink text-canvas" : "bg-sunken text-ink-2 hover:text-ink",
                )}
              >
                {c.label}
                {c.count !== undefined && <span className={clsx("ml-1.5 tabular-nums", shownFilter === c.id ? "opacity-60" : "text-ink-3")}>{c.count}</span>}
              </button>
            ))}
          </div>

          {shownFilter === "decisions" ? (
            <Decisions data={data} />
          ) : (
            <ul className="mt-5 grid gap-2 sm:grid-cols-2">
              {KINDS.filter((k) => shownFilter === "all" || shownFilter === k.id)
                .flatMap((k) => kept.filter((e) => e.kind === k.id))
                .map((e) => (
                  <Entry key={e.id} entry={e} run={run} />
                ))}
            </ul>
          )}
        </>
      ) : (
        !adding &&
        suggested.length === 0 && (
          <div className="mt-16 flex flex-col items-center text-center">
            <div className="flex -space-x-2">
              {KINDS.slice(0, 4).map((k) => (
                <span key={k.id} className="flex size-9 items-center justify-center rounded-full border-2 border-canvas bg-sunken text-ink-3">
                  {k.icon}
                </span>
              ))}
            </div>
            <p className="mt-4 text-[14px] font-medium">Wisp doesn't know anything yet</p>
            <p className="mt-1 max-w-sm text-[13px] text-ink-2">
              After your meetings, Wisp suggests people, projects and words worth knowing. You can also teach it yourself.
            </p>
            <Button className="mt-4" size="sm" onClick={() => setAdding(true)}>
              <Plus size={14} /> Teach Wisp
            </Button>
          </div>
        )
      )}

      {!data.suggest && (
        <p className="mt-10 text-center text-[12px] text-ink-3">
          Wisp isn't suggesting new things.{" "}
          <button className="underline decoration-line underline-offset-2 hover:text-ink" onClick={() => run(ipc.setSetting("memory.suggest", true))}>
            Turn suggestions on
          </button>
        </p>
      )}
    </div>
  );
}

/** A small round badge: initials for a person, an icon for anything else. */
function Glyph({ entry }: { entry: MemoryEntry }) {
  const k = kindOf(entry.kind);
  if (entry.kind === "person") {
    const initials = entry.subject
      .split(/\s+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((w) => w[0]?.toUpperCase())
      .join("");
    return <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-accent/15 text-[11.5px] font-semibold text-accent">{initials || "?"}</span>;
  }
  return <span className="flex size-8 shrink-0 items-center justify-center rounded-full bg-sunken text-ink-2">{k.icon}</span>;
}

function Entry({ entry: e, run }: { entry: MemoryEntry; run: (p: Promise<unknown>) => Promise<void> }) {
  const { navigate } = useApp();
  const [editing, setEditing] = useState(false);
  const suggestion = e.status === "suggested";
  if (editing) {
    return (
      <li className="sm:col-span-2">
        <EntryForm
          initial={e}
          onCancel={() => setEditing(false)}
          onSave={(v) => run(ipc.updateMemory(e.id, { ...v, status: suggestion ? "active" : e.status })).then(() => setEditing(false))}
        />
      </li>
    );
  }
  const off = e.status === "disabled";
  const first = e.sources[0];
  return (
    <li
      className={clsx(
        "group relative flex gap-3 rounded-xl px-3.5 py-3 transition-colors",
        suggestion ? "bg-canvas" : "border border-line hover:border-ink-3/40",
        off && "opacity-55",
      )}
    >
      <Glyph entry={e} />
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2 pr-16">
          <span className="truncate text-[14px] font-medium">{e.subject}</span>
          {suggestion && <span className="text-[11.5px] text-ink-3">{kindOf(e.kind).label}</span>}
          {off && <span className="rounded-full bg-sunken px-1.5 text-[10.5px] text-ink-3">Paused</span>}
        </div>
        <p className="mt-0.5 text-[13px] leading-snug text-ink-2">{e.detail}</p>
        {e.invalidated && (
          <p className="mt-1.5 flex items-start gap-1.5 text-[12px] text-accent">
            <AlertTriangle size={12} className="mt-0.5 shrink-0" />
            {e.sources.length === 0 ? "The meeting this came from was deleted." : "A meeting this came from was deleted."} Edit it to keep it, or forget it.
          </p>
        )}
        <div className="mt-1.5 truncate text-[11.5px] text-ink-3">
          {first ? (
            <>
              From{" "}
              <button
                className="underline decoration-line underline-offset-2 hover:text-ink"
                onClick={() =>
                  navigate(first.segmentIds[0] ? { name: "meetings", meetingId: first.meetingId, lineId: first.segmentIds[0] } : { name: "meetings", meetingId: first.meetingId })
                }
              >
                {first.meetingTitle}
              </button>
              {e.sources.length > 1 ? ` and ${e.sources.length - 1} more` : ` · ${dayLabel(first.startedAt)}`}
            </>
          ) : e.origin === "user" ? (
            "You taught Wisp this"
          ) : null}
        </div>
      </div>

      {suggestion ? (
        <div className="flex shrink-0 items-center gap-0.5 self-center">
          <IconButton label="Edit, then keep" onClick={() => setEditing(true)}>
            <Pencil size={14} />
          </IconButton>
          <IconButton label="Not right" onClick={() => run(ipc.updateMemory(e.id, { status: "dismissed" }))}>
            <X size={15} />
          </IconButton>
          <Button size="sm" variant="primary" onClick={() => run(ipc.updateMemory(e.id, { status: "active" }))}>
            <Check size={14} /> Keep
          </Button>
        </div>
      ) : (
        <div className="absolute right-2 top-2 flex items-center rounded-lg bg-canvas opacity-0 transition-opacity focus-within:opacity-100 group-hover:opacity-100">
          <IconButton label="Edit" onClick={() => setEditing(true)}>
            <Pencil size={13} />
          </IconButton>
          <IconButton label={off ? "Use again" : "Pause (keep, but don't use)"} onClick={() => run(ipc.updateMemory(e.id, { status: off ? "active" : "disabled" }))}>
            {off ? <Eye size={13} /> : <EyeOff size={13} />}
          </IconButton>
          <IconButton label="Forget" onClick={() => run(ipc.deleteMemory(e.id))}>
            <Trash2 size={13} />
          </IconButton>
        </div>
      )}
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
  const [kind, setKind] = useState<MemoryKind>(initial?.kind ?? "person");
  const [subject, setSubject] = useState(initial?.subject ?? "");
  const [detail, setDetail] = useState(initial?.detail ?? "");
  const ok = subject.trim() && detail.trim();
  const k = kindOf(kind);
  return (
    <form
      className="mt-5 rounded-2xl border border-line bg-panel p-4 shadow-sm"
      onSubmit={(ev) => {
        ev.preventDefault();
        if (ok) onSave({ kind, subject: subject.trim(), detail: detail.trim() });
      }}
      onKeyDown={(ev) => ev.key === "Escape" && onCancel()}
    >
      <div className="flex flex-wrap gap-1.5" role="radiogroup" aria-label="What is it?">
        {KINDS.map((x) => (
          <button
            key={x.id}
            type="button"
            role="radio"
            aria-checked={kind === x.id}
            onClick={() => setKind(x.id)}
            className={clsx(
              "flex h-7 items-center gap-1.5 rounded-full px-2.5 text-[12.5px] transition-colors",
              kind === x.id ? "bg-ink text-canvas" : "bg-sunken text-ink-2 hover:text-ink",
            )}
          >
            {x.icon}
            {x.label}
          </button>
        ))}
      </div>
      <input
        autoFocus
        value={subject}
        maxLength={120}
        onChange={(e) => setSubject(e.target.value)}
        placeholder={kind === "preference" ? "About what? e.g. Summaries" : kind === "person" ? "Name, e.g. Priya" : "Name"}
        aria-label="Name"
        className={clsx(inputCls, "mt-3")}
      />
      <textarea
        value={detail}
        maxLength={600}
        rows={2}
        onChange={(e) => setDetail(e.target.value)}
        placeholder={k.hint}
        aria-label="What Wisp should know"
        className={clsx(inputCls, "mt-2 h-auto py-2")}
      />
      <div className="mt-3 flex justify-end gap-2">
        <Button size="sm" variant="ghost" type="button" onClick={onCancel}>
          Cancel
        </Button>
        <Button size="sm" variant="primary" type="submit" disabled={!ok}>
          {initial?.status === "suggested" ? "Save and keep" : "Save"}
        </Button>
      </div>
    </form>
  );
}

/** Decisions and promises (FR-17.03), read live from the meetings. */
function Decisions({ data }: { data: MemoryOverview }) {
  const { navigate } = useApp();
  const row = (key: string, title: ReactNode, meta: string, go: () => void) => (
    <li key={key}>
      <button className="w-full rounded-lg px-2.5 py-2 text-left hover:bg-sunken" onClick={go}>
        <span className="block text-[13px]">{title}</span>
        <span className="block truncate text-[11.5px] text-ink-3">{meta}</span>
      </button>
    </li>
  );
  return (
    <div className="mt-6 grid gap-8 sm:grid-cols-2">
      <section>
        <h2 className="mb-1 px-2.5 text-[11.5px] font-medium uppercase tracking-wider text-ink-3">Decided</h2>
        <ul>
          {data.decisions.slice(0, 10).map((d) =>
            row(
              d.id,
              <>
                {d.description}
                {d.status !== "confirmed" && <span className="ml-1.5 text-[11.5px] text-ink-3">(proposed)</span>}
              </>,
              `${d.meetingTitle} · ${dayLabel(d.startedAt)}`,
              () => navigate({ name: "meetings", meetingId: d.meetingId, tab: "summary" }),
            ),
          )}
          {data.decisions.length === 0 && <li className="px-2.5 text-[12.5px] text-ink-3">Nothing decided yet.</li>}
        </ul>
      </section>
      <section>
        <h2 className="mb-1 px-2.5 text-[11.5px] font-medium uppercase tracking-wider text-ink-3">Promised</h2>
        <ul>
          {data.commitments.slice(0, 10).map((a) =>
            row(
              a.id,
              a.title,
              [a.owner ?? "No owner", a.dueDate ? `due ${a.dueDate}` : "", a.meetingTitle ?? ""].filter(Boolean).join(" · "),
              () => (a.meetingId ? navigate({ name: "meetings", meetingId: a.meetingId, tab: "actions" }) : navigate({ name: "actions" })),
            ),
          )}
          {data.commitments.length === 0 && <li className="px-2.5 text-[12.5px] text-ink-3">No open promises.</li>}
        </ul>
      </section>
    </div>
  );
}
