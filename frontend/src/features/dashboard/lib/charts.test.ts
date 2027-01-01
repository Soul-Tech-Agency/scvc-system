import { describe, expect, it } from "vitest";

import type { BarsChart, BarsChartId, ChartChosen, ChartId, ColumnsChartId } from "../api/chart-types";
import { aChartCard, aChartValue, aSampleValue, catalogWithCharts, columnsChart, months, SAMPLE_BARS, SAMPLE_CHARTS } from "../test/chart-factories";
import { IDS } from "../test/dashboard-factories";
import { chartDefaults, choiceToReady, drawableCharts, NEW_CHOICE, periodOptions, suggestedChartTitle } from "./chart-choice";
import { chartModel, currentColumn } from "./chart-model";
import { scaleOf, shortValue } from "./chart-scale";
import { barName, chartSentence, chartSubtitle, columnName, noteTexts, periodText, restName, seriesName } from "./chart-text";
import { isKnownChartCard, isKnownChartValue } from "./known-chart";

const SPACE = "\u00a0";
const CHART_IDS = Object.keys(SAMPLE_CHARTS) as ColumnsChartId[];
const BAR_IDS = Object.keys(SAMPLE_BARS) as BarsChartId[];
const DUE = aChartCard("open_by_due_month").ready;
const readyWith = (months: number) => ({ chart: "money_in_and_out" as const, options: { months } });

describe("the model of a size", () => {
  it.each([
    [4, 3, 6, "chart_small"],
    [12, 3, 6, "chart_small"],
    [5, 8, 6, "chart_small"],
    [6, 4, 6, "chart"],
    [6, 8, 8, "chart"],
    [12, 5, 12, "chart"],
    [7, 8, 12, "chart_small"],
    [8, 4, 12, "chart"],
    [8, 6, 12, "chart_table"],
    [12, 8, 6, "chart_table"],
  ])("%i by %i with %i columns", (w, h, columns, model) => {
    expect(chartModel({ w, h }, columns === 8 ? DUE : readyWith(columns))).toBe(model);
  });

  it("keeps the chosen model while it fits, and an unknown one is automatic", () => {
    expect(chartModel({ w: 8, h: 6 }, readyWith(6), "chart_small")).toBe("chart_small");
    expect(chartModel({ w: 6, h: 4 }, readyWith(6), "chart_table")).toBe("chart");
    expect(chartModel({ w: 6, h: 4 }, readyWith(6), "chart_pie")).toBe("chart");
  });
});

describe("the model of a chart in bars", () => {
  const { ready } = aChartCard("expenses_by_category");

  it.each([
    [4, 3, "bars_top"],
    [12, 4, "bars_top"],
    [5, 8, "bars_top"],
    [6, 5, "bars"],
    [12, 8, "bars"],
  ])("%i by %i", (w, h, model) => {
    expect(chartModel({ w, h }, ready)).toBe(model);
  });

  it("keeps the chosen model while it fits, and never one of the columns", () => {
    expect(chartModel({ w: 6, h: 5 }, ready, "bars_top")).toBe("bars_top");
    expect(chartModel({ w: 6, h: 4 }, ready, "bars")).toBe("bars_top");
    expect(chartModel({ w: 6, h: 5 }, ready, "chart_small")).toBe("bars");
  });
});

describe("the current column", () => {
  it("is the month in progress, the first month to come, or the first column", () => {
    expect(currentColumn(SAMPLE_CHARTS.money_in_and_out.columns)).toBe(5);
    expect(currentColumn(SAMPLE_CHARTS.open_by_due_month.columns)).toBe(1);
    expect(currentColumn(SAMPLE_CHARTS.overdue_by_delay.columns)).toBe(0);
  });
});

describe("the answer of a chart", () => {
  it.each(CHART_IDS)("reads the answer of %s", (id) => {
    expect(isKnownChartValue(aChartCard(id), aSampleValue(id))).toBe(true);
  });

  it.each([
    ["another shape", { shape: "bars" }],
    ["an unknown note", { notes: ["estimated"] }],
    ["fewer columns", { columns: months("2026-07", 5) }],
    ["an unknown column", { columns: [...months("2026-07", 5), { kind: "week" }] }],
    ["an unknown series", { series: [{ key: "profit", label: null, points: [] }] }],
    ["a series with fewer points", { series: [{ key: "expenses", label: null, points: [{ value: "1.00" }] }] }],
    ["a number that is not text", { series: [{ key: "expenses", label: null, points: Array(6).fill({ value: 1 }) }] }],
    ["a missing value without a reason", { series: [{ key: "expenses", label: null, points: Array(6).fill({ value: null }) }] }],
  ])("does not read %s", (_, change) => {
    const chart = { ...SAMPLE_CHARTS.expenses_by_month, ...change } as never;
    expect(isKnownChartValue(aChartCard("expenses_by_month"), aChartValue(chart))).toBe(false);
  });

  it("does not read a chart this version does not know", () => {
    const card = aChartCard("expenses_by_month", { ready: { chart: "rain_by_month" as never, options: {} } });
    expect(isKnownChartValue(card, aChartValue(SAMPLE_CHARTS.expenses_by_month))).toBe(false);
  });
});

