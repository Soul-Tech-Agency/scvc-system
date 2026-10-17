import { describe, expect, it } from "vitest";

import { TOO_LARGE_VALUE_TEXT } from "./formatters";
import {
  costPerUnit,
  formatQuantity,
  gramsToSacaHundredths,
  isQuantityTooLarge,
  parseQuantity,
  productUnitSymbol,
  quantityDecimalsMessage,
  quantityInputText,
  withholdingAmount,
  withholdingTotals,
} from "./units";

const NBSP = " ";

describe("formatQuantity", () => {
  it.each([
    [12_500_000, `12.500${NBSP}kg`],
    [12_500_500, `12.500,5${NBSP}kg`],
    [1, `0,001${NBSP}kg`],
    [0, `0${NBSP}kg`],
  ])("shows %i grams in kg", (grams, expected) => {
    expect(formatQuantity(grams, "kg")).toBe(expected);
  });

  it("shows milliliters in liters", () => {
    expect(formatQuantity(1_200_000, "L")).toBe(`1.200${NBSP}L`);
    expect(formatQuantity(1_250, "L")).toBe(`1,25${NBSP}L`);
  });

  it("shows grams in sacas of 60 kg with 2 decimals", () => {
    expect(formatQuantity(12_500_000, "sc")).toBe(`208,33${NBSP}sc`);
    expect(formatQuantity(60_000, "sc")).toBe(`1,00${NBSP}sc`);
  });

  it("uses the minus sign for negative quantities", () => {
    expect(formatQuantity(-1_500, "kg")).toBe(`−1,5${NBSP}kg`);
  });

  it("shows a dash when there is no value", () => {
    expect(formatQuantity(null, "kg")).toBe("—");
  });
});

describe("gramsToSacaHundredths", () => {
  it("rounds half up with integer math", () => {
    expect(gramsToSacaHundredths(300)).toBe(1);
    expect(gramsToSacaHundredths(299)).toBe(0);
    expect(gramsToSacaHundredths(-300)).toBe(-1);
  });
});

describe("formatQuantity, edge cases", () => {
  it("shows a negative saca count with the minus sign", () => {
    expect(formatQuantity(-60_000, "sc")).toBe(`−1,00${NBSP}sc`);
  });

  it("shows zero sacas with 2 decimals", () => {
    expect(formatQuantity(0, "sc")).toBe(`0,00${NBSP}sc`);
  });

  it("rounds sacas only for display", () => {
    expect(formatQuantity(29_999, "sc")).toBe(`0,50${NBSP}sc`);
    expect(formatQuantity(29_999, "kg")).toBe(`29,999${NBSP}kg`);
  });

  it("never shows more than 3 decimals of a kilo", () => {
    expect(formatQuantity(1_001, "kg")).toBe(`1,001${NBSP}kg`);
    expect(formatQuantity(12_345_678, "kg")).toBe(`12.345,678${NBSP}kg`);
  });

  it("refuses an amount that is not whole grams", () => {
    expect(() => formatQuantity(1.5, "kg")).toThrow(TypeError);
    expect(() => formatQuantity(1.5, "sc")).toThrow(TypeError);
  });
});

describe("units, un", () => {
  it("shows units as a whole number", () => {
    expect(formatQuantity(40, "un")).toBe(`40${NBSP}un`);
    expect(formatQuantity(1_200, "un")).toBe(`1.200${NBSP}un`);
    expect(formatQuantity(-3, "un")).toBe(`−3${NBSP}un`);
  });
});

describe("formatQuantity with base kg", () => {
  it("shows a ticket weight in whole kilograms", () => {
    expect(formatQuantity(12_500, "kg", { base: "kg" })).toBe(`12.500${NBSP}kg`);
  });

  it("shows the sacas of a ticket weight with 2 decimals", () => {
    expect(formatQuantity(12_500, "sc", { base: "kg" })).toBe(`208,33${NBSP}sc`);
    expect(formatQuantity(60, "sc", { base: "kg" })).toBe(`1,00${NBSP}sc`);
  });

  it("refuses units other than kg and sc", () => {
    expect(() => formatQuantity(1, "L", { base: "kg" })).toThrow(RangeError);
  });
});

