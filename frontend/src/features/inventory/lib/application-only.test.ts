import { describe, expect, it } from "vitest";

import { usedByApplication } from "./application-only";

describe("usedByApplication", () => {
  it("holds only for a farm's exit or loss of its own defensivo or fertilizante", () => {
    expect(usedByApplication("farm", "exit", "fertilizer", true)).toBe(true);
    expect(usedByApplication("farm", "exit", "agrochemical", true)).toBe(true);
    expect(usedByApplication("farm", "exit", "seed", true)).toBe(false);
    expect(usedByApplication("farm", "loss", "fertilizer", true)).toBe(true);
    expect(usedByApplication("farm", "adjustment", "fertilizer", true)).toBe(false);
    expect(usedByApplication("farm", "exit", "fertilizer", false)).toBe(false);
    expect(usedByApplication("grain_merchant", "exit", "fertilizer", true)).toBe(false);
  });
});
