import { describe, expect, it } from "vitest";

import { formatSentSize } from "./files";
import { formatDeadline } from "./formatters";

const MEGABYTE = 1_048_576;

describe("formatSentSize", () => {
  it("shows both sizes in the unit of the whole file", () => {
    expect(formatSentSize(Math.round(4.2 * MEGABYTE), 7 * MEGABYTE)).toBe("4,2 de 7,0 MB");
    expect(formatSentSize(0, 7 * MEGABYTE)).toBe("0,0 de 7,0 MB");
    expect(formatSentSize(512, 900 * 1_024)).toBe("1 de 900 KB");
  });
});

describe("formatDeadline", () => {
  it("writes the day and the time in Brasília, without the year", () => {
    expect(formatDeadline("2026-11-27T17:30:00Z")).toBe("27/11 às 14:30");
    expect(formatDeadline("2026-11-28T02:59:00Z")).toBe("27/11 às 23:59");
  });
});
