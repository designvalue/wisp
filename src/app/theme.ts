import { useEffect, useSyncExternalStore } from "react";
import { resolveDark } from "../lib/theme";
import { useApp } from "../stores/app";

const query = () => window.matchMedia("(prefers-color-scheme: dark)");

/** Whether macOS (or the OS) is in dark mode, whatever theme Wisp uses. */
export function useSystemDark(): boolean {
  return useSyncExternalStore(
    (onChange) => {
      const mq = query();
      mq.addEventListener("change", onChange);
      return () => mq.removeEventListener("change", onChange);
    },
    () => query().matches,
  );
}

/** Whether the dark theme is currently showing (resolves "system" against the OS). */
export function useIsDark(): boolean {
  return resolveDark(useApp((s) => s.theme), useSystemDark());
}

/** Keeps the `dark` class on <html> in sync with the chosen theme and the OS setting. */
export function useThemeClass() {
  const dark = useIsDark();
  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
  }, [dark]);
}
