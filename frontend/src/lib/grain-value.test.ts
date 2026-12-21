import { describe, expect, it } from "vitest";

import { smallerOf, valueOf } from "./grain-value";

describe("valueOf", () => {
  it("rounds half up to the cent with integer math", () => {
    expect(valueOf(6_000_000, 6_000)).toBe(600_000);
    expect(valueOf(30_000, 1)).toBe(1);
    expect(valueOf(29_999, 1)).toBe(0);
    expect(valueOf(18_000_000, 6_001)).toBe(1_800_300);
  });
});

describe("smallerOf", () => {
  it("answers the smallest of the values", () => {
    expect(smallerOf(3, -1, 2)).toBe(-1);
  });
});