describe("the answer of a chart in bars", () => {
  const read = (id: BarsChartId, change: Partial<Record<keyof BarsChart, unknown>>) =>
    isKnownChartValue(aChartCard(id), aSampleValue(id, { chart: { ...SAMPLE_BARS[id], ...change } as never }));

  it.each(BAR_IDS)("reads the answer of %s", (id) => {
    expect(read(id, {})).toBe(true);
  });

  it.each([
    ["columns", { shape: "columns" }],
    ["no bar in a chart that is not empty", { bars: [] }],
    ["a name with an unknown code", { bars: [{ key: "a", name: { code: "secret" }, value: "1.00" }] }],
    ["a bar without a name", { bars: [{ key: "a", name: null, value: "1.00" }] }],
    ["a number that is not text", { bars: [{ key: "a", name: { text: "A" }, value: 1 }] }],
    ["another kind of total", { total: { kind: "partial", value: "1.00" } }],
    ["bars left out of a total", { left_out: 3 }],
    ["no period", { period: null }],
  ])("does not read %s", (_, change) => {
    expect(read("expenses_by_category", change)).toBe(false);
  });

  it("never draws people's pay that the answer says is hidden, or in another chart", () => {
    const { bars } = SAMPLE_BARS.expenses_by_category;
    expect(read("expenses_by_category", { notes: ["payroll_hidden"] })).toBe(false);
    expect(read("expenses_by_category", { total: { kind: "without_personnel", value: "1.00" } })).toBe(false);
    expect(read("income_by_category", { bars })).toBe(false);
    expect(read("expenses_by_category", { bars: bars.slice(1), notes: ["payroll_hidden"] })).toBe(true);
  });
});

describe("the answer of a grain chart", () => {
  const read = (id: ChartId, change: object, value: object = {}) => {
    const { chart, ...answer } = aSampleValue(id);
    return isKnownChartValue(aChartCard(id), { ...answer, chart: { ...chart, ...change }, ...value } as never);
  };

  it("is not read in another unit, or without its product", () => {
    expect(read("own_stock_by_month", {}, { unit: "brl" })).toBe(false);
    expect(read("own_stock_by_month", { chosen: { product: null, harvest: null } })).toBe(false);
    expect(read("own_stock_by_month", { chosen: { product: { code: "hidden" }, harvest: { code: "hidden" } } })).toBe(true);
  });

  it("leaves products out only where the screen says so", () => {
    expect(read("stock_by_harvest", { left_out: 2 })).toBe(false);
    expect(read("stock_by_product", { without_price: [{ text: "Milho" }] })).toBe(false);
    expect(read("stock_at_board_price", { bars: [], total: null, empty: true })).toBe(true);
  });
});

describe("the answer of a chart of the fields", () => {
  const read = (id: ChartId, change: object, value: object = {}) => {
    const { chart, ...answer } = aSampleValue(id);
    return isKnownChartValue(aChartCard(id), { ...answer, chart: { ...chart, ...change }, ...value } as never);
  };

  it("is not read in the unit of the other, or without its harvest", () => {
    expect(read("field_yield_per_hectare", {}, { unit: "brl_per_ha" })).toBe(false);
    expect(read("field_cost_per_hectare", { chosen: { product: null, harvest: null } })).toBe(false);
    expect(read("field_cost_per_hectare", { chosen: { product: null, harvest: { code: "hidden" } } })).toBe(true);
    expect(read("harvested_by_month", { chosen: { product: null, harvest: null } })).toBe(true);
  });
});

