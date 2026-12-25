import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { LayoutCard } from "../api/types";
import { aChartCard, aHistory, catalogWithCharts, catalogWithPast, FUEL } from "../test/chart-factories";
import { aCard, cardId, IDS } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { fakeView } from "../test/view";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const chart = (position: number, change: Partial<Extract<LayoutCard, { kind: "chart" }>> = {}): LayoutCard =>
  aChartCard("money_in_and_out", { id: cardId(position), title: `Gráfico ${position}`, ...change });
const withPast = (position = 1): LayoutCard =>
  aCard(position, { title: "Caixa", width: 2, grid: { x: 0, y: 0, w: 6, h: 3 } });
const region = (title: string) => screen.getByRole("region", { name: title });
const findRegion = (title: string) => screen.findByRole("region", { name: title });
const settle = (ms = 80) => act(() => new Promise((resolve) => setTimeout(resolve, ms)));

let view: ReturnType<typeof fakeView>;

function open() {
  renderInCompany(
    <>
      <DashboardPage />
      <Toaster />
    </>,
  );
  return userEvent.setup();
}

const askedIds = (fake: ReturnType<typeof fakeDashboard>) =>
  fake.callsTo("chart").map(({ body }) => (body as { card_id: string }).card_id);

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
  view = fakeView();
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

it("draws the charts one at a time, by the card's id, and never waits for them to show the numbers", async () => {
  const fake = fakeDashboard([chart(1), chart(2), aCard(3, { title: "Saldo" })]);
  const release = fake.hold("chart");
  open();
  expect(await within(await findRegion("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(1)]));
  await settle();
  expect(askedIds(fake)).toEqual([cardId(1)]);
  expect(region("Gráfico 1")).toHaveTextContent("Carregando gráfico…");
  await act(async () => release());
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(1), cardId(2)]));
  await waitFor(() => expect(region("Gráfico 2")).toHaveTextContent("Entradas"));
  expect(region("Gráfico 1")).toHaveTextContent("dez/26 (em andamento)");
  await settle();
  expect(fake.callsTo("chart")).toHaveLength(2);
});

it("starts a second chart when the first takes more than 3 seconds, and never a third", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const fake = fakeDashboard([chart(1), chart(2), chart(3)]);
  fake.hold("chart");
  open();
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(1)]));
  await act(() => vi.advanceTimersByTimeAsync(2_500));
  expect(askedIds(fake)).toEqual([cardId(1)]);
  await act(() => vi.advanceTimersByTimeAsync(1_000));
  await waitFor(() => expect(askedIds(fake)).toHaveLength(2));
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(askedIds(fake)).toEqual([cardId(1), cardId(2)]);
});

it("draws a chart that was loading when the member opened Editar and gave up", async () => {
  const fake = fakeDashboard([aCard(1), chart(2)]);
  const release = fake.hold("chart");
  const user = open();
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(2)]));
  await user.click(screen.getByRole("button", { name: "Editar" }));
  expect(await findRegion("Gráfico 2")).toHaveTextContent("Carregando gráfico…");
  await user.click(await screen.findByRole("button", { name: "Cancelar" }));
  await findRegion("Gráfico 2");
  await act(async () => release());
  await waitFor(() => expect(region("Gráfico 2")).toHaveTextContent("Entradas"));
});

it("asks first for the chart nearest to the screen", async () => {
  const tops: Record<string, number> = { "Gráfico 1": -2_000, "Gráfico 2": 5_000, "Gráfico 3": 100 };
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
    return new DOMRect(0, tops[this.querySelector("h3")?.textContent ?? ""] ?? 0, 300, 200);
  });
  const fake = fakeDashboard([chart(1), chart(2), chart(3)]);
  open();
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(3), cardId(1), cardId(2)]));
});

it("asks one at a time while the numbers are being read, however slow", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const fake = fakeDashboard([aCard(1), chart(2), chart(3)]);
  const releaseValues = fake.hold("values");
  fake.hold("chart");
  open();
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(2)]));
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(askedIds(fake)).toEqual([cardId(2)]);
  await act(async () => releaseValues());
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(2), cardId(3)]));
});

it("reads the panel again when a chart is no longer there", async () => {
  const fake = fakeDashboard([aCard(1, { title: "Saldo" }), chart(2)]);
  open();
  await findRegion("Gráfico 2");
  fake.dashboard = { version: 3, cards: [aCard(1, { title: "Saldo" })] };
  await waitFor(() => expect(screen.queryByRole("region", { name: "Gráfico 2" })).not.toBeInTheDocument());
  expect(region("Saldo")).toBeInTheDocument();
  expect(fake.callsTo("layout")).toHaveLength(2);
});

it("asks nothing for a chart out of the screen until it comes near", async () => {
  const fake = fakeDashboard([chart(1), chart(2)]);
  const release = fake.hold("chart");
  open();
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(1)]));
  view.hide(cardId(2));
  await act(async () => release());
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("Entradas"));
  await settle();
  expect(askedIds(fake)).toEqual([cardId(1)]);
  view.show(cardId(2));
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(1), cardId(2)]));
});

