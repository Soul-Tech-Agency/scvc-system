import { cleanup, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";

import type { NumberHistory } from "../api/chart-types";
import type { Card, CardValue } from "../api/types";
import type { Place } from "../lib/grid/geometry";
import { EMPTY_CHARTS } from "../lib/texts";
import { aHistory, catalogWithPast } from "../test/chart-factories";
import { aCard, aCatalog, aValue, BALANCE, IDS, RECEIVABLE } from "../test/dashboard-factories";
import { DashboardCard, type DashboardCardProps } from "./dashboard-card";

const place = (w: number, h: number): Place => ({ x: 0, y: 0, w, h });
const COMPARISON = place(4, 3);
const CHART = place(6, 4);
const NOW = "70000.00";

function show(
  answer: NumberHistory | undefined,
  { card, value, ...change }: Partial<Omit<DashboardCardProps, "card" | "value">> & { card?: Partial<Card>; value?: Partial<CardValue> } = {},
) {
  render(
    <DashboardCard
      card={aCard(1, { title: "Caixa", ...card })}
      value={aValue({ value: NOW, ...value })}
      catalog={catalogWithPast()}
      place={COMPARISON}
      history={{ answer, onRetry: vi.fn() }}
      {...change}
    />,
  );
  return screen.getByRole("region", { name: "Caixa" });
}

const text = (region: HTMLElement) => region.textContent?.replaceAll("\u00a0", " ");

describe("Número e comparação", () => {
  it.each([
    ["more", NOW, "60000.00", "10000.00", "Fim de novembro: R$ 60.000,00", "R$ 10.000,00 a mais que no fim de novembro"],
    ["less", NOW, "81500.50", "-11500.50", "Fim de novembro: R$ 81.500,50", "R$ 11.500,50 a menos que no fim de novembro"],
    ["the same", NOW, "70000.00", "0.00", "Fim de novembro: R$ 70.000,00", "Igual ao fim de novembro"],
    ["zero last month", NOW, "0.00", NOW, "Fim de novembro: R$ 0,00", "R$ 70.000,00 a mais que no fim de novembro"],
    ["below zero to above", "5000.00", "-3000.00", "8000.00", "Fim de novembro: −R$ 3.000,00", "R$ 8.000,00 a mais que no fim de novembro"],
    ["above zero to below", "-5000.00", "3000.00", "-8000.00", "Fim de novembro: R$ 3.000,00", "R$ 8.000,00 a menos que no fim de novembro"],
    ["less negative", "-20.00", "-50.00", "30.00", "Fim de novembro: −R$ 50,00", "R$ 30,00 a mais que no fim de novembro"],
  ])("says in words: %s", (_, now, past, difference, pastText, differenceText) => {
    const region = show(aHistory(now, past, { difference }), { value: { value: now } });
    expect(text(region)).toContain(pastText);
    expect(text(region)).toContain(differenceText);
    expect(text(region)).not.toContain("%");
    expect(region.querySelectorAll(".lucide-arrow-up, .lucide-arrow-down")).toHaveLength(difference === "0.00" ? 0 : 1);
  });

  it("never treats a month without an account as zero", () => {
    const region = show(aHistory(NOW, null));
    expect(text(region)).toContain("Sem valor no mês passado.");
    expect(text(region)).not.toContain("a mais");
    expect(text(region)).not.toContain("Fim de");
  });

  it("does not call a month too large to calculate a month without a value", () => {
    const region = show(aHistory(NOW, null, { reason: "too_large" }));
    expect(text(region)).toContain("Fim de novembro: Valor grande demais para mostrar.");
    expect(text(region)).not.toContain("Sem valor");
  });

  it("says that money is dated ahead before the difference", () => {
    const region = show(aHistory(NOW, "60000.00", { difference: "10000.00", notes: ["money_dated_ahead"] }));
    const note = within(region).getByText(/^O valor de hoje inclui/);
    const difference = within(region).getByText(/a mais que no fim/);
    expect(note.compareDocumentPosition(difference)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
  });

  it("does not compare with another number of today", () => {
    const region = show(aHistory("69000.00", "60000.00", { difference: "9000.00" }));
    expect(text(region)).toContain("R$ 70.000,00");
    expect(text(region)).toContain("Fim de novembro: R$ 60.000,00");
    expect(text(region)).not.toContain("a mais");
  });

  it("explains money dated ahead", () => {
    const region = show(aHistory(NOW, "60000.00", { difference: "10000.00", notes: ["money_dated_ahead"] }));
    expect(region).toHaveTextContent("O valor de hoje inclui lançamento ou abertura de conta com data depois deste mês.");
  });
});

describe("the stock and the lousa", () => {
  const stock = (product: string, season?: "first"): Partial<Card> => ({
    formula: { metric: "inventory.stock", params: { product_id: product, owner: "company", ...(season && { season }) } },
  });
  const lousa: Partial<Card> = { formula: { metric: "finance.board_price", params: { product_id: IDS.soy } } };

  it.each([
    ["grain", stock(IDS.soy, "first"), "sc", "900,00 sc", "100,00 sc a mais que no fim de novembro"],
    ["a product in its own unit", stock(IDS.diesel), "product_unit", "900,00 L", "100,00 L a mais que no fim de novembro"],
    ["the lousa", lousa, "brl_per_sc", "R$ 900,00/sc", "R$ 100,00/sc a mais que no fim de novembro"],
  ] as const)("compares %s in its unit", (_, card, unit, past, difference) => {
    const answer = { ...aHistory("1000.00", "900.00", { difference: "100.00" }), unit };
    const region = show(answer, { card, value: { value: "1000.00", unit } });
    expect(text(region)).toContain(`Fim de novembro: ${past}`);
    expect(text(region)).toContain(difference);
  });

  it("writes the unit of the product in the columns and in the table", () => {
    const answer = { ...aHistory("1000.00", "900.00"), unit: "product_unit" as const };
    const region = show(answer, { card: stock(IDS.diesel), value: { value: "1000.00", unit: "product_unit" }, place: CHART });
    expect(within(region).getByRole("table")).toHaveTextContent(/900,00.L/);
    expect(text(region)).toContain("mil L");
  });

  it("says that last month had no lousa, never zero", () => {
    const answer = { ...aHistory("118.00", null, { reason: "no_board_price" }), unit: "brl_per_sc" as const };
    const region = show(answer, { card: lousa, value: { value: "118.00", unit: "brl_per_sc" } });
    expect(text(region)).toContain("Sem valor no mês passado.");
    expect(text(region)).not.toContain("a mais");
  });

  it("shows only today's lines of a stock with a value for each harvest", () => {
    const harvest = { id: IDS.soyHarvest, name: "Soja 2026/27", crop: "soybean" };
    const lines = [{ harvest, value: "10.00", unit: "sc" as const }];
    const region = show(aHistory(NOW, "60000.00"), { card: stock(IDS.soy), value: { value: null, unit: null, lines } });
    expect(region).toHaveTextContent("Soja 2026/27");
    expect(region).not.toHaveTextContent("novembro");
    expect(region).not.toHaveTextContent("meses passados");
  });
});

describe("the past months and the number of today", () => {
  it.each([COMPARISON, CHART])("keeps the number while the past loads", (size) => {
    const region = show(undefined, { place: size });
    expect(text(region)).toContain("R$ 70.000,00");
    expect(region).toHaveTextContent(size === CHART ? "Carregando gráfico…" : "Calculando…");
  });

  it.each([
    ["the request fails", { failed: true }],
    ["the answer is a failure", { answer: { ...aHistory(NOW, null), state: "failed" as const, chart: null } }],
    ["the answer is not known", { answer: { ...aHistory(NOW, "60000.00"), chart: null } }],
    [
      "the comparison is of another month",
      { answer: { ...aHistory(NOW, "60000.00"), comparison: { month: "2026-10", value: "60000.00", difference: "10000.00" } } },
    ],
  ])("keeps the number and offers to try again when %s", async (_, history) => {
    const onRetry = vi.fn();
    const region = show(undefined, { history: { ...history, onRetry } });
    expect(text(region)).toContain("R$ 70.000,00");
    expect(region).toHaveTextContent("Não foi possível calcular os meses passados.");
    await userEvent.click(within(region).getByRole("button", { name: "Tentar de novo: Caixa" }));
    expect(onRetry).toHaveBeenCalledOnce();
  });

  it("keeps the number without permission for the past", () => {
    const region = show({ ...aHistory(NOW, null), state: "no_permission", value: null, unit: null, chart: null });
    expect(text(region)).toContain("R$ 70.000,00");
    expect(region).toHaveTextContent("Sem permissão para ver os meses passados.");
    expect(within(region).queryByRole("button", { name: /Tentar/ })).not.toBeInTheDocument();
  });

  it("says nothing of the past when the number of today has no value", () => {
    expect(show(aHistory(NOW, "60000.00"))).toHaveTextContent("novembro");
    cleanup();
    const region = show(aHistory(NOW, "60000.00"), { value: { state: "failed", value: null, unit: null } });
    expect(region).not.toHaveTextContent("novembro");
    expect(region).not.toHaveTextContent("meses passados");
  });

  it.each<[string, Partial<Omit<DashboardCardProps, "card" | "value">> & { card?: Partial<Card> }]>([
    ["the catalog does not offer it", { catalog: aCatalog() }],
    ["another figure is in the card", { card: { formula: RECEIVABLE } }],
    ["the member chose only the number", { card: { model: "number" } }],
    ["the card is small", { place: place(4, 2) }],
    ["nothing asks for it", { history: undefined }],
  ])("shows the card of today when %s", (_, change) => {
    const answer = aHistory(NOW, "60000.00", { difference: "10000.00" });
    expect(show(answer)).toHaveTextContent("a mais que no fim de novembro");
    cleanup();
    const region = show(answer, change);
    expect(text(region)).toContain("R$ 70.000,00");
    expect(region).not.toHaveTextContent("novembro");
    expect(within(region).queryByRole("table")).not.toBeInTheDocument();
  });
});

describe("Número e gráfico", () => {
  it("shows the number, the last 6 months, and all of it in Ver tudo", async () => {
    const answer = aHistory(NOW, "60000.00", { difference: "10000.00" });
    const region = show(answer, { place: CHART });
    expect(text(region)).toContain("R$ 70.000,00");
    expect(region).toHaveTextContent("Últimos 6 meses");
    expect(region.querySelectorAll("[data-slot=chart-column], [data-slot=chart-zero]")).toHaveLength(5);
    expect(within(region).getAllByRole("row")).toHaveLength(7);
    await userEvent.click(within(region).getByRole("button", { name: "Ver tudo: Caixa" }));
    const dialog = screen.getByRole("dialog", { name: "Caixa" });
    expect(text(dialog)).toContain("R$ 70.000,00");
    expect(within(dialog).getByRole("rowheader", { name: /nov\/26/ })).toBeInTheDocument();
    expect(dialog).toHaveTextContent("Os meses passados já contam as correções feitas até hoje.");
    expect(region).not.toHaveTextContent("correções");
    expect(await seriousAxeViolations(dialog)).toEqual([]);
  });

  it("keeps the comparison when it was chosen", () => {
    const region = show(aHistory(NOW, "60000.00", { difference: "10000.00" }), {
      place: CHART,
      card: { model: "number_comparison" },
    });
    expect(text(region)).toContain("a mais que no fim de novembro");
    expect(within(region).queryByRole("table")).not.toBeInTheDocument();
  });

  it("says when no month has an account", () => {
    const answer = aHistory(NOW, null);
    const region = show({ ...answer, chart: answer.chart && { ...answer.chart, empty: true } }, { place: CHART });
    expect(within(region).queryByRole("table")).not.toBeInTheDocument();
    expect(text(region)).toContain("R$ 70.000,00");
    expect(region).toHaveTextContent(EMPTY_CHARTS.account_balance_by_month);
  });

  it("leaves the month in progress out when the number of today is another", () => {
    const region = show(aHistory("69000.00", "60000.00", { difference: "9000.00" }), { place: CHART });
    expect(region).toHaveTextContent("Últimos 5 meses");
    expect(within(region).getAllByRole("rowheader").at(-1)).toHaveTextContent("nov/26");
    expect(text(region)).not.toContain("R$ 69.000,00");
  });

  it("says that the past months have no value when the account is of this month and today's number is another", () => {
    const { chart, ...answer } = aHistory("69000.00", null);
    const isNew = chart && {
      ...chart,
      series: chart.series.map((series) => ({
        ...series,
        points: series.points.map((point, index) => (index < series.points.length - 1 ? { value: null, reason: "no_account" as const } : point)),
      })),
    };
    const region = show({ ...answer, chart: isNew }, { place: CHART });
    expect(region).toHaveTextContent("Sem valor nos meses passados.");
    expect(region).not.toHaveTextContent(EMPTY_CHARTS.account_balance_by_month);
    expect(within(region).queryByText("—")).not.toBeInTheDocument();
    expect(within(region).queryByRole("button", { name: /^Ver tudo/ })).not.toBeInTheDocument();
  });

  it("follows the cards used in the formula", () => {
    const used = aCard(2, { title: "Outro" });
    const card = { formula: { op: "add", args: [BALANCE, { card: used.id }] } } satisfies Partial<Card>;
    const answer = aHistory(NOW, "60000.00", { difference: "10000.00" });
    expect(show(answer, { card, cards: [used] })).toHaveTextContent("a mais que no fim de novembro");
    cleanup();
    expect(show(answer, { card, cards: [{ ...used, formula: RECEIVABLE }] })).not.toHaveTextContent("novembro");
  });
});

it("puts the mark of a missing month on the side with more room", () => {
  const region = show(aHistory("-90000.00", "-80000.00", { difference: "-10000.00" }), {
    place: CHART,
    value: { value: "-90000.00" },
  });
  expect(within(region).getAllByText("—")[0].style.top).not.toBe("");
});