describe("the first choices of a chart", () => {
  const catalog = catalogWithCharts();

  it("are the crop and the harvest in progress that started last", () => {
    const newest = [...catalog.harvests].filter(({ current }) => current).sort((a, b) => b.starts_on.localeCompare(a.starts_on))[0];
    expect(choiceToReady(chartDefaults("field_cost_per_hectare", catalog))?.options).toEqual({ harvest: newest.id });
    expect(choiceToReady(chartDefaults("harvested_by_month", catalog))?.options).toEqual({ months: 6, crop: newest.crop });
  });

  it("keep the harvest already chosen only where it is of the crop", () => {
    const fromFields = { ...NEW_CHOICE, harvestId: IDS.soyPast };
    expect(chartDefaults("harvested_by_month", catalog, fromFields)).toMatchObject({ crop: "soybean", harvestId: IDS.soyPast });
    expect(chartDefaults("withdrawals_by_month", catalog, fromFields)).toMatchObject({ productId: IDS.corn, harvestId: null });
  });

  it("leave out of the gallery a chart of a harvest the company doesn't have", () => {
    const charts = drawableCharts({ ...catalog, harvests: [], products: [] });
    expect(charts).not.toContain("field_yield_per_hectare");
    expect(charts).not.toContain("harvested_by_month");
  });

  it("name the crop and the harvest in the title", () => {
    const choice = { ...NEW_CHOICE, harvestId: IDS.soyHarvest };
    expect(suggestedChartTitle({ ...choice, chart: "harvested_by_month", crop: "soybean" }, catalog)).toBe(
      "Colheita por mês · Soja · Soja 2026/27",
    );
    expect(suggestedChartTitle({ ...choice, chart: "field_yield_per_hectare" }, catalog)).toBe(
      "Produtividade por talhão · Soja 2026/27",
    );
  });
});

describe("the periods of a chart", () => {
  const offered = (...given: Parameters<typeof periodOptions>) => periodOptions(...given).map(({ label }) => label);

  it("offers last year only when it is on, or when the card already has it", () => {
    expect(offered("this_month")).toEqual(["Este mês", "Mês passado", "Este ano"]);
    expect(offered("last_year")).toEqual(["Este mês", "Mês passado", "Este ano", "Ano passado"]);
    expect(offered("this_month", true)).toEqual(["Este mês", "Mês passado", "Este ano", "Ano passado"]);
  });
});

describe("the scale", () => {
  it("ends at a round number and always has zero", () => {
    expect(scaleOf([412300, 388150])).toEqual({ high: 500000, low: 0, range: 500000 });
    expect(scaleOf([78420, -14750, null])).toEqual({ high: 80000, low: -15000, range: 95000 });
    expect(scaleOf([-10, -20])).toEqual({ high: 0, low: -20, range: 20 });
    expect(scaleOf([800, -1])).toEqual({ high: 800, low: -100, range: 900 });
    expect(scaleOf([0, null])).toEqual({ high: 0, low: 0, range: 1 });
  });

  it("is written short", () => {
    expect(shortValue(500000)).toBe(`R$${SPACE}500${SPACE}mil`);
    expect(shortValue(-1_500_000)).toBe(`−R$${SPACE}1,5${SPACE}mi`);
    expect(shortValue(0.0375, { unit: "none", format: "auto" })).toBe("0,038");
    expect(shortValue(3500, { unit: "sc", format: "auto" })).toBe(`3,5${SPACE}mil${SPACE}sc`);
    expect(shortValue(120, { unit: "brl_per_sc", format: "auto" })).toBe(`R$${SPACE}120/sc`);
  });
});

