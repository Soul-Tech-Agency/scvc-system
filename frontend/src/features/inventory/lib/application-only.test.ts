import { describe, expect, it } from "vitest";

import { leavesByApplication } from "./application-only";

describe("leavesByApplication", () => {
  it("holds only for a farm's exit of its own defensivo or fertilizante", () => {
    expect(leavesByApplication("farm", "exit", "fertilizer", true)).toBe(true);
    expect(leavesByApplication("farm", "exit", "agrochemical", true)).toBe(true);
    expect(leavesByApplication("farm", "exit", "seed", true)).toBe(false);
    expect(leavesByApplication("farm", "loss", "fertilizer", true)).toBe(false);
    expect(leavesByApplication("farm", "exit", "fertilizer", false)).toBe(false);
    expect(leavesByApplication("grain_merchant", "exit", "fertilizer", true)).toBe(false);
  });
});
