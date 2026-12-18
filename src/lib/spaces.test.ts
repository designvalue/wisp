import { describe, expect, it } from "vitest";
import type { Space } from "../types";
import { ALL_SPACES, inSpace, MY_SPACE, spaceName, validCurrent } from "./spaces";

const spaces: Space[] = [
  { id: MY_SPACE, name: "My Space", position: 0, meetings: 2 },
  { id: "a1", name: "Client A", position: 1, meetings: 1 },
];

describe("spaces", () => {
  it("puts meetings without a space in My Space", () => {
    expect(inSpace({ spaceId: null }, MY_SPACE)).toBe(true);
    expect(inSpace({ spaceId: null }, "a1")).toBe(false);
    expect(inSpace({ spaceId: "a1" }, "a1")).toBe(true);
    expect(inSpace({ spaceId: "a1" }, ALL_SPACES)).toBe(true);
  });

  it("falls back to all spaces when the chosen one is gone", () => {
    expect(validCurrent("a1", spaces)).toBe("a1");
    expect(validCurrent("deleted", spaces)).toBe(ALL_SPACES);
    expect(validCurrent(undefined, spaces)).toBe(ALL_SPACES);
  });

  it("names spaces", () => {
    expect(spaceName(ALL_SPACES, spaces)).toBe("All spaces");
    expect(spaceName("a1", spaces)).toBe("Client A");
  });
});
