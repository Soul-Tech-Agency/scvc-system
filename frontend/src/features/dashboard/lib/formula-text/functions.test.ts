import { describe, expect, it } from "vitest";

import type { Formula } from "../../api/types";
import { BALANCE } from "../../test/dashboard-factories";
import { isPlainFormula, metricLeavesOf } from "../leaves";
import { readFormula } from "../readout";
import { callAt, spokenArgument } from "./functions";

describe("callAt", () => {
  it.each<[string, number, string, number]>([
    ["=SOMA(", 6, "SOMA", 0],
    ["=soma(1;2", 9, "SOMA", 1],
    ["=SOMA(1;2;3;4;", 14, "SOMA", 4],
    ["=SE(5>3;1;0)", 9, "SE", 1],
    ["=SE(5>3;ABS(2);0)", 12, "ABS", 0],
    ["=SE(5>3;ABS(2);0)", 15, "SE", 2],
    ["=SOMA(1;(2+3", 12, "SOMA", 1],
  ])("finds the function and the argument in %s at %i", (text, cursor, name, argument) => {
    const call = callAt(text, cursor);
    expect([call?.info.name, call?.argument]).toEqual([name, argument]);
  });

  it.each([["=SOMA(1;2)", 10], ["=SOMA(1;2)", 5], ["=(1+2", 5], ["=SOMAR(1", 8]])("finds none in %s at %i", (text, cursor) => {
    expect(callAt(text, cursor)).toBeNull();
  });
});

describe("spokenArgument", () => {
  it.each([
    ["=SOMA(", "SOMA: número 1"],
    ["=SOMA(1;2;3;", "SOMA: número 4"],
    ["=ARRED(1;", "ARRED: casas decimais, de 0 a 6"],
    ["=ABS(1;2", "ABS: número"],
  ])("says where the cursor is in %s", (text, spoken) => {
    const call = callAt(text, text.length);
    expect(call && spokenArgument(call)).toBe(spoken);
  });
});

describe("a formula with functions", () => {
  const formula: Formula = {
    fn: "if",
    args: [{ cmp: "gt", args: [BALANCE, { const: "1" }] }, { op: "add", args: [BALANCE, { const: "2" }] }, { const: "0" }],
  };

  it("gives the figures of the condition and of both sides", () => {
    expect(metricLeavesOf(formula)).toEqual([BALANCE, BALANCE]);
    expect(isPlainFormula(formula)).toBe(false);
    expect(isPlainFormula({ op: "add", args: [BALANCE, formula] })).toBe(false);
    expect(isPlainFormula({ op: "add", args: [BALANCE, { const: "1" }] })).toBe(true);
  });

  it("is read on the card as it is written in the bar", () => {
    expect(readFormula(formula)).toBe("=SE([Saldo das contas]>1;[Saldo das contas]+2;0)");
  });
});
