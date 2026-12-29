import { describe, expect, it } from "vitest";

import { needsApplication } from "./application-only";

describe("needsApplication", () => {
  it("holds only for a farm's exit without a buyer of a defensivo or fertilizante", () => {
    expect(needsApplication("farm", "exit", "fertilizer", null)).toBe(true);
    expect(needsApplication("farm", "exit", "agrochemical", null)).toBe(true);
    expect(needsApplication("farm", "exit", "seed", null)).toBe(false);
    expect(needsApplication("farm", "loss", "fertilizer", null)).toBe(false);
    expect(needsApplication("farm", "exit", "fertilizer", "buyer")).toBe(false);
    expect(needsApplication("grain_merchant", "exit", "fertilizer", null)).toBe(false);
  });
});
