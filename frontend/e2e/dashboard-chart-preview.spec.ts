import { expect, test, type Page } from "@playwright/test";

import type { LayoutCard } from "@/features/dashboard/api/types";
import { aSampleValue, catalogWithCharts } from "@/features/dashboard/test/chart-factories";
import { aCard, aValue, cardId } from "@/features/dashboard/test/dashboard-factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const MONEY = "Entradas e saídas por mês";
const CARDS: LayoutCard[] = [1, 2, 3, 4].map((id) => aCard(id, { title: `Número ${id}` }));

async function openGallery(page: Page): Promise<string[]> {
  const asked: string[] = [];
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /dashboard": () => ({ status: 200, body: { data: { version: 1, cards: CARDS } } }),
    "GET /dashboard/values": () => ({
      status: 200,
      body: {
        data: {
          version: 1,
          evaluated_at: "2026-12-24T17:32:00Z",
          cards: CARDS.map((_, index) => aValue({ id: cardId(index + 1) })),
        },
      },
    }),
    "GET /dashboard/catalog": () => ({ status: 200, body: { data: catalogWithCharts() } }),
    "POST /dashboard/charts/preview": (request) => {
      const { card } = request.postDataJSON() as { card: LayoutCard };
      const chart = card.kind === "chart" ? card.ready.chart : "money_in_and_out";
      asked.push(chart);
      return {
        status: 200,
        body: { data: { ...aSampleValue(chart), id: card.id }, meta: { version: 1, evaluated_at: "2026-12-24T17:32:00Z" } },
      };
    },
  });
  await storeActiveCompany(page, owner.id);
  await page.goto("/painel");
  await waitForHydration(page);
  await page.getByRole("button", { name: "Editar", exact: true }).click();
  await page.getByRole("button", { name: "Adicionar", exact: true }).click();
  return asked;
}

test.describe("a chart seen before it is added (G15)", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [360, 1024, 1440]) {
      test(`previews with the keyboard, goes back and adds, at ${width} px in ${colorScheme}`, async ({ page }, info) => {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.setViewportSize({ width, height: 900 });
        const asked = await openGallery(page);
        const gallery = page.getByRole("complementary", { name: "Adicionar" });
        const line = gallery.getByRole("button", { name: `${MONEY} gráfico de colunas` });
        const add = gallery.getByRole("button", { name: "Adicionar", exact: true });
        const onGrid = page.locator("[data-grid]").getByRole("region", { name: MONEY, exact: true });
        await expect(line).toBeVisible();
        const gridWidth = (await page.locator("[data-grid]").boundingBox())!.width;
        expect(await wcagViolations(page)).toEqual([]);
        expect(asked).toEqual([]);

        await line.focus();
        await page.keyboard.press("Enter");
        await expect(gallery.getByRole("heading", { name: MONEY })).toBeFocused();
        await expect(gallery.getByText("Quanto entrou e quanto saiu em cada mês.")).toBeVisible();
        await expect(gallery.locator('[data-slot="chart-column"]').first()).toBeVisible();
        await add.scrollIntoViewIfNeeded();
        await expect(add).toBeInViewport({ ratio: 1 });
        await expect(onGrid).toHaveCount(0);
        expect(asked).toEqual(["money_in_and_out"]);
        expect((await page.locator("[data-grid]").boundingBox())!.width, "the grid keeps its width").toBe(gridWidth);
        expect(await gallery.evaluate((panel) => panel.scrollWidth - panel.clientWidth)).toBeLessThanOrEqual(0);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        expect(await wcagViolations(page)).toEqual([]);
        if (width === 360) {
          for (const target of [add, gallery.getByRole("button", { name: "Voltar" })]) {
            expect((await target.boundingBox())!.height).toBeGreaterThanOrEqual(44);
          }
        }
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-preview.png`) });

        await page.keyboard.press("Escape");
        await expect(line).toBeFocused();
        await expect(onGrid).toHaveCount(0);

        await page.keyboard.press("Enter");
        await expect(gallery.getByRole("heading", { name: MONEY })).toBeFocused();
        await page.keyboard.press("Tab");
        await expect(add).toBeFocused();
        await page.keyboard.press("Enter");
        await expect(onGrid).toHaveCount(1);
        await expect(onGrid).toBeInViewport();
        await expect(line).toBeFocused();
      });

      test(`asks for the product before it draws, at ${width} px in ${colorScheme}`, async ({ page }, info) => {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.setViewportSize({ width, height: 900 });
        const asked = await openGallery(page);
        const gallery = page.getByRole("complementary", { name: "Adicionar" });
        await gallery.getByRole("button", { name: /^Estoque por mês/ }).click();
        await gallery.getByRole("button", { name: "Adicionar", exact: true }).click();
        const product = gallery.getByRole("combobox", { name: "Produto" });
        await expect(gallery.getByText("Falta escolher o produto em Estoque por mês.")).toBeVisible();
        await expect(product).toBeFocused();
        expect(asked).toEqual([]);
        expect(await wcagViolations(page)).toEqual([]);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-missing.png`) });
        await product.click();
        await page.getByRole("option", { name: "Milho", exact: true }).click();
        await expect(gallery.locator('[data-slot="chart-column"]').first()).toBeVisible();
        expect(asked).toEqual(["own_stock_by_month"]);
      });
    }
  }

  test("shows how each model looks, and marks the chosen one", async ({ page }, info) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openGallery(page);
    const gallery = page.getByRole("complementary", { name: "Adicionar" });
    await gallery.getByRole("button", { name: new RegExp(`^${MONEY}`) }).click();
    await gallery.getByRole("button", { name: "Adicionar", exact: true }).click();
    await page.getByRole("button", { name: `Ações do card ${MONEY}` }).click();
    const models = page.getByRole("group", { name: "Modelo" }).getByRole("button");
    await expect(models).toHaveCount(3);
    for (const model of await models.all()) {
      const drawing = (await model.locator('[data-slot="drawing"]').boundingBox())!;
      expect([Math.round(drawing.width), Math.round(drawing.height)]).toEqual([40, 20]);
    }
    await expect(models.nth(0)).toHaveAccessibleName("Gráfico e tabela precisa de 8 por 6");
    await expect(models.nth(1)).toHaveAttribute("aria-pressed", "true");
    await expect(models.nth(1).locator("svg")).toHaveCount(2);
    expect(await wcagViolations(page)).toEqual([]);
    await page.screenshot({ path: info.outputPath("models.png") });
  });
});
