import { describe, expect, it } from "vitest";
import type { UpcomingEvent } from "../../types";
import { dayLabel, groupByDay, peopleLabel, soonLabel } from "./upcoming";

const ev = (over: Partial<UpcomingEvent>): UpcomingEvent => ({
  id: "x",
  title: "Sync",
  startsAt: "2026-12-18T10:00:00",
  endsAt: "2026-12-18T10:30:00",
  allDay: false,
  location: null,
  joinUrl: null,
  attendees: [],
  calendar: "Work",
  source: "s",
  agenda: null,
  ...over,
});

const now = new Date("2026-12-18T09:55:00");

describe("upcoming events", () => {
  it("labels days", () => {
    expect(dayLabel("2026-12-18T15:00:00", now)).toBe("Today");
    expect(dayLabel("2026-12-19T08:00:00", now)).toBe("Tomorrow");
  });

  it("groups by day with running events under today and all-day first", () => {
    const groups = groupByDay(
      [
        ev({ id: "b", startsAt: "2026-12-19T09:00:00", endsAt: "2026-12-19T09:30:00" }),
        ev({ id: "a" }),
        ev({ id: "run", startsAt: "2026-12-18T09:00:00", endsAt: "2026-12-18T11:00:00" }),
        ev({ id: "hol", allDay: true, startsAt: "2026-12-18T00:00:00", endsAt: "2026-12-19T00:00:00" }),
      ],
      now,
    );
    expect(groups.map((g) => g.day)).toEqual(["Today", "Tomorrow"]);
    expect(groups[0].events.map((e) => e.id)).toEqual(["hol", "run", "a"]);
  });

  it("says when an event is soon or on now", () => {
    expect(soonLabel(ev({}), now)).toBe("in 5 min");
    expect(soonLabel(ev({ startsAt: "2026-12-18T09:00:00" }), now)).toBe("Now");
    expect(soonLabel(ev({ startsAt: "2026-12-18T13:00:00", endsAt: "2026-12-18T14:00:00" }), now)).toBe("");
  });

  it("names people briefly and leaves you out", () => {
    const people = [
      { name: "Srinivasan D", email: "me@x.com" },
      { name: "Priya Raman", email: "priya@x.com" },
      { name: null, email: "arun@x.com" },
      { name: "Lee", email: null },
      { name: "Kim", email: null },
    ];
    expect(peopleLabel(ev({ attendees: people }), { email: "ME@x.com" })).toBe("Priya, arun and 2 others");
    expect(peopleLabel(ev({ attendees: people.slice(0, 3) }), { email: "me@x.com" })).toBe("Priya and arun");
  });
});
