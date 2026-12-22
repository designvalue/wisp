import clsx from "clsx";
import { X } from "lucide-react";
import type { ReactNode } from "react";
import { IconButton } from "../../components/ui";

export interface InvitePerson {
  key: string;
  name: string;
  email: string | null;
  /** Short facts shown after the name: "Organizer", "In the call", "12 lines". */
  tags: string[];
  you?: boolean;
}

/**
 * A meeting's people and agenda: from the calendar invite, and for a recorded
 * meeting also its speakers and who the call app showed. The agenda is the
 * invite's own text, shown as written (never acted on).
 */
export function InviteDialog({
  title,
  subtitle,
  people,
  agenda,
  actions,
  empty,
  onClose,
}: {
  title: string;
  subtitle?: string;
  people: InvitePerson[];
  agenda: string | null;
  actions?: ReactNode;
  /** Shown when there are no people and no agenda. */
  empty?: string;
  onClose: () => void;
}) {
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/30 p-6" onClick={onClose}>
      <div
        role="dialog"
        aria-modal="true"
        aria-labelledby="invite-title"
        onClick={(e) => e.stopPropagation()}
        onKeyDown={(e) => e.key === "Escape" && onClose()}
        className="flex max-h-[80vh] w-full max-w-lg flex-col rounded-2xl border border-line bg-canvas shadow-xl"
      >
        <div className="flex items-start gap-3 px-6 pb-3 pt-5">
          <div className="min-w-0 flex-1">
            <h1 id="invite-title" className="text-[17px] font-semibold leading-snug">
              {title}
            </h1>
            {subtitle && <p className="mt-0.5 text-[12.5px] text-ink-3">{subtitle}</p>}
          </div>
          <IconButton label="Close" onClick={onClose} autoFocus>
            <X size={16} />
          </IconButton>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto px-6 pb-5">
          {people.length === 0 && !agenda && <p className="py-4 text-[13px] text-ink-3">{empty ?? "Nothing more in this invite."}</p>}

          {people.length > 0 && (
            <section>
              <h2 className="pb-1.5 text-[12px] font-medium text-ink-3">
                {people.length === 1 ? "1 person" : `${people.length} people`}
              </h2>
              <ul className="divide-y divide-line/60">
                {people.map((p) => (
                  <li key={p.key} className="flex items-center gap-3 py-2">
                    <span
                      className={clsx(
                        "flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[11px] font-medium",
                        p.you ? "bg-accent/15 text-accent" : "bg-sunken text-ink-2",
                      )}
                      aria-hidden
                    >
                      {initials(p.name)}
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-[13.5px]">
                        {p.name}
                        {p.you && <span className="text-ink-3"> (you)</span>}
                      </div>
                      {p.email && <div className="truncate text-[12px] text-ink-3">{p.email}</div>}
                    </div>
                    {p.tags.length > 0 && <div className="shrink-0 text-right text-[11.5px] text-ink-3">{p.tags.join(" · ")}</div>}
                  </li>
                ))}
              </ul>
            </section>
          )}

          {agenda && (
            <section className={clsx(people.length > 0 && "mt-5")}>
              <h2 className="pb-1.5 text-[12px] font-medium text-ink-3">Agenda from the invite</h2>
              <div className="whitespace-pre-wrap rounded-xl bg-sunken/60 px-4 py-3 text-[13.5px] leading-relaxed text-ink-2">{agenda}</div>
            </section>
          )}
        </div>

        {actions && <div className="flex justify-end gap-2 border-t border-line px-6 py-3">{actions}</div>}
      </div>
    </div>
  );
}

function initials(name: string): string {
  const parts = name.replace(/[^\p{L}\p{N}\s]/gu, " ").trim().split(/\s+/).filter(Boolean);
  if (parts.length === 0) return "?";
  return (parts[0][0] + (parts.length > 1 ? parts[parts.length - 1][0] : "")).toUpperCase();
}
