import { describe, expect, it } from "vitest";

import type { PlainFormula } from "../api/types";
import { aCatalog, BALANCE, IDS } from "../test/dashboard-factories";
import { addTerm, firstRows, formulaToRows, removeRow, type Row } from "./rows";
import { FOOTER, fieldPath, levelPath, validateRows, type Readable } from "./validation";

const catalog = aCatalog();
const ALL: Readable = { accounts: true, products: true, harvests: true };

const check = (rows: Row[], readable = ALL) => validateRows(rows, catalog, readable);
const messages = (rows: Row[], readable = ALL) => [...check(rows, readable).values()];
const stock = (params: object): PlainFormula => ({ metric: "inventory.stock", params }) as PlainFormula;

describe("validateRows", () => {
  it("accepts a complete measure", () => {
    expect(messages(formulaToRows(BALANCE))).toEqual([]);
    expect(messages(formulaToRows(stock({ product_id: IDS.soy, harvest: "current" })))).toEqual([]);
  });

  it("asks for the number in the words of its place", () => {
    const { rows } = addTerm(firstRows(), null, "metric");
    rows[1] = { ...rows[1], op: "mul" };
    expect(messages(rows)).toEqual([
      "Escolha o número que o card mostra.",
      "Fórmula incompleta: falta um número depois de ×.",
    ]);
  });

  it("asks for the product, and not for the optional one", () => {
    expect(messages(formulaToRows({ metric: "inventory.stock" }))).toEqual(["Escolha o produto."]);
    expect(messages(formulaToRows({ metric: "finance.receiving_capacity" }))).toEqual([]);
  });

  it("asks for the type of harvest in a formula, naming the product", () => {
    const { rows, added } = addTerm(
      formulaToRows(stock({ product_id: IDS.corn, harvest: "current" })),
      null,
      "const",
    );
    expect(check(rows).get(fieldPath(rows[0].key, "season"))).toBe("Escolha o tipo de safra para Milho.");
    expect(check(removeRow(rows, null, added)).get(fieldPath(rows[0].key, "season"))).toBe(
      "Escolha o tipo de safra para Milho.",
    );
  });

  it("points at what was removed, only when the member could see it", () => {
    const product = formulaToRows(stock({ product_id: IDS.gone, harvest: "current" }));
    const harvest = formulaToRows(stock({ product_id: IDS.soy, harvest: IDS.gone }));
    const account = formulaToRows({ metric: "finance.account_balance", params: { account_id: IDS.gone } });
    expect(messages(product)).toEqual(["Este produto não existe mais. Escolha outro."]);
    expect(messages(harvest)).toEqual(["Esta safra não existe mais. Escolha outra."]);
    expect(messages(account)).toEqual(["Esta conta não existe mais. Escolha outra."]);
    const none = { accounts: false, products: false, harvests: false };
    expect([product, harvest, account].flatMap((rows) => messages(rows, none))).toEqual([]);
  });

  it.each([
    ["", "Digite o valor fixo."],
    ["-", "Digite um número, por exemplo 0,10."],
    ["0.10", "Use vírgula para as casas decimais."],
    ["1.000", "Use vírgula para as casas decimais."],
    ["1.234,56", "Use vírgula para as casas decimais."],
    ["1,2,3", "Digite um número, por exemplo 0,10."],
    ["12345678901234", "Use até 13 dígitos antes da vírgula e até 6 depois."],
    ["1,1234567", "Use até 13 dígitos antes da vírgula e até 6 depois."],
  ])("refuses the fixed number %j", (text, message) => {
    const rows: Row[] = [{ key: "a", op: "add", term: { kind: "const", text } }];
    expect(messages(rows)).toEqual([message]);
  });

  it("refuses an empty group", () => {
    const { rows, added, focus } = addTerm(formulaToRows(BALANCE), null, "group");
    expect(messages(removeRow(rows, added, focus))).toEqual(["Fórmula incompleta: o grupo está vazio."]);
  });

  it("refuses what passes the limits of the account", () => {
    const line = (length: number, op: Row["op"]): Row[] =>
      Array.from({ length }, (_, index) => ({ key: `k${index}`, op, term: { kind: "const", text: "1" } }));
    expect(check(line(9, "add")).get(levelPath(null))).toContain("somar mais de 8");
    expect(check(line(9, "mul")).get(levelPath(null))).toContain("multiplicar mais de 8");
    expect(check(line(8, "mul")).size).toBe(0);
    expect(check(line(13, "add")).get(FOOTER)).toBe("A conta tem números demais. O máximo é 12.");
    const deep = Array.from({ length: 6 }).reduce<Row[]>(
      (rows, _, index) => [{ key: `g${index}`, op: "add", term: { kind: "group", rows } }],
      line(1, "add"),
    );
    expect(check(deep).get(FOOTER)).toContain("O máximo é 5 níveis.");
  });
});
