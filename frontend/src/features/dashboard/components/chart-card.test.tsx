import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";

import type { ChartId } from "../api/chart-types";
import { CHART_DEFINITIONS } from "../lib/chart-model";
import type { Place } from "../lib/grid/geometry";
import { aChartCard, aChartValue, columnsChart, months, SAMPLE_CHARTS } from "../test/chart-factories";
import { ChartCard, type ChartCardProps } from "./chart-card";

const place = (w: number, h: number): Place => ({ x: 0, y: 0, w, h });
const SMALL = place(4, 3);
const MEDIUM = place(6, 4);
const LARGE = place(8, 6);
const SEE_ALL = "Ver tudo: Meu gráfico";

function show(chart: ChartId, change: Partial<ChartCardProps> = {}) {
  return render(
    <ChartCard card={aChartCard(chart)} place={MEDIUM} value={aChartValue(SAMPLE_CHARTS[chart])} {...change} />,
  );
}

const cells = (row: HTMLElement) =>
  within(row)
    .getAllByRole("cell")
    .map((cell) => cell.textContent);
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

  it("keeps the notice of the payroll left out", () => {
    show("expenses_by_month", { place: SMALL });
    expect(screen.getByText("Sem os gastos com pessoal: você não tem permissão para ver.")).toBeInTheDocument();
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

  it.each(Object.keys(CHART_DEFINITIONS) as ChartId[])("writes the empty text of %s instead of a drawing", (id) => {
    show(id, { value: aChartValue({ ...SAMPLE_CHARTS[id], empty: true }) });
    expect(screen.getByText(/^Nenhuma |^Nada /)).toBeInTheDocument();
    expect(slots("chart-plot")).toHaveLength(0);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("shows nothing of a chart without permission", () => {
    show("money_in_and_out", { value: aChartValue(null, { state: "no_permission", unit: null }) });
    expect(screen.getByText("Sem permissão para ver este dado.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("offers to edit when the account is gone", () => {
    show("money_in_and_out", { value: aChartValue(null, { state: "unavailable", unit: null }), canEdit: true });
    expect(screen.getByText("Este registro não existe mais. Edite o card.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Editar card" })).toBeInTheDocument();
  });

  it.each([
    ["failed", "Não foi possível calcular."],
    ["busy", "O painel está ocupado. Tente de novo em instantes."],
  ] as const)("tries again after %s", async (problem, text) => {
    const onRetry = vi.fn();
    show("money_in_and_out", { value: undefined, problem, onRetry });
    expect(screen.getByText(text)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo: Meu gráfico" }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it("doesn't draw an answer this version doesn't know", () => {
    show("money_in_and_out", { value: aChartValue(SAMPLE_CHARTS.expected_cash) });
    expect(screen.getByText(/versão mais nova do sistema/)).toBeInTheDocument();
  });
});
