import { describe, expect, it } from "vitest";

import {
  formatPercent,
  isRateInRange,
  parsePercentText,
  percentInputText,
  rateFromHundredths,
  rateHundredths,
} from "./percent";

describe("parsePercentText", () => {
  it.each([
    ["1,63", 163],
    ["1.63", 163],
    ["1,63%", 163],
    [" 1,63 % ", 163],
    ["0,5", 50],
    [",5", 50],
    ["20", 2_000],
    ["20,", 2_000],
    ["100", 10_000],
    ["0", 0],
  ])("reads %s as %i hundredths of a percent", (text, hundredths) => {
    expect(parsePercentText(text)).toEqual({ status: "ok", hundredths });
  });

  it("refuses a third decimal place instead of cutting it", () => {
    expect(parsePercentText("1,633")).toEqual({ status: "too-many-decimals" });
    expect(parsePercentText("1.000")).toEqual({ status: "too-many-decimals" });
  });

  it("tells empty from what is not a percent", () => {
    expect(parsePercentText("")).toEqual({ status: "empty" });
    expect(parsePercentText(" % ")).toEqual({ status: "empty" });
    expect(parsePercentText(",")).toEqual({ status: "invalid" });
    expect(parsePercentText("-1")).toEqual({ status: "invalid" });
    expect(parsePercentText("1,2,3")).toEqual({ status: "invalid" });
    expect(parsePercentText("abc")).toEqual({ status: "invalid" });
    expect(parsePercentText("99999999999999999")).toEqual({ status: "invalid" });
  });
});

describe("the rate as the API writes it", () => {
  it("reads and writes the decimal string with a dot", () => {
    expect(rateHundredths("1.63")).toBe(163);
    expect(rateHundredths("0.5")).toBe(50);
    expect(rateHundredths(null)).toBeNull();
    expect(rateFromHundredths(163)).toBe("1.63");
    expect(rateFromHundredths(50)).toBe("0.50");
    expect(rateFromHundredths(10_000)).toBe("100.00");
  });

  it("keeps a rate above 0 and up to 100", () => {
    expect(isRateInRange(1)).toBe(true);
    expect(isRateInRange(10_000)).toBe(true);
    expect(isRateInRange(0)).toBe(false);
    expect(isRateInRange(10_001)).toBe(false);
  });
});

describe("formatPercent", () => {
  it("writes the rate with its comma, two places, and the sign", () => {
    expect(formatPercent("1.63")).toBe("1,63%");
    expect(formatPercent("0.5")).toBe("0,50%");
    expect(formatPercent("0.20")).toBe("0,20%");
    expect(formatPercent("100")).toBe("100,00%");
  });

  it("shows a dash without a rate", () => {
    expect(formatPercent(null)).toBe("—");
    expect(formatPercent("abc")).toBe("—");
  });
});

describe("percentInputText", () => {
  it("shows the API's rate with a comma in the input", () => {
    expect(percentInputText("1.63")).toBe("1,63");
    expect(percentInputText("0.5")).toBe("0,50");
    expect(percentInputText(null)).toBe("");
  });
});