describe("the texts of a chart", () => {
  it("says the account and the months", () => {
    const all = aChartCard("money_in_and_out");
    const one = aChartCard("money_in_and_out", {
      ready: { chart: "money_in_and_out", options: { months: 12, account_id: "a" } },
    });
    expect(chartSubtitle(all, {})).toBe("Todas as contas · Últimos 6 meses");
    expect(chartSubtitle(one, { account: "Banco Exemplo" })).toBe("Conta: Banco Exemplo · Últimos 12 meses");
    expect(chartSubtitle(one, {})).toBe("Conta: nome oculto · Últimos 12 meses");
    expect(chartSubtitle(aChartCard("expected_cash"), {})).toBeNull();
  });

  it("says the product and the harvest, also when the member can't see their names", () => {
    const card = aChartCard("own_stock_by_month");
    const product = { text: "Soja" };
    const hidden = { code: "hidden" } as const;
    const subtitle = (chosen: ChartChosen) => chartSubtitle(card, {}, chosen);
    expect(subtitle({ product, harvest: null })).toBe("Soja · Todas as safras · Últimos 6 meses");
    expect(subtitle({ product, harvest: { text: "Soja 2026/27" } })).toBe("Soja · Safra: Soja 2026/27 · Últimos 6 meses");
    expect(subtitle({ product: hidden, harvest: hidden })).toBe(
      "Produto: nome oculto · Safra: nome oculto · Últimos 6 meses",
    );
    expect(chartSubtitle(aChartCard("board_price_by_month"), {}, { product, harvest: null })).toBe("Soja · Últimos 6 meses");
  });

  it("says the crop, which the answer doesn't repeat", () => {
    const card = aChartCard("harvested_by_month");
    expect(chartSubtitle(card, {}, { product: null, harvest: null })).toBe("Soja · Todas as safras · Últimos 6 meses");
  });

  it("says which stock it is, and how the scale counts", () => {
    const card = aChartCard("own_stock_by_month");
    expect(noteTexts(SAMPLE_CHARTS.own_stock_by_month, card, {})).toEqual(["Estoque da companhia, safra Soja 2026/27."]);
    const named = { ...SAMPLE_CHARTS.own_stock_by_month, chosen: { product: null, harvest: { text: "Safra 26/27" } } };
    expect(noteTexts(named, card, {})).toEqual(["Estoque da companhia, Safra 26/27."]);
    expect(noteTexts(SAMPLE_BARS.stock_by_product, card, {})).toEqual(["Estoque da companhia, todas as safras."]);
    expect(noteTexts(SAMPLE_CHARTS.scale_movement_by_month, aChartCard("scale_movement_by_month"), {})).toEqual([
      "Pelo peso final, sem as pesagens avulsas.",
    ]);
  });

  it("says how much of a total was by encontro de contas", () => {
    const card = aChartCard("paid_by_supplier");
    const texts = noteTexts({ ...SAMPLE_BARS.paid_by_supplier, notes: [], encontro_amount: "1234.00" }, card, {});

    expect(texts).toEqual([`Inclui R$${SPACE}1.234,00 por encontro de contas, sem passar por banco ou caixa.`]);
  });

  it("sums the chart up in one sentence", () => {
    const card = aChartCard("expenses_by_month", { title: "Despesas" });
    expect(chartSentence(card, SAMPLE_CHARTS.expenses_by_month)).toBe(
      "Despesas, de julho de 2026 a dezembro de 2026. Os valores estão na tabela abaixo.",
    );
  });

  it.each(["field_cost_per_hectare", "field_yield_per_hectare"] as const)("says the harvest of %s, never today", (id) => {
    const card = aChartCard(id, { title: "Talhões" });
    const past = { product: null, harvest: { text: "Soja 2025/26" } };
    expect(chartSentence(card, { ...SAMPLE_BARS[id], chosen: past })).toBe(
      "Talhões, Safra: Soja 2025/26. Os valores estão na lista abaixo.",
    );
    expect(chartSentence(aChartCard("stock_by_product", { title: "Estoque" }), SAMPLE_BARS.stock_by_product)).toBe(
      "Estoque, hoje. Os valores estão na lista abaixo.",
    );
  });

  it("names the columns and the series", () => {
    expect(months("2026-12", 2).map(columnName)).toEqual(["dez/26", "jan/27"]);
    expect(columnName({ kind: "late", days: "over_90" })).toBe("Mais de 90 dias");
    expect(seriesName({ key: "category", label: null }, { categoryKind: "income" })).toBe("Recebido");
    expect(seriesName({ key: "category", label: null }, {})).toBe("Valor");
  });

  it("takes the member's own name of a series without a key", () => {
    expect(seriesName({ key: null, label: "Caixa" }, {})).toBe("Caixa");
  });

  it("keeps in an empty chart only the notes on what was left out", () => {
    const card = aChartCard("category_by_month");
    const chart = SAMPLE_CHARTS.category_by_month;
    expect(noteTexts(chart, card, { categoryKind: "expense" })).toHaveLength(2);
    expect(noteTexts(chart, card, {})[1]).toBe(
      "Inclui contas quitadas sem movimentar dinheiro, como na troca por grão.",
    );
    expect(noteTexts(columnsChart([], [], { ...chart, empty: true }), card, { categoryKind: "expense" })).toEqual([
      "Contas de pessoal não entram neste gráfico.",
    ]);
    const payable = columnsChart([], [], { empty: true, notes: ["payroll_left_out", "card_bills_left_out"] });
    expect(noteTexts(payable, aChartCard("payable_by_supplier"), {})).toEqual([
      "Contas de pessoal não entram neste gráfico.",
      "Faturas de cartão ficam de fora.",
    ]);
  });

  it("names the bars, the rest and the period", () => {
    const expenses = aChartCard("expenses_by_category", { title: "Despesas" });
    expect(barName({ code: "personnel" }, expenses)).toBe("Pessoal");
    expect(barName({ code: "no_partner" }, aChartCard("paid_by_supplier"))).toBe("Sem fornecedor informado");
    expect(barName({ code: "no_partner" }, aChartCard("payable_by_supplier"))).toBe("Sem fornecedor informado");
    expect(barName({ code: "no_partner" }, aChartCard("receivable_by_client"))).toBe("Sem cliente informado");
    expect(barName({ code: "removed_partner" }, aChartCard("paid_by_supplier"))).toBe("Parceiro removido");
    expect(barName({ code: "no_partner" }, aChartCard("sales_by_buyer"))).toBe("Sem comprador");
    expect(barName({ code: "no_harvest" }, aChartCard("stock_by_harvest"))).toBe("Sem safra");
    expect(barName({ code: "hidden" }, aChartCard("stock_by_product"))).toBe("nome oculto");
    expect(restName(2, aChartCard("stock_by_harvest"))).toBe("Outras (2 safras)");
    expect(restName(1, aChartCard("stock_at_board_price"))).toBe("Outros (1 produto)");
    expect(restName(1, aChartCard("paid_by_supplier"))).toBe("Outros (1 nome)");
    expect(restName(4, aChartCard("receivable_by_client"))).toBe("Outros (4 nomes)");
    expect(restName(1, expenses)).toBe("Outros (1 categoria)");
    expect(restName(3, aChartCard("balance_by_account"))).toBe("Outras (3 contas)");
    expect(chartSentence(expenses, SAMPLE_BARS.expenses_by_category)).toBe(
      "Despesas, Este mês: dezembro de 2026. Os valores estão na lista abaixo.",
    );
  });

  it.each([
    ["this_year", "2027-01-01", "2027-12-31", "Este ano: 2027"],
    ["last_year", "2026-01-01", "2026-12-31", "Ano passado: 2026"],
  ] as const)("names the year of %s, asked on 1 January", (period, from, to, text) => {
    const card = aChartCard("expenses_by_category", { ready: { chart: "expenses_by_category", options: { period } } });
    expect(periodText(card, { ...SAMPLE_BARS.expenses_by_category, period: { from, to } })).toBe(text);
  });

  it("says that income was received, not paid, without money moving", () => {
    expect(noteTexts(SAMPLE_BARS.income_by_category, aChartCard("income_by_category"), {})).toEqual([
      "Inclui contas quitadas sem entrar dinheiro, como na troca por grão.",
    ]);
  });
});

