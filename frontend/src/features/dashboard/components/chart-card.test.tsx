import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";

import type { BarsChart, BarsChartId, ColumnsChartId } from "../api/chart-types";
import type { Place } from "../lib/grid/geometry";
import {
  aChartCard,
  aChartValue,
  aSampleValue,
  barsChart,
  columnsChart,
  months,
  SAMPLE_BARS,
  SAMPLE_CHARTS,
} from "../test/chart-factories";
import { IDS } from "../test/dashboard-factories";
import { ChartCard, type ChartCardProps } from "./chart-card";
import { ChartFigure } from "./chart-lines";

const place = (w: number, h: number): Place => ({ x: 0, y: 0, w, h });
const SMALL = place(4, 3);
const MEDIUM = place(6, 4);
const LARGE = place(8, 6);
const SEE_ALL = "Ver tudo: Meu gráfico";

function show(chart: ColumnsChartId, change: Partial<ChartCardProps> = {}) {
  return render(
    <ChartCard card={aChartCard(chart)} place={MEDIUM} value={aSampleValue(chart)} {...change} />,
  );
}

const cells = (row: HTMLElement) =>
  within(row)
    .getAllByRole("cell")
    .map((cell) => {
      const seen = cell.cloneNode(true) as HTMLElement;
      seen.querySelector("[data-slot=chart-series]")?.remove();
      return seen.textContent;
    });
const slots = (name: string) => document.querySelectorAll(`[data-slot=${name}]`);

afterEach(() => vi.restoreAllMocks());

