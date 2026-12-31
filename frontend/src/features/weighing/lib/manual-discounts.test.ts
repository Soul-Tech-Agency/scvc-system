import { describe, expect, it } from "vitest";

import { manualDiscountLines, manualDiscountsText, manualDiscountsTotal, sumsAboveWhole } from "./manual-discounts";

function grams(netKg: number, percentages: Parameters<typeof manualDiscountLines>[1]): number[] {
  return manualDiscountLines(netKg * 1000, percentages).map((line) => line.grams);
}

describe("manual discounts", () => {
  it("works out the same kilograms as the API", () => {
    expect(grams(30_000, { moisture: "4", impurity: "1" })).toEqual([1_200_000, 300_000]);
    expect(grams(33_333, { moisture: "1.125", impurity: "1.375" })).toEqual([374_996, 458_329]);
  });

  it("gives the gram left over to the largest one, and to the first of two equal ones", () => {
    expect(grams(30_050, { moisture: "1.001", impurity: "2.001" })).toEqual([300_801, 601_300]);
    expect(grams(30_050, { moisture: "1.001", burnt: "1.001" })).toEqual([300_800, 300_801]);
  });

  it("leaves zeros and empty kinds out, and may take everything", () => {
    expect(grams(30_000, { moisture: "0", broken: null })).toEqual([]);
    expect(manualDiscountsTotal(30_001_000, { moisture: "33.333", impurity: "66.667" })).toBe(30_001_000);
    expect(sumsAboveWhole({ moisture: "60", impurity: "40" })).toBe(false);
    expect(sumsAboveWhole({ moisture: "60", impurity: "40.001" })).toBe(true);
  });

  it("writes the percentages in the scale's order", () => {
    expect(manualDiscountsText({ damaged: "2", moisture: "1.5" })).toBe("Umidade 1,5%, Avariado 2%");
  });
});
