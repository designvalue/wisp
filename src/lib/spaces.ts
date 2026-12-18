import type { Meeting, Space } from "../types";

/** The built-in space; meetings with no space are in it. */
export const MY_SPACE = "my-space";
/** The sidebar choice that shows every space. */
export const ALL_SPACES = "all";
/** Setting the backend also reads, so new recordings land in the space you're in. */
export const CURRENT_SPACE_KEY = "spaces.current";

export function spaceOf(m: Pick<Meeting, "spaceId">): string {
  return m.spaceId ?? MY_SPACE;
}

/** Whether a meeting shows in the chosen space ("all" shows every one). */
export function inSpace(m: Pick<Meeting, "spaceId">, current: string): boolean {
  return current === ALL_SPACES || spaceOf(m) === current;
}

/** The chosen space if it still exists, else "all". */
export function validCurrent(current: string | undefined, spaces: Space[]): string {
  if (!current || current === ALL_SPACES) return ALL_SPACES;
  return spaces.some((s) => s.id === current) ? current : ALL_SPACES;
}

export function spaceName(id: string, spaces: Space[]): string {
  if (id === ALL_SPACES) return "All spaces";
  return spaces.find((s) => s.id === id)?.name ?? "My Space";
}
