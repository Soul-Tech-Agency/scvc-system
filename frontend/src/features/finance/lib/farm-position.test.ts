import { describe, expect, it } from "vitest";

import { aContract, aContractByValue, sacks } from "../test/factories";
import { closedShortGrams, deliveredGrams, farmFigures, toDeliverGrams } from "./farm-position";

const OPEN = aContract({ quantity: sacks(5000), delivered: sacks(2000) });
const CLOSED_SHORT = aContract({ quantity: sacks(3000), delivered: sacks(2500), status: "closed" });
const OVER_DELIVERED = aContract({ quantity: sacks(1000), delivered: sacks(1200), over_delivered: true });

describe("the farm's delivered figures (#114)", () => {
  it("leaves a closed contract's rest out of what is still to deliver (AC-1, AC-9)", () => {
    const contracts = [OPEN, CLOSED_SHORT];
    expect(deliveredGrams(contracts)).toBe(sacks(4500));
    expect(toDeliverGrams(contracts)).toBe(sacks(3000));
    expect(closedShortGrams(contracts)).toBe(sacks(500));
  });

  it("never takes an over-delivered contract from another contract's rest (AC-2)", () => {
    expect(deliveredGrams([OVER_DELIVERED])).toBe(sacks(1200));
    expect(toDeliverGrams([OVER_DELIVERED])).toBe(0);
    expect(toDeliverGrams([OPEN, OVER_DELIVERED])).toBe(sacks(3000));
    expect(closedShortGrams([CLOSED_SHORT, { ...OVER_DELIVERED, status: "closed" }])).toBe(sacks(500));
  });

  it("counts a contract by value by what it delivered, and what is left in reais (#149 AC-8)", () => {
    const byValue = aContractByValue({ pricing: "fixed" });
    const over = aContractByValue({ delivered_value: 10_200_000, missing_value: 0, delivered: 0, unpriced_delivered: 0 });
    expect(farmFigures(undefined, [OPEN, byValue, over, { ...byValue, status: "closed" }])).toMatchObject({
      sold: sacks(5900),
      fixed: sacks(5600),
      delivered: sacks(2900),
      toDeliver: sacks(3000),
      closedShort: 0,
      closedShortValue: 6_400_000,
      leftByValue: { contracts: 1, value: 6_400_000 },
    });
  });

  it("has no delivery figures without the contracts, and zero with none", () => {
    expect(farmFigures(undefined, undefined)).toMatchObject({ delivered: null, toDeliver: null, closedShort: 0 });
    expect(farmFigures(undefined, [])).toMatchObject({ delivered: 0, toDeliver: 0, closedShort: 0 });
  });
});