describe("parseQuantity", () => {
  it.each([
    ["12,5", "kg", 12_500],
    ["12.500", "kg", 12_500_000],
    ["12.500,25", "kg", 12_500_250],
    ["0,001", "kg", 1],
    ["1,25", "L", 1_250],
    ["208,33", "sc", 12_499_800],
    ["1", "sc", 60_000],
    ["40", "un", 40],
    ["1.5", "kg", 1_500],
    [",5", "kg", 500],
  ] as const)("reads %s %s", (text, unit, value) => {
    expect(parseQuantity(text, unit)).toEqual({ status: "ok", value });
  });

  it("reads whole kilograms with base kg", () => {
    expect(parseQuantity("12500", "kg", { base: "kg" })).toEqual({
      status: "ok",
      value: 12_500,
    });
    expect(parseQuantity("12,5", "kg", { base: "kg" })).toEqual({
      status: "too-many-decimals",
    });
  });

  it("refuses more decimals than the unit allows", () => {
    expect(parseQuantity("1,2345", "kg")).toEqual({ status: "too-many-decimals" });
    expect(parseQuantity("1,234", "sc")).toEqual({ status: "too-many-decimals" });
    expect(parseQuantity("1,5", "un")).toEqual({ status: "too-many-decimals" });
  });

  it("tells empty and invalid text apart", () => {
    expect(parseQuantity("  ", "kg")).toEqual({ status: "empty" });
    expect(parseQuantity("1,2,3", "kg")).toEqual({ status: "invalid" });
    expect(parseQuantity("abc", "kg")).toEqual({ status: "invalid" });
  });
});

describe("quantityInputText", () => {
  it("writes the value in the unit, with a decimal comma and no grouping", () => {
    expect(quantityInputText(12_500_000, "kg")).toBe("12500");
    expect(quantityInputText(12_500_500, "kg")).toBe("12500,5");
    expect(quantityInputText(12_000_000, "sc")).toBe("200,00");
    expect(quantityInputText(1_250, "L")).toBe("1,25");
    expect(quantityInputText(40, "un")).toBe("40");
    expect(quantityInputText(100, "un")).toBe("100");
    expect(quantityInputText(12_500, "kg", { base: "kg" })).toBe("12500");
    expect(quantityInputText(null, "kg")).toBe("");
  });
});

describe("quantityDecimalsMessage", () => {
  it("names the decimals of each unit", () => {
    expect(quantityDecimalsMessage("kg")).toBe("Use até 3 casas decimais.");
    expect(quantityDecimalsMessage("L")).toBe("Use até 3 casas decimais.");
    expect(quantityDecimalsMessage("sc")).toBe("Use até 2 casas decimais.");
    expect(quantityDecimalsMessage("un")).toBe("Use um número inteiro.");
    expect(quantityDecimalsMessage("kg", { base: "kg" })).toBe(
      "Use um número inteiro de quilos.",
    );
  });
});

