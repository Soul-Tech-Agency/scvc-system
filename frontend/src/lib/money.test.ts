import { describe, expect, it } from "vitest";

import { centsFromDigits, formatMoneyInput, parseMoneyText } from "./money";

describe("centsFromDigits", () => {
  it("fills from the right", () => {
    expect(centsFromDigits("1")).toBe(1);
    expect(centsFromDigits("12345")).toBe(12_345);
    expect(centsFromDigits("000123")).toBe(123);
    expect(centsFromDigits("0")).toBe(0);
  });

  it("is empty without digits", () => {
    expect(centsFromDigits("")).toBe(null);
    expect(centsFromDigits(",")).toBe(null);
  });

  it("keeps every digit up to the largest integer the browser holds exactly", () => {
    expect(centsFromDigits("9007199254740991")).toBe(Number.MAX_SAFE_INTEGER);
  });

  it("refuses a number the browser can not keep exactly", () => {
    expect(centsFromDigits("9007199254740992")).toBe(null);
    expect(centsFromDigits("1234567890123456789")).toBe(null);
  });
});

describe("formatMoneyInput", () => {
  it("writes reais with a decimal comma and grouping", () => {
    expect(formatMoneyInput(12_345)).toBe("123,45");
    expect(formatMoneyInput(123_456)).toBe("1.234,56");
    expect(formatMoneyInput(0)).toBe("0,00");
    expect(formatMoneyInput(null)).toBe("");
  });
});

describe("parseMoneyText", () => {
  it.each([
    ["1.234,56", 123_456],
    ["1234,56", 123_456],
    ["1234.56", 123_456],
    ["1234.5", 123_450],
    ["1.234", 123_400],
    ["1.234.567", 123_456_700],
    ["R$ 1.234,56", 123_456],
    ["1234", 123_400],
    ["0,5", 50],
  ])("reads %s as %i cents", (text, cents) => {
    expect(parseMoneyText(text)).toBe(cents);
  });

  it("refuses text that is not money", () => {
    expect(parseMoneyText("abc")).toBe(null);
    expect(parseMoneyText("1,234,56")).toBe(null);
    expect(parseMoneyText("1,234")).toBe(null);
    expect(parseMoneyText("")).toBe(null);
  });
});

describe("parseMoneyText, what a person pastes", () => {
  it.each([
    ["0", 0],
    ["0,00", 0],
    [",50", 50],
    ["R$ 0,01", 1],
    ["  12,3  ", 1_230],
    ["1.000", 100_000],
    ["9999999999999,99", 999_999_999_999_999],
  ])("reads %j as %i cents", (text, cents) => {
    expect(parseMoneyText(text)).toBe(cents);
  });

  it("refuses what is not money, a sign, or more than the field can hold", () => {
    for (const text of ["-5", "1e3", "12,345", "99999999999999,99", "1,2.3", "R$", "---"]) {
      expect(parseMoneyText(text), text).toBe(null);
    }
  });

  it("keeps cents as an exact integer for any amount it reads", () => {
    for (const text of ["0,07", "0,29", "1,15", "4,35", "8,20", "1.234.567,89", "9999999999999,99"]) {
      const cents = parseMoneyText(text);
      expect(Number.isSafeInteger(cents), text).toBe(true);
    }
    expect(parseMoneyText("0,29")).toBe(29);
    expect(parseMoneyText("1,15")).toBe(115);
    expect(parseMoneyText("4,35")).toBe(435);
  });

  it("refuses dots in the wrong places instead of reading them as thousands", () => {
    expect(parseMoneyText("1.2.3")).toBe(null);
    expect(parseMoneyText("12.34.56")).toBe(null);
  });
});

describe("formatMoneyInput", () => {
  it("shows the largest amount the field accepts with its grouping", () => {
    expect(formatMoneyInput(999_999_999_999_999)).toBe("9.999.999.999.999,99");
  });

  it("round-trips what the field shows", () => {
    for (const cents of [1, 99, 100, 12_345, 123_456, 100_000_000, 999_999_999_999_999]) {
      expect(parseMoneyText(formatMoneyInput(cents))).toBe(cents);
    }
  });
});
