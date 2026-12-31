import { expect, test } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  newPartner,
  newWorld,
  picture,
  sacks,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

test("refuses a purchase of a closed harvest and marks the closing outdated after a late entry", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "safra");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const enter = (count: number, owner_id?: string) =>
    api(world, "post", "/movements", {
      kind: "entry",
      reason: "Teste de navegador",
      lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id, quantity: sacks(count) }],
    });
  await enter(100, producer.id);
  const purchase = await api<{ id: string }>(world, "post", "/purchases", {
    producer_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(10),
    purchased_on: dayInBrasilia(),
  });
  type Moved = { stock_movement_id: string | null };
  await expect
    .poll(async () => (await api<Moved>(world, "get", `/purchases/${purchase.id}`)).stock_movement_id !== null, {
      timeout: 30_000,
    })
    .toBe(true);
  const closing = await api<{ id: string }>(world, "post", "/harvest-closings", {
    harvest_id: soy.harvestId,
    products: [],
  });
  const outdated = async () =>
    (await api<{ outdated: boolean }>(world, "get", `/harvest-closings/${closing.id}`)).outdated;

  await page.goto(`/comercial/compras/nova?produtor=${producer.id}&produto=${soy.productId}&safra=${soy.harvestId}`);
  await waitForHydration(page);
  await expect(
    page.getByText("A safra Safra E2E está fechada. Esta compra só será aceita depois que a safra for reaberta."),
  ).toBeVisible();
  await page.getByRole("textbox", { name: "Quantidade" }).fill("5");
  await page.getByRole("radio", { name: "Definir depois" }).check();
  await page.getByRole("radio", { name: "Sim, a nota já está aqui" }).check();
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  await expect(
    page.getByRole("alert").filter({
      hasText: "A safra Safra E2E está fechada. Reabra o fechamento da safra antes de registrar esta compra.",
    }).first(),
  ).toBeVisible();
  await expect(page).toHaveURL(/\/comercial\/compras\/nova/);
  expect(await api<unknown[]>(world, "get", "/purchases")).toHaveLength(1);
  await checkAccessible(page);
  await picture(page, "11-compra-recusada-safra-fechada");

  expect(await outdated()).toBe(false);
  await enter(7);
  await expect.poll(outdated, { timeout: 30_000 }).toBe(true);
  await page.goto(`/comercial/fechamentos-de-safra/${closing.id}`);
  await waitForHydration(page);
  await expect(page.getByText("Desatualizado", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("Este fechamento está desatualizado")).toBeVisible();
  await checkAccessible(page);
  await picture(page, "12-fechamento-desatualizado");
});
