import { describe, expect, it } from "vitest";

import {
  areaSchema,
  decimalQuantitySchema,
  decimalSchema,
  monthSchema,
  optionalMonthSchema,
} from "./form-schemas";

function issues(result: { success: boolean; error?: { issues: { message: string; path: PropertyKey[] }[] } }) {
  return result.error?.issues.map((issue) => [issue.path.join("."), issue.message]) ?? [];
}

describe("the schemas of the new inputs", () => {
  it("asks for a month as yyyy-MM", () => {
    expect(monthSchema().parse("2026-09")).toBe("2026-09");
    expect(issues(monthSchema().safeParse(""))).toEqual([["", "Informe o mês."]]);
    expect(issues(monthSchema().safeParse("13/2026"))).toEqual([["", "Mês inválido. Use mm/aaaa."]]);
    expect(optionalMonthSchema().parse("")).toBeNull();
  });

  it("asks for an area above zero in square meters", () => {
    expect(areaSchema().parse(2_420_000)).toBe(2_420_000);
    expect(issues(areaSchema().safeParse(null))).toEqual([["", "Informe a área."]]);
    expect(issues(areaSchema().safeParse(0))).toEqual([["", "A área deve ser maior que zero."]]);
    expect(issues(areaSchema({ requiredMessage: "Informe a área do talhão." }).safeParse(null))).toEqual([
      ["", "Informe a área do talhão."],
    ]);
    expect(issues(areaSchema().safeParse({ invalid: "Use até 2 casas decimais em alqueires." }))).toEqual([
      ["", "Use até 2 casas decimais em alqueires."],
    ]);
  });

  it("passes a decimal string through and reports its field's message", () => {
    expect(decimalSchema({ requiredMessage: "Informe o peso." }).parse("857.5")).toBe("857.5");
    expect(issues(decimalSchema({ requiredMessage: "Informe o peso." }).safeParse(null))).toEqual([
      ["", "Informe o peso."],
    ]);
  });

  it("asks for a quantity above zero and a unit in the decimal mode", () => {
    expect(decimalQuantitySchema().parse({ quantity: "2.5", unit: "bag" })).toEqual({
      quantity: "2.5",
      unit: "bag",
    });
    expect(issues(decimalQuantitySchema().safeParse({ quantity: "0", unit: "bag" }))).toEqual([
      ["quantity", "Informe uma quantidade maior que zero."],
    ]);
    expect(issues(decimalQuantitySchema().safeParse({ quantity: "2", unit: null }))).toEqual([
      ["unit", "Escolha a unidade."],
    ]);
    expect(
      issues(decimalQuantitySchema().safeParse({ quantity: { invalid: "Use no máximo 3 casas decimais." }, unit: null })),
    ).toEqual([["quantity", "Use no máximo 3 casas decimais."]]);
  });
});
