import clsx from "clsx";
import { ChevronRight } from "lucide-react";
import { useEffect, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { meterLevel } from "../lib/format";
import { useApp } from "../stores/app";
import type { MeetingStatus } from "../types";

type Variant = "primary" | "secondary" | "ghost" | "danger" | "record";

export function Button({
  variant = "secondary",
  size = "md",
  className,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; size?: "sm" | "md" | "lg" }) {
  return (
    <button
      {...props}
      className={clsx(
        "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-lg font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-50",
        size === "sm" && "h-7 px-2.5 text-[13px]",
        size === "md" && "h-9 px-3.5 text-sm",
        size === "lg" && "h-11 px-5 text-[15px]",
        variant === "primary" && "bg-ink text-canvas hover:opacity-90",
        variant === "secondary" && "border border-line bg-canvas text-ink hover:bg-panel",
        variant === "ghost" && "text-ink-2 hover:bg-sunken hover:text-ink",
        variant === "danger" && "text-rec hover:bg-rec/10",
        variant === "record" && "bg-rec-solid text-white hover:opacity-90",
        className,
      )}
    />
  );
}

export function IconButton({
  label,
  className,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { label: string }) {
  return (
    <button
      aria-label={label}
      title={label}
      {...props}
      className={clsx(
        "inline-flex h-8 w-8 items-center justify-center rounded-lg text-ink-2 transition-colors hover:bg-sunken hover:text-ink disabled:opacity-40",
        className,
      )}
    />
  );
}

const STATUS_STYLE: Record<MeetingStatus, { label: string; cls: string }> = {
  recording: { label: "Recording", cls: "bg-rec/10 text-rec" },
  paused: { label: "Paused", cls: "bg-accent/10 text-accent" },
  processing: { label: "Processing", cls: "bg-accent/10 text-accent" },
  completed: { label: "Recorded", cls: "bg-sunken text-ink-2" },
  failed: { label: "Failed", cls: "bg-rec/10 text-rec" },
  cancelled: { label: "Cancelled", cls: "bg-sunken text-ink-3" },
  recovered: { label: "Recovered", cls: "bg-accent/10 text-accent" },
};

export function StatusBadge({ status }: { status: MeetingStatus }) {
  const s = STATUS_STYLE[status];
  return (
    <span className={clsx("inline-flex h-5 items-center rounded-md px-1.5 text-[11px] font-medium", s.cls)}>
      {status === "recording" && <span className="rec-dot mr-1 h-1.5 w-1.5 rounded-full bg-rec" />}
      {s.label}
    </span>
  );
}

/** Horizontal audio level meter on a dB scale. */
export function LevelMeter({
  rms,
  className,
  muted,
  label = "Microphone level",
}: {
  rms: number;
  className?: string;
  muted?: boolean;
  label?: string;
}) {
  const pct = meterLevel(rms) * 100;
  return (
    <div
      className={clsx("h-1.5 overflow-hidden rounded-full bg-sunken", className)}
      role="meter"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(pct)}
    >
      <div
        className={clsx("h-full rounded-full transition-[width] duration-75", muted ? "bg-ink-3" : "bg-ok")}
        style={{ width: `${pct}%` }}
      />
    </div>
  );
}

export function EmptyState({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-14 text-center">
      <div className="mb-3 text-ink-3">{icon}</div>
      <div className="text-[15px] font-medium">{title}</div>
      {children && <div className="mt-1.5 max-w-sm text-[13px] leading-relaxed text-ink-2">{children}</div>}
    </div>
  );
}

/**
 * A group on a Settings page: a heading, an optional line of explanation,
 * and its controls in a card. `plain` drops the card (for content that
 * brings its own boxes, like model lists).
 */
export function Section({
  id,
  title,
  description,
  children,
  plain,
  action,
}: {
  id?: string;
  title: string;
  description?: ReactNode;
  children?: ReactNode;
  plain?: boolean;
  /** A control on the right of the heading, e.g. the switch for the whole section. */
  action?: ReactNode;
}) {
  return (
    <section id={id} className="scroll-mt-6">
      <div className="flex items-center gap-4">
        <div className="min-w-0 flex-1">
          <h2 className="text-[14px] font-medium text-ink-2">{title}</h2>
          {description && <p className="mt-1 max-w-2xl text-[13px] leading-relaxed text-ink-3">{description}</p>}
        </div>
        {action && <div className="shrink-0">{action}</div>}
      </div>
      {children && <div className={plain ? "mt-3" : "settings-card mt-3 rounded-2xl border border-line bg-panel px-5 py-2"}>{children}</div>}
    </section>
  );
}

/** One key, drawn as a keycap. */
export function Kbd({ children }: { children: ReactNode }) {
  return (
    <kbd className="inline-flex h-[22px] min-w-[22px] items-center justify-center rounded-md border border-line bg-canvas px-1.5 align-middle font-sans text-[11.5px] font-medium leading-none text-ink-2 shadow-[inset_0_-1.5px_0_var(--wisp-line)]">
      {children}
    </kbd>
  );
}

/** A key combination: one keycap per key, e.g. ["⌘", "K"]. */
export function Keys({ keys, label }: { keys: string[]; label?: string }) {
  return (
    <span className="inline-flex items-center gap-1 align-middle" aria-label={label ?? keys.join(" ")}>
      {keys.map((k, i) => (
        <Kbd key={`${k}-${i}`}>{k}</Kbd>
      ))}
    </span>
  );
}

export const inputCls =
  "h-9 w-full rounded-lg border border-line bg-canvas px-3 text-sm text-ink placeholder:text-ink-3 focus:border-accent focus:outline-none";

/** The global record shortcut, or a note when another app already owns it. */
export function ShortcutKeys() {
  const shortcut = useApp((s) => s.shortcut);
  if (!shortcut) return null;
  const keys = <Keys keys={shortcut.label.split(" ")} label={shortcut.label} />;
  if (!shortcut.registered) {
    return <span className="text-ink-2">{keys} unavailable: another app is using it</span>;
  }
  return keys;
}

export function Segmented<T extends string | number | null>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { label: string; value: T }[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-lg border border-line bg-panel p-0.5">
      {options.map((o) => (
        <button
          key={String(o.value)}
          role="radio"
          aria-checked={o.value === value}
          onClick={() => onChange(o.value)}
          className={clsx(
            "h-7 rounded-md px-3 text-[13px] transition-colors",
            o.value === value ? "bg-canvas font-medium shadow-sm" : "text-ink-2 hover:text-ink",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

export function Switch({
  checked,
  onChange,
  id,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  id?: string;
  label?: string;
  disabled?: boolean;
}) {
  return (
    <button
      id={id}
      role="switch"
      aria-checked={checked}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={clsx(
        "relative h-6 w-10 shrink-0 rounded-full transition-colors disabled:opacity-50",
        checked ? "bg-accent" : "bg-line",
      )}
    >
      <span
        className={clsx(
          "absolute top-0.5 h-5 w-5 rounded-full bg-white shadow transition-[left]",
          checked ? "left-[18px]" : "left-0.5",
        )}
      />
    </button>
  );
}

/** A settings row: optional icon, title and hint on the left, the control on the right. */
export function SettingRow({
  htmlFor,
  icon,
  title,
  hint,
  children,
}: {
  htmlFor?: string;
  icon?: ReactNode;
  title: string;
  hint?: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="setting-row flex items-center gap-4 py-3.5 text-[14px]">
      {icon && <span className="inline-flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-sunken text-ink-2">{icon}</span>}
      <label htmlFor={htmlFor} className="min-w-0 flex-1">
        {title}
        {hint && <div className="mt-0.5 text-[12.5px] leading-snug text-ink-3">{hint}</div>}
      </label>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

/**
 * "More options": advanced settings stay folded away so each page shows the
 * few choices most people need. Opens by itself when it holds a required step.
 */
export function MoreOptions({ children, open: startOpen = false, label = "More options" }: { children: ReactNode; open?: boolean; label?: string }) {
  const [open, setOpen] = useState(startOpen);
  useEffect(() => {
    if (startOpen) setOpen(true);
  }, [startOpen]);
  return (
    <div>
      <button
        onClick={() => setOpen(!open)}
        aria-expanded={open}
        className="inline-flex items-center gap-1 text-[13px] text-ink-2 hover:text-ink"
      >
        <ChevronRight size={14} className={clsx("transition-transform", open && "rotate-90")} />
        {open ? "Fewer options" : label}
      </button>
      {open && <div className="mt-4 space-y-10">{children}</div>}
    </div>
  );
}

/**
 * The card at the top of a Settings page: where things stand, in one line,
 * with the page's main switch or button on the right.
 */
export function PageHero({
  icon,
  tone = "neutral",
  title,
  children,
  action,
  footer,
}: {
  icon: ReactNode;
  tone?: "neutral" | "accent" | "ok" | "warn";
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
  footer?: ReactNode;
}) {
  return (
    <section className="rounded-3xl border border-line bg-panel p-6">
      <div className="flex items-center gap-5">
        <span
          className={clsx(
            "inline-flex h-14 w-14 shrink-0 items-center justify-center rounded-2xl",
            tone === "neutral" && "bg-sunken text-ink-2",
            tone === "accent" && "bg-accent/15 text-accent",
            tone === "ok" && "bg-ok/12 text-ok",
            tone === "warn" && "bg-rec/10 text-rec",
          )}
        >
          {icon}
        </span>
        <div className="min-w-0 flex-1">
          <h2 className="font-display text-[24px] leading-tight tracking-tight">{title}</h2>
          {children && <div className="mt-1 text-[13px] leading-relaxed text-ink-2">{children}</div>}
        </div>
        {action && <div className="shrink-0">{action}</div>}
      </div>
      {footer && <div className="mt-5 border-t border-line pt-4">{footer}</div>}
    </section>
  );
}

/** A choice shown as cards you click (a radio group), each with a line of explanation. */
export function ChoiceCards<T extends string | number>({
  label,
  value,
  options,
  onChange,
  columns = 2,
}: {
  label: string;
  value: T;
  options: { value: T; label: string; hint: string; icon?: ReactNode }[];
  onChange: (v: T) => void;
  columns?: 2 | 3 | 4;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={clsx("grid gap-3", columns === 2 && "grid-cols-2", columns === 3 && "grid-cols-3", columns === 4 && "grid-cols-4")}
    >
      {options.map((o) => {
        const on = o.value === value;
        return (
          <button
            key={String(o.value)}
            role="radio"
            aria-checked={on}
            onClick={() => onChange(o.value)}
            className={clsx(
              "relative flex flex-col justify-start rounded-2xl border bg-panel p-4 text-left transition-colors",
              on ? "border-accent ring-2 ring-accent/25" : "border-line hover:border-ink-3",
            )}
          >
            <span className="flex items-center gap-2 text-[14px]">
              {o.icon && <span className={on ? "text-accent" : "text-ink-3"}>{o.icon}</span>}
              <span className={on ? "font-medium" : ""}>{o.label}</span>
            </span>
            <span className="mt-1.5 block text-[12.5px] leading-snug text-ink-3">{o.hint}</span>
            <span
              aria-hidden
              className={clsx(
                "absolute right-3.5 top-3.5 h-4 w-4 rounded-full border",
                on ? "border-[5px] border-accent bg-canvas" : "border-line bg-canvas",
              )}
            />
          </button>
        );
      })}
    </div>
  );
}

/**
 * One line of status at the top of a Settings page: an icon, what's true now,
 * and at most one action. Quieter than PageHero.
 */
export function StatusStrip({
  icon,
  tone = "neutral",
  title,
  children,
  action,
}: {
  icon: ReactNode;
  tone?: "neutral" | "ok" | "warn";
  title: ReactNode;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="flex items-center gap-3.5 rounded-2xl border border-line bg-panel px-4 py-3.5">
      <span
        className={clsx(
          "relative inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-xl",
          tone === "neutral" && "bg-sunken text-ink-2",
          tone === "ok" && "bg-ok/10 text-ok",
          tone === "warn" && "bg-rec/10 text-rec",
        )}
      >
        {icon}
      </span>
      <div className="min-w-0 flex-1">
        <div className="text-[14.5px] font-medium">{title}</div>
        {children && <div className="mt-0.5 text-[12.5px] leading-relaxed text-ink-3">{children}</div>}
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}
