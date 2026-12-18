import { describe, expect, it } from "vitest";
import { channelLabel } from "../../lib/transcript";
import { initials } from "../../lib/profile";

describe("profile", () => {
  it("makes initials from first and last name, any script", () => {
    expect(initials("Priya Raman")).toBe("PR");
    expect(initials("  arun  ")).toBe("A");
    expect(initials("Ana María de la Cruz")).toBe("AC");
    expect(initials("அருண் குமார்")).toBe("அக");
    expect(initials("")).toBe("");
  });

  it("labels only your own channel with your name", () => {
    expect(channelLabel("microphone", "Priya")).toBe("Priya");
    expect(channelLabel("microphone", null)).toBe("You");
    expect(channelLabel("system", "Priya")).toBe("Call");
    expect(channelLabel("combined", "Priya")).toBe("Mixed");
  });
});
