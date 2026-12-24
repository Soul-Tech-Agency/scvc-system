import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { toast, Toaster } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { CHART_KEPT_MS } from "../api/charts";
import type { ChartCard, LayoutCard } from "../api/types";
import { CHART_IDS } from "../lib/charts";
import { CHART_NAMES } from "../lib/texts";
import { aChartCard, aChartCatalog, aChartValue, barsChart, columnsChart, months, SAMPLE_CHARTS } from "../test/chart-factories";
import { aCard, cardId } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type Seen = (isNear: boolean) => void;

const watched = new Map<string, Seen>();

class FakeObserver {
  constructor(private readonly callback: (entries: { target: Element; isIntersecting: boolean }[]) => void) {}
  observe(target: Element) {
    const id = (target as HTMLElement).dataset.chart ?? "";
    watched.set(id, (isIntersecting) => this.callback([{ target, isIntersecting }]));
  }
  unobserve(target: Element) {
    watched.delete((target as HTMLElement).dataset.chart ?? "");
  }
  disconnect() {}
}

const near = (...positions: number[]) =>
  act(() => positions.forEach((position) => watched.get(cardId(position))?.(true)));
const far = (position: number) => act(() => watched.get(cardId(position))?.(false));

function Tab() {
  const [open, setOpen] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setOpen(!open)}>
        Trocar de aba
      </button>
      {open ? <DashboardPage /> : null}
      <Toaster />
    </>
  );
}

function open() {
  const user = userEvent.setup();
  renderInCompany(<Tab />);
  return user;
}

const FOUR = () => [
  aChartCard(1, "money_in_and_out"),
  aChartCard(2, "expected_cash"),
  aChartCard(3, "balance_by_account"),
  aChartCard(4, "overdue_by_delay"),
];

const findCard = (title: string) => screen.findByRole("region", { name: title });
const card = (title: string) => screen.getByRole("region", { name: title });
const button = (name: string) => screen.getByRole("button", { name });
const settle = () => act(() => new Promise((resolve) => setTimeout(resolve, 60)));

const asked = (fake: ReturnType<typeof fakeDashboard>) =>
  fake.callsTo("chart").map(({ body }) => (body as { card_id: string }).card_id);
const ids = (...positions: number[]) => positions.map(cardId);

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
});

