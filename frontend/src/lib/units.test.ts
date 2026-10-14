import { describe, expect, it } from "vitest";

import { formatQuantity, gramsToSacaHundredths } from "./units";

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
