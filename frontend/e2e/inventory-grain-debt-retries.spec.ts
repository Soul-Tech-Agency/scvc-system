import { expect, test, type Page, type Request } from "@playwright/test";

import { aGrainDebt, anAction } from "@/features/inventory/test/grain-debts";
import { errorBody, pageOf } from "@/test/factories";

import { SHORT, open } from "./finance-commerce-world";
import { wcagViolations } from "./support/axe";
import { horizontalOverflow, type Reply } from "./support/mock-api";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const WHOLE = 18_000_000;
const PART = 6_000_000;

async function openPage(page: Page) {
  const world = { saved: new Map<string, string>(), sent: [] as string[] };
  const save = (request: Request): Reply => {
    const key = request.headers()["idempotency-key"] ?? "";
    const body = request.postData() ?? "";
    const earlier = world.saved.get(key);
    world.sent.push(key);
    if (earlier !== undefined && earlier !== body) return { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
    world.saved.set(key, body);
    return { status: earlier === undefined ? 201 : 200, body: { data: anAction({ quantity: PART }) } };
  };
  await open(page, "/estoque/dividas-de-grao", SHORT, {
    "GET /grain-debts": () => ({
      status: 200,
      body: pageOf([aGrainDebt({ open_quantity: WHOLE - PART * world.saved.size })]),
    }),
    "GET /grain-debts/summary": () => ({ status: 200, body: { data: [] } }),
    "GET /grain-debts/history": () => ({ status: 200, body: pageOf([]) }),
    "GET /board-prices": () => ({ status: 200, body: pageOf([]) }),
    "POST /grain-debts/charge": save,
  });
  let dropped = false;
  await page.route(
    (url) => url.pathname.endsWith("/grain-debts/charge"),
    async (route) => {
      if (route.request().method() !== "POST" || dropped) {
        await route.fallback();
        return;
      }
      dropped = true;
      save(route.request());
      await route.abort("connectionreset");
    },
  );
  return world;
}

async function review(page: Page) {
  await page.getByRole("button", { name: /^Cobrar: P1/ }).first().click();
  const form = page.getByRole("dialog", { name: "Cobrar a dívida de P1" });
  await form.getByRole("textbox", { name: "Quantidade a cobrar" }).fill("100");
  await form.getByRole("textbox", { name: "Preço por saca" }).fill("60,00");
  await form.getByRole("button", { name: "Conferir" }).click();
  return page.getByRole("dialog", { name: "Confira antes de cobrar" });
}

test.describe("the charge of a grain debt whose answer was lost", () => {
  test("is not charged twice when confirmed again", async ({ page }, info) => {
    const world = await openPage(page);
    const dialog = await review(page);
    const charge = dialog.getByRole("button", { name: "Cobrar", exact: true });
    await charge.click();
    await expect(dialog.getByRole("alert").filter({ hasText: LOST })).toBeVisible();
    await expect(charge).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.screenshot({ path: info.outputPath("lost.png") });

    await charge.click();
    await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect(world.sent).toHaveLength(2);
    expect(world.saved.size).toBe(1);
  });

  test("is not charged again when the window is closed and opened, until the person asks", async ({ page }, info) => {
    const world = await openPage(page);
    let dialog = await review(page);
    await dialog.getByRole("button", { name: "Cobrar", exact: true }).click();
    await expect(dialog.getByRole("alert").filter({ hasText: LOST })).toBeVisible();
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);

    dialog = await review(page);
    await dialog.getByRole("button", { name: "Cobrar", exact: true }).click();
    await expect(dialog.getByRole("alert").filter({ hasText: REUSED })).toBeVisible();
    await expect(dialog.getByRole("link", { name: /^Ver o histórico/ })).toBeFocused();
    await expect(dialog.getByRole("button", { name: "Cobrar", exact: true })).toBeDisabled();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.screenshot({ path: info.outputPath("earlier.png") });
    expect(world.saved.size).toBe(1);

    await dialog.getByRole("button", { name: "Registrar outro" }).click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    expect(world.saved.size).toBe(2);
  });
});
