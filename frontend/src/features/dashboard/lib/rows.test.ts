import { describe, expect, it } from "vitest";

import type { PlainFormula } from "../api/types";
import { aCatalog, BALANCE, IDS, PAYABLE, RECEIVABLE } from "../test/dashboard-factories";
import { readFormula, readRows } from "./readout";
import {
  addTerm,
  changeMetric,
  changeProduct,
  firstRows,
  formulaToRows,
  groupLevels,
  moveRow,
  removeRow,
  rowsToFormula,
  updateRow,
  type MeasureTerm,
  type Operation,
  type Row,
  type Term,
} from "./rows";

const catalog = aCatalog();

const stock = (params: object): PlainFormula => ({ metric: "inventory.stock", params }) as PlainFormula;
const fixed = (value: string): PlainFormula => ({ const: value });

function row(op: Operation, term: Term): Row {
  return { key: crypto.randomUUID(), op, term };
}

function measure(metric: string): Term {
  return { ...(firstRows()[0].term as MeasureTerm), metric };
}

const text = (value: string): Term => ({ kind: "const", text: value });

describe("rowsToFormula", () => {
  it("sends a lone measure as the leaf itself", () => {
    expect(rowsToFormula([row("add", measure("finance.account_balance"))], catalog)).toEqual(BALANCE);
  });

  it("puts what is added before what is taken away", () => {
    const rows = [
      row("add", measure("finance.account_balance")),
      row("add", measure("finance.receivable_open")),
      row("sub", measure("finance.payable_open")),
    ];
    expect(rowsToFormula(rows, catalog)).toEqual({
      op: "sub",
      args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, PAYABLE],
    });
  });

  it("multiplies and divides before it adds and subtracts", () => {
    const rows = [
      row("sub", measure("finance.account_balance")),
      row("add", measure("finance.receivable_open")),
      row("mul", text("0,10")),
      row("div", text("2")),
      row("div", text("3")),
      row("mul", text("1000")),
    ];
    expect(rowsToFormula(rows, catalog)).toEqual({
      op: "add",
      args: [
        BALANCE,
        {
          op: "div",
          args: [
            { op: "mul", args: [RECEIVABLE, fixed("0.10"), fixed("1000")] },
            { op: "mul", args: [fixed("2"), fixed("3")] },
          ],
        },
      ],
    });
  });

  it("uses a group as one factor", () => {
    const group: Term = {
      kind: "group",
      rows: [row("add", measure("finance.account_balance")), row("add", measure("finance.receivable_open"))],
    };
    expect(rowsToFormula([row("add", group), row("div", text("−2"))], catalog)).toEqual({
      op: "div",
      args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, fixed("-2")],
    });
  });

  it("sends the harvest filters only for a grain product", () => {
    const start = changeMetric(firstRows()[0].term as MeasureTerm, "inventory.stock", catalog);
    const soy = changeProduct(start, IDS.soy, catalog);
    const diesel = changeProduct(start, IDS.diesel, catalog);
    expect(rowsToFormula([row("add", soy)], catalog)).toEqual(
      stock({ product_id: IDS.soy, owner: "company", harvest: "current", unit: "sc" }),
    );
    expect(rowsToFormula([row("add", diesel)], catalog)).toEqual(
      stock({ product_id: IDS.diesel, owner: "company" }),
    );
  });

  it("sends the type only with the current harvest", () => {
    const start = changeProduct(
      changeMetric(firstRows()[0].term as MeasureTerm, "inventory.stock", catalog),
      IDS.soy,
      catalog,
    );
    const typed: Term = { ...start, filters: { ...start.filters, season: "none" } };
    const old: Term = { ...start, filters: { ...start.filters, season: "first", harvest: IDS.soyPast } };
    expect(rowsToFormula([row("add", typed)], catalog)).toMatchObject({
      params: { harvest: "current", season: "none" },
    });
    expect(rowsToFormula([row("add", old)], catalog)).toEqual(
      stock({ product_id: IDS.soy, owner: "company", harvest: IDS.soyPast, unit: "sc" }),
    );
  });
});

describe("formulaToRows", () => {
  const typedStock = stock({
    product_id: IDS.soy,
    harvest: "current",
    season: "first",
    owner: "third_parties",
    unit: "kg",
  });
  const formulas: [string, PlainFormula][] = [
    ["a measure", BALANCE],
    ["a measure with a date", { metric: "finance.payable_open", params: { due_until: "2026-12-31" } }],
    ["a measure of a grain", typedStock],
    ["a measure of a product without harvest", stock({ product_id: IDS.diesel, owner: "company" })],
    ["a measure of a product that is gone", stock({ product_id: IDS.gone, owner: "company" })],
    ["a sum minus a sum", { op: "sub", args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, { op: "add", args: [PAYABLE, typedStock] }] }],
    ["a product over a product", { op: "div", args: [{ op: "mul", args: [BALANCE, fixed("0.1")] }, { op: "mul", args: [fixed("2"), typedStock] }] }],
    ["a sum over a number", { op: "div", args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, fixed("3")] }],
    ["a subtraction of a subtraction", { op: "sub", args: [BALANCE, { op: "sub", args: [RECEIVABLE, PAYABLE] }] }],
    ["a subtraction taken from", { op: "sub", args: [{ op: "sub", args: [BALANCE, RECEIVABLE] }, PAYABLE] }],
    ["a division inside a division", { op: "div", args: [{ op: "div", args: [BALANCE, RECEIVABLE] }, { op: "div", args: [PAYABLE, fixed("1234567.5")] }] }],
    ["a sum inside a product", { op: "mul", args: [{ op: "add", args: [BALANCE, fixed("-1.5")] }, { op: "sub", args: [BALANCE, PAYABLE] }] }],
  ];

  it.each(formulas)("gives back the same tree for %s", (_name, formula) => {
    expect(rowsToFormula(formulaToRows(formula), catalog)).toEqual(formula);
  });
});

