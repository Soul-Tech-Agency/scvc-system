import { describe, expect, it } from "vitest";

import type { Comparator, Formula, MetricLeaf } from "../../api/types";
import { BALANCE, IDS, PAYABLE, RECEIVABLE } from "../../test/dashboard-factories";
import { depthOf, leavesOf } from "../leaves";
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
const n = (value: string): Formula => ({ const: value });
const op = (name: Operation, ...args: Formula[]): Formula => ({ op: name, args });
const textOf = (formula: Formula) => formulaPlainText(printFormula(formula), ({ metric }) => metricName(metric));

const COMPARATORS: readonly Comparator[] = ["eq", "ne", "lt", "le", "gt", "ge"];
const CONSTANTS = ["-1", "0", "2", "0.10", "-3.5", "1000", "-1.0", "007", "-0", "1234567890123.123456"];

function randomTrees(seed: number, count: number): Formula[] {
  let state = seed;
  const below = (limit: number) => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return Math.floor((state / 2 ** 32) * limit);
  };
  let isFilled = false;
  const pick = <T,>(items: readonly T[]): T => items[below(items.length)];
  const split = (leaves: number, parts: number, depth: number): Formula[] => {
    const sizes = Array<number>(parts).fill(1);
    for (let left = leaves - parts; left > 0; left -= 1) sizes[below(parts)] += 1;
    return sizes.map((size) => tree(size, depth));
  };
  const tree = (leaves: number, depth: number): Formula => {
    if (depth > leaves && (below(3) === 0 || (isFilled && leaves === 1))) return { fn: "abs", args: [tree(leaves, depth - 1)] };
    if (leaves === 1) return below(3) > 0 ? pick(FIGURES) : n(pick(CONSTANTS));
    const inside = depth - 1;
    const kind = below(leaves >= 4 ? 7 : 6);
    if (kind === 0) return op("mul", n("-1"), tree(leaves - 1, inside));
    if (kind === 1) return { fn: "round", args: [tree(leaves - 1, inside), n(String(below(7)))] };
    if (kind === 2) return { fn: "if_error", args: split(leaves, 2, inside) };
    if (kind === 3) return { fn: pick(["sum", "avg", "min", "max"]), args: split(leaves, 2 + below(leaves - 1), inside) };
    if (kind === 6) {
      const sides = 2 + below(leaves - 3);
      const condition = { cmp: pick(COMPARATORS), args: split(sides, 2, inside - 1) };
      return { fn: "if", args: [condition, ...split(leaves - sides, 2, inside)] };
    }
    const name = pick(["add", "sub", "mul", "div"] as const);
    const parts = name === "add" || name === "mul" ? 2 + below(Math.min(leaves, 8) - 1) : 2;
    return op(name, ...split(leaves, parts, inside));
  };
  return Array.from({ length: count }, () => {
    const leaves = 1 + below(12);
    isFilled = below(2) === 0;
    return tree(leaves, pick([leaves, leaves + 1, MAX_DEPTH]));
  });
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
    ["=-(5)", op("mul", n("-1"), n("5"))],
    ["=--5", op("mul", n("-1"), n("-5"))],
    ["=SOMA([Saldo das contas];2)/2", op("div", { fn: "sum", args: [BALANCE, n("2")] }, n("2"))],
    [
      "=SE([Estoque]>1000;MÉDIA(1;2);-MÍNIMO(1;2))",
      {
        fn: "if",
        args: [
          { cmp: "gt", args: [STOCK, n("1000")] },
          { fn: "avg", args: [n("1"), n("2")] },
          op("mul", n("-1"), { fn: "min", args: [n("1"), n("2")] }),
        ],
      },
    ],
    ["=SEERRO(ARRED(MÁXIMO(1;2);2);ABS(1-2))", {
      fn: "if_error",
      args: [
        { fn: "round", args: [{ fn: "max", args: [n("1"), n("2")] }, n("2")] },
        { fn: "abs", args: [op("sub", n("1"), n("2"))] },
      ],
    }],
    ["=2*-5", op("mul", n("2"), n("-5"))],
  ])("writes %s", (text, formula) => {
    expect(textOf(formula)).toBe(text);
  });

  it("keeps the ids of a figure without a name", () => {
    const pieces = printFormula(op("mul", STOCK, n("2")));
    expect(pieces).toEqual(["=", STOCK, "*2"]);
    expect(formulaPlainText(pieces, () => null)).toBe("=[inventory.stock]*2");
  });

  it("reads every tree back as it was, up to 12 numbers and 24 levels", () => {
    const trees = randomTrees(20261225, 5000);
    for (const tree of trees) {
      const pieces = printFormula(tree);
      expect(parseFormula(pieces), JSON.stringify(pieces)).toEqual({ ok: true, formula: tree });
    }
    expect(Math.max(...trees.map((tree) => leavesOf(tree).length))).toBe(12);
    expect(Math.max(...trees.map(depthOf))).toBe(MAX_DEPTH);
  });
});
