import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Toaster } from "sonner";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { ChartCard } from "../api/chart-types";
import type { LayoutCard, LayoutInput } from "../api/types";
import { cardsInPlace, inPhoneOrder } from "../lib/grid/placed-cards";
import { aChartCard, aChartValue, catalogWithCharts, FUEL } from "../test/chart-factories";
import { aCard, anUnsupportedCard, cardId, IDS } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { CardEditor } from "./card-editor";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const USER_ID = "00000000-0000-4000-8000-0000000000a1";

beforeAll(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
});

function open(id: string | null = null, membership?: ReturnType<typeof restrictedTo>) {
  const view = renderInCompany(
    <>
      <CardEditor cardId={id} />
      <Toaster />
    </>,
    { userId: USER_ID, membership },
  );
  return { user: userEvent.setup(), ...view };
}

const button = (name: string) => screen.getByRole("button", { name });
const title = () => screen.getByRole("textbox", { name: "Título" });
const preview = () => screen.getByRole("region", { name: "Prévia do card" });
const choose = async (user: ReturnType<typeof userEvent.setup>, field: string, option: string | RegExp) => {
  await user.click(await screen.findByRole("combobox", { name: field }));
  await user.click(await screen.findByRole("option", { name: option }));
};
const savedCards = (fake: ReturnType<typeof fakeDashboard>) =>
  (fake.callsTo("save").at(-1)?.body as LayoutInput | undefined)?.cards;

const drawn = (cards: readonly LayoutCard[]) => cardsInPlace(cards).map(({ id, x, y, w, h }) => ({ id, x, y, w, h }));

function withCharts(cards: Parameters<typeof fakeDashboard>[0] = []) {
  const fake = fakeDashboard(cards);
  fake.catalog = catalogWithCharts();
  return fake;
}