describe("editing the rows", () => {
  const rowsOf = (...formulas: PlainFormula[]) => formulaToRows({ op: "add", args: formulas });

  it("asks for the type of harvest when a second number arrives", () => {
    const alone = firstRows();
    expect((alone[0].term as MeasureTerm).filters.season).toBe("all");
    const { rows, added, focus } = addTerm(alone, null, "metric");
    expect(rows).toHaveLength(2);
    expect(rows[1].key).toBe(added);
    expect(focus).toBe(added);
    expect((rows[0].term as MeasureTerm).filters.season).toBeNull();
    const back = removeRow(rows, null, added);
    expect((back[0].term as MeasureTerm).filters.season).toBeNull();
  });

  it("adds inside the group it was asked to", () => {
    const outer = addTerm(firstRows(), null, "group");
    const inner = addTerm(outer.rows, outer.added, "const");
    expect(groupLevels(inner.rows)).toBe(1);
    expect(inner.rows[1].term).toMatchObject({ kind: "group", rows: [{ key: outer.focus }, { key: inner.added }] });
  });

  it("moves and changes a row by its key", () => {
    const rows = rowsOf(BALANCE, RECEIVABLE, PAYABLE);
    expect(moveRow(rows, null, 2, 0).map((item) => item.key)).toEqual([rows[2].key, rows[0].key, rows[1].key]);
    expect(updateRow(rows, rows[1].key, (item) => ({ ...item, op: "div" }))[1].op).toBe("div");
  });

  it("forgets the operation of the row that becomes the first", () => {
    const rows = formulaToRows({ op: "sub", args: [BALANCE, RECEIVABLE] });
    const up = moveRow(rows, null, 1, 0);
    expect(up.map((item) => item.op)).toEqual(["add", "add"]);
    const alone = removeRow(rows, null, rows[0].key);
    const { rows: again, added } = addTerm(alone, null, "metric");
    expect(moveRow(again, null, 1, 0).map((item) => [item.key, item.op])).toEqual([
      [added, "add"],
      [rows[1].key, "add"],
    ]);
  });

  it("never leaves the card without a number, and lets a group become empty", () => {
    const alone = firstRows();
    const [fresh] = removeRow(alone, null, alone[0].key);
    expect(fresh.key).not.toBe(alone[0].key);
    const { rows, added, focus } = addTerm(alone, null, "group");
    expect(removeRow(rows, added, focus)[1].term).toEqual({ kind: "group", rows: [] });
  });

  it("keeps the product and the harvest when the new measure has them", () => {
    const start = formulaToRows(stock({ product_id: IDS.soy, harvest: IDS.soyPast, owner: "third_parties", unit: "t" }));
    const next = changeMetric(start[0].term as MeasureTerm, "finance.contracts_to_deliver", catalog);
    expect(next.filters).toMatchObject({ productId: IDS.soy, harvest: IDS.soyPast, owner: "company", unit: "sc" });
    const diesel = formulaToRows(stock({ product_id: IDS.diesel }));
    expect(
      changeMetric(diesel[0].term as MeasureTerm, "finance.contracts_to_deliver", catalog).filters.productId,
    ).toBeNull();
  });

  it("goes back to the current harvest when the crop changes", () => {
    const start = formulaToRows(stock({ product_id: IDS.soy, harvest: IDS.soyPast }));
    expect(changeProduct(start[0].term as MeasureTerm, IDS.corn, catalog).filters.harvest).toBe("current");
  });
});

describe("the readout", () => {
  it("shows the parentheses that the order of the account implies", () => {
    const formula: PlainFormula = { op: "add", args: [BALANCE, { op: "mul", args: [RECEIVABLE, fixed("0.10")] }] };
    expect(readFormula(formula, catalog)).toBe("Saldo das contas + (A receber em aberto × 0,10)");
  });

  it("shows the groups, the signs and what is still missing", () => {
    const formula: PlainFormula = { op: "div", args: [{ op: "sub", args: [BALANCE, PAYABLE] }, fixed("-1234.5")] };
    expect(readFormula(formula)).toBe("(Saldo das contas − A pagar em aberto) ÷ −1.234,5");
    expect(readRows(addTerm(formulaToRows(BALANCE), null, "metric").rows)).toBe("Saldo das contas + …");
  });
});
