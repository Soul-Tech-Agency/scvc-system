import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { ChartCard } from "../api/chart-types";
import type { LayoutCard, LayoutInput } from "../api/types";
import { CHART_DEFINITIONS } from "../lib/chart-model";
import { galleryGroups } from "../lib/gallery";
import { aChartCard, aChartValue, catalogWithCharts, catalogWithPast, FUEL } from "../test/chart-factories";
import { aCard, anUnsupportedCard, cardId, IDS } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { fakeView } from "../test/view";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const region = (title: string) => screen.getByRole("region", { name: title });
const settle = () => act(() => new Promise((resolve) => setTimeout(resolve, 80)));
const money = (change: Partial<ChartCard> = {}) => aChartCard("money_in_and_out", { id: cardId(2), title: "Dinheiro do mês", ...change });

const GONE = "00000000-0000-4000-8000-00000000dead";

let view: ReturnType<typeof fakeView>;

async function open(cards: LayoutCard[], catalog = catalogWithCharts()) {
  const fake = fakeDashboard(cards);
  fake.catalog = catalog;
  renderInCompany(<DashboardPage />);
  await screen.findByRole("button", { name: "Editar" });
  return { fake, user: userEvent.setup() };
}

async function openPanel(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.click(button(`Ações do card ${title}`));
  await user.click(await screen.findByRole("button", { name: "Detalhes do gráfico" }));
  return screen.findByRole("complementary", { name: "Detalhes do gráfico" });
}

async function choose(user: ReturnType<typeof userEvent.setup>, field: string, option: string) {
  await user.click(await screen.findByRole("combobox", { name: field }));
  await user.click(await screen.findByRole("option", { name: option }));
}

async function addChart(user: ReturnType<typeof userEvent.setup>, name: RegExp, product?: string) {
  await user.click(await screen.findByRole("button", { name }));
  if (product) await choose(user, "Produto", product);
  await user.click(within(screen.getByRole("complementary", { name: "Adicionar" })).getByRole("button", { name: "Adicionar" }));
}

const PREVIEWED = "00000000-0000-4000-8000-000000000000";
const askedCharts = (fake: ReturnType<typeof fakeDashboard>) =>
  fake
    .callsTo("chart")
    .map(({ body }) => (body as { card: ChartCard }).card)
    .filter(({ id }) => id !== PREVIEWED)
    .map(({ ready }) => ready.chart);
const saved = (fake: ReturnType<typeof fakeDashboard>) => (fake.callsTo("save")[0].body as LayoutInput).cards;

beforeEach(() => {
  resetNavigation();
  view = fakeView();
});

afterEach(() => {
  vi.useRealTimers();
  setViewportWidth(1024);
});

describe("the charts in the gallery", () => {
  it("lists every chart of the catalog once, in its group", () => {
    const groups = galleryGroups(catalogWithCharts());
    const charts = groups.flatMap(({ items }) => items).filter(({ chart }) => chart !== undefined);
    expect(charts.map(({ id }) => id).sort()).toEqual(Object.keys(CHART_DEFINITIONS).sort());
    expect(groups.map(({ label }) => label)).toEqual(["Dinheiro", "Estoque", "Contratos", "Compras e vendas", "Recebimento e lousa", "Lavoura"]);
  });

  it("leaves out the charts whose choice the company doesn't have", () => {
    const ids = galleryGroups(catalogWithCharts({ products: [], categories: [] })).flatMap(({ items }) => items.map(({ id }) => id));
    expect(ids).toContain("money_in_and_out");
    expect(ids).toContain("stock_by_product");
    expect(ids).not.toContain("own_stock_by_month");
    expect(ids).not.toContain("category_by_month");
  });

  it("adds a chart of a product at 6 by 4, asks only for it, and saves it", async () => {
    const { fake, user } = await open([aCard(1, { title: "Saldo" })]);
    await user.click(button("Editar"));
    await user.click(await screen.findByRole("button", { name: "Adicionar" }));
    await user.type(await screen.findByRole("textbox", { name: "Buscar número ou gráfico" }), "estoque por mes{Enter}");
    await addChart(user, /^Estoque por mês/, "Milho");
    const title = "Estoque por mês · Milho";
    await waitFor(() => expect(region(title)).toHaveTextContent("1.450,50 sc"));
    expect(screen.getByText(`${title}, coluna 5, linha 1, 6 por 4`)).toHaveAttribute("role", "status");
    expect(askedCharts(fake)).toEqual(["own_stock_by_month"]);
    expect(fake.callsTo("chart")).toHaveLength(2);
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[1]).toEqual({
      id: expect.any(String),
      kind: "chart",
      title,
      width: 2,
      ready: { chart: "own_stock_by_month", options: { months: 6, product_id: IDS.corn } },
      grid: { x: 4, y: 0, w: 6, h: 4 },
    });
  });
});