it("asks a busy chart again once by itself, then offers to try again", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const fake = fakeDashboard([chart(1)]);
  fake.fail("chart", { status: 503, code: "busy", message: "Ocupado." });
  open();
  const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
  await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
  await act(() => vi.advanceTimersByTimeAsync(2_500));
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("O dashboard está ocupado."));
  await act(() => vi.advanceTimersByTimeAsync(10_000));
  expect(fake.callsTo("chart")).toHaveLength(2);
  fake.recover("chart");
  await user.click(within(region("Gráfico 1")).getByRole("button", { name: "Tentar de novo: Gráfico 1" }));
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("Entradas"));
  expect(fake.callsTo("chart")).toHaveLength(3);
});

it("keeps the problem on the screen while it tries again", async () => {
  const fake = fakeDashboard([chart(1)]);
  fake.fail("chart", { status: 500, code: "internal", message: "Erro." });
  const user = open();
  const retry = await screen.findByRole("button", { name: "Tentar de novo: Gráfico 1" });
  const release = fake.hold("chart");
  await user.click(retry);
  await settle();
  expect(region("Gráfico 1")).toHaveTextContent("Não foi possível calcular");
  expect(region("Gráfico 1")).not.toHaveTextContent("Carregando gráfico…");
  await act(async () => release());
});

it("tries again in its turn, after the chart that is loading", async () => {
  const fake = fakeDashboard([chart(1), chart(2)]);
  fake.fail("chart", { status: 500, code: "internal", message: "Erro.", times: 1 });
  const user = open();
  const retry = await screen.findByRole("button", { name: "Tentar de novo: Gráfico 1" });
  await waitFor(() => expect(region("Gráfico 2")).toHaveTextContent("Entradas"));
  const release = fake.hold("chart");
  view.hide(cardId(1));
  await user.click(screen.getByRole("button", { name: "Atualizar" }));
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(1), cardId(2), cardId(2)]));
  view.show(cardId(1));
  await user.click(retry);
  await settle();
  expect(askedIds(fake)).toHaveLength(3);
  expect(region("Gráfico 1")).toHaveTextContent("Não foi possível calcular");
  await act(async () => release());
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("Entradas"));
  expect(askedIds(fake)).toEqual([cardId(1), cardId(2), cardId(2), cardId(1)]);
});

it("marks an older chart out of the screen, and asks it again when it comes near", async () => {
  const fake = fakeDashboard([aCard(1), chart(2), chart(3)]);
  fake.chartMeta = { evaluated_at: "2026-12-24T17:40:00Z" };
  const user = open();
  await waitFor(() => expect(region("Gráfico 3")).toHaveTextContent("Entradas"));
  expect(region("Gráfico 3")).not.toHaveTextContent("Atualizado às");
  view.hide(cardId(3));
  await user.click(screen.getByRole("button", { name: "Atualizar" }));
  await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(3));
  await settle();
  expect(region("Gráfico 2")).not.toHaveTextContent("Atualizado às");
  expect(region("Gráfico 3")).toHaveTextContent("Atualizado às 14:40");
  view.show(cardId(3));
  await waitFor(() => expect(askedIds(fake)).toEqual([cardId(2), cardId(3), cardId(2), cardId(3)]));
  await waitFor(() => expect(region("Gráfico 3")).not.toHaveTextContent("Atualizado às"));
});

it("reads the panel again, and draws nothing, when the chart is of a newer version", async () => {
  const fake = fakeDashboard([chart(1)]);
  open();
  await findRegion("Gráfico 1");
  fake.dashboard = { version: 4, cards: [chart(1, { title: "Novo nome" })] };
  await waitFor(() => expect(region("Novo nome")).toHaveTextContent("Entradas"));
  expect(fake.callsTo("layout")).toHaveLength(2);
});

it("shows the time of the oldest answer", async () => {
  const fake = fakeDashboard([aCard(1), chart(2)]);
  fake.chartMeta = { evaluated_at: "2026-12-24T17:20:00Z" };
  open();
  expect(await screen.findByText("Atualizado às 14:20")).toBeInTheDocument();
  expect(screen.getByText("Dashboard atualizado às 14:20.")).toHaveAttribute("role", "status");
});

it("asks the charts again with the numbers when the member updates the panel", async () => {
  const fake = fakeDashboard([aCard(1), chart(2)]);
  const user = open();
  await waitFor(() => expect(region("Gráfico 2")).toHaveTextContent("Entradas"));
  await user.click(screen.getByRole("button", { name: "Atualizar" }));
  await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(2));
  await settle();
  expect(fake.callsTo("chart")).toHaveLength(2);
});

