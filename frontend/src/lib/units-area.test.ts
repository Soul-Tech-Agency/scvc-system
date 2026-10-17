import { describe, expect, it } from "vitest";

import {
  AREA_UNITS,
  AREA_UNIT_ORDER,
  DEFAULT_AREA_UNIT,
  areaDecimalsMessage,
  areaHundredths,
  areaToM2,
  defaultDoseUnit,
  dosePerPump,
  doseUnits,
  formatArea,
  formatAreaAll,
  formatDecimalQuantity,
  formatDose,
  formatHundredths,
  formatQuantity,
  formatWeightKg,
  initialAreaUnit,
  kgDecimalToGrams,
  m2ToArea,
  parseKgDecimal,
  parseQuantity,
  pumps,
  quantityInputText,
  sacksPerArea,
  suggestedQuantity,
} from "./units";

const NBSP = " ";
const plain = (text: string) => text.replaceAll(NBSP, " ");

describe("the three units of area (7.13)", () => {
  it("knows the size, symbol, and names of each unit, in the order of the select", () => {
    expect(AREA_UNIT_ORDER).toEqual(["hectare", "alqueire_paulista", "alqueire_mineiro"]);
    expect(AREA_UNITS.hectare).toMatchObject({ m2: 10_000, symbol: "ha", decimals: 4 });
    expect(AREA_UNITS.alqueire_paulista).toMatchObject({
      m2: 24_200,
      symbol: "alq. paulista",
      nickname: "alqueirinho",
      description: "alqueire paulista, o alqueirinho (2,42 ha)",
      decimals: 2,
    });
    expect(AREA_UNITS.alqueire_mineiro).toMatchObject({
      m2: 48_400,
      symbol: "alq. mineiro",
      nickname: "alqueirão",
      description: "alqueire mineiro, o alqueirão (4,84 ha)",
      decimals: 2,
    });
    expect(DEFAULT_AREA_UNIT).toBe("alqueire_paulista");
  });

  it("turns a typed area into whole square meters with integer math", () => {
    expect(areaToM2("100", "alqueire_paulista")).toEqual({ status: "ok", value: 2_420_000 });
    expect(areaToM2("0,01", "alqueire_paulista")).toEqual({ status: "ok", value: 242 });
    expect(areaToM2("0,0001", "hectare")).toEqual({ status: "ok", value: 1 });
    expect(areaToM2("242", "hectare")).toEqual({ status: "ok", value: 2_420_000 });
    expect(areaToM2("50", "alqueire_mineiro")).toEqual({ status: "ok", value: 2_420_000 });
    expect(areaToM2("1.000,5", "hectare")).toEqual({ status: "ok", value: 10_005_000 });
    expect(areaToM2("2.5", "alqueire_paulista")).toEqual({ status: "ok", value: 60_500 });
  });

  it("refuses a third decimal in alqueires and a fifth in hectares, and what is not a number", () => {
    expect(areaToM2("1,234", "alqueire_paulista")).toEqual({ status: "too-many-decimals" });
    expect(areaToM2("1,23456", "hectare")).toEqual({ status: "too-many-decimals" });
    expect(areaToM2("", "hectare")).toEqual({ status: "empty" });
    expect(areaToM2("12a", "hectare")).toEqual({ status: "invalid" });
    expect(areaDecimalsMessage("hectare")).toBe("Use até 4 casas decimais em hectares.");
    expect(areaDecimalsMessage("alqueire_mineiro")).toBe("Use até 2 casas decimais em alqueires.");
  });

  it("refuses an area the browser cannot keep exact", () => {
    expect(areaToM2("999999999999999", "alqueire_mineiro")).toEqual({ status: "too-large" });
  });

  it("writes square meters back in a unit, exact where it can", () => {
    expect(m2ToArea(2_420_000, "alqueire_paulista")).toBe("100");
    expect(m2ToArea(60_500, "alqueire_paulista")).toBe("2,5");
    expect(m2ToArea(12_345, "hectare")).toBe("1,2345");
    expect(m2ToArea(1, "alqueire_paulista")).toBe("0");
  });

  it("opens a stored area in alq. paulista when it is whole hundredths of one, else in hectares", () => {
    expect(initialAreaUnit(2_420_000)).toBe("alqueire_paulista");
    expect(initialAreaUnit(242)).toBe("alqueire_paulista");
    expect(initialAreaUnit(10_000)).toBe("hectare");
    expect(initialAreaUnit(null)).toBe("alqueire_paulista");
  });

  it("shows an area with 2 decimals, rounded half up, in each unit and in the three at once", () => {
    expect(plain(formatArea(2_420_000, "hectare"))).toBe("242,00 ha");
    expect(plain(formatArea(2_420_000, "alqueire_paulista"))).toBe("100,00 alq. paulista");
    expect(plain(formatArea(2_420_000, "alqueire_mineiro"))).toBe("50,00 alq. mineiro");
    expect(plain(formatAreaAll(2_420_000))).toBe("242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro");
    expect(areaHundredths(121, "alqueire_paulista")).toBe(1);
    expect(areaHundredths(120, "alqueire_paulista")).toBe(0);
    expect(plain(formatArea(123_456_789, "hectare"))).toBe("12.345,68 ha");
    expect(formatArea(null, "hectare")).toBe("—");
  });
});

