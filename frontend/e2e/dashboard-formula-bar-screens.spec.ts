import { expect, test, type Page } from "@playwright/test";

import { aValue, cardId } from "@/features/dashboard/test/dashboard-factories";

import { wcagViolations } from "./support/axe";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";
import { mockApi } from "./support/mock-api";

test.beforeAll(async () => {
  await startInteractiveServer("formula-bar");
});

const bar = (page: Page) => page.getByRole("textbox", { name: "Fórmula" });
const formula = async (page: Page) => JSON.parse((await page.getByTestId("formula").textContent()) ?? "null");
const sum = (...ids: number[]) =>
  ids.map((id): unknown => ({ card: cardId(id) })).reduce((left, right) => ({ op: "add", args: [left, right] }));

async function open(page: Page) {
  await mockApi(page, { "POST /dashboard/preview": () => ({ status: 200, body: { data: aValue() } }) });
  await openInteractivePage(page, "formula-bar");
  await expect(bar(page)).toBeVisible();
  await bar(page).focus();
}

test("a card with a repeated title or without one keeps its place when it is cut and pasted", async ({ page }) => {
  await open(page);
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+x");
  await expect(bar(page)).toHaveText("");
  await page.keyboard.press("ControlOrMeta+v");
  await expect(bar(page).getByRole("img")).toHaveCount(3);
  expect(await formula(page)).toEqual(sum(1, 3, 5));

  await page.keyboard.type("+[Card: Caixa (posição 1)]");
  await expect(page.getByText("Há mais de um card com este título. Escolha o card na lista.")).toBeVisible();
  await expect(bar(page).getByRole("img")).toHaveCount(3);
});

test("the last result leaves while the formula has an error, and is dimmed and readable while the next one comes", async ({ page }) => {
  await open(page);
  const preview = page.getByRole("region", { name: "Prévia do card" });
  const amount = preview.getByText(/^R\$/).first();
  await expect(amount).toBeVisible();
  const color = () => amount.evaluate((element) => getComputedStyle(element).color);
  const before = await color();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.type("+");
  await expect(page.getByText("Falta um número depois de +.")).toBeVisible();
  await expect(preview.getByText("Preencha o que falta para ver o resultado.")).toBeVisible();
  await expect(amount).toHaveCount(0);
  await page.route("**/dashboard/preview", () => new Promise<void>(() => undefined));
  await page.keyboard.type("1");
  await expect(amount).toBeVisible();
  expect(await color()).not.toBe(before);
  expect((await wcagViolations(page)).filter(({ rule }) => rule === "color-contrast")).toEqual([]);
});