describe("the charts while editing", () => {
  it("keeps what was read, and goes on reading the others as they come", async () => {
    const fake = fakeDashboard([money(), money({ id: cardId(3), title: "Longe" })]);
    const release = fake.hold("chart");
    renderInCompany(<DashboardPage />);
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    view.hide(cardId(3));
    await userEvent.click(button("Editar"));
    await screen.findByRole("button", { name: "Salvar" });
    await act(async () => release());
    await waitFor(() => expect(region("Dinheiro do mês")).toHaveTextContent("dez/26 (em andamento)"));
    await settle();
    expect(fake.callsTo("chart")).toHaveLength(1);
    expect(region("Longe")).toHaveTextContent("Carregando gráfico…");
    view.show(cardId(3));
    await waitFor(() => expect(region("Longe")).toHaveTextContent("dez/26 (em andamento)"));
    expect(fake.callsTo("chart")).toHaveLength(2);
    expect(button("Salvar")).toBeDisabled();

    await userEvent.click(button("Cancelar"));
    await screen.findByRole("button", { name: "Editar" });
    await settle();
    expect(region("Longe")).toHaveTextContent("dez/26 (em andamento)");
    expect(fake.callsTo("chart")).toHaveLength(2);
  });

  it("reads a chart that was removed before it came, after Desfazer", async () => {
    const fake = fakeDashboard([money(), money({ id: cardId(3), title: "Longe" })]);
    const release = fake.hold("chart");
    renderInCompany(<DashboardPage />);
    const user = userEvent.setup();
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    await user.click(button("Editar"));
    await user.click(await screen.findByRole("button", { name: "Ações do card Longe" }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await act(async () => release());
    await waitFor(() => expect(region("Dinheiro do mês")).toHaveTextContent("em andamento"));
    await settle();
    expect(fake.callsTo("chart")).toHaveLength(1);
    await user.click(button("Desfazer"));
    await waitFor(() => expect(region("Longe")).toHaveTextContent("em andamento"));
  });

  it("offers no new try of a chart that failed", async () => {
    const fake = fakeDashboard([money()]);
    fake.fail("chart", { status: 500, code: "internal", message: "Erro interno." });
    renderInCompany(<DashboardPage />);
    expect(await screen.findByRole("button", { name: "Tentar de novo: Dinheiro do mês" })).toBeInTheDocument();
    await userEvent.click(button("Editar"));
    await screen.findByRole("button", { name: "Salvar" });
    expect(screen.queryByRole("button", { name: /Tentar de novo/ })).not.toBeInTheDocument();
  });

  it("orders, removes and saves charts on the phone, without changing their places", async () => {
    setViewportWidth(390);
    const cards = [money({ grid: { x: 0, y: 0, w: 6, h: 4 } }), aCard(1, { title: "Saldo", grid: { x: 6, y: 0, w: 4, h: 2 } }), anUnsupportedCard(4)];
    const { fake, user } = await open(cards);
    await user.click(button("Editar"));
    await user.click(await screen.findByRole("button", { name: "Descer o card Dinheiro do mês" }));
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const sent = saved(fake);
    expect(sent).toHaveLength(3);
    expect(sent.find(({ id }) => id === cardId(2))).toEqual({ ...cards[0], phone: 1 });
    expect(sent.find(({ id }) => id === cardId(1))).toEqual({ ...cards[1], phone: 0 });
  });

  it("keeps the past months of a number", async () => {
    const past = aCard(1, { title: "Caixa", width: 2, grid: { x: 0, y: 0, w: 6, h: 3 } });
    const { user } = await open([past], catalogWithPast());
    await waitFor(() => expect(region("Caixa")).toHaveTextContent("12.340,55"));
    await user.click(button("Editar"));
    await screen.findByRole("button", { name: "Salvar" });
    expect(region("Caixa")).toHaveTextContent("12.340,55");
  });

  it("changes the options in the panel, asks once, and goes back with Desfazer", async () => {
    const { fake, user } = await open([money({ title: "Entradas e saídas por mês" })]);
    const title = "Entradas e saídas por mês";
    await waitFor(() => expect(region(title)).toHaveTextContent("em andamento"));
    await user.click(button("Editar"));
    await openPanel(user, title);
    expect(screen.queryByRole("combobox", { name: "Formato" })).not.toBeInTheDocument();
    await choose(user, "Conta", "Banco Exemplo");
    const named = `${title} · Banco Exemplo`;
    await waitFor(() => expect(region(named)).toHaveTextContent("em andamento"));
    expect(fake.callsTo("chart")).toHaveLength(2);
    expect(fake.callsTo("chart")[1].body).toMatchObject({
      card: { id: cardId(2), ready: { chart: "money_in_and_out", options: { months: 6, account_id: IDS.account } } },
    });
    await user.click(button("Desfazer"));
    expect(region(title)).toHaveTextContent("em andamento");
    expect(button("Salvar")).toBeDisabled();
    expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Todas as contas");
  });

  it("changes the chart itself, with its first choice, and gives up the model", async () => {
    const { fake, user } = await open([money({ model: "chart_small", grid: { x: 0, y: 0, w: 8, h: 6 } })]);
    await user.click(button("Editar"));
    await openPanel(user, "Dinheiro do mês");
    await choose(user, "Qual gráfico", "Uma categoria por mês");
    expect(await screen.findByRole("combobox", { name: "Categoria" })).toHaveTextContent("Óleo diesel");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[0]).toMatchObject({
      title: "Dinheiro do mês",
      model: null,
      ready: { chart: "category_by_month", options: { months: 6, category_id: FUEL } },
    });
  });

  it("asks the harvest of a chart of the fields, and changes the crop with its harvests", async () => {
    const { fake, user } = await open([money()]);
    await user.click(button("Editar"));
    await openPanel(user, "Dinheiro do mês");
    await choose(user, "Qual gráfico", "Produtividade por talhão");
    await user.click(await screen.findByRole("combobox", { name: "Safra" }));
    expect(screen.queryByRole("option", { name: "Todas as safras" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: /^Soja 2025\/26/ }));
    await choose(user, "Qual gráfico", "Colheita por mês");
    expect(screen.getByRole("combobox", { name: "Cultura" })).toHaveTextContent("Soja");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26");
    await choose(user, "Cultura", "Milho");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Todas as safras");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[0]).toMatchObject({ ready: { chart: "harvested_by_month", options: { months: 6, crop: "corn" } } });
  });

  it("moves a chart whose account is gone, but doesn't save its options without another", async () => {
    const gone = "00000000-0000-4000-8000-00000000dead";
    const card = money({ ready: { chart: "money_in_and_out", options: { months: 6, account_id: gone } } });
    const { fake, user } = await open([card]);
    await user.click(button("Editar"));
    await openPanel(user, "Dinheiro do mês");
    await choose(user, "Período", "Últimos 12 meses");
    await user.click(button("Salvar"));
    expect((await screen.findAllByRole("alert"))[0]).toHaveTextContent("Esta conta não existe mais.");
    expect(fake.callsTo("save")).toHaveLength(0);
    await user.click(button("Desfazer"));
    await user.click(button("Fechar"));
    button("Mover: Dinheiro do mês").focus();
    await user.keyboard("{Enter}{ArrowRight}{Enter}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[0]).toMatchObject({ ready: card.ready });
  });

  it("shows under its field what the server refuses", async () => {
    const { fake, user } = await open([money()]);
    await waitFor(() => expect(region("Dinheiro do mês")).toHaveTextContent("em andamento"));
    await user.click(button("Editar"));
    fake.fail("chart", { status: 422, code: "invalid", message: "Período inválido.", field: "card/ready/options/months" });
    const panel = await openPanel(user, "Dinheiro do mês");
    await choose(user, "Período", "Últimos 12 meses");
    expect(await within(panel).findByText("Período inválido.")).toBeInTheDocument();
    expect(within(region("Dinheiro do mês")).queryByRole("button", { name: /Tentar de novo/ })).not.toBeInTheDocument();
  });

  it("asks for the changed charts first, two at a time, and drops the ones given up", async () => {
    const { fake, user } = await open([aCard(1, { title: "Saldo" })]);
    await screen.findByText("R$ 182.340,55");
    await user.click(button("Editar"));
    await user.click(await screen.findByRole("button", { name: "Adicionar" }));
    const release = fake.hold("chart");
    for (const name of [/^Sobra do mês/, /^Despesas por mês/, /^Caixa previsto por mês/, /^Saldo por conta/]) {
      await addChart(user, name);
    }
    await settle();
    expect(askedCharts(fake)).toEqual(["money_left_by_month", "expenses_by_month"]);
    await user.click(button("Desfazer"));
    await user.click(button("Desfazer"));
    await act(async () => release());
    await waitFor(() => expect(region("Despesas por mês")).not.toHaveTextContent("Carregando"));
    await settle();
    expect(askedCharts(fake)).toEqual(["money_left_by_month", "expenses_by_month"]);
  });

  it("tries a busy preview again by itself once, and then offers it", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const fake = fakeDashboard([aCard(1, { title: "Saldo" })]);
    fake.catalog = catalogWithCharts();
    renderInCompany(<DashboardPage />);
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await user.click(await screen.findByRole("button", { name: "Adicionar" }));
    await user.click(await screen.findByRole("button", { name: /^Sobra do mês/ }));
    const gallery = screen.getByRole("complementary", { name: "Adicionar" });
    await waitFor(() => expect(gallery).toHaveTextContent("em andamento"));
    fake.fail("chart", { status: 503, code: "busy", message: "Ocupado." });
    await user.click(within(gallery).getByRole("button", { name: "Adicionar" }));
    await waitFor(() => expect(askedCharts(fake)).toHaveLength(1));
    expect(screen.queryByRole("button", { name: "Tentar de novo: Sobra do mês" })).not.toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(2_100));
    const retry = await screen.findByRole("button", { name: "Tentar de novo: Sobra do mês" });
    expect(askedCharts(fake)).toHaveLength(2);
    fake.recover("chart");
    await user.click(retry);
    await waitFor(() => expect(region("Sobra do mês")).toHaveTextContent("em andamento"));
  });

  it("goes on showing the chart of the edit when another tab changed it, and the save says so", async () => {
    const first = money();
    const { fake, user } = await open([first]);
    fake.chartMeta = { version: 3 };
    await waitFor(() => expect(region("Dinheiro do mês")).toHaveTextContent("Entradas"));
    await user.click(button("Editar"));
    await screen.findByRole("button", { name: "Salvar" });
    fake.dashboard = { version: 4, cards: [{ ...first, ready: { chart: "expenses_by_month", options: { months: 6 } } }] };
    fake.chartMeta = { version: 4 };
    await user.click(await screen.findByRole("button", { name: "Adicionar" }));
    await addChart(user, /^Sobra do mês/);
    await waitFor(() => expect(region("Sobra do mês")).toHaveTextContent("em andamento"));
    expect(region("Dinheiro do mês")).toHaveTextContent("Entradas");
    await user.click(button("Salvar"));
    const dialog = await screen.findByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" });
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(region("Dinheiro do mês")).toHaveTextContent("Entradas");
    expect(region("Sobra do mês")).toBeInTheDocument();
  });

  it("never draws the answer of another tab's chart under the title of the edit", async () => {
    const [first, second] = [money(), money({ id: cardId(3), title: "Longe" })];
    const fake = fakeDashboard([first, second]);
    fake.chartMeta = { version: 3 };
    const release = fake.hold("chart");
    renderInCompany(<DashboardPage />);
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    view.hide(cardId(3));
    await userEvent.click(button("Editar"));
    await act(async () => release());
    await waitFor(() => expect(region("Dinheiro do mês")).toHaveTextContent("em andamento"));
    fake.dashboard = { version: 4, cards: [first, { ...second, ready: { chart: "expenses_by_month", options: { months: 6 } } } as LayoutCard] };
    fake.chartMeta = { version: 4 };
    view.show(cardId(3));
    await waitFor(() => expect(region("Longe")).toHaveTextContent("Entradas"));
    expect(region("Longe")).not.toHaveTextContent("Despesas");
    expect(fake.callsTo("chart").at(-1)?.body).toMatchObject({ card: { ready: second.ready } });
  });

  it.each([
    ["product", "Produto", "Este produto", { chart: "own_stock_by_month", options: { months: 6, product_id: GONE } }],
    ["category", "Categoria", "Esta categoria não existe mais.", { chart: "category_by_month", options: { months: 6, category_id: GONE } }],
  ] as const)("says in the panel that the %s is gone, also to who can't see the payroll", async (_, field, text, ready) => {
    const fake = fakeDashboard([money({ ready })]);
    fake.catalog = catalogWithCharts();
    fake.chart = () => aChartValue(null, { state: "unavailable", unit: null, reason: { code: "record_removed" } as never });
    renderInCompany(<DashboardPage />, {
      membership: restrictedTo("account:read", "transaction:read", "title:read", "category:read", "product:read", "harvest:read", "stock_balance:read"),
    });
    const user = userEvent.setup();
    await waitFor(() => expect(region("Dinheiro do mês")).not.toHaveTextContent("Carregando"));
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await openPanel(user, "Dinheiro do mês");
    expect(await screen.findByRole("combobox", { name: field })).toHaveAccessibleDescription(expect.stringContaining(text));
  });

  it("gives back the model of a saved chart that was changed and changed back", async () => {
    const { user } = await open([money({ model: "chart_small", grid: { x: 0, y: 0, w: 8, h: 6 } })]);
    await user.click(button("Editar"));
    await openPanel(user, "Dinheiro do mês");
    await choose(user, "Qual gráfico", "Sobra do mês");
    expect(button("Salvar")).toBeEnabled();
    await choose(user, "Qual gráfico", "Entradas e saídas por mês");
    expect(button("Salvar")).toBeDisabled();
  });

  it("keeps the model chosen in this edit when the chart is changed and changed back", async () => {
    const { fake, user } = await open([money({ grid: { x: 0, y: 0, w: 8, h: 6 } })]);
    await user.click(button("Editar"));
    await user.click(button("Ações do card Dinheiro do mês"));
    await user.click(await screen.findByRole("button", { name: "Resumido" }));
    await user.click(button("Detalhes do gráfico"));
    await choose(user, "Qual gráfico", "Sobra do mês");
    await choose(user, "Qual gráfico", "Entradas e saídas por mês");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[0]).toMatchObject({ model: "chart_small", ready: { chart: "money_in_and_out" } });
  });

  it("keeps the numbers of the edit when another tab removed a chart and changed a number", async () => {
    const number = aCard(1, { title: "Saldo" });
    const fake = fakeDashboard([number, money()]);
    const release = fake.hold("chart");
    renderInCompany(<DashboardPage />);
    await waitFor(() => expect(region("Saldo")).toHaveTextContent("182.340,55"));
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    await userEvent.click(button("Editar"));
    fake.dashboard = { version: 4, cards: [{ ...number, title: "Contas a pagar" }] };
    fake.values[cardId(1)] = { value: "999.00" };
    await act(async () => release());
    await waitFor(() => expect(fake.callsTo("values")).toHaveLength(2));
    await settle();
    expect(region("Saldo")).toHaveTextContent("182.340,55");
    await userEvent.click(button("Cancelar"));
    await waitFor(() => expect(region("Contas a pagar")).toHaveTextContent("999,00"));
  });

  it("adds, moves, resizes and changes a chart in one save", async () => {
    const { fake, user } = await open([aCard(1, { title: "Saldo" })]);
    await user.click(button("Editar"));
    await user.click(await screen.findByRole("button", { name: "Adicionar" }));
    await addChart(user, /^Sobra do mês/);
    button("Mover: Sobra do mês").focus();
    await user.keyboard("{Enter}{ArrowRight}{Shift>}{ArrowDown}{/Shift}{Enter}");
    await openPanel(user, "Sobra do mês");
    await choose(user, "Período", "Últimos 12 meses");
    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(1);
    expect(saved(fake)[1]).toMatchObject({
      grid: { x: 5, y: 0, w: 6, h: 5 },
      ready: { chart: "money_left_by_month", options: { months: 12 } },
    });
  });

  it("keeps a chart the member may not read, which can be moved and saved", async () => {
    const card = money();
    const { fake, user } = await open([card]);
    fake.chart = () => aChartValue(null, { state: "no_permission", unit: null });
    await waitFor(() => expect(region("Dinheiro do mês")).toHaveTextContent(/permissão/));
    await user.click(button("Editar"));
    await screen.findByRole("button", { name: "Salvar" });
    expect(region("Dinheiro do mês")).toHaveTextContent(/permissão/);
    button("Mover: Dinheiro do mês").focus();
    await user.keyboard("{Enter}{ArrowRight}{Enter}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[0]).toMatchObject({ ready: card.ready, title: card.title });
  });
});
