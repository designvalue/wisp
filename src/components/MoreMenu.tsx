import clsx from "clsx";
import { MoreHorizontal } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { IconButton } from "./ui";

export type MenuItem = {
  label: string;
  icon: ReactNode;
  onClick: () => void;
  disabled?: boolean;
  danger?: boolean;
  /** Draw a line above this item. */
  separator?: boolean;
};

/** The "…" menu. `items` is read when the menu opens. */
export function MoreMenu({ items }: { items: () => MenuItem[] }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const close = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) setOpen(false);
    };
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setOpen(false);
    document.addEventListener("mousedown", close);
    document.addEventListener("keydown", esc);
    return () => {
      document.removeEventListener("mousedown", close);
      document.removeEventListener("keydown", esc);
    };
  }, [open]);
  return (
    <div ref={ref} className="relative">
      <IconButton label="More" onClick={() => setOpen(!open)} aria-haspopup="menu" aria-expanded={open}>
        <MoreHorizontal size={17} />
      </IconButton>
      {open && (
        <div role="menu" className="absolute right-0 z-30 mt-1 w-64 rounded-xl border border-line bg-canvas p-1 shadow-lg">
          {items().map((it) => (
            <div key={it.label}>
              {it.separator && <div role="separator" className="mx-2 my-1 h-px bg-line" />}
              <button
                role="menuitem"
                disabled={it.disabled}
                onClick={() => {
                  setOpen(false);
                  it.onClick();
                }}
                className={clsx(
                  "flex w-full items-center gap-2.5 rounded-lg px-2.5 py-1.5 text-left text-[13px] hover:bg-sunken disabled:opacity-40",
                  it.danger ? "text-rec" : "text-ink",
                )}
              >
                <span className={clsx(!it.danger && "text-ink-3")}>{it.icon}</span>
                {it.label}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
