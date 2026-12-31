import { describe, expect, it } from "vitest";

import { parseHours } from "./expected-hours";

describe("parseHours", () => {
  it.each([
    ["8", 480],
    ["08", 480],
    ["800", 480],
    ["0800", 480],
    ["8h", 480],
    ["8h00", 480],
    ["7:30", 450],
    ["730", 450],
    ["0", 0],
    ["0h00", 0],
    ["24", 1_440],
    ["2400", 1_440],
    ["2430", 1_470],
    [" 4H15 ", 255],
  ])("reads %s as %i minutes", (text, minutes) => {
    expect(parseHours(text)).toBe(minutes);
  });

  it.each(["", "h", "7,5", "7.5", "8h5", "1h75", "175", "12345", "-8", "oito"])("doesn't guess the hours of «%s»", (text) => {
    expect(parseHours(text)).toBeNull();
  });
});
