import { describe, expect, it } from "vitest";

import { withholdingAmount, withholdingTotals } from "./units";

describe("withholdingAmount, the backend's rule: gross x rate / 10_000, half up to the cent, per tax", () => {
  it.each([
    ["a tie rounds up", 1_050, "1.00", 11],
    ["just under a tie rounds down", 1_049, "1.00", 10],
    ["half a cent rounds up", 50, "1.00", 1],
    ["a cent and a half rounds up", 150, "1.00", 2],
    ["a quarter of a cent rounds down", 25, "1.00", 0],
    ["a tie at the smallest rate, 0,01%", 5_000, "0.01", 1],
    ["just under a tie at the smallest rate", 4_999, "0.01", 0],
    ["a whole percent of a round gross", 1_000_000, "1.00", 10_000],
    ["a rate with two places", 2_196_000, "1.63", 35_795],
    ["a rate that ends in zero as the API writes it", 3_000_000, "0.20", 6_000],
    ["a rate without the cents", 10_000, "1.5", 150],
    ["a rate of 100%", 12_345, "100.00", 12_345],
    ["a gross of zero", 0, "1.63", 0],
    ["a gross of one cent at 50%", 1, "50.00", 1],
    ["a gross of one cent at 49,99%", 1, "49.99", 0],
  ])("%s: %i at %s is %i", (_name, gross, rate, expected) => {
    expect(withholdingAmount(gross, rate)).toBe(expected);
  });

  it("never goes through a float, even where one would round the wrong way", () => {
    expect(withholdingAmount(1_005, "1.00")).toBe(10);
    expect(withholdingAmount(1_115, "1.00")).toBe(11);
    expect(withholdingAmount(2_675, "1.00")).toBe(27);
    expect(withholdingAmount(8_999_999_999_999_995, "1.00")).toBe(90_000_000_000_000);
  });

  it("stays exact on a gross at the edge of a safe integer", () => {
    expect(withholdingAmount(Number.MAX_SAFE_INTEGER, "100.00")).toBe(Number.MAX_SAFE_INTEGER);
    expect(withholdingAmount(Number.MAX_SAFE_INTEGER, "0.01")).toBe(900_719_925_474);
  });

  it.each([
    ["no gross", null, "1.00"],
    ["an unknown gross", undefined, "1.00"],
    ["a negative gross", -1, "1.00"],
    ["a gross that is not a whole number of cents", 10.5, "1.00"],
    ["a gross beyond a safe integer", Number.MAX_SAFE_INTEGER + 1, "1.00"],
    ["a gross that is NaN", Number.NaN, "1.00"],
    ["an infinite gross", Number.POSITIVE_INFINITY, "1.00"],
    ["no rate", 10_000, null],
    ["a rate that is not a number", 10_000, "abc"],
    ["a rate with a third place", 10_000, "1.633"],
    ["a negative rate", 10_000, "-1.00"],
    ["an empty rate", 10_000, ""],
  ])("has no amount with %s", (_name, gross, rate) => {
    expect(withholdingAmount(gross, rate)).toBeNull();
  });
});

describe("withholdingTotals, each tax on the gross and the net as the producer receives it", () => {
  it("rounds each tax by itself, so the amounts can differ from the rounded sum", () => {
    expect(withholdingTotals(1_050, ["1.00", "1.00"])).toEqual({
      amounts: [11, 11],
      withheld: 22,
      net: 1_028,
    });
  });

  it("keeps the amounts in the order of the rates, never working one on another's result", () => {
    expect(withholdingTotals(3_000_000, ["0.20", "1.50", "1.63"])).toEqual({
      amounts: [6_000, 45_000, 48_900],
      withheld: 99_900,
      net: 2_900_100,
    });
  });

  it("has nothing when a single rate can not be read", () => {
    expect(withholdingTotals(10_000, ["1.00", "abc"])).toBeNull();
    expect(withholdingTotals(10_000, ["1.00", "1.633"])).toBeNull();
  });

  it("has nothing without a gross", () => {
    expect(withholdingTotals(null, ["1.00"])).toBeNull();
    expect(withholdingTotals(undefined, ["1.00"])).toBeNull();
  });

  it("may net below zero when the rates reach the whole, for the screen to refuse as the API does", () => {
    const totals = withholdingTotals(100, ["60.00", "50.00"]);

    expect(totals?.withheld).toBe(110);
    expect(totals?.net).toBe(-10);
  });

  it("has nothing for a gross it can not trust, with or without taxes", () => {
    expect(withholdingTotals(Number.NaN, [])).toBeNull();
    expect(withholdingTotals(-5, [])).toBeNull();
    expect(withholdingTotals(Number.POSITIVE_INFINITY, [])).toBeNull();
  });
});