describe("parseQuantity, what a person pastes", () => {
  it("reads a pt-BR number with thousands and a decimal comma", () => {
    expect(parseQuantity("12.500,5", "kg")).toEqual({ status: "ok", value: 12_500_500 });
    expect(parseQuantity("1.234.567", "kg")).toEqual({ status: "ok", value: 1_234_567_000 });
  });

  it("reads a dot followed by one or two digits as a decimal", () => {
    expect(parseQuantity("1.5", "kg")).toEqual({ status: "ok", value: 1_500 });
    expect(parseQuantity("1.25", "sc")).toEqual({ status: "ok", value: 75_000 });
  });

  it("refuses what is not a number", () => {
    for (const text of ["abc", "-5", "1e3", "1,2,3", "12 kg"]) {
      expect(parseQuantity(text, "kg"), text).toEqual({ status: "invalid" });
    }
  });

  it("counts the decimals of each unit", () => {
    expect(parseQuantity("1,2345", "kg")).toEqual({ status: "too-many-decimals" });
    expect(parseQuantity("1,234", "sc")).toEqual({ status: "too-many-decimals" });
    expect(parseQuantity("1,5", "un")).toEqual({ status: "too-many-decimals" });
  });

  it("keeps the integer exact for every unit, and calls too large what would not stay exact", () => {
    for (const unit of ["kg", "L", "un"] as const) {
      const result = parseQuantity("999999999999", unit);
      expect(result.status, unit).toBe("ok");
      if (result.status === "ok") {
        expect(Number.isSafeInteger(result.value), `${unit}: ${result.value}`).toBe(true);
      }
    }
    expect(parseQuantity("99999999999", "sc")).toEqual({ status: "ok", value: 5_999_999_999_940_000 });
    expect(parseQuantity("999999999999", "sc")).toEqual({ status: "too-large" });
    expect(parseQuantity("99999999999999", "kg")).toEqual({ status: "too-large" });
  });

  it("reads 0.500 as half a kilo, not as 500 kilos", () => {
    expect(parseQuantity("0.500", "kg")).toEqual({ status: "ok", value: 500 });
  });

  it("refuses a number with dots in the wrong places instead of guessing", () => {
    expect(parseQuantity("12.5.5", "kg").status).not.toBe("ok");
    expect(parseQuantity("1..2", "kg").status).not.toBe("ok");
  });
});

describe("quantityInputText", () => {
  it("writes the stored grams back in the unit the field shows", () => {
    expect(quantityInputText(12_500_000, "kg")).toBe("12500");
    expect(quantityInputText(12_500_500, "kg")).toBe("12500,5");
    expect(quantityInputText(12_000_000, "sc")).toBe("200,00");
    expect(quantityInputText(1_000_000, "sc")).toBe("16,67");
    expect(quantityInputText(null, "kg")).toBe("");
  });

  it("round-trips what the field accepts for kg and un", () => {
    for (const text of ["0,001", "1", "12,5", "999,999", "12500,25"]) {
      const parsed = parseQuantity(text, "kg");
      expect(parsed.status).toBe("ok");
      if (parsed.status === "ok") expect(quantityInputText(parsed.value, "kg")).toBe(text);
    }
    expect(quantityInputText(40, "un")).toBe("40");
  });

  it("round-trips sacas with two decimals", () => {
    for (const text of ["0,01", "1,00", "208,33", "500,00"]) {
      const parsed = parseQuantity(text, "sc");
      expect(parsed.status).toBe("ok");
      if (parsed.status === "ok") expect(quantityInputText(parsed.value, "sc")).toBe(text);
    }
  });
});

describe("productUnitSymbol", () => {
  it("names the unit of a product as the screens show it", () => {
    expect(productUnitSymbol("kilogram")).toBe("kg");
    expect(productUnitSymbol("liter")).toBe("L");
    expect(productUnitSymbol("unit")).toBe("un");
  });

  it("has no symbol for an unknown or absent unit", () => {
    expect(productUnitSymbol("toString")).toBeNull();
    expect(productUnitSymbol("ton")).toBeNull();
    expect(productUnitSymbol(null)).toBeNull();
  });
});

describe("quantities beyond what the browser keeps exact", () => {
  const LARGEST_BIGINT = Number("9223372036854775807");

  it("never throws for a sum the API capped at the largest 64-bit integer", () => {
    for (const unit of ["kg", "L", "sc", "un"] as const) {
      expect(formatQuantity(LARGEST_BIGINT, unit)).toBe(TOO_LARGE_VALUE_TEXT);
      expect(formatQuantity(-LARGEST_BIGINT, unit)).toBe(TOO_LARGE_VALUE_TEXT);
    }
    expect(formatQuantity(LARGEST_BIGINT, "sc", { base: "kg" })).toBe(TOO_LARGE_VALUE_TEXT);
  });

  it("refuses kilograms whose grams the browser can not keep exact", () => {
    const kilograms = Math.floor(Number.MAX_SAFE_INTEGER / 1_000) + 1;
    expect(isQuantityTooLarge(kilograms, { base: "kg" })).toBe(true);
    expect(isQuantityTooLarge(kilograms)).toBe(false);
    expect(formatQuantity(kilograms, "kg", { base: "kg" })).toBe(TOO_LARGE_VALUE_TEXT);
    expect(formatQuantity(kilograms - 1, "kg", { base: "kg" })).toBe(`9.007.199.254.740${NBSP}kg`);
  });

  it("still formats the largest safe integer", () => {
    expect(formatQuantity(Number.MAX_SAFE_INTEGER, "un")).toBe(`9.007.199.254.740.991${NBSP}un`);
    expect(formatQuantity(Number.MAX_SAFE_INTEGER, "kg")).toBe(`9.007.199.254.740,991${NBSP}kg`);
  });

  it("keeps refusing what is not whole and a unit the base does not allow", () => {
    expect(() => formatQuantity(Number.NaN, "kg")).toThrow(TypeError);
    expect(() => formatQuantity(LARGEST_BIGINT, "L", { base: "kg" })).toThrow(RangeError);
  });
});

