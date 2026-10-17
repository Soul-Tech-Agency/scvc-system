import { describe, expect, it } from "vitest";

import { canonicalDecimal, decimalInputText, formatDecimalString, parseDecimalText } from "./number-text";

describe("decimal strings built without floats", () => {
  it("reads a typed decimal with a comma or a pasted dot, within the places", () => {
    expect(parseDecimalText("2,5", 3)).toEqual({ status: "ok", value: "2.5" });
    expect(parseDecimalText("2.5", 3)).toEqual({ status: "ok", value: "2.5" });
    expect(parseDecimalText("1.000", 3)).toEqual({ status: "ok", value: "1000" });
    expect(parseDecimalText("007,250", 3)).toEqual({ status: "ok", value: "7.25" });
    expect(parseDecimalText("2,5555", 3)).toEqual({ status: "too-many-decimals" });
    expect(parseDecimalText(" ", 3)).toEqual({ status: "empty" });
    expect(parseDecimalText("2,5,5", 3)).toEqual({ status: "invalid" });
    expect(parseDecimalText("-2", 3)).toEqual({ status: "invalid" });
  });

  it("accepts a leading minus only where it is allowed", () => {
    expect(parseDecimalText("-2,5", 1, { allowNegative: true })).toEqual({ status: "ok", value: "-2.5" });
    expect(parseDecimalText("-0", 1, { allowNegative: true })).toEqual({ status: "ok", value: "0" });
  });

  it("writes the canonical string and the typed text back", () => {
    expect(canonicalDecimal("", "50")).toBe("0.5");
    expect(decimalInputText("18.5")).toBe("18,5");
    expect(decimalInputText(null)).toBe("");
  });

  it("formats a decimal string exactly, with the thousands dot", () => {
    expect(formatDecimalString("1234567.125")).toBe("1.234.567,125");
    expect(formatDecimalString("13.5", { minDecimals: 1, maxDecimals: 1 })).toBe("13,5");
    expect(formatDecimalString("85", { minDecimals: 1, maxDecimals: 1 })).toBe("85,0");
    expect(formatDecimalString("-2.5")).toBe("−2,5");
    expect(formatDecimalString("9007199254740993.5")).toBe("9.007.199.254.740.993,5");
  });
});
