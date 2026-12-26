import { describe, expect, it } from "vitest";

import type { CardFormat, FigureUnit, Formula } from "../api/types";
import { aCatalog, aCard, aValue, BALANCE, cardId, IDS } from "../test/dashboard-factories";
import { formatFigure, mixedUnitsText, productUnitOf } from "./figure";
import { filterWords, needsCatalog } from "./filter-words";
import { suggestedTitle } from "./title";

const catalog = aCatalog();
const plain = (text: string) => text.replaceAll("\u00a0", " ");
const stock = (params: object): Formula => ({ metric: "inventory.stock", params }) as Formula;

describe("formatFigure", () => {
  it.each<[string, FigureUnit | null, CardFormat, string]>([
    ["182340.55", "brl", "auto", "R$ 182.340,55"],
    ["-1234.56", "brl", "auto", "−R$ 1.234,56"],
    ["3000.00", "sc", "auto", "3.000,00 sc"],
    ["12000", "kg", "auto", "12.000 kg"],
    ["12.50", "t", "auto", "12,50 t"],
    ["480.00", "product_unit", "auto", "480,00 L"],
    ["12", "count", "auto", "12"],
    ["128.50", "brl_per_sc", "auto", "R$ 128,50/sc"],
    ["0.2534", "none", "auto", "0,2534"],
    ["182340.55", "brl", "number", "182.340,55"],
    ["182341", "brl", "integer", "R$ 182.341"],
    ["25.34", "none", "percent", "25,34 %"],
    ["-0.00", "brl", "auto", "R$ 0,00"],
  ])("shows %s %s as %s: %s", (value, unit, format, text) => {
    expect(plain(formatFigure(value, unit, format, "L").text)).toBe(text);
  });

  it.each<[string, FigureUnit | null, CardFormat, string]>([
    ["1234567890123.45", "brl", "auto", "R$ 1,2 trilhão"],
    ["2000000000000.00", "brl", "auto", "R$ 2 trilhões"],
    ["10000000000000.00", "brl", "auto", "R$ 10 trilhões"],
    ["-9876543210.99", "brl", "auto", "−R$ 9,9 bi"],
    ["2000000.00", "sc", "auto", "2 mi sc"],
    ["999949.00", "brl", "number", "999,9 mil"],
    ["999950.00", "brl", "auto", "R$ 1 mi"],
    ["1250", "brl_per_sc", "auto", "R$ 1,3 mil/sc"],
    ["123456.78", "none", "percent", "123,5 mil %"],
    ["999.99", "brl", "auto", "R$ 999,99"],
    ["0.2534", "none", "auto", "0,2534"],
  ])("shortens %s %s as %s to %s", (value, unit, format, text) => {
    expect(plain(formatFigure(value, unit, format, "L").short)).toBe(text);
  });

  it("marks only a number the browser does not keep exact", () => {
    expect(formatFigure("90071992547409.91", "brl", "auto").isTooLarge).toBe(false);
    expect(formatFigure("90071992547409.92", "brl", "auto").isTooLarge).toBe(true);
  });
});

describe("the units", () => {
  it("names the product's own unit", () => {
    expect(productUnitOf({ formula: stock({ product_id: IDS.diesel }) }, catalog)).toBe("L");
    expect(productUnitOf({ formula: BALANCE }, catalog)).toBeNull();
  });

  it("finds the unit of a product through the cards used", () => {
    const cards = [aCard(1, { formula: stock({ product_id: IDS.diesel }) }), aCard(2, { formula: { card: cardId(1) } })];
    expect(productUnitOf({ formula: { card: cardId(2) } }, catalog, cards)).toBe("L");
  });

  it("lists the units that were mixed", () => {
    const card = aCard(1, { formula: { op: "add", args: [BALANCE, stock({ product_id: IDS.diesel })] } });
    const value = aValue({ warnings: [{ code: "mixed_units", units: ["brl", "sc", "product_unit"] }] });
    expect(mixedUnitsText(value, card, catalog)).toBe("R$, sc e L");
    expect(mixedUnitsText(aValue(), card, catalog)).toBeNull();
  });
});

