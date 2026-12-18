export type Theme = "system" | "light" | "dark";

/** True when the dark palette should show for a theme choice and the OS setting. */
export function resolveDark(theme: Theme, systemDark: boolean): boolean {
  return theme === "dark" || (theme === "system" && systemDark);
}
