import { expect, test, type Page } from "@playwright/test";

import type { Formula, LayoutCard } from "@/features/dashboard/api/types";
import { aChartCard, aSampleValue, catalogWithCharts } from "@/features/dashboard/test/chart-factories";
import {
  aCard,
  aCatalog,
  aValue,
  anUnsupportedCard,
  BALANCE,
  cardId,
  IDS,
  PAYABLE,
  RECEIVABLE,
} from "@/features/dashboard/test/dashboard-factories";
import { aCompany, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const NOTHING = { value: null, unit: null };
const CORN = { id: IDS.cornHarvest, name: "Milho 2026/27", crop: "milho" };
const SECOND_CORN = { id: IDS.cornSecond, name: "Milho safrinha 2027", crop: "milho" };
const CORN_STOCK: Formula = { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } };
const SOY_STOCK: Formula = {
  metric: "inventory.stock",
  params: { product_id: IDS.soy, harvest: "current", season: "first" },
};

const CARDS = [
  aCard(1, { title: "Saldo das contas" }),
  aCard(2, { title: "A pagar em aberto, com um título comprido o bastante", formula: PAYABLE }),
  aCard(3, { title: "Estoque · Milho", width: 2, formula: CORN_STOCK }),
  aCard(4, { title: "Contas e estoque", formula: { op: "add", args: [BALANCE, SOY_STOCK] } }),
  aCard(5, { title: "Dado reservado" }),
  aCard(6, { title: "Preço da soja" }),
  aCard(7, { title: "Cálculo com falha" }),
  aCard(8, { title: "Relação", formula: { op: "div", args: [BALANCE, RECEIVABLE] } }),
];

const VALUES = [
  aValue({ id: cardId(1) }),
  aValue({ id: cardId(2), value: "-9876543210.99" }),
  aValue({
    ...NOTHING,
    id: cardId(3),
    harvests: [CORN, SECOND_CORN],
    lines: [
      { harvest: CORN, value: "1200.00", unit: "sc" },
      { harvest: SECOND_CORN, value: "800.00", unit: "sc" },
    ],
  }),
  aValue({ id: cardId(4), unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "sc"] }] }),
  aValue({ ...NOTHING, id: cardId(5), state: "no_permission" }),
  aValue({
    ...NOTHING,
    id: cardId(6),
    state: "unavailable",
    reason: { code: "no_board_price", product_id: IDS.soy },
  }),
  aValue({ ...NOTHING, id: cardId(7), state: "failed" }),
  aValue({ ...NOTHING, id: cardId(8), state: "division_by_zero" }),
];

const restricted = aCompany({
  id: "c-panel",
  membership: {
    member_id: "m-panel",
    role: "restricted",
    permissions: ["account:read"],
    effective_permissions: ["account:read"],
  },
});

async function open(page: Page, path: string, cards: LayoutCard[] = CARDS, company = owner, extra: Handlers = {}) {
  await mockApi(page, {
    ...signedIn({ companies: [company] }),
    "GET /dashboard": () => ({ status: 200, body: { data: { version: 1, cards } } }),
    "GET /dashboard/values": () => ({
      status: 200,
      body: { data: { version: 1, evaluated_at: "2026-12-24T17:32:00Z", cards: VALUES } },
    }),
    "GET /dashboard/catalog": () => ({ status: 200, body: { data: aCatalog() } }),
    "POST /dashboard/preview": () => ({ status: 200, body: { data: aValue() } }),
    ...extra,
  });
  await storeActiveCompany(page, company.id);
  await page.goto(path);
  await waitForHydration(page);
}

