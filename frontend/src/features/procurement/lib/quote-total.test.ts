import { describe, expect, it } from "vitest";

import { quoteTotal } from "./quote-total";

describe("quoteTotal", () => {
  it("multiplies the quantity by both prices with integer math (AC-5, AC-6)", () => {
    expect(quoteTotal("10", 3800, 500)).toBe(43000);
    expect(quoteTotal("10", 4100, 0)).toBe(41000);
    expect(quoteTotal("10", 3650, 800)).toBe(44500);
  });

  it("rounds half up to the cent", () => {
    expect(quoteTotal("2.5", 3333, 0)).toBe(8333);
    expect(quoteTotal("0.5", 1, 0)).toBe(1);
    expect(quoteTotal("1.333", 1, 0)).toBe(1);
  });

  it("refuses a quantity that is not a decimal string", () => {
    expect(quoteTotal("2,5", 100, 0)).toBeNull();
    expect(quoteTotal("1.2345", 100, 0)).toBeNull();
  });
});
