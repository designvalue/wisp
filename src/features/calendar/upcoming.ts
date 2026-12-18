import type { UpcomingEvent } from "../../types";

/** "Today", "Tomorrow" or a weekday and date, for grouping upcoming events. */
export function dayLabel(iso: string, now = new Date()): string {
  const d = new Date(iso);
  const start = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((start(d) - start(now)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Tomorrow";
  return d.toLocaleDateString(undefined, { weekday: "long", day: "numeric", month: "short" });
}

/** Events grouped by day, in order; all-day events first within a day. */
export function groupByDay(events: UpcomingEvent[], now = new Date()): { day: string; events: UpcomingEvent[] }[] {
  const groups: { day: string; events: UpcomingEvent[] }[] = [];
  const sorted = [...events].sort((a, b) =>
    a.startsAt === b.startsAt ? Number(b.allDay) - Number(a.allDay) : a.startsAt < b.startsAt ? -1 : 1,
  );
  for (const e of sorted) {
    // An event already running counts as today.
    const day = dayLabel(new Date(e.startsAt) < now ? now.toISOString() : e.startsAt, now);
    const g = groups.find((x) => x.day === day);
    if (g) g.events.push(e);
    else groups.push({ day, events: [e] });
  }
  for (const g of groups) g.events.sort((a, b) => Number(b.allDay) - Number(a.allDay));
  return groups;
}

/** "Now", "in 5 min", or "" when more than an hour away. */
export function soonLabel(e: UpcomingEvent, now = new Date()): string {
  if (e.allDay) return "";
  const start = new Date(e.startsAt).getTime();
  const end = new Date(e.endsAt).getTime();
  const t = now.getTime();
  if (start <= t && t < end) return "Now";
  const mins = Math.round((start - t) / 60_000);
  return mins > 0 && mins <= 60 ? `in ${mins} min` : "";
}

/** Who's invited, briefly: "Priya, Arun and 3 others". */
export function peopleLabel(e: UpcomingEvent, me?: { name?: string; email?: string }): string {
  const names = e.attendees
    .filter((a) => !(me?.email && a.email && a.email.toLowerCase() === me.email.toLowerCase()))
    .map((a) => a.name?.trim() || a.email?.split("@")[0] || "")
    .filter((n) => n && !(me?.name && n.toLowerCase() === me.name.toLowerCase()))
    .map((n) => n.split(/\s+/)[0]);
  if (names.length === 0) return "";
  if (names.length <= 2) return names.join(" and ");
  return `${names.slice(0, 2).join(", ")} and ${names.length - 2} ${names.length - 2 === 1 ? "other" : "others"}`;
}
