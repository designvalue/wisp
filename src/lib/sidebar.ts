/** Sidebar width limits (px): narrow enough for small windows, wide enough for long space names. */
export const SIDEBAR_MIN = 200;
export const SIDEBAR_MAX = 420;
export const SIDEBAR_DEFAULT = 248;

/** Keeps a dragged or saved width inside the limits; junk gives the default. */
export function clampSidebar(px: number): number {
  return Math.round(Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Number.isFinite(px) ? px : SIDEBAR_DEFAULT)));
}