async function expectClean(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

const CHART_CARDS = [
  aCard(1, { title: "Saldo das contas" }),
  aChartCard("money_in_and_out", { id: cardId(2), title: "Entradas e saídas por mês" }),
  aChartCard("expenses_by_category", { id: cardId(3), title: "Despesas por categoria" }),
  aChartCard("account_balance_by_month", { id: cardId(4), title: "Fora da tela" }),
];

const LAST_CHARTS = [
  aChartCard("withdrawals_by_month", { id: cardId(1), title: "Retiradas por mês · Soja", grid: { x: 0, y: 0, w: 8, h: 6 } }),
  aChartCard("harvested_by_month", { id: cardId(2), title: "Colheita por mês · Soja", grid: { x: 0, y: 6, w: 8, h: 6 } }),
  aChartCard("field_cost_per_hectare", { id: cardId(3), title: "Custo por hectare", grid: { x: 0, y: 12, w: 6, h: 5 } }),
  aChartCard("field_yield_per_hectare", { id: cardId(4), title: "Produtividade", grid: { x: 6, y: 12, w: 6, h: 5 } }),
];

function chartHandlers(asked: string[], cards: readonly LayoutCard[] = CHART_CARDS): Handlers {
  return {
    "GET /dashboard/catalog": () => ({ status: 200, body: { data: catalogWithCharts() } }),
    "POST /dashboard/charts/preview": (request) => {
      const body = request.postDataJSON() as { card_id?: string; card?: LayoutCard };
      const card = body.card ?? cards.find(({ id }) => id === body.card_id);
      asked.push(card?.id ?? "");
      const id = card?.kind === "chart" ? card.ready.chart : "money_in_and_out";
      return {
        status: 200,
        body: {
          data: { ...aSampleValue(id), id: card?.id },
          meta: { version: 1, evaluated_at: "2026-12-24T17:30:00Z" },
        },
      };
    },
  };
}

test.describe("#80 the custom dashboard", () => {
  test("draws the charts near the screen, and the others as they come", async ({ page }) => {
    const asked: string[] = [];
    await page.setViewportSize({ width: 360, height: 400 });
    await open(page, "/painel", CHART_CARDS, owner, chartHandlers(asked));
    const last = page.getByRole("region", { name: "Fora da tela" });
    await page.getByRole("region", { name: "Entradas e saídas por mês" }).scrollIntoViewIfNeeded();
    await expect(page.getByRole("region", { name: "Entradas e saídas por mês" }).getByText("dez/26").first()).toBeVisible();
    expect(asked).not.toContain(cardId(4));
    await last.scrollIntoViewIfNeeded();
    await expect(last.getByText("R$ 195.331,00").first()).toBeVisible();
    expect(new Set(asked).size).toBe(asked.length);
    await expect(page.getByText("Atualizado às 14:30", { exact: true })).toBeVisible();
    await expectClean(page);
  });

  for (const width of [390, 1440]) {
    test(`draws the withdrawals, the harvest and the fields at ${width} px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await open(page, "/painel", LAST_CHARTS, owner, chartHandlers([], LAST_CHARTS));
      const region = async (title: string) => {
        const card = page.getByRole("region", { name: title, exact: true });
        await card.scrollIntoViewIfNeeded();
        await expect(card.getByText("Carregando gráfico…")).toHaveCount(0);
        return card;
      };
      const thisMonth = (card: Awaited<ReturnType<typeof region>>) => card.getByRole("row").filter({ hasText: "(em andamento)" });
      const bar = (card: Awaited<ReturnType<typeof region>>, name: string) => card.getByRole("listitem").filter({ hasText: name });

      await expect(thisMonth(await region("Retiradas por mês · Soja"))).toContainText("120,50 sc");
      const harvested = await region("Colheita por mês · Soja");
      await expect(thisMonth(harvested)).toContainText("310,00 sc");
      await expect(harvested.getByText("Soja · Todas as safras · Últimos 6 meses", { exact: true })).toBeVisible();
      const cost = await region("Custo por hectare");
      await expect(bar(cost, "Sede · Fazenda Exemplo")).toContainText("R$ 2.700,00/ha");
      await expect(cost.getByText("Mais 2 talhões fora do gráfico.")).toBeVisible();
      await expect(bar(await region("Produtividade"), "Talhão 3")).toContainText("68,42 sc/ha");
      await expectClean(page);
    });
  }

  test("builds a chart with the keyboard", async ({ page }) => {
    await open(page, "/painel/novo", CHART_CARDS, owner, chartHandlers([]));
    await page.getByRole("radio", { name: "Número", exact: true }).focus();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("radio", { name: "Gráfico", exact: true })).toBeChecked();
    await page.getByRole("combobox", { name: "Qual gráfico" }).focus();
    await page.keyboard.press("Enter");
    const option = page.getByRole("option", { name: "Despesas por categoria" });
    await expect(option).toBeVisible();
    await page.keyboard.type("Despesas por cat");
    await expect(option).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Título" })).toHaveValue("Despesas por categoria");
    await expect(page.getByRole("region", { name: "Prévia do card" }).getByText("Óleo diesel").first()).toBeVisible();
    await expectClean(page);
  });

  test("shows every kind of card, and edits the dashboard", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/painel");
    await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
    await expect(page.getByText("1.200,00 sc", { exact: true })).toBeVisible();
    await expect(page.getByText("Falta a lousa de Soja.")).toBeVisible();
    await expect(page.getByText("Divisão por zero.")).toBeVisible();
    await expectClean(page);

    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await expect(page.getByRole("button", { name: "Salvar", exact: true })).toBeDisabled();
    await expectClean(page);
    await page.getByRole("button", { name: "Cancelar", exact: true }).click();
    await expect(page.getByRole("button", { name: "Editar", exact: true })).toBeFocused();
  });

  test("shows a card of a newer version among the others", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/painel", [CARDS[0], anUnsupportedCard(9), CARDS[1]]);
    const card = page.getByRole("region", { name: "Vendas por mês" });
    await expect(card).toContainText("Esta versão do sistema não mostra este card. Recarregue a página. O card continua salvo.");
    await expect(page.getByText("R$ 182.340,55", { exact: true })).toBeVisible();
    await expectClean(page);

    await page.goto(`/painel/${cardId(9)}`);
    await waitForHydration(page);
    await expect(page.getByRole("heading", { name: "Vendas por mês" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar ao dashboard" })).toBeVisible();
    await expectClean(page);
  });

  test("lands a member with a card and no notice on the same page", async ({ page }) => {
    await open(page, "/", CARDS, restricted);
    await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
    await expect(page).toHaveURL(/\/$/);
    await expect(page).toHaveTitle(/^Dashboard · /);
    await expect(page.getByRole("heading", { level: 2 })).toHaveText(["Cards"]);
  });

  test("opens empty, and fills by the button", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/painel", [], owner, {
      "POST /dashboard/suggestions": () => ({
        status: 200,
        body: { data: { version: 1, cards: CARDS }, meta: { truncated: false } },
      }),
    });
    await expect(page.getByRole("heading", { name: "Seu dashboard está vazio." })).toBeVisible();
    await expectClean(page);
    await page.getByRole("button", { name: "Usar cards prontos" }).click();
    await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
    await expect(page.getByRole("region", { name: "Saldo das contas" })).toBeVisible();
    await expectClean(page);
  });

  test("says when it could not fill the dashboard, and when nothing has a value yet", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await open(page, "/painel", [], owner, {
      "POST /dashboard/suggestions": () => {
        attempts += 1;
        return attempts === 1
          ? { status: 500, body: errorBody("internal", "Erro interno.") }
          : { status: 200, body: { data: { version: 0, cards: [] }, meta: { truncated: false } } };
      },
    });
    await page.getByRole("button", { name: "Usar cards prontos" }).click();
    await expect(page.getByText("Não foi possível montar o seu dashboard.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Adicionar card" })).toBeVisible();
    await expectClean(page);
    await page.getByRole("region", { name: "Cards", exact: true }).getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("heading", { name: "Ainda não há números para mostrar." })).toBeVisible();
    await expectClean(page);
    expect(attempts).toBe(2);
  });

  test("builds a new card from one choice", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/painel/novo");
    await expect(page.getByRole("textbox", { name: "Fórmula" })).toBeFocused();
    await page.keyboard.type("saldo");
    await page.getByRole("option", { name: "Saldo das contas R$" }).click();
    await expect(page.getByRole("textbox", { name: "Título" })).toHaveValue("Saldo das contas");
    await expect(page.getByRole("region", { name: "Prévia do card" }).getByText("R$ 182.340,55", { exact: true })).toBeVisible();
    await expectClean(page);
  });

  test("writes a function over another card in a stored formula", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/painel/${cardId(4)}`);
    await expect(page.getByRole("textbox", { name: "Título" })).toBeFocused();
    const formula = page.getByRole("textbox", { name: "Fórmula" });
    await expect(formula).toHaveText("=Saldo das contas+Estoque · Soja · safra atual, 1ª safra");
    await formula.click();
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.type("=maximo(relaç");
    await page.getByRole("option", { name: /^Card: Relação/ }).click();
    await page.keyboard.type(";0)");
    await expect(formula.getByRole("img", { name: "Card: Relação" })).toBeVisible();
    await expect(page.getByRole("region", { name: "Prévia do card" })).toContainText("=MÁXIMO([Card: Relação];0)");
    await expectClean(page);

    await page.keyboard.type("+");
    await expect(page.getByText("Falta um número depois de +.")).toBeVisible();
    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(formula).toBeFocused();
    await expectClean(page);
  });

  test("names who uses a card before removing it", { tag: "@visual" }, async ({ page }) => {
    const half = aCard(9, { title: "Metade", formula: { op: "div", args: [{ card: cardId(1) }, { const: "2" }] } });
    await open(page, "/painel", [CARDS[0], half]);
    await page.getByRole("button", { name: "Ações do card Saldo das contas" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover o card Saldo das contas?" })).toContainText(
      "1 card usa este na fórmula e vai parar de mostrar o valor: Metade.",
    );
    await expectClean(page);
  });
});