describe("a stored chart card", () => {
  const read = (change: object) => isKnownChartCard({ ...aChartCard("money_in_and_out"), ...change } as never);

  it.each([...CHART_IDS, ...BAR_IDS])("is known: %s", (id) => {
    expect(isKnownChartCard(aChartCard(id))).toBe(true);
  });

  it("is known with last year, before the screen offers it", () => {
    expect(read({ ready: { chart: "expenses_by_category", options: { period: "last_year" } } })).toBe(true);
  });

  it.each([1, 2, 3])("is known with its place, model and order on the phone, at width %i", (width) => {
    expect(read({ width, grid: { x: 0, y: 0, w: 6, h: 4 }, model: "from_a_newer_version", phone: 3 })).toBe(true);
  });

  it.each([
    ["another width", { width: 4 }],
    ["another field", { note: "x" }],
    ["another kind", { kind: "number" }],
    ["a chart of a later version", { ready: { chart: "rain_by_month", options: {} } }],
    ["no months", { ready: { chart: "money_in_and_out", options: {} } }],
    ["other months", { ready: { chart: "money_in_and_out", options: { months: 24 } } }],
    ["an option that the chart does not take", { ready: { chart: "expected_cash", options: { account_id: "a" } } }],
    ["another period", { ready: { chart: "expenses_by_category", options: { period: "next_year" } } }],
    ["no product", { ready: { chart: "own_stock_by_month", options: { months: 6 } } }],
    ["a harvest that the chart does not take", { ready: { chart: "stock_by_harvest", options: { product_id: "a", harvest: "b" } } }],
    ["no crop", { ready: { chart: "harvested_by_month", options: { months: 6 } } }],
    ["a crop that the chart does not take", { ready: { chart: "own_stock_by_month", options: { months: 6, product_id: "a", crop: "corn" } } }],
    ["no harvest where it is required", { ready: { chart: "field_yield_per_hectare", options: {} } }],
    ["no category", { ready: { chart: "category_by_month", options: { months: 6 } } }],
  ])("is not known with %s", (_, change) => {
    expect(read(change)).toBe(false);
  });
});