describe("the filters in words", () => {
  const words = (formula: Formula, change = {}) => filterWords({ formula }, aValue(change), catalog);
  const soyRef = { id: IDS.soyHarvest, name: "Soja 2026/27", crop: "soja" };
  const cornRef = { id: IDS.cornHarvest, name: "Milho 2026/27", crop: "milho" };

  it.each<[string, Formula, string[]]>([
    ["all accounts", BALANCE, ["Todas as contas"]],
    [
      "one account",
      { metric: "finance.account_balance", params: { account_id: IDS.account } },
      ["Conta: Banco Exemplo"],
    ],
    ["no date", { metric: "finance.payable_open" }, ["Sem data limite"]],
    [
      "a date",
      { metric: "finance.payable_open", params: { due_until: "2026-12-31" } },
      ["Vencimento até 31/12/2026"],
    ],
    ["the capacity", { metric: "finance.receiving_capacity" }, ["Total em reais"]],
    [
      "the capacity of a product",
      { metric: "finance.receiving_capacity", params: { product_id: IDS.soy } },
      ["Capacidade de Soja, em sacas"],
    ],
    [
      "a fixed harvest in kilos",
      stock({ product_id: IDS.soy, harvest: IDS.soyPast, owner: "third_parties", unit: "kg" }),
      ["Safra: Soja 2025/26", "Estoque de terceiros", "Em quilos"],
    ],
  ])("says %s", (_name, formula, lines) => {
    expect(words(formula)).toEqual({ readout: null, lines });
  });

  it("says which current harvest was read, and leaves it to the lines when there are lines", () => {
    const formula = stock({ product_id: IDS.soy, harvest: "current", season: "first" });
    expect(words(formula, { harvests: [soyRef] }).lines).toEqual([
      "Safra atual: Soja 2026/27",
      "Do estoque da companhia",
    ]);
    const lines = [{ harvest: soyRef, value: "1.00", unit: "sc" }];
    expect(words(formula, { harvests: [soyRef], lines }).lines).toEqual(["Do estoque da companhia"]);
  });

  it("reads a formula and every harvest it used", () => {
    const formula: Formula = { op: "add", args: [BALANCE, stock({ product_id: IDS.soy })] };
    expect(words(formula, { harvests: [soyRef, cornRef] })).toEqual({
      readout: "Saldo das contas + Estoque",
      lines: ["Safras usadas: Soja 2026/27 · Milho 2026/27"],
    });
  });

  it("asks for the catalog only when a name is missing", () => {
    expect(needsCatalog({ formula: BALANCE }, aValue())).toBe(false);
    expect(needsCatalog({ formula: stock({ product_id: IDS.soy, harvest: "current" }) }, aValue())).toBe(false);
    expect(needsCatalog({ formula: stock({ product_id: IDS.soy, harvest: IDS.soyPast }) }, aValue())).toBe(true);
    expect(needsCatalog({ formula: BALANCE }, aValue({ unit: "product_unit" }))).toBe(true);
  });
});

describe("suggestedTitle", () => {
  it("follows the measure, the product and a fixed harvest", () => {
    const title = (formula: Formula) => suggestedTitle(formula, catalog);
    expect(title(BALANCE)).toBe("Saldo das contas");
    expect(title(stock({ product_id: IDS.soy, harvest: "current" }))).toBe("Estoque · Soja");
    expect(title(stock({ product_id: IDS.soy, harvest: IDS.soyPast }))).toBe("Estoque · Soja · Soja 2025/26");
    expect(title({ op: "add", args: [BALANCE, BALANCE] })).toBe("");
  });

  it("cuts a long one at sixty characters", () => {
    const long = aCatalog({
      products: [{ id: IDS.soy, name: "ç".repeat(80), grain: true, crop: "soja", unit_label: "sc" }],
    });
    const title = suggestedTitle(stock({ product_id: IDS.soy }), long);
    expect([...title]).toHaveLength(60);
    expect(title.endsWith("…")).toBe(true);
  });
});
