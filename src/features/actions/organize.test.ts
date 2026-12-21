import { describe, expect, it } from "vitest";
import type { ActionItem } from "../../types";
import { EMPTY_FILTERS, NO_OWNER, choices, matches, sortActions } from "./organize";

const now = new Date(2026, 11, 21, 15, 0); // Mon 21 Dec 2026, 3 pm

let n = 0;
function item(p: Partial<ActionItem>): ActionItem {
  n++;
  return {
    id: `a${n}`,
    meetingId: "m1",
    meetingTitle: "Launch sync",
    title: `Task ${n}`,
    owner: null,
    dueDate: null,
    status: "open",
    origin: "ai",
    confirmed: true,
    sourceSegmentIds: [],
    createdAt: `2026-12-${String(10 + n).padStart(2, "0")}T10:00:00Z`,
    updatedAt: `2026-12-${String(10 + n).padStart(2, "0")}T10:00:00Z`,
    ...p,
  };
}

describe("Actions: filter and sort", () => {
  const late = item({ title: "Send the contract", owner: "Priya", dueDate: "2026-12-18" });
  const today = item({ title: "Call SIB", owner: "priya", dueDate: "2026-12-21" });
  const week = item({ title: "Draft FAQ", owner: "Arun", dueDate: "2026-12-26", meetingId: "m2", meetingTitle: "Bank call" });
  const spoken = item({ title: "Book the room", dueDate: "Friday", meetingId: null, meetingTitle: null, origin: "user" });
  const done = item({ title: "Old thing", status: "completed", dueDate: "2026-12-01" });
  const all = [late, today, week, spoken, done];

  it("sorts one flat list by due date, finished ones last", () => {
    const list = sortActions(all.filter((a) => matches(a, { ...EMPTY_FILTERS, status: "all" }, now)), "due", now);
    expect(list.map((a) => a.title)).toEqual(["Send the contract", "Call SIB", "Draft FAQ", "Book the room", "Old thing"]);
  });

  it("tabs, owner, meeting, due and search narrow the list", () => {
    const pick = (f: Partial<typeof EMPTY_FILTERS>) => all.filter((a) => matches(a, { ...EMPTY_FILTERS, ...f }, now)).map((a) => a.title);
    expect(pick({})).toEqual(["Send the contract", "Call SIB", "Draft FAQ", "Book the room"]);
    expect(pick({ status: "done" })).toEqual(["Old thing"]);
    expect(pick({ owner: "priya" })).toEqual(["Send the contract", "Call SIB"]);
    expect(pick({ owner: NO_OWNER })).toEqual(["Book the room"]);
    expect(pick({ meeting: "m2" })).toEqual(["Draft FAQ"]);
    expect(pick({ due: "overdue" })).toEqual(["Send the contract"]);
    expect(pick({ due: "week" })).toEqual(["Send the contract", "Call SIB", "Draft FAQ"]);
    expect(pick({ due: "none" })).toEqual(["Book the room"]);
    expect(pick({ q: "bank faq" })).toEqual(["Draft FAQ"]);
  });

  it("sorts by owner, meeting or newest, empty ones last", () => {
    const open = all.filter((a) => matches(a, EMPTY_FILTERS, now));
    expect(sortActions(open, "owner", now).map((a) => a.owner)).toEqual(["Arun", "Priya", "priya", null]);
    expect(sortActions(open, "meeting", now).map((a) => a.meetingTitle)).toEqual(["Bank call", "Launch sync", "Launch sync", null]);
    expect(sortActions(open, "newest", now)[0].title).toBe("Book the room");
  });

  it("offers owners and meetings by how often they appear", () => {
    const c = choices(all);
    expect(c.owners.map((o) => [o.label, o.n])).toEqual([["Priya", 2], ["Arun", 1]]);
    expect(c.meetings[0]).toMatchObject({ id: "m1", n: 3 });
    expect([c.noOwner, c.noMeeting]).toEqual([2, 1]);
  });
});