describe("a new chart", () => {
  it("starts from a number, and shows the first chart when asked for one", async () => {
    const fake = withCharts();
    const { user, container } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    expect(title()).toHaveValue("Entradas e saídas por mês");
    expect(screen.queryByRole("textbox", { name: "Fórmula" })).not.toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Tamanho" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Médio" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Formato" })).not.toBeInTheDocument();
    await waitFor(() => expect(preview()).toHaveTextContent("Entradas"));
    await waitFor(() => expect(preview()).toHaveTextContent("Atualizado agora"));
    expect(await seriousAxeViolations(container)).toEqual([]);
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(savedCards(fake)).toEqual([
      {
        id: expect.any(String),
        kind: "chart",
        title: "Entradas e saídas por mês",
        width: 2,
        ready: { chart: "money_in_and_out", options: { months: 6 } },
        grid: { x: 0, y: 0, w: 6, h: 4 },
      },
    ]);
  });

  it.each([
    ["Sobra do mês", { x: 0, y: 6, w: 6, h: 4 }],
    ["Despesas por categoria", { x: 0, y: 6, w: 6, h: 5 }],
  ])("lands at its starting size, and the cards without a place stay where they are drawn: %s", async (name, grid) => {
    const before = [aCard(1), aCard(2, { width: 2 }), anUnsupportedCard(9), aCard(3, { width: 3 })];
    const fake = withCharts(before);
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(user, "Qual gráfico", name);
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(savedCards(fake)).toEqual([
      { ...before[0], grid: { x: 0, y: 0, w: 4, h: 2 } },
      { ...before[1], grid: { x: 4, y: 0, w: 8, h: 2 } },
      { ...before[2], grid: { x: 0, y: 2, w: 8, h: 2 } },
      { ...before[3], grid: { x: 0, y: 4, w: 12, h: 2 } },
      expect.objectContaining({ kind: "chart", title: name, grid }),
    ]);
    expect(drawn(fake.dashboard.cards).slice(0, -1)).toEqual(drawn(before));
  });

  it("goes last on the phone and moves nobody, with places and an order of their own", async () => {
    const before = [aCard(1, { grid: { x: 6, y: 4, w: 4, h: 3 }, phone: 1 }), aCard(2, { phone: 0 }), aCard(3)];
    const fake = withCharts(before);
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    const after = fake.dashboard.cards;
    expect(drawn(after).slice(0, -1)).toEqual(drawn(before));
    expect(inPhoneOrder(cardsInPlace(after)).map(({ id }) => id)).toEqual([
      cardId(2),
      cardId(1),
      cardId(3),
      after.at(-1)?.id,
    ]);
    expect(after.map(({ phone }) => phone)).toEqual([1, 0, undefined, undefined]);
  });

  it("takes its place among the current cards when the dashboard changed elsewhere", async () => {
    const fake = withCharts([aCard(1)]);
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    const elsewhere = aCard(2, { grid: { x: 0, y: 0, w: 12, h: 3 } });
    fake.dashboard = { version: 9, cards: [elsewhere] };
    await user.click(button("Salvar card"));
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/^O dashboard mudou em outra tela\./)).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(2));
    expect(savedCards(fake)).toEqual([
      elsewhere,
      expect.objectContaining({ kind: "chart", grid: { x: 0, y: 3, w: 6, h: 4 } }),
    ]);
  });

  it("sends only the options that the chart takes, with a title of its own", async () => {
    const fake = withCharts();
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(user, "Conta", "Banco Exemplo");
    expect(title()).toHaveValue("Entradas e saídas por mês · Banco Exemplo");
    await choose(user, "Qual gráfico", "Despesas por categoria");
    expect(title()).toHaveValue("Despesas por categoria");
    await choose(user, "Período", "Este ano");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(savedCards(fake)).toHaveLength(1));
    expect(savedCards(fake)?.[0]).toMatchObject({
      ready: { chart: "expenses_by_category", options: { period: "this_year" } },
    });
    expect((savedCards(fake)?.[0] as ChartCard).ready.options).toEqual({ period: "this_year" });
  });

  it("asks for the category before anything is calculated or saved", async () => {
    const fake = withCharts();
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(user, "Qual gráfico", "Uma categoria por mês");
    expect(preview()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    const asked = fake.callsTo("chart").length;
    await user.click(button("Salvar card"));
    const category = screen.getByRole("combobox", { name: "Categoria" });
    await waitFor(() => expect(category).toHaveAccessibleDescription("Escolha a categoria."));
    expect(category).toHaveFocus();
    expect(fake.callsTo("chart")).toHaveLength(asked);
    expect(fake.callsTo("save")).toHaveLength(0);
    await choose(user, "Categoria", "Óleo diesel");
    expect(title()).toHaveValue("Óleo diesel por mês");
    await waitFor(() => expect(preview()).toHaveTextContent("Pago"));
  });

  it("keeps the formula typed when the member goes to the charts and comes back", async () => {
    withCharts([aCard(2, { title: "Outro" })]);
    const { user } = open();
    fireEvent.paste(await screen.findByRole("textbox", { name: "Fórmula" }), {
      clipboardData: { getData: (type: string) => (type === "text/plain" ? "2+3" : ""), types: ["text/plain"], files: [], items: [] },
    });
    expect(screen.getByRole("textbox", { name: "Fórmula" })).toHaveTextContent("=2+3");
    await user.click(screen.getByRole("radio", { name: "Gráfico" }));
    expect(screen.queryByRole("textbox", { name: "Fórmula" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Número" }));
    expect(screen.getByRole("textbox", { name: "Fórmula" })).toHaveTextContent("=2+3");
    expect(screen.getByRole("radio", { name: "Pequeno" })).toBeChecked();
  });

  it("starts a grain chart with the first grain product, and offers its harvests", async () => {
    const fake = withCharts();
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    expect(screen.queryByRole("combobox", { name: "Produto" })).not.toBeInTheDocument();
    await choose(user, "Qual gráfico", "Compras e vendas de grão por mês");
    expect(title()).toHaveValue("Compras e vendas de grão por mês · Milho");
    await user.click(screen.getByRole("combobox", { name: "Produto" }));
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["Milho", "Soja"]);
    await user.click(screen.getByRole("option", { name: "Soja" }));
    await choose(user, "Safra", /^Soja 2026\/27/);
    expect(title()).toHaveValue("Compras e vendas de grão por mês · Soja · Soja 2026/27");
    await waitFor(() => expect(preview()).toHaveTextContent("sc"));
    await user.click(button("Salvar card"));
    await waitFor(() => expect(savedCards(fake)).toHaveLength(1));
    expect((savedCards(fake)?.[0] as ChartCard).ready).toEqual({
      chart: "grain_trades_by_month",
      options: { months: 6, product_id: IDS.soy, harvest: IDS.soyHarvest },
    });
  });

  it("asks for a product when the company has no grain", async () => {
    const fake = withCharts();
    fake.catalog = { ...catalogWithCharts(), products: [] };
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(user, "Qual gráfico", "Lousa por mês");
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Produto" })).toHaveAccessibleDescription("Escolha o produto."),
    );
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("asks for the harvest of a chart of the fields when the company has none", async () => {
    const fake = withCharts();
    fake.catalog = { ...catalogWithCharts(), harvests: [] };
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(user, "Qual gráfico", "Custo por hectare por talhão");
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Safra" })).toHaveAccessibleDescription("Escolha a safra."),
    );
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it.each(["harvested_by_month", "field_cost_per_hectare", "field_yield_per_hectare"] as const)(
    "asks for another harvest in a stored card of %s whose harvest was deleted",
    async (id) => {
      const card = aChartCard(id);
      const fake = withCharts([
        { ...card, ready: { ...card.ready, options: { ...card.ready.options, harvest: IDS.gone } } },
      ]);
      const { user } = open(card.id);
      const harvest = await screen.findByRole("combobox", { name: "Safra" });
      expect(harvest).toHaveAccessibleDescription("Esta safra não existe mais. Escolha outra.");
      await user.type(title(), "!");
      await user.click(button("Salvar card"));
      await waitFor(() => expect(harvest).toHaveFocus());
      expect(fake.callsTo("save")).toHaveLength(0);
      await choose(user, "Safra", /^Soja 2025\/26/);
      await user.click(button("Salvar card"));
      await waitFor(() => expect(savedCards(fake)).toHaveLength(1));
      expect((savedCards(fake)?.[0] as ChartCard).ready.options.harvest).toBe(IDS.soyPast);
    },
  );

  it("saves the crop chosen in the page of the card", async () => {
    const fake = withCharts();
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(user, "Qual gráfico", "Colheita por mês");
    await choose(user, "Cultura", "Soja");
    await choose(user, "Safra", /^Soja 2026\/27/);
    expect(title()).toHaveValue("Colheita por mês · Soja · Soja 2026/27");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(savedCards(fake)).toHaveLength(1));
    expect((savedCards(fake)?.[0] as ChartCard).ready).toEqual({
      chart: "harvested_by_month",
      options: { months: 6, crop: "soybean", harvest: IDS.soyHarvest },
    });
  });

  it("opens on the charts for who can read no number", async () => {
    const fake = withCharts();
    fake.catalog = { ...catalogWithCharts(), metrics: [] };
    open();
    expect(await screen.findByRole("combobox", { name: "Qual gráfico" })).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Número" })).not.toBeInTheDocument();
    expect(title()).toHaveValue("Entradas e saídas por mês");
  });

  it("says when there is no chart to offer", async () => {
    fakeDashboard();
    const { user } = open();
    await user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    expect(screen.getByText("Não há gráficos para o que você pode ver agora.")).toBeInTheDocument();
  });

  it("restores what was chosen", async () => {
    withCharts();
    const first = open();
    await first.user.click(await screen.findByRole("radio", { name: "Gráfico" }));
    await choose(first.user, "Qual gráfico", "Sobra do mês");
    first.unmount();
    open();
    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Qual gráfico" })).toHaveTextContent("Sobra do mês");
    expect(title()).toHaveValue("Sobra do mês");
  });
});

describe("a stored chart", () => {
  const stored = aChartCard("money_in_and_out", {
    title: "Meu caixa",
    ready: { chart: "money_in_and_out", options: { months: 12, account_id: IDS.account } },
  });

  it("opens with its choices and saves only what changed", async () => {
    const other = aCard(2, { title: "Outro" });
    const fake = withCharts([stored, other]);
    const { user } = open(cardId(1));
    expect(await screen.findByRole("combobox", { name: "Período" })).toHaveTextContent("Últimos 12 meses");
    expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Banco Exemplo");
    expect(screen.queryByRole("radio", { name: "Número" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Modelo" })).not.toBeInTheDocument();
    await choose(user, "Conta", "Todas as contas");
    expect(title()).toHaveValue("Meu caixa");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(savedCards(fake)).toHaveLength(2));
    expect(savedCards(fake)?.[0]).toEqual({ ...stored, ready: { chart: "money_in_and_out", options: { months: 12 } } });
    expect(savedCards(fake)?.[1]).toEqual(other);
  });

  it("opens, shows and saves a chart of last year", async () => {
    const ofLastYear = aChartCard("expenses_by_category", {
      title: "Despesas de 2026",
      ready: { chart: "expenses_by_category", options: { period: "last_year" } },
    });
    const fake = withCharts([ofLastYear]);
    const { user } = open(cardId(1));
    expect(await screen.findByRole("combobox", { name: "Período" })).toHaveTextContent("Ano passado");
    await user.clear(title());
    await user.type(title(), "Despesas do ano");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(savedCards(fake)).toEqual([{ ...ofLastYear, title: "Despesas do ano" }]));
  });

  it("offers the models that fit its place, the richest being the automatic one", async () => {
    const placed = { ...stored, grid: { x: 0, y: 0, w: 8, h: 6 }, model: "chart" };
    const fake = withCharts([placed]);
    const { user } = open(cardId(1));
    expect(await screen.findByRole("combobox", { name: "Modelo" })).toHaveTextContent("Gráfico");
    await choose(user, "Modelo", "Gráfico e tabela");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(savedCards(fake)?.[0]).toMatchObject({ model: null }));
  });

  it("puts what the server refuses on its field", async () => {
    const fake = withCharts([stored]);
    const { user } = open(cardId(1));
    await screen.findByRole("combobox", { name: "Conta" });
    await choose(user, "Período", "Últimos 6 meses");
    fake.fail("save", {
      status: 422,
      code: "invalid",
      message: "Escolha outra conta.",
      field: "cards/0/ready/options/account_id",
    });
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Conta" })).toHaveAccessibleDescription(/Escolha outra conta\./),
    );
  });

  it("says when its account is gone", async () => {
    withCharts([{ ...stored, ready: { chart: "money_in_and_out", options: { months: 6, account_id: FUEL } } }]);
    open(cardId(1));
    expect(await screen.findByText("Esta conta não existe mais. Escolha outra.")).toBeInTheDocument();
  });

  it("asks for another category when its own is gone, and saves nothing before", async () => {
    const card = aChartCard("category_by_month", { title: "Diesel" });
    const fake = withCharts([card]);
    const { user } = open(cardId(1));
    const category = await screen.findByRole("combobox", { name: "Categoria" });
    expect(category).toHaveAccessibleDescription("Esta categoria não existe mais. Escolha outra.");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(category).toHaveAttribute("aria-invalid", "true"));
    expect(category).toHaveAccessibleDescription("Esta categoria não existe mais. Escolha outra.");
    expect(fake.callsTo("save")).toHaveLength(0);
    await choose(user, "Categoria", "Óleo diesel");
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect(savedCards(fake)?.[0]).toMatchObject({ ready: { options: { months: 6, category_id: FUEL } } }),
    );
  });

  it("takes a category that the member can't see for hidden, and for gone only when the server says so", async () => {
    const fake = withCharts([aChartCard("category_by_month", { title: "Folha" })]);
    const hidden = restrictedTo("finance_report:read", "category:read");
    fake.chart = () => aChartValue(null, { state: "no_permission", unit: null });
    const first = open(cardId(1), hidden);
    await waitFor(() => expect(preview()).toHaveTextContent("Sem permissão para ver este dado."));
    expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveTextContent("nome oculto");
    expect(screen.queryByText("Esta categoria não existe mais. Escolha outra.")).not.toBeInTheDocument();
    first.unmount();
    fake.chart = () => aChartValue(null, { state: "unavailable", unit: null, reason: { code: "not_found" } as never });
    const { user } = open(cardId(1), hidden);
    expect(await screen.findByText("Esta categoria não existe mais. Escolha outra.")).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveAttribute("aria-invalid", "true"));
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("says that the name of its account is hidden, and keeps it", async () => {
    const fake = withCharts([stored]);
    fake.catalog = { ...catalogWithCharts(), accounts: [] };
    const { user } = open(cardId(1), restrictedTo("transaction:read"));
    expect(await screen.findByRole("combobox", { name: "Conta" })).toHaveTextContent("nome oculto");
    await choose(user, "Período", "Últimos 6 meses");
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect(savedCards(fake)?.[0]).toMatchObject({ ready: { options: { months: 6, account_id: IDS.account } } }),
    );
  });

  it("asks for another product or harvest when its own is gone", async () => {
    const options = { months: 6, product_id: IDS.gone, harvest: IDS.soyPast };
    const fake = withCharts([aChartCard("own_stock_by_month", { title: "Meu", ready: { chart: "own_stock_by_month", options } })]);
    const { user } = open(cardId(1));
    const product = await screen.findByRole("combobox", { name: "Produto" });
    expect(product).toHaveAccessibleDescription("Este produto não existe mais. Escolha outro.");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(product).toHaveAttribute("aria-invalid", "true"));
    expect(fake.callsTo("save")).toHaveLength(0);
    await choose(user, "Produto", "Milho");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Todas as safras");
    await user.click(button("Salvar card"));
    await waitFor(() =>
      expect((savedCards(fake)?.[0] as ChartCard).ready.options).toEqual({ months: 6, product_id: IDS.corn }),
    );
  });

  it("says when its harvest is gone", async () => {
    const options = { months: 6, product_id: IDS.soy, harvest: IDS.gone };
    withCharts([aChartCard("own_stock_by_month", { ready: { chart: "own_stock_by_month", options } })]);
    open(cardId(1));
    expect(await screen.findByRole("combobox", { name: "Safra" })).toHaveAccessibleDescription(
      "Esta safra não existe mais. Escolha outra.",
    );
  });

  it("offers no harvest to who can't read them, and keeps the one it has", async () => {
    const options = { months: 6, product_id: IDS.soy, harvest: IDS.soyPast };
    const fake = withCharts([
      aChartCard("own_stock_by_month", { ready: { chart: "own_stock_by_month", options } }),
      { ...aChartCard("grain_losses_by_month", { title: "Quebras" }), id: cardId(2) },
    ]);
    fake.catalog = { ...catalogWithCharts(), harvests: [] };
    const membership = restrictedTo("stock_balance:read", "product:read");
    const first = open(cardId(1), membership);
    expect(await screen.findByRole("combobox", { name: "Safra" })).toHaveTextContent("nome oculto");
    await choose(first.user, "Período", "Últimos 12 meses");
    await first.user.click(button("Salvar card"));
    await waitFor(() => expect((savedCards(fake)?.[0] as ChartCard).ready.options).toEqual({ ...options, months: 12 }));
    first.unmount();
    open(cardId(2), membership);
    expect(await screen.findByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
    expect(screen.queryByRole("combobox", { name: "Safra" })).not.toBeInTheDocument();
  });

  it("offers to try the preview again", async () => {
    const fake = withCharts([stored]);
    fake.fail("chart", { status: 500, code: "internal", message: "Erro.", times: 1 });
    const { user } = open(cardId(1));
    expect(await screen.findByText("Não foi possível calcular.")).toBeInTheDocument();
    await user.click(within(preview()).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(preview()).toHaveTextContent("Atualizado agora"));
  });
});
