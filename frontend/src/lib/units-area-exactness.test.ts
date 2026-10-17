import { describe, expect, it } from "vitest";

import {
  AREA_UNITS,
  areaHundredths,
  areaToM2,
  formatArea,
  m2ToArea,
  sacksPerArea,
  suggestedQuantity,
  type AreaUnit,
} from "./units";

const NBSP = "\u00a0";
const plain = (text: string) => text.replaceAll(NBSP, " ");

const MAX_SAFE = BigInt(Number.MAX_SAFE_INTEGER);

function typed(scaled: bigint, decimals: number): string {
  const scale = BigInt(10 ** decimals);
  const whole = scaled / scale;
  const fraction = String(scaled % scale).padStart(decimals, "0");
  return decimals === 0 ? `${whole}` : `${whole},${fraction}`;
}

describe("area conversions are exact (7.13)", () => {
  it("turns every hundredth of an alqueire paulista up to 300 into whole square meters, 242 each", () => {
    for (let hundredths = 0; hundredths <= 30_000; hundredths += 1) {
      const text = typed(BigInt(hundredths), 2);
      expect(areaToM2(text, "alqueire_paulista")).toEqual({ status: "ok", value: hundredths * 242 });
    }
  });

  it("turns every hundredth of an alqueire mineiro up to 300 into whole square meters, 484 each", () => {
    for (let hundredths = 0; hundredths <= 30_000; hundredths += 1) {
      const text = typed(BigInt(hundredths), 2);
      expect(areaToM2(text, "alqueire_mineiro")).toEqual({ status: "ok", value: hundredths * 484 });
    }
  });

  it("turns every 0,0001 ha up to 3 ha into the same number of square meters", () => {
    for (let units = 0; units <= 30_000; units += 1) {
      const text = typed(BigInt(units), 4);
      expect(areaToM2(text, "hectare")).toEqual({ status: "ok", value: units });
    }
  });

  it("writes back in hectares exactly what was stored, for every square meter up to 30.000", () => {
    for (let m2 = 0; m2 <= 30_000; m2 += 1) {
      const text = m2ToArea(m2, "hectare");
      expect(areaToM2(text, "hectare")).toEqual({ status: "ok", value: m2 });
    }
  });

  it("writes back in alq. paulista exactly what was stored when it is whole hundredths of one", () => {
    for (let hundredths = 0; hundredths <= 5_000; hundredths += 1) {
      const m2 = hundredths * 242;
      const text = m2ToArea(m2, "alqueire_paulista");
      expect(areaToM2(text, "alqueire_paulista")).toEqual({ status: "ok", value: m2 });
    }
  });

  it("rounds half up at the hundredth when the square meters are not whole hundredths", () => {
    expect(m2ToArea(120, "alqueire_paulista")).toBe("0");
    expect(m2ToArea(121, "alqueire_paulista")).toBe("0,01");
    expect(m2ToArea(363, "alqueire_paulista")).toBe("0,02");
    expect(m2ToArea(362, "alqueire_paulista")).toBe("0,01");
    expect(m2ToArea(241, "alqueire_mineiro")).toBe("0");
    expect(m2ToArea(242, "alqueire_mineiro")).toBe("0,01");
    expect(m2ToArea(5, "hectare")).toBe("0,0005");
  });

  it("keeps the largest safe integer exact in every unit and refuses one more square meter", () => {
    const limits: Record<AreaUnit, bigint> = {
      hectare: MAX_SAFE,
      alqueire_paulista: MAX_SAFE / BigInt(242),
      alqueire_mineiro: MAX_SAFE / BigInt(484),
    };
    for (const unit of Object.keys(limits) as AreaUnit[]) {
      const { decimals, m2 } = AREA_UNITS[unit];
      const perHundredth = BigInt(m2 / 10 ** decimals);
      const largest = limits[unit];
      const text = typed(largest, decimals);
      expect(areaToM2(text, unit)).toEqual({ status: "ok", value: Number(largest * perHundredth) });
      expect(areaToM2(typed(largest + BigInt(1), decimals), unit)).toEqual({ status: "too-large" });
    }
  });

  it("refuses an enormous typed number instead of rounding it", () => {
    expect(areaToM2("99999999999999999999999999", "hectare")).toEqual({ status: "too-large" });
    expect(areaToM2("99999999999999999999999999,9999", "hectare")).toEqual({ status: "too-large" });
  });

  it("shows the largest safe integer in each unit without a float error", () => {
    const halfUp = (numerator: bigint, denominator: bigint) =>
      Number((numerator * BigInt(2) + denominator) / (BigInt(2) * denominator));
    expect(plain(formatArea(Number.MAX_SAFE_INTEGER, "hectare"))).toBe("900.719.925.474,10 ha");
    expect(areaHundredths(Number.MAX_SAFE_INTEGER, "hectare")).toBe(90_071_992_547_410);
    expect(areaHundredths(Number.MAX_SAFE_INTEGER, "alqueire_paulista")).toBe(
      halfUp(MAX_SAFE * BigInt(100), BigInt(24_200)),
    );
    expect(areaHundredths(Number.MAX_SAFE_INTEGER, "alqueire_mineiro")).toBe(
      halfUp(MAX_SAFE * BigInt(100), BigInt(48_400)),
    );
  });

  it("works the previews out in BigInt, so a product past 2^53 is still right", () => {
    expect(suggestedQuantity(1_000_000_000_000, 9_000_000, "hectare")).toBe(900_000_000_000_000);
    expect(suggestedQuantity(3, 24_200 * 7 + 12_100, "alqueire_paulista")).toBe(23);
    expect(suggestedQuantity(3, 24_200 * 7 + 12_099, "alqueire_paulista")).toBe(22);
    expect(sacksPerArea(60_000, 10_000, "hectare")).toBe(100);
    expect(sacksPerArea(60_000, 24_200, "alqueire_paulista")).toBe(100);
  });
});
