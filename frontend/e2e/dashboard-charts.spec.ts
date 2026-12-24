import { expect, test, type Page } from "@playwright/test";

import type { ChartCard, Dashboard, LayoutCard } from "@/features/dashboard/api/types";
import { CHART_IDS } from "@/features/dashboard/lib/charts";
import { aChartCard, aChartCatalog, aChartValue, SAMPLE_CHARTS } from "@/features/dashboard/test/chart-factories";
import { aCard, aValue, cardId } from "@/features/dashboard/test/dashboard-factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const EVALUATED_AT = "2026-12-24T17:32:00Z";
const ALL = CHART_IDS.map((id, index) => aChartCard(index + 2, id));
const CARDS: LayoutCard[] = [aCard(1, { title: "Saldo das contas" }), ...ALL];

async function open(page: Page, path: string, cards: LayoutCard[] = CARDS) {
  let panel: Dashboard = { version: 1, cards };
  const asked: string[] = [];
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /dashboard": () => ({ status: 200, body: { data: panel } }),
    "PUT /dashboard": (request) => {
      panel = { version: panel.version + 1, cards: request.postDataJSON().cards };
      return { status: 200, body: { data: panel } };
    },
    "GET /dashboard/values": () => ({
      status: 200,
      body: { data: { version: panel.version, evaluated_at: EVALUATED_AT, cards: [aValue({ id: cardId(1) })] } },
    }),
    "GET /dashboard/catalog": () => ({ status: 200, body: { data: aChartCatalog() } }),
    "POST /dashboard/charts/preview": (request) => {
      const body = request.postDataJSON() as { card?: ChartCard; card_id?: string };
      const card = body.card ?? (panel.cards.find((item) => item.id === body.card_id) as ChartCard);
      asked.push(card.ready.chart);
      return {
        status: 200,
        body: {
          data: aChartValue(SAMPLE_CHARTS[card.ready.chart], { id: card.id }),
          meta: { version: panel.version, evaluated_at: EVALUATED_AT },
        },
      };
    },
  });
  await storeActiveCompany(page, owner.id);
  await page.goto(path);
  await waitForHydration(page);
  return asked;
}

async function expectClean(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

test.describe("#80 the money charts", () => {
  test("shows the eleven charts, each read once when it is near", { tag: "@visual" }, async ({ page }) => {
    const asked = await open(page, "/painel");
    await expect(page.getByRole("region", { name: "Entradas e saídas por mês" }).getByRole("table")).toBeVisible();
    await page.waitForLoadState("networkidle");
    expect(asked).toContain("money_in_and_out");
    expect(asked).not.toContain("category_by_month");

    for (const card of ALL) {
      const region = page.getByRole("region", { name: card.title, exact: true });
      await region.scrollIntoViewIfNeeded();
      await expect(region).toContainText("Os valores estão na");
    }
    expect([...asked].sort()).toEqual([...CHART_IDS].sort());
    await expectClean(page);

    await page.getByRole("region", { name: "Saldo das contas", exact: true }).scrollIntoViewIfNeeded();
    await page.waitForLoadState("networkidle");
    expect(asked).toHaveLength(CHART_IDS.length);
  });

  test("a medium chart fills the line when the next card does not fit", async ({ page }, info) => {
    test.skip(info.project.name !== "desktop", "The grid has three columns only on a wide screen");
    await open(page, "/painel", [ALL[0], ALL[1], aCard(1, { title: "Saldo das contas" })]);
    const width = async (name: string) =>
      (await page.getByRole("region", { name, exact: true }).boundingBox())?.width ?? 0;
    await expect(page.getByRole("region", { name: ALL[1].title }).getByRole("table")).toBeVisible();
    const [first, second, small] = [await width(ALL[0].title), await width(ALL[1].title), await width("Saldo das contas")];
    expect(first).toBeGreaterThan(second + small);
    expect(second).toBeGreaterThan(small * 1.9);
  });

  test("adds a chart with one touch", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/painel/novo", []);
    await page.getByRole("tab", { name: "Gráfico" }).click();
    await expect(page.getByRole("heading", { name: "Gráficos prontos" })).toBeVisible();
    await expectClean(page);
    await page.getByRole("button", { name: "Despesas por categoria", exact: true }).click();
    await expect(page).toHaveURL(/\/painel$/);
    await expect(page.getByRole("heading", { name: "Despesas por categoria" })).toBeFocused();
    await expect(page.getByRole("region", { name: "Despesas por categoria" })).toContainText("Outros (5 categorias)");
  });

  test("customizes a chart and does not read it again on the panel", { tag: "@visual" }, async ({ page }) => {
    const asked = await open(page, "/painel/novo", []);
    await page.getByRole("tab", { name: "Gráfico" }).click();
    await page.getByRole("button", { name: "Uma categoria por mês", exact: true }).click();
    const category = page.getByRole("combobox", { name: "Categoria" });
    await expect(category).toBeFocused();
    await category.click();
    await page.getByRole("option", { name: /Fretes/ }).click();
    await expect(page.getByRole("textbox", { name: "Título" })).toHaveValue("Fretes por mês");
    await expect(page.getByRole("region", { name: "Prévia do card" }).getByRole("table")).toBeVisible();
    await expectClean(page);

    await page.getByRole("button", { name: "Salvar card" }).click();
    await expect(page).toHaveURL(/\/painel$/);
    await expect(page.getByRole("region", { name: "Fretes por mês" }).getByRole("table")).toBeVisible();
    await page.waitForLoadState("networkidle");
    expect(asked).toEqual(["category_by_month"]);
  });
});