describe("the values of a chart", () => {
  it.each([
    ["Resumido", SMALL],
    ["Gráfico", MEDIUM],
    ["Gráfico e tabela", LARGE],
  ])("are the same, in a table, in %s", async (_, size) => {
    show("money_in_and_out", { place: size });
    const table = screen.getByRole("table");
    const rows = within(table).getAllByRole("row");
    expect(within(rows[0]).getAllByRole("columnheader").map((header) => header.textContent)).toEqual([
      "Mês",
      "Entradas",
      "Saídas",
    ]);
    expect(rows).toHaveLength(7);
    expect(cells(rows[2])).toEqual(["R$ 388.150,40", "R$ 402.310,00"]);
    expect(within(rows[6]).getByRole("rowheader")).toHaveTextContent("dez/26 (em andamento)");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("hides the table from the eyes only in the small models", () => {
    const { unmount } = show("expenses_by_month", { place: MEDIUM });
    expect(screen.getByRole("table").closest(".sr-only")).not.toBeNull();
    unmount();
    show("expenses_by_month", { place: LARGE });
    expect(screen.getByRole("table").closest(".sr-only")).toBeNull();
  });

  it("tells a missing month from zero, in the table and in the drawing", () => {
    show("account_balance_by_month");
    const rows = screen.getAllByRole("row");
    expect(cells(rows[1])).toEqual(["—Sem conta neste mês"]);
    expect(cells(rows[4])).toEqual(["R$ 0,00"]);
    expect(slots("chart-zero")).toHaveLength(1);
    expect(slots("chart-column")).toHaveLength(4);
    expect(within(slots("chart-plot")[0] as HTMLElement).getAllByText("—")).toHaveLength(1);
  });

  it("says that a value is too large, without a number", () => {
    const chart = columnsChart(months("2026-07", 6), [["expenses", ["1.00", "1.00", "1.00", "1.00", "1.00", "1.00"]]]);
    chart.series[0].points[5] = { value: null, reason: "too_large" };
    show("expenses_by_month", { place: SMALL, value: aChartValue(chart) });
    expect(screen.getAllByText("Valor grande demais para mostrar.")).toHaveLength(2);
  });

  it("draws a month too large to calculate unlike a month without an account", () => {
    const chart = columnsChart(months("2026-07", 6), [["balance", [null, "1.00", "1.00", "1.00", "1.00", "1.00"]]]);
    chart.series[0].points[2] = { value: null, reason: "too_large" };
    show("account_balance_by_month", { value: aChartValue(chart) });
    const plot = slots("chart-plot")[0] as HTMLElement;
    expect(within(plot).getAllByText("—")).toHaveLength(1);
    expect(slots("chart-too-large")).toHaveLength(1);
  });

  it("gives a tiny value a column of its own, down when it is negative", () => {
    const values = ["900000000.00", "0.01", "-0.01", "0.00", "1.00", "1.00"];
    show("money_left_by_month", { value: aChartValue(columnsChart(months("2026-07", 6), [["left", values]])) });
    const drawn = [...slots("chart-column")] as HTMLElement[];
    expect(drawn).toHaveLength(5);
    drawn.forEach((column) => expect(column).toHaveClass("min-h-1.5"));
    expect(drawn[1].style.bottom).not.toBe("");
    expect(drawn[2].style.top).not.toBe("");
    expect(Number.parseFloat(drawn[2].style.top)).toBeLessThan(90);
    expect(slots("chart-zero")).toHaveLength(1);
  });

  it("draws negative values under the zero line and writes the sign", () => {
    show("money_left_by_month");
    expect(cells(screen.getAllByRole("row")[3])).toEqual(["−R$ 114.750,25"]);
    const [above, below] = slots("chart-column") as NodeListOf<HTMLElement>;
    expect(above.style.top).toBe("");
    expect(above.style.bottom).not.toBe("");
    expect(below.style.top).not.toBe("");
    expect(screen.getByText("−R$ 120 mil")).toBeInTheDocument();
  });
});

describe("the small model", () => {
  it("shows the month in progress of each series", () => {
    show("money_in_and_out", { place: SMALL });
    const items = screen.getAllByRole("listitem").map((item) => item.textContent.replace("\u00a0", " "));
    expect(items).toEqual(["EntradasR$ 210.480,75", "SaídasR$ 187.320,00"]);
    expect(screen.getByText("dez/26 (em andamento)", { selector: "p" })).toBeInTheDocument();
    expect(screen.queryByText("Todas as contas · Últimos 6 meses")).not.toBeInTheDocument();
  });

  it("shows the first column by name when there is no current month", () => {
    show("overdue_by_delay", { place: SMALL });
    expect(screen.getByText("Até 30 dias", { selector: "p" })).toBeInTheDocument();
    expect(screen.getAllByRole("listitem")[0]).toHaveTextContent("A receberR$ 12.400,00");
  });

  it.each([SMALL, MEDIUM, LARGE])("keeps the notice of the payroll left out above the drawing", (size) => {
    show("expenses_by_month", { place: size });
    const notice = screen.getByText("Sem os gastos com pessoal: você não tem permissão para ver.");
    expect(notice.compareDocumentPosition(slots("chart-plot")[0])).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("says which account it is of", () => {
    const ready = { chart: "money_in_and_out" as const, options: { months: 6, account_id: "a" } };
    const card = aChartCard("money_in_and_out", { ready });
    const { rerender } = show("money_in_and_out", { card, place: SMALL, names: { account: "Banco Exemplo" } });
    expect(screen.getByText("Conta: Banco Exemplo")).toBeInTheDocument();
    const value = aChartValue(SAMPLE_CHARTS.money_in_and_out);
    rerender(<ChartCard card={card} place={SMALL} value={value} names={{ account: null }} />);
    expect(screen.getByText("Conta: nome oculto")).toBeInTheDocument();
  });

  it("names the only series with its month", () => {
    show("expenses_by_month", { place: SMALL });
    expect(screen.getByText("Despesas pagas · dez/26 (em andamento)")).toBeInTheDocument();
  });
});

describe("Ver tudo", () => {
  it.each([SMALL, MEDIUM])("opens the chart, the table and the notes with the keyboard", async (size) => {
    const user = userEvent.setup();
    show("money_in_and_out", { place: size });
    await user.tab();
    expect(screen.getByRole("button", { name: SEE_ALL })).toHaveFocus();
    await user.keyboard("{Enter}");
    const dialog = screen.getByRole("dialog", { name: "Meu gráfico" });
    expect(within(dialog).getAllByRole("row")).toHaveLength(7);
    expect(within(dialog).getByRole("table").closest(".sr-only")).toBeNull();
    expect(within(dialog).getByText("Transferências entre as suas contas não entram.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: SEE_ALL })).toHaveFocus();
  });

  it("isn't offered when the card already shows every value", () => {
    show("money_in_and_out", { place: LARGE });
    expect(screen.queryByRole("button", { name: SEE_ALL })).not.toBeInTheDocument();
  });
});

describe("the states of a chart", () => {
  it("says that it is loading", () => {
    show("money_in_and_out", { value: undefined });
    expect(screen.getByText("Carregando gráfico…")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Meu gráfico" })).toHaveAttribute("aria-busy", "true");
  });

  it.each(Object.keys(SAMPLE_CHARTS) as ColumnsChartId[])("writes the empty text of %s instead of a drawing", (id) => {
    show(id, { value: aSampleValue(id, { chart: { ...SAMPLE_CHARTS[id], empty: true } }) });
    expect(screen.getByText(/^Nenhuma? |^Nada /)).toBeInTheDocument();
    expect(slots("chart-plot")).toHaveLength(0);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("shows nothing of a chart without permission", () => {
    show("money_in_and_out", { value: aChartValue(null, { state: "no_permission", unit: null }) });
    expect(screen.getByText("Sem permissão para ver este dado.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("doesn't lead to the number's editor when the account is gone", () => {
    show("money_in_and_out", { value: aChartValue(null, { state: "unavailable", unit: null }) });
    expect(screen.getByText("Este registro não existe mais. Edite o card.")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it.each([
    ["failed", "Não foi possível calcular."],
    ["busy", "O dashboard está ocupado. Tente de novo em instantes."],
  ] as const)("tries again after %s", async (problem, text) => {
    const onRetry = vi.fn();
    show("money_in_and_out", { value: undefined, problem, onRetry });
    expect(screen.getByText(text)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo: Meu gráfico" }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it("doesn't draw an answer this version doesn't know", () => {
    show("money_in_and_out", { value: aChartValue(SAMPLE_CHARTS.expected_cash) });
    expect(screen.getByText(/^Esta versão do sistema não mostra este card/)).toBeInTheDocument();
  });
});

const BARS = place(6, 5);

function showBars(chart: BarsChartId, change: Partial<BarsChart> = {}, props: Partial<ChartCardProps> = {}) {
  const value = aSampleValue(chart, { chart: { ...SAMPLE_BARS[chart], ...change } });
  return render(<ChartCard card={aChartCard(chart)} place={BARS} value={value} {...props} />);
}

const items = () => screen.getAllByRole("listitem").map((item) => item.textContent);

describe("Barras", () => {
  it("writes every bar, the rest as a sum of categories, and the total", async () => {
    showBars("expenses_by_category");
    expect(screen.getByText("Este mês: dezembro de 2026")).toBeInTheDocument();
    expect(items()).toEqual([
      "PessoalR$ 84.200,00",
      "Óleo dieselR$ 41.870,55",
      "FretesR$ 28.300,00",
      "Manutenção de máquinasR$ 19.640,10",
      "Energia elétricaR$ 12.480,32",
      "SecagemR$ 9.310,00",
      "SegurosR$ 6.200,00",
      "Outros (5 categorias)R$ 10.570,18",
    ]);
    expect(screen.getByText("Total").parentElement).toHaveTextContent("TotalR$ 212.571,15");
    expect(screen.queryByRole("button", { name: SEE_ALL })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("draws a negative value on the other side of zero, and zero as a line", () => {
    showBars("balance_by_account");
    expect(items()[2]).toBe("Caixa da fazenda−R$ 35.780,00");
    const [positive, , negative] = slots("chart-bar") as NodeListOf<HTMLElement>;
    expect(positive.style.left).not.toBe("");
    expect(negative.style.right).not.toBe("");
    expect(slots("chart-zero")).toHaveLength(1);
  });

  it("gives a tiny value a bar of its own, unlike zero", () => {
    const bars = barsChart([["Banco", "900000000.00"], ["Caixa", "-0.01"], ["Outra", "0.00"]]).bars;
    showBars("balance_by_account", { bars });
    const [, tiny] = slots("chart-bar") as NodeListOf<HTMLElement>;
    expect(tiny).toHaveClass("min-w-1.5");
    expect(Number.parseFloat(tiny.style.right)).toBeLessThan(90);
    expect(slots("chart-zero")).toHaveLength(1);
  });

  it("draws a single bar whole", () => {
    showBars("income_by_category");
    const [bar] = slots("chart-bar") as NodeListOf<HTMLElement>;
    expect(items()).toEqual(["Venda de grãosR$ 210.480,75"]);
    expect(bar.style.width).toBe("100%");
  });

  it("keeps equal names apart", () => {
    showBars("balance_by_account", { bars: barsChart([["Conta Exemplo", "20.00"], ["Conta Exemplo", "10.00"]]).bars });
    expect(items()).toEqual(["Conta ExemploR$ 20,00", "Conta ExemploR$ 10,00"]);
  });

  it.each([BARS, SMALL])("names the total without people's pay and says why above the bars", (size) => {
    const { bars } = SAMPLE_BARS.expenses_by_category;
    const total = { kind: "without_personnel", value: "128371.15" } as const;
    showBars("expenses_by_category", { bars: bars.slice(1), total, notes: ["payroll_hidden"] }, { place: size });
    expect(screen.getByText("Total sem pessoal").parentElement).toHaveTextContent("R$ 128.371,15");
    const notice = screen.getByText("Sem os gastos com pessoal: você não tem permissão para ver.");
    expect(notice.compareDocumentPosition(screen.getAllByRole("listitem")[0])).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(screen.queryByText("Pessoal")).not.toBeInTheDocument();
  });

  it("shows no amount when the pay comes with the notice that it is hidden", () => {
    showBars("expenses_by_category", { notes: ["payroll_hidden"] });
    expect(screen.queryByText(/R\$/)).not.toBeInTheDocument();
    expect(screen.getByText(/^Esta versão do sistema não mostra este card/)).toBeInTheDocument();
  });
});

describe("Maiores", () => {
  it("shows three bars, the total and how many more, with no amount, and reads the others out", async () => {
    showBars("expenses_by_category", {}, { place: SMALL });
    const others = screen.getByText("Mais 9", { selector: "li" });
    expect(within(others).getByRole("list")).toHaveClass("sr-only");
    expect(within(others).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Manutenção de máquinas R$ 19.640,10",
      "Energia elétrica R$ 12.480,32",
      "Secagem R$ 9.310,00",
      "Seguros R$ 6.200,00",
      "Outros (5 categorias) R$ 10.570,18",
    ]);
    expect(items().slice(0, 3)).toEqual(["PessoalR$ 84.200,00", "Óleo dieselR$ 41.870,55", "FretesR$ 28.300,00"]);
    expect(screen.getByText("Total").parentElement).toHaveTextContent("TotalR$ 212.571,15");
    expect(slots("chart-bar")).toHaveLength(0);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("doesn't say that there is more when there isn't", () => {
    showBars("income_by_category", {}, { place: SMALL });
    expect(screen.queryByText(/^Mais /)).not.toBeInTheDocument();
  });

  it("opens every bar in Ver tudo, with a long name whole", async () => {
    const user = userEvent.setup();
    const name = "Cooperativa Agroindustrial Exemplo dos Produtores de Grãos do Norte";
    showBars("income_by_category", { bars: barsChart([[name, "1.00"]]).bars }, { place: SMALL });
    await user.click(screen.getByRole("button", { name: SEE_ALL }));
    const dialog = screen.getByRole("dialog", { name: "Meu gráfico" });
    expect(within(dialog).getByText(name)).not.toHaveAttribute("data-card-clamp");
    expect(slots("chart-bar")).toHaveLength(1);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
});

describe("the empty chart in bars", () => {
  it.each(Object.keys(SAMPLE_BARS) as BarsChartId[])("writes the empty text of %s", (id) => {
    showBars(id, { bars: [], total: null, rest: null, without_price: [], empty: true });
    expect(screen.getByText(/^Nenhuma? |^Nada /)).toBeInTheDocument();
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });
});

describe("the charts of grain", () => {
  it("writes sacas in the value, the scale and the table", () => {
    show("own_stock_by_month", { place: LARGE });
    expect(screen.getByText("Soja · Safra: Soja 2026/27 · Últimos 6 meses")).toBeInTheDocument();
    expect(cells(screen.getAllByRole("row")[6])).toEqual(["1.450,50 sc"]);
    expect(slots("chart-plot")[0]).toHaveTextContent("2,5 mil sc");
    expect(screen.queryByText(/R\$/)).not.toBeInTheDocument();
  });

  it("writes the price of a saca, and why a month has none", () => {
    show("grain_average_prices_by_month", { place: LARGE });
    expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual(["Mês", "Compra", "Venda"]);
    expect(cells(screen.getAllByRole("row")[5])).toEqual(["—Sem compra com preço", "R$ 123,00/sc"]);
    expect(cells(screen.getAllByRole("row")[1])).toEqual(["—Sem compra com preço", "—Sem venda com preço"]);
  });

  it("names the product and the harvest in Resumido", () => {
    show("own_stock_by_month", { place: SMALL });
    expect(screen.getByText("Soja · Safra: Soja 2026/27")).toBeInTheDocument();
    expect(screen.getByText("1.450,50 sc", { selector: "p, p *" })).toBeInTheDocument();
  });

  it.each([BARS, SMALL])("counts the products left out, without adding them", (size) => {
    showBars("stock_by_product", {}, { place: size });
    expect(screen.getByText("Mais 3 produtos fora do gráfico.")).toBeInTheDocument();
    expect(screen.queryByText("Total")).not.toBeInTheDocument();
  });

  it.each([BARS, SMALL])("ranks the fields of a harvest per hectare, without a total", (size) => {
    const { unmount } = showBars("field_cost_per_hectare", {}, { place: size });
    expect(screen.getByText("Safra: Soja 2026/27")).toBeInTheDocument();
    expect(screen.getByText("Sede · Fazenda Exemplo").closest("li")).toHaveTextContent("R$ 2.700,00/ha");
    expect(screen.getByText("Mais 2 talhões fora do gráfico.")).toBeInTheDocument();
    expect(screen.queryByText("Total")).not.toBeInTheDocument();
    unmount();
    showBars("field_yield_per_hectare", {}, { place: size });
    expect(screen.getByText("Talhão 3").closest("li")).toHaveTextContent("68,42 sc/ha");
  });

  it("writes the sacas harvested and withdrawn in the table", () => {
    const { unmount } = show("harvested_by_month", { place: LARGE });
    expect(screen.getByText("Soja · Todas as safras · Últimos 6 meses")).toBeInTheDocument();
    expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual(["Mês", "Colheita"]);
    expect(cells(screen.getAllByRole("row")[4])).toEqual(["9.850,50 sc"]);
    unmount();
    show("withdrawals_by_month", { place: LARGE });
    expect(screen.getAllByRole("columnheader").map((header) => header.textContent)).toEqual(["Mês", "Retiradas"]);
    expect(cells(screen.getAllByRole("row")[6])).toEqual(["120,50 sc"]);
  });

  it.each([BARS, SMALL])("lists the products without a lousa, with and without bars", (size) => {
    const { unmount } = showBars("stock_at_board_price", {}, { place: size });
    expect(screen.getByText("Sem lousa, fora do gráfico: Milho e Sorgo.")).toBeInTheDocument();
    expect(screen.getByText("Total").parentElement).toHaveTextContent("R$ 171.884,25");
    unmount();
    showBars("stock_at_board_price", { bars: [], total: null, empty: true }, { place: size });
    expect(screen.getByText("Sem lousa, fora do gráfico: Milho e Sorgo.")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum grão em estoque.")).not.toBeInTheDocument();
  });

  it.each(["harvested_by_month", "field_cost_per_hectare", "field_yield_per_hectare"] as const)(
    "says that the harvest of %s was deleted",
    (id) => {
      const card = aChartCard(id);
      const ready = { ...card.ready, options: { ...card.ready.options, harvest: IDS.gone } };
      const value = aChartValue(null, { state: "unavailable", unit: null, reason: { code: "not_found" } as never });
      render(<ChartCard card={{ ...card, ready }} place={MEDIUM} value={value} />);
      const region = screen.getByRole("region", { name: "Meu gráfico" });
      expect(region).toHaveTextContent("Este registro não existe mais. Edite o card.");
      expect(within(region).queryByRole("list")).not.toBeInTheDocument();
      expect(within(region).queryByRole("table")).not.toBeInTheDocument();
    },
  );

  it("says that its product or harvest is gone, or that the company has no such chart", () => {
    const gone = (code: "not_found" | "not_served") =>
      aChartValue(null, { state: "unavailable", unit: null, reason: { code } as never });
    const { unmount } = show("own_stock_by_month", { value: gone("not_found") });
    expect(screen.getByRole("region", { name: "Meu gráfico" })).toHaveTextContent("Produto ou safra não encontrado.");
    unmount();
    show("board_price_by_month", { value: gone("not_served") });
    expect(screen.getByText("Este dado não está disponível agora.")).toBeInTheDocument();
  });
});

it("doesn't wait for a chart this version doesn't know", () => {
  const card = aChartCard("money_in_and_out", { ready: { chart: "rain_by_month" as never, options: {} } });
  render(<ChartCard card={card} place={SMALL} />);
  expect(screen.getByText(/^Esta versão do sistema não mostra este card/)).toBeInTheDocument();
});

describe("bars at the edges", () => {
  it("keeps the marks of zero inside the bars when no value is positive", () => {
    const chart = barsChart([
      ["Conta parada", "0.00"],
      ["Caixa da fazenda", "-35780.00"],
    ]);
    render(<ChartCard card={aChartCard("balance_by_account")} place={LARGE} value={aChartValue(chart)} />);
    expect(slots("chart-zero")[0]).toHaveStyle({ right: "0%" });
    expect(slots("chart-bar")[0]).toHaveStyle({ right: "0%" });
  });

  it("cuts the name before the value goes to another line", () => {
    const chart = barsChart([["Manutenção de máquinas", "212571150.00"]], { total: { kind: "all", value: "212571150.00" } });
    render(<ChartCard card={aChartCard("balance_by_account")} place={SMALL} value={aChartValue(chart)} />);
    expect(screen.getByText("Manutenção de máquinas")).toHaveClass("lg:basis-6", "lg:line-clamp-1");
  });
});

it("shrinks a wide amount to its line, never under 12 px at the usual text size", () => {
  expect(renderToStaticMarkup(<ChartFigure value="100000000.00" />)).toContain(
    "font-size:max(0.75rem, min(1em, calc(100cqi / 8.68)))",
  );
});