describe("how many requests the charts make", () => {
  beforeEach(() => {
    watched.clear();
    vi.stubGlobal("IntersectionObserver", FakeObserver);
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  it("reads a chart only when it is near the screen, and once", async () => {
    const fake = fakeDashboard(FOUR());
    open();
    await findCard("Saldo por conta");
    await settle();
    expect(asked(fake)).toEqual([]);

    near(1, 2);
    await within(card("Caixa previsto por mês")).findByRole("table");
    await settle();
    expect(asked(fake)).toEqual(ids(1, 2));

    far(1);
    near(1);
    near(3);
    await within(card("Saldo por conta")).findByText("Banco Exemplo");
    await settle();
    expect(asked(fake)).toEqual(ids(1, 2, 3));
    expect(card("Contas vencidas por atraso")).toHaveTextContent("Carregando gráfico…");
  });

  it("keeps what was read less than five minutes ago when the panel opens again", async () => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-24T17:32:00Z") });
    const fake = fakeDashboard(FOUR());
    const user = open();
    await findCard("Saldo por conta");
    near(1, 2);
    await within(card("Caixa previsto por mês")).findByRole("table");

    const comeBack = async () => {
      await user.click(button("Trocar de aba"));
      await user.click(button("Trocar de aba"));
      await findCard("Saldo por conta");
      near(1, 2);
      await settle();
    };
    vi.setSystemTime(Date.now() + CHART_KEPT_MS - 1_000);
    await comeBack();
    expect(within(card("Caixa previsto por mês")).getByRole("table")).toBeInTheDocument();
    expect(asked(fake)).toEqual(ids(1, 2));

    vi.setSystemTime(Date.now() + 2_000);
    await comeBack();
    await waitFor(() => expect(asked(fake)).toEqual(ids(1, 2, 1, 2)));
  });

  it("does not read again when the window is focused", async () => {
    const fake = fakeDashboard(FOUR());
    open();
    await findCard("Saldo por conta");
    near(1);
    await within(card("Entradas e saídas por mês")).findByRole("table");
    act(() => void window.dispatchEvent(new Event("visibilitychange")));
    act(() => void window.dispatchEvent(new Event("focus")));
    await settle();
    expect(asked(fake)).toEqual(ids(1));
  });

  it("reads again the charts in sight on Atualizar, and the others when they are reached", async () => {
    const fake = fakeDashboard(FOUR());
    const user = open();
    await findCard("Saldo por conta");
    near(1, 2);
    await within(card("Caixa previsto por mês")).findByRole("table");
    far(2);

    await user.click(button("Atualizar"));
    await waitFor(() => expect(asked(fake)).toEqual(ids(1, 2, 1)));
    expect(within(card("Entradas e saídas por mês")).getByRole("table")).toBeInTheDocument();
    await waitFor(() => expect(button("Atualizar")).toBeEnabled());
    await settle();
    expect(asked(fake)).toEqual(ids(1, 2, 1));

    near(2);
    await waitFor(() => expect(asked(fake)).toEqual(ids(1, 2, 1, 2)));
  });

  it("asks for one chart at a time, and for a second one after three seconds", async () => {
    const fake = fakeDashboard(FOUR());
    const release = fake.hold("chart");
    open();
    await findCard("Saldo por conta");
    near(1, 2, 3);
    await settle();
    expect(asked(fake)).toEqual(ids(1));

    await waitFor(() => expect(asked(fake)).toEqual(ids(1, 2)), { timeout: 4_000 });
    await settle();
    expect(asked(fake)).toEqual(ids(1, 2));
    release();
    await waitFor(() => expect(asked(fake)).toEqual(ids(1, 2, 3)));
  });

  it("asks for no number when the panel has only charts", async () => {
    const fake = fakeDashboard(FOUR());
    open();
    await findCard("Saldo por conta");
    near(1);
    await within(card("Entradas e saídas por mês")).findByRole("table");
    expect(fake.callsTo("values")).toHaveLength(0);
    expect(fake.callsTo("catalog")).toHaveLength(0);
  });
});

describe("a chart on the panel", () => {
  it.each(CHART_IDS)("shows %s with its values in words", async (id) => {
    const fake = fakeDashboard([aChartCard(1, id)]);
    fake.catalog = aChartCatalog();
    open();
    const title = id === "category_by_month" ? "Fretes por mês" : CHART_NAMES[id];
    const region = await findCard(title);
    await waitFor(() => expect(region).toHaveTextContent(/Os valores estão na (tabela|lista) abaixo\./));
    expect(within(region).getByRole(SAMPLE_CHARTS[id].shape === "bars" ? "list" : "table")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("writes the month in progress, a month without an account and a negative value", async () => {
    fakeDashboard([aChartCard(1, "account_balance_by_month")]);
    open();
    const rows = within(await within(await findCard("Saldo das contas por mês")).findByRole("table")).getAllByRole("row");
    expect(rows.map((row) => row.textContent?.replaceAll("\u00a0", " "))).toEqual([
      "MêsSaldo no fim do mês",
      "jul/26—Sem conta neste mês",
      "ago/26R$ 39.240,40",
      "set/26−R$ 24.489,85",
      "out/26R$ 102.910,25",
      "nov/26R$ 172.170,25",
      "dez/26 (em andamento)R$ 195.331,00",
    ]);
  });

  it("sums the bars and says what the total leaves out", async () => {
    const fake = fakeDashboard([aChartCard(1, "expenses_by_category")]);
    fake.chart = () =>
      aChartValue(
        barsChart([["Fretes", "100.00"]], {
          rest: { count: 1, value: "20.00" },
          total: { kind: "without_personnel", value: "120.00" },
          period: { from: "2026-12-01", to: "2026-12-31" },
          notes: ["payroll_hidden"],
        }),
      );
    open();
    const region = await findCard("Despesas por categoria");
    expect(await within(region).findByText("Total sem pessoal")).toBeInTheDocument();
    expect(region).toHaveTextContent("Outros (1 categoria)");
    expect(region).toHaveTextContent("Sem os gastos com pessoal: você não tem permissão para ver.");
  });

  it.each<[string, () => ReturnType<typeof aChartValue>, string]>([
    ["no permission", () => aChartValue(null, { state: "no_permission", unit: null }), "Sem permissão para ver este dado."],
    [
      "a removed account",
      () => aChartValue(null, { state: "unavailable", unit: null, reason: { code: "not_found" } }),
      "Este registro não existe mais. Edite o card.",
    ],
    [
      "an empty period",
      () =>
        aChartValue(
          columnsChart(
            months("2026-07", 6),
            [["expenses", ["0.00", "0.00", "0.00", "0.00", "0.00", "0.00"]]],
            { empty: true },
          ),
        ),
      "Nenhuma despesa paga neste período.",
    ],
    [
      "an answer of a newer version",
      () => aChartValue({ ...SAMPLE_CHARTS.expenses_by_month, notes: ["estimated"] } as never),
      "Este card foi criado em uma versão mais nova do sistema. Atualize a página para ver.",
    ],
  ])("says %s", async (_, answer, text) => {
    const fake = fakeDashboard([aChartCard(1, "expenses_by_month")]);
    fake.chart = answer;
    open();
    expect(await within(await findCard("Despesas por mês")).findByText(text)).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("reads again only the chart that failed", async () => {
    const fake = fakeDashboard([aChartCard(1, "expenses_by_month"), aChartCard(2, "expected_cash")]);
    fake.fail("chart", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    const user = open();
    await user.click(await screen.findByRole("button", { name: "Tentar de novo: Despesas por mês" }));
    expect(await within(card("Despesas por mês")).findByRole("table")).toBeInTheDocument();
    expect(asked(fake)).toEqual(ids(1, 2, 1));
  });

  it("shows the current panel when a chart is gone", async () => {
    const cards: LayoutCard[] = [aChartCard(1, "expenses_by_month"), aCard(2, { title: "Saldo" })];
    const fake = fakeDashboard(cards);
    fake.chart = (one: ChartCard) => aChartValue(SAMPLE_CHARTS[one.ready.chart]);
    const release = fake.hold("chart");
    open();
    await findCard("Despesas por mês");
    await waitFor(() => expect(asked(fake)).toHaveLength(1));
    fake.dashboard = { version: 4, cards: [cards[1]] };
    release();
    await waitFor(() => expect(screen.queryByRole("region", { name: "Despesas por mês" })).not.toBeInTheDocument());
    expect(card("Saldo")).toBeInTheDocument();
  });
});
