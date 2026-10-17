import { describe, expect, it } from "vitest";

import { formatDuration } from "./formatters";

describe("formatDuration (7.10)", () => {
  it("writes hours worked as 8h04, without padding the hours", () => {
    expect(formatDuration(484)).toBe("8h04");
    expect(formatDuration(0)).toBe("0h00");
    expect(formatDuration(8_550)).toBe("142h30");
    expect(formatDuration(60_150)).toBe("1.002h30");
    expect(formatDuration(null)).toBe("—");
  });
});