it("names the account and the kind of the category", async () => {
  const fake = fakeDashboard([
    chart(1, { ready: { chart: "money_in_and_out", options: { months: 6, account_id: IDS.account } } }),
    chart(2, { ready: { chart: "category_by_month", options: { months: 6, category_id: FUEL } } }),
  ]);
  fake.catalog = catalogWithCharts();
  open();
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("Banco Exemplo"));
  await waitFor(() => expect(region("Gráfico 2")).toHaveTextContent("Pago · dez/26"));
});

it("says that a chart is of one account when the name can't be found", async () => {
  const ready = { chart: "money_in_and_out" as const, options: { months: 6, account_id: IDS.gone } };
  const fake = fakeDashboard([chart(1, { ready })]);
  fake.catalog = catalogWithCharts();
  open();
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("Conta: nome oculto"));
});

it("offers to edit and remove a chart, and sends it back whole with the others", async () => {
  const fake = fakeDashboard([aCard(1, { title: "Saldo" }), chart(2)]);
  const user = open();
  await user.click(within(await findRegion("Gráfico 2")).getByRole("button", { name: "Ações do card Gráfico 2" }));
  expect(await screen.findByRole("menuitem", { name: "Editar" })).toHaveAttribute("href", `/painel/${cardId(2)}`);
  await user.keyboard("{Escape}");
  await user.click(within(region("Saldo")).getByRole("button", { name: "Ações do card Saldo" }));
  await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
  await user.click(await screen.findByRole("button", { name: "Remover" }));
  await waitFor(() => expect(fake.dashboard.cards).toEqual([chart(2)]));
});

it("shows the past months of a number when the catalog and the size allow it", async () => {
  const fake = fakeDashboard([withPast()]);
  fake.catalog = catalogWithPast();
  open();
  await waitFor(() => expect(region("Caixa")).toHaveTextContent("a mais que no fim de novembro"));
  expect(askedIds(fake)).toEqual([cardId(1)]);
  await settle();
  expect(fake.callsTo("chart")).toHaveLength(1);
});

it("asks nothing for the past of a number that does not show it", async () => {
  const fake = fakeDashboard([aCard(1, { title: "Caixa" }), { ...withPast(2), title: "Só hoje", model: "number" } as LayoutCard, { ...withPast(3), title: "Com meses", grid: { x: 0, y: 3, w: 6, h: 3 } } as LayoutCard]);
  fake.catalog = catalogWithPast();
  open();
  await waitFor(() => expect(region("Com meses")).toHaveTextContent("a mais que no fim de novembro"));
  await settle();
  expect(askedIds(fake)).toEqual([cardId(3)]);
});

it("asks the past again once when today's number is another, never in a loop", async () => {
  const fake = fakeDashboard([withPast()]);
  fake.catalog = catalogWithPast();
  fake.chart = () => aHistory("99.00", "60.00", { difference: "39.00" });
  open();
  await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(2));
  await settle(200);
  expect(fake.callsTo("chart")).toHaveLength(2);
  expect(region("Caixa")).toHaveTextContent("Fim de novembro");
  expect(region("Caixa")).not.toHaveTextContent("a mais");
});

it("does not ask again because of money dated ahead when today's number is the same", async () => {
  const fake = fakeDashboard([withPast()]);
  fake.catalog = catalogWithPast();
  fake.chart = () => {
    const answer = aHistory("182340.55", "170000.00", { difference: "12340.55", notes: ["money_dated_ahead"] });
    answer.chart!.series[0].points[5] = { value: "150000.00" };
    return answer;
  };
  open();
  await waitFor(() => expect(region("Caixa")).toHaveTextContent("a mais que no fim de novembro"));
  await settle(200);
  expect(fake.callsTo("chart")).toHaveLength(1);
  expect(region("Caixa")).toHaveTextContent("O valor de hoje inclui lançamento ou abertura de conta");
});

it("asks again for a chart whose answer came ahead of the layout, when the chart is back", async () => {
  const chart = aChartCard("money_in_and_out", { id: cardId(2), title: "Dinheiro" });
  const other = { ...chart, ready: { chart: "expenses_by_month" as const, options: { months: 6 } } };
  const far = aChartCard("money_left_by_month", { id: cardId(3), title: "Longe" });
  const fake = fakeDashboard([chart, far]);
  const release = fake.hold("chart");
  renderInCompany(<DashboardPage />);
  await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
  view.hide(cardId(3));
  fake.dashboard = { version: 4, cards: [other, far] };
  await act(async () => release());
  await waitFor(() => expect(screen.getByRole("region", { name: "Dinheiro" })).toHaveTextContent("Despesas"));
  fake.dashboard = { version: 5, cards: [chart, far] };
  view.show(cardId(3));
  await waitFor(() => expect(screen.getByRole("region", { name: "Dinheiro" })).toHaveTextContent("Entradas"));
  expect(screen.getByRole("region", { name: "Dinheiro" })).not.toHaveTextContent("Despesas");
});
