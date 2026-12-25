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
  await waitFor(() => expect(region("Gráfico 1")).toHaveTextContent("O painel está ocupado."));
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
  const fake = fakeDashboard([aCard(1, { title: "Caixa" }), { ...withPast(2), title: "Só hoje", model: "number" } as LayoutCard]);
  fake.catalog = catalogWithPast();
  open();
  await within(await findRegion("Caixa")).findByText("R$ 182.340,55");
  await settle();
  expect(fake.callsTo("chart")).toHaveLength(0);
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