describe("costPerUnit", () => {
  it("divides the total by the quantity in the product's unit, half up", () => {
    expect(costPerUnit(1_830_000, 3_000_000, "liter")).toBe(610);
    expect(costPerUnit(1_000, 3_000, "kilogram")).toBe(333);
    expect(costPerUnit(500, 3, "unit")).toBe(167);
    expect(costPerUnit(0, 1_000, "liter")).toBe(0);
  });

  it("has nothing to show without a positive quantity or a cost", () => {
    expect(costPerUnit(null, 1_000, "liter")).toBeNull();
    expect(costPerUnit(100, null, "liter")).toBeNull();
    expect(costPerUnit(100, 0, "liter")).toBeNull();
    expect(costPerUnit(-1, 1_000, "liter")).toBeNull();
    expect(costPerUnit(1.5, 1_000, "liter")).toBeNull();
  });

  it("stays exact for large numbers", () => {
    expect(costPerUnit(900_719_925_474_099, 1_000, "kilogram")).toBe(900_719_925_474_099);
  });
});

describe("withholdingAmount", () => {
  it("rounds each tax half up to the cent, as the backend does", () => {
    expect(withholdingAmount(2_196_000, "1.63")).toBe(35_795);
    expect(withholdingAmount(3_000_000, "1.50")).toBe(45_000);
    expect(withholdingAmount(3_000_000, "0.20")).toBe(6_000);
    expect(withholdingAmount(50, "1.00")).toBe(1);
    expect(withholdingAmount(49, "1.00")).toBe(0);
  });

  it("takes the rate as the API writes it, with or without the cents", () => {
    expect(withholdingAmount(10_000, "1.5")).toBe(150);
    expect(withholdingAmount(10_000, "100")).toBe(10_000);
  });

  it("stays exact on a gross the size of a whole harvest", () => {
    expect(withholdingAmount(9_007_199_254_740_991, "1.63")).toBe(146_817_347_852_278);
  });

  it("has no amount without a gross or a rate it can read", () => {
    expect(withholdingAmount(null, "1.63")).toBeNull();
    expect(withholdingAmount(-1, "1.63")).toBeNull();
    expect(withholdingAmount(10_000, "1.633")).toBeNull();
    expect(withholdingAmount(10_000, "abc")).toBeNull();
    expect(withholdingAmount(10_000, null)).toBeNull();
  });
});

describe("withholdingTotals", () => {
  it("works each tax out on the gross, never on another tax, and nets the rest", () => {
    expect(withholdingTotals(3_000_000, ["1.50", "0.20"])).toEqual({
      amounts: [45_000, 6_000],
      withheld: 51_000,
      net: 2_949_000,
    });
    expect(withholdingTotals(2_196_000, ["1.63"])).toEqual({
      amounts: [35_795],
      withheld: 35_795,
      net: 2_160_205,
    });
  });

  it("keeps the gross with no tax, and has nothing without a gross", () => {
    expect(withholdingTotals(2_196_000, [])).toEqual({ amounts: [], withheld: 0, net: 2_196_000 });
    expect(withholdingTotals(null, ["1.63"])).toBeNull();
  });
});
