import { isIsoDate } from "../../lib/summary";
import type { ActionItem } from "../../types";

/** Which to-dos the status tabs show. */
export type StatusFilter = "todo" | "in_progress" | "blocked" | "done" | "all";
/** When they're due. */
export type DueFilter = "any" | "overdue" | "today" | "week" | "none";
export type SortBy = "due" | "newest" | "meeting" | "owner";

export interface Filters {
  q: string;
  status: StatusFilter;
  /** An owner's name, "" for any, or NO_OWNER. */
  owner: string;
  /** A meeting id, "" for any, or NO_MEETING. */
  meeting: string;
  due: DueFilter;
}

export const NO_OWNER = "\u0000none";
export const NO_MEETING = "\u0000none";
export const EMPTY_FILTERS: Filters = { q: "", status: "todo", owner: "", meeting: "", due: "any" };

const isOpen = (a: ActionItem) => a.status !== "completed" && a.status !== "cancelled";

function dayIndex(iso: string): number {
  const [y, m, d] = iso.split("-").map(Number);
  return Math.floor(new Date(y, m - 1, d).getTime() / 86_400_000);
}
function todayIndex(now: Date): number {
  return Math.floor(new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime() / 86_400_000);
}

/** Days from today to the due date (negative = late), or null when no date was picked. */
export function daysLeft(a: ActionItem, now: Date): number | null {
  if (!a.dueDate || !isIsoDate(a.dueDate)) return null;
  return dayIndex(a.dueDate) - todayIndex(now);
}

type Bucket = "overdue" | "today" | "tomorrow" | "week" | "later" | "none";
function bucket(a: ActionItem, now: Date): Bucket {
  const d = daysLeft(a, now);
  if (d === null) return "none";
  if (d < 0) return isOpen(a) ? "overdue" : "later";
  if (d === 0) return "today";
  if (d === 1) return "tomorrow";
  if (d <= 7) return "week";
  return "later";
}

export function matches(a: ActionItem, f: Filters, now: Date): boolean {
  switch (f.status) {
    case "todo":
      if (!isOpen(a)) return false;
      break;
    case "in_progress":
    case "blocked":
      if (a.status !== f.status) return false;
      break;
    case "done":
      if (a.status !== "completed") return false;
      break;
  }
  if (f.owner === NO_OWNER ? !!a.owner?.trim() : f.owner && a.owner?.trim().toLowerCase() !== f.owner.toLowerCase()) return false;
  if (f.meeting === NO_MEETING ? !!a.meetingId : f.meeting && a.meetingId !== f.meeting) return false;
  const b = bucket(a, now);
  if (f.due === "overdue" && b !== "overdue") return false;
  if (f.due === "today" && b !== "today") return false;
  if (f.due === "week" && !["overdue", "today", "tomorrow", "week"].includes(b)) return false;
  if (f.due === "none" && b !== "none") return false;
  const q = f.q.trim().toLowerCase();
  if (q) {
    const hay = [a.title, a.owner ?? "", a.meetingTitle ?? "", a.dueDate ?? ""].join(" ").toLowerCase();
    if (!q.split(/\s+/).every((w) => hay.includes(w))) return false;
  }
  return true;
}

/** True when anything but the default tab narrows the list. */
export function narrowed(f: Filters): boolean {
  return !!f.q.trim() || !!f.owner || !!f.meeting || f.due !== "any";
}

const byDue = (now: Date) => (a: ActionItem, b: ActionItem) =>
  (daysLeft(a, now) ?? Infinity) - (daysLeft(b, now) ?? Infinity) || b.createdAt.localeCompare(a.createdAt);

/** One flat list: open to-dos in the chosen order, then finished ones, newest change first. */
export function sortActions(items: ActionItem[], sort: SortBy, now: Date): ActionItem[] {
  const open = items.filter(isOpen);
  const closed = items.filter((a) => !isOpen(a)).sort((a, b) => b.updatedAt.localeCompare(a.updatedAt));
  const text = (v: string | null | undefined) => v?.trim().toLowerCase() || "\uffff"; // empty last
  const cmp: Record<SortBy, (a: ActionItem, b: ActionItem) => number> = {
    due: byDue(now),
    newest: (a, b) => b.createdAt.localeCompare(a.createdAt),
    owner: (a, b) => text(a.owner).localeCompare(text(b.owner)) || byDue(now)(a, b),
    meeting: (a, b) => text(a.meetingTitle).localeCompare(text(b.meetingTitle)) || byDue(now)(a, b),
  };
  return [...open.sort(cmp[sort]), ...closed];
}

/** Owners and meetings to offer in the filters, most used first. */
export function choices(items: ActionItem[]) {
  const owners = new Map<string, { label: string; n: number }>();
  const meetings = new Map<string, { label: string; n: number }>();
  let noOwner = 0;
  let noMeeting = 0;
  for (const a of items) {
    const o = a.owner?.trim();
    if (o) {
      const k = o.toLowerCase();
      owners.set(k, { label: owners.get(k)?.label ?? o, n: (owners.get(k)?.n ?? 0) + 1 });
    } else noOwner++;
    if (a.meetingId) meetings.set(a.meetingId, { label: a.meetingTitle ?? "Meeting", n: (meetings.get(a.meetingId)?.n ?? 0) + 1 });
    else noMeeting++;
  }
  const sorted = (m: Map<string, { label: string; n: number }>) =>
    [...m.entries()].sort((a, b) => b[1].n - a[1].n || a[1].label.localeCompare(b[1].label)).map(([id, v]) => ({ id, ...v }));
  return { owners: sorted(owners), meetings: sorted(meetings), noOwner, noMeeting };
}
