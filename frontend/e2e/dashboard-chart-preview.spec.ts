import { expect, test, type Locator, type Page } from "@playwright/test";

import type { LayoutCard } from "@/features/dashboard/api/types";
import { aSampleValue, catalogWithCharts } from "@/features/dashboard/test/chart-factories";
import { aCard, aValue, cardId } from "@/features/dashboard/test/dashboard-factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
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

async function focusLastCard(page: Page, gallery: Locator): Promise<void> {
  const wide = (await gallery.boundingBox())!.width;
  await tabTo(page, page.getByRole("button", { name: "Mover: Número 3", exact: true }));
  await expect.poll(async () => (await gallery.boundingBox())!.width).toBeLessThan(wide);
}

async function clickHolding(page: Page, button: Locator): Promise<void> {
  await button.scrollIntoViewIfNeeded();
  const { x, y, width, height } = (await button.boundingBox())!;
  await page.mouse.move(x + width / 2, y + height / 2);
  await page.mouse.down();
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  const held = (await button.boundingBox())!;
  expect([held.x, held.width], "the button stays under the pointer").toEqual([x, width]);
  expect(Math.abs(held.y - y)).toBeLessThanOrEqual(2);
  await page.mouse.up();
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

  for (const name of ["Mover: Número 3", "Ações do card Número 3"]) {
    test(`never covers the focus on the last column: ${name}`, async ({ page }) => {
      await page.setViewportSize({ width: 1440, height: 900 });
      await openGallery(page);
      const gallery = page.getByRole("complementary", { name: "Adicionar" });
      await gallery.getByRole("button", { name: new RegExp(`^${MONEY}`) }).click();
      const add = gallery.getByRole("button", { name: "Adicionar", exact: true });
      const target = page.getByRole("button", { name, exact: true });
      const gridBox = async () => (await page.locator("[data-grid]").boundingBox())!;
      const before = await gridBox();
      const isCovered = async () => (await gallery.boundingBox())!.x < before.x + before.width - 1;
      await expect.poll(isCovered, "over the grid, as drawn").toBe(true);
      await add.focus();
      await tabTo(page, target);
      await expect.poll(isCovered, "beside the grid").toBe(false);
      const isOnTop = (element: Element) => {
        const { left, top, width, height } = element.getBoundingClientRect();
        return element.contains(document.elementFromPoint(left + width / 2, top + height / 2));
      };
      expect(await target.evaluate(isOnTop)).toBe(true);
      expect((await gridBox()).width).toBe(before.width);
      expect(await gallery.evaluate((panel) => panel.scrollWidth - panel.clientWidth)).toBeLessThanOrEqual(0);
      await add.focus();
      await expect.poll(isCovered, "over the grid again").toBe(true);
    });
  }

  test("stays off the card whose menu was opened with the keyboard", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openGallery(page);
    const gallery = page.getByRole("complementary", { name: "Adicionar" });
    await gallery.getByRole("button", { name: new RegExp(`^${MONEY}`) }).click();
    await expect(gallery.getByRole("heading", { name: MONEY })).toBeFocused();
    const grid = (await page.locator("[data-grid]").boundingBox())!;
    const isCovered = async () => (await gallery.boundingBox())!.x < grid.x + grid.width - 1;
    await expect.poll(isCovered).toBe(true);
    const trigger = page.getByRole("button", { name: "Ações do card Número 3", exact: true });
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const menu = page.getByRole("dialog", { name: "Ações do card Número 3" });
    await expect(menu.locator(":focus")).toHaveCount(1);
    await expect.poll(isCovered, "with the menu open").toBe(false);
    await page.keyboard.press("Escape");
    await expect(trigger).toBeFocused();
    await expect.poll(isCovered, "back on the card").toBe(false);
  });

  for (const [chart, mark] of [[MONEY, "chart-column"], ["Despesas por categoria", "chart-bar"]] as const) {
    for (const pressed of ["Voltar", "Adicionar"]) {
      test(`acts once on a click on ${pressed} with the focus on a card, in ${chart}`, async ({ page }) => {
        await page.setViewportSize({ width: 1440, height: 900 });
        await openGallery(page);
        const gallery = page.getByRole("complementary", { name: "Adicionar" });
        const line = gallery.getByRole("button", { name: new RegExp(`^${chart}`) });
        await line.click();
        await expect(gallery.locator(`[data-slot="${mark}"]`).first()).toBeVisible();
        const marks = await gallery.locator(`[data-slot="${mark}"]`).count();
        const button = gallery.getByRole("button", { name: pressed, exact: true });
        await focusLastCard(page, gallery);
        if (pressed === "Adicionar") await expect(button, "on the window, with no scroll").toBeInViewport({ ratio: 1 });
        await clickHolding(page, button);
        await expect(line).toBeFocused();
        const added = page.locator("[data-grid]").getByRole("region", { name: chart, exact: true });
        await expect(added).toHaveCount(pressed === "Adicionar" ? 1 : 0);
        if (pressed === "Voltar") return;
        const drawn = added.locator(`[data-slot="${mark}"]`);
        await expect(drawn, "the card draws what the preview showed").toHaveCount(marks);
        const isWhole = (elements: Element[]) =>
          elements.every((element) => {
            const card = element.closest("[data-card-content]")!.getBoundingClientRect();
            const box = element.getBoundingClientRect();
            return box.bottom <= card.bottom + 1 && box.right <= card.right + 1;
          });
        await expect.poll(() => drawn.evaluateAll(isWhole)).toBe(true);
      });
    }
  }

  test("tries again on the first click, with the focus on a card", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await openGallery(page);
    await page.route("**/dashboard/charts/preview", (route) => route.abort());
    const gallery = page.getByRole("complementary", { name: "Adicionar" });
    await gallery.getByRole("button", { name: /^Despesas por categoria/ }).click();
    const retry = gallery.getByRole("button", { name: "Tentar de novo", exact: true });
    await expect(retry).toBeVisible();
    await focusLastCard(page, gallery);
    await page.unroute("**/dashboard/charts/preview");
    await clickHolding(page, retry);
    await expect(gallery.locator('[data-slot="chart-bar"]').first()).toBeVisible();
  });

  for (const width of [360, 768, 1023]) {
    test(`has targets of at least 44 px at ${width} px, and no Modelo`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await openGallery(page);
      await page.route("**/dashboard/charts/preview", (route) => route.abort());
      const gallery = page.getByRole("complementary", { name: "Adicionar" });
      const expectTall = async (target: Locator) => {
        await expect(target).toBeVisible();
        await expect.poll(async () => Math.round((await target.boundingBox())!.height)).toBeGreaterThanOrEqual(44);
      };
      await gallery.getByRole("button", { name: /^Estoque por mês/ }).click();
      const product = gallery.getByRole("combobox", { name: "Produto" });
      await expectTall(gallery.getByRole("button", { name: "Voltar", exact: true }));
      await expectTall(gallery.getByRole("button", { name: "Adicionar", exact: true }));
      await expectTall(product);
      await product.click();
      const option = page.getByRole("option", { name: "Milho", exact: true });
      await expectTall(option);
      await option.click();
      await expectTall(gallery.getByRole("button", { name: "Tentar de novo", exact: true }));
      await page.getByRole("button", { name: "Ações do card Número 1", exact: true }).click();
      await expect(page.getByRole("button", { name: "Remover", exact: true })).toBeVisible();
      await expect(page.getByRole("group", { name: "Modelo" })).toHaveCount(0);
    });
  }

  test("leaves no gap under Adicionar while the panel scrolls at 360 px", async ({ page }, info) => {
    await page.setViewportSize({ width: 360, height: 640 });
    await openGallery(page);
    const gallery = page.getByRole("complementary", { name: "Adicionar" });
    await gallery.getByRole("button", { name: /^Despesas por categoria/ }).click();
    await expect(gallery.locator('[data-slot="chart-bar"]').first()).toBeVisible();
    const gapAt = (end: boolean) =>
      gallery.evaluate((panel, isEnd) => {
        panel.scrollTop = isEnd ? panel.scrollHeight : 0;
        const footer = panel.querySelector("[data-chart-preview]")!.lastElementChild!;
        return Math.abs(panel.getBoundingClientRect().bottom - footer.getBoundingClientRect().bottom);
      }, end);
    expect(await gallery.evaluate((panel) => panel.scrollHeight > panel.clientHeight)).toBe(true);
    expect(await gapAt(false)).toBeLessThanOrEqual(2);
    await page.screenshot({ path: info.outputPath("360-scroll.png") });
    expect(await gapAt(true)).toBeLessThanOrEqual(2);
  });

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
      const drawing = model.locator('[data-slot="drawing"]');
      await expect(drawing).toHaveCSS("width", "40px");
      await expect(drawing).toHaveCSS("height", "20px");
    }
    await expect(models.nth(0)).toHaveAccessibleName("Gráfico e tabela precisa de 8 por 6");
    await expect(models.nth(1)).toHaveAttribute("aria-pressed", "true");
    await expect(models.nth(1).locator("svg")).toHaveCount(2);
    expect(await wcagViolations(page)).toEqual([]);
    await page.screenshot({ path: info.outputPath("models.png") });
  });
});