describe("doses (7.2 and 7.13)", () => {
  it("offers the unit set of the product", () => {
    expect(doseUnits("liter")).toEqual(["ml", "L"]);
    expect(doseUnits("kilogram")).toEqual(["g", "kg"]);
    expect(doseUnits("unit")).toEqual(["un"]);
  });

  it("starts on the small unit for agrochemicals and biologicals, else on the large one", () => {
    expect(defaultDoseUnit("liter", "agrochemical")).toBe("ml");
    expect(defaultDoseUnit("kilogram", "biological")).toBe("g");
    expect(defaultDoseUnit("liter", "fertilizer")).toBe("L");
    expect(defaultDoseUnit("unit", "agrochemical")).toBe("un");
  });

  it("types ml and g as whole numbers and L and kg with up to 3 decimals, all in the smallest unit", () => {
    expect(parseQuantity("100", "ml")).toEqual({ status: "ok", value: 100 });
    expect(parseQuantity("2,5", "L")).toEqual({ status: "ok", value: 2_500 });
    expect(parseQuantity("2,5", "ml")).toEqual({ status: "too-many-decimals" });
    expect(quantityInputText(2_500, "ml")).toBe("2500");
    expect(quantityInputText(2_500, "L")).toBe("2,5");
  });

  it("shows a dose in ml below 1 L and in L from 1 L, and per area", () => {
    expect(plain(formatDose(100, "liter"))).toBe("100 ml");
    expect(plain(formatDose(2_500, "liter"))).toBe("2,5 L");
    expect(plain(formatDose(130, "kilogram"))).toBe("130 g");
    expect(plain(formatDose(1_300, "kilogram"))).toBe("1,3 kg");
    expect(plain(formatDose(40, "unit"))).toBe("40 un");
    expect(plain(formatDose(100, "liter", "alqueire_paulista"))).toBe("100 ml por alq. paulista");
    expect(plain(formatQuantity(1_000, "ml"))).toBe("1.000 ml");
  });

  it("previews the suggested quantity, the dose per bomba, and the bombas as the backend does", () => {
    const applied = 2_420_000;
    const perPump = 242_000;
    expect(suggestedQuantity(100, applied, "alqueire_paulista")).toBe(10_000);
    expect(dosePerPump(100, perPump, "alqueire_paulista")).toBe(1_000);
    expect(pumps(applied, perPump)).toBe(1_000);
    expect(formatHundredths(1_000)).toBe("10,00");
    expect(suggestedQuantity(1, 12_100, "alqueire_paulista")).toBe(1);
    expect(suggestedQuantity(1, 12_099, "alqueire_paulista")).toBe(0);
    expect(suggestedQuantity(null, applied, "hectare")).toBeNull();
    expect(pumps(applied, 0)).toBeNull();
  });

  it("keeps the multiplication exact past 2^53 and refuses a result that is not", () => {
    expect(suggestedQuantity(10_000_000_000, 10_000_000_000, "hectare")).toBeNull();
    expect(suggestedQuantity(9_000_000_000_000, 10_000, "hectare")).toBe(9_000_000_000_000);
  });

  it("works out the sacas per area in hundredths", () => {
    expect(sacksPerArea(60_000 * 6_000, 1_000_000, "hectare")).toBe(6_000);
    expect(sacksPerArea(60_000 * 6_000, 1_000_000, "alqueire_paulista")).toBe(14_520);
    expect(sacksPerArea(60_000 * 6_000, 1_000_000, "alqueire_mineiro")).toBe(29_040);
    expect(sacksPerArea(1, 0, "hectare")).toBeNull();
  });
});

describe("weights in kilograms as decimal strings (7.2)", () => {
  it("turns the API's decimal strings and integers into grams without a float", () => {
    expect(kgDecimalToGrams("857.5")).toBe(857_500);
    expect(kgDecimalToGrams("33442.5")).toBe(33_442_500);
    expect(kgDecimalToGrams("728.875")).toBe(728_875);
    expect(kgDecimalToGrams(857)).toBe(857_000);
    expect(kgDecimalToGrams("1.2345")).toBeNull();
    expect(kgDecimalToGrams("99999999999999999")).toBeNull();
  });

  it("writes a weight with a comma and no trailing zeros", () => {
    expect(plain(formatWeightKg("33442.5"))).toBe("33.442,5 kg");
    expect(plain(formatWeightKg("857"))).toBe("857 kg");
    expect(plain(formatWeightKg("728.875"))).toBe("728,875 kg");
    expect(plain(formatWeightKg(30_000))).toBe("30.000 kg");
    expect(formatWeightKg(null)).toBe("—");
  });

  it("reads a typed weight with up to 3 decimals and keeps it as a decimal string with a point", () => {
    expect(parseKgDecimal("857,5")).toEqual({ status: "ok", value: "857.5" });
    expect(parseKgDecimal("857,500")).toEqual({ status: "ok", value: "857.5" });
    expect(parseKgDecimal("1.000,25")).toEqual({ status: "ok", value: "1000.25" });
    expect(parseKgDecimal("0,1234")).toEqual({ status: "too-many-decimals" });
    expect(parseKgDecimal("")).toEqual({ status: "empty" });
  });
});

describe("a quantity in a unit that is not the stock's (decimal mode)", () => {
  it("writes up to 3 decimals without trailing zeros and the unit's name", () => {
    expect(plain(formatDecimalQuantity("10", "Saco"))).toBe("10 Saco");
    expect(plain(formatDecimalQuantity("2.5", "Metro"))).toBe("2,5 Metro");
    expect(plain(formatDecimalQuantity("1000", "Quilo"))).toBe("1.000 Quilo");
    expect(formatDecimalQuantity(null, "Saco")).toBe("—");
  });
});
