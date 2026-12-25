import { describe, expect, it } from "vitest";

import type { Formula, MetricLeaf } from "../../api/types";
import { BALANCE, IDS, PAYABLE, RECEIVABLE } from "../../test/dashboard-factories";
import { leavesOf, metricLeavesOf } from "../leaves";
import { metricName } from "../metrics";
import type { Operation } from "../rows";
import { MAX_DEPTH, parseFormula } from "./parse";
import { formulaPlainText, printFormula } from "./print";

const STOCK: MetricLeaf = {
  metric: "inventory.stock",
  params: { product_id: IDS.gone, owner: "company", harvest: "current", season: "none" },
};
const PRICE: MetricLeaf = { metric: "finance.board_price", params: { product_id: IDS.soy } };
const COUNT: MetricLeaf = { metric: "inventory.negative_count" };
const FIGURES = [BALANCE, RECEIVABLE, PAYABLE, STOCK, STOCK, PRICE, PRICE, COUNT] as MetricLeaf[];
const VALUES: Record<string, [bigint, string]> = {
  "finance.account_balance": [BigInt(100_000), "brl"],
  "finance.receivable_open": [BigInt(60_000), "brl"],
  "finance.payable_open": [BigInt(83_000), "brl"],
  "inventory.stock": [BigInt(700), "sc"],
  "inventory.negative_count": [BigInt(3), "count"],
  "finance.board_price": [BigInt(131), "brl/sc"],
};

const n = (value: string): Formula => ({ const: value });
const op = (name: Operation, ...args: Formula[]): Formula => ({ op: name, args });
const textOf = (formula: Formula) => formulaPlainText(printFormula(formula), ({ metric }) => metricName(metric));

type Amount = { top: bigint; bottom: bigint };
type Result = Amount & { unit: string; mixed: string[] };

const UNITLESS = ["", "count"];

function unitOf(name: Operation, units: string[]): string | null {
  const [first, second] = units;
  if (name === "add" || name === "sub") {
    if (units.every((unit) => unit === first)) return first;
    return units.every((unit) => UNITLESS.includes(unit)) ? "" : null;
  }
  if (name === "mul") {
    const measured = units.filter((unit) => !UNITLESS.includes(unit));
    if (measured.length === 0) return units.includes("count") ? "count" : "";
    if (measured.length === 1) return measured[0];
    return measured.length === 2 && [...measured].sort().join() === "brl/sc,sc" ? "brl" : null;
  }
  if (first === second) return "";
  if (UNITLESS.includes(second)) return first;
  return first === "brl" && second === "sc" ? "brl/sc" : null;
}

function amountOf(name: Operation, a: Amount, b: Amount): Amount {
  const [top, bottom] = {
    add: [a.top * b.bottom + b.top * a.bottom, a.bottom * b.bottom],
    sub: [a.top * b.bottom - b.top * a.bottom, a.bottom * b.bottom],
    mul: [a.top * b.top, a.bottom * b.bottom],
    div: [a.top * b.bottom, a.bottom * b.top],
  }[name];
  if (bottom === BigInt(0)) throw new RangeError("division by zero");
  return { top, bottom };
}

function resultOf(formula: Formula): Result {
  if ("metric" in formula) {
    const [top, unit] = VALUES[formula.metric];
    return { top, bottom: BigInt(1), unit, mixed: [] };
  }
  if ("const" in formula) {
    const [whole, fraction = ""] = formula.const.split(".");
    return { top: BigInt(whole + fraction), bottom: BigInt(10) ** BigInt(fraction.length), unit: "", mixed: [] };
  }
  const args = formula.args.map(resultOf);
  const units = args.map(({ unit }) => unit);
  const unit = unitOf(formula.op, units);
  const amount = args.map(({ top, bottom }) => ({ top, bottom })).reduce((a, b) => amountOf(formula.op, a, b));
  const mixed = [...new Set([...args.flatMap((arg) => arg.mixed), ...(unit === null ? units : [])])];
  return { ...amount, unit: unit ?? "", mixed };
}

function valueOf(formula: Formula) {
  try {
    const { top, bottom, unit, mixed } = resultOf(formula);
    let [a, b] = [top, bottom];
    while (b !== BigInt(0)) [a, b] = [b, a % b];
    return { top: top / a, bottom: bottom / a, unit, mixed };
  } catch (error) {
    if (error instanceof RangeError) return "division by zero";
    throw error;
  }
}

