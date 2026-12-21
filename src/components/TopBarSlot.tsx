import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

/** Puts page controls into the window's top bar (`topbar-start` / `topbar-end`). */
export function TopBarSlot({ id, children }: { id: "topbar-start" | "topbar-end"; children: ReactNode }) {
  const [el, setEl] = useState<HTMLElement | null>(null);
  useEffect(() => setEl(document.getElementById(id)), [id]);
  return el ? createPortal(children, el) : null;
}