function depthOf(formula: Formula): number {
  return "op" in formula ? 1 + Math.max(...formula.args.map(depthOf)) : 1;
}

function randomTrees(seed: number, count: number): Formula[] {
  let state = seed;
  const below = (limit: number) => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return Math.floor((state / 2 ** 32) * limit);
  };
  const pick = <T,>(items: readonly T[]): T => items[below(items.length)];
  const tree = (leaves: number): Formula => {
    if (leaves === 1) return below(3) > 0 ? pick(FIGURES) : n(pick(["-1", "0", "2", "0.10", "-3.5", "1000", "-1.0"]));
    if (below(5) === 0) return op("mul", n("-1"), tree(leaves - 1));
    const name = pick(["add", "sub", "mul", "div"] as const);
    const parts = name === "add" || name === "mul" ? 2 + below(Math.min(leaves, 8) - 1) : 2;
    const sizes = Array<number>(parts).fill(1);
    for (let left = leaves - parts; left > 0; left -= 1) sizes[below(parts)] += 1;
    return op(name, ...sizes.map(tree));
  };
  return Array.from({ length: count }, () => tree(1 + below(12)));
}

describe("printFormula", () => {
  it.each<[string, Formula]>([
    ["=[Saldo das contas]", BALANCE],
    ["=[Saldo das contas]+[A receber em aberto]-[A pagar em aberto]", op("sub", op("add", BALANCE, RECEIVABLE), PAYABLE)],
    ["=[Saldo das contas]/([Estoque]*2)", op("div", BALANCE, op("mul", STOCK, n("2")))],
    ["=[Saldo das contas]/[Estoque]*2", op("mul", op("div", BALANCE, STOCK), n("2"))],
    ["=(2+3)*4", op("mul", op("add", n("2"), n("3")), n("4"))],
    ["=2+3*4", op("add", n("2"), op("mul", n("3"), n("4")))],
    ["=2-(3-4)", op("sub", n("2"), op("sub", n("3"), n("4")))],
    ["=1+2+3", op("add", n("1"), n("2"), n("3"))],
    ["=(1+2)+3", op("add", op("add", n("1"), n("2")), n("3"))],
    ["=([Estoque]*[Estoque])*[Preço da lousa em vigor]", op("mul", op("mul", STOCK, STOCK), PRICE)],
    ["=1+1+1+1+1+1+1+1+2", op("add", op("add", ...Array<Formula>(8).fill(n("1"))), n("2"))],
    ["=-[Estoque]*2", op("mul", op("mul", n("-1"), STOCK), n("2"))],
    ["=[A receber em aberto]*0,10", op("mul", RECEIVABLE, n("0.10"))],
    ["=1234567,5", n("1234567.5")],
    ["=-[Saldo das contas]", op("mul", n("-1"), BALANCE)],
    ["=-(2+3)", op("mul", n("-1"), op("add", n("2"), n("3")))],
    ["=2*-5", op("mul", n("2"), n("-5"))],
  ])("writes %s", (text, formula) => {
    expect(textOf(formula)).toBe(text);
  });

  it("keeps the ids of a figure without a name", () => {
    const pieces = printFormula(op("mul", STOCK, n("2")));
    expect(pieces).toEqual(["=", STOCK, "*2"]);
    expect(formulaPlainText(pieces, () => null)).toBe("=[inventory.stock]*2");
  });

  it("reads back every tree with the same value, unit, warning and figures", () => {
    for (const tree of randomTrees(20261225, 3000)) {
      const text = JSON.stringify(printFormula(tree));
      const parsed = parseFormula(printFormula(tree));
      if (!parsed.ok) throw new Error(`${text}: ${parsed.error.message}`);
      expect(valueOf(parsed.formula), text).toEqual(valueOf(tree));
      expect(metricLeavesOf(parsed.formula), text).toEqual(metricLeavesOf(tree));
      expect(leavesOf(parsed.formula).length, text).toBeLessThanOrEqual(12);
      expect(depthOf(parsed.formula), text).toBeLessThanOrEqual(MAX_DEPTH);
      expect(printFormula(parsed.formula), text).toEqual(printFormula(tree));
    }
  });
});
