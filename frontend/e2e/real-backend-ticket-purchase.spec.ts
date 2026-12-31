import { expect, test, type Page } from "@playwright/test";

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
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

type Ticket = {
  id: string;
  scale_code: string;
  stock_status: string;
  stock_weight_kg: string | null;
  second_weighing_at: string;
};
type Purchase = { producer_id: string; product_id: string; harvest_id: string | null; quantity: number };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function approve(world: World, ticketId: string): Promise<void> {
  const { manual } = await api<{ manual: { approval: { version: number } } }>(world, "get", `/tickets/${ticketId}`);
  await api(world, "post", `/manual-tickets/${ticketId}/approve`, { version: manual.approval.version }, 200);
}

async function postedTicket(world: World, data: Record<string, unknown>): Promise<Ticket> {
  const sent = await api<Ticket>(world, "post", "/manual-tickets", {
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "ABC1D23",
    ...data,
  });
  await approve(world, sent.id);
  const read = () => api<Ticket>(world, "get", `/tickets/${sent.id}`);
  await expect.poll(async () => (await read()).stock_status, { timeout: 30_000 }).toBe("posted");
  return read();
}

const moreActions = async (page: Page) => {
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  return page.getByRole("menu");
};

test("registers from the ticket a purchase of its final weight, and an exit has no button", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "compraticket");
  const soy = await grain(world);
  const older = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra Anterior",
    crop: "soybean",
    season: "second",
    starts_on: dayInBrasilia(-400),
    ends_on: dayInBrasilia(10),
  });
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const other = await newPartner(world, "Vizinho E2E", "producer");

  const entry = await postedTicket(world, {
    product_id: soy.productId,
    harvest_id: older.id,
    direction: "inbound",
    partners: { producer: producer.id },
    gross_weight_kg: 30_000,
    tare_weight_kg: 10_000,
    manual_discounts: { impurity: "1" },
  });
  expect(Number(entry.stock_weight_kg)).toBe(19_800);

  await api(world, "post", "/movements", {
    kind: "entry",
    reason: "Teste de navegador",
    lines: [{ product_id: soy.productId, harvest_id: older.id, owner_id: other.id, quantity: sacks(100) }],
  });
  const exit = await postedTicket(world, {
    product_id: soy.productId,
    harvest_id: older.id,
    direction: "outbound",
    partners: { producer: other.id },
    gross_weight_kg: 12_000,
    tare_weight_kg: 10_000,
  });

  await open(page, `/balanca/tickets/${exit.id}`);
  const exitMenu = await moreActions(page);
  await expect(exitMenu.getByRole("menuitem", { name: "Registrar frete" })).toBeVisible();
  await expect(exitMenu.getByRole("menuitem", { name: /^Registrar compra/ })).toHaveCount(0);

  await open(page, `/balanca/tickets/${entry.id}`);
  await (await moreActions(page)).getByRole("menuitem", { name: "Registrar compra" }).click();
  await expect(page).toHaveURL(new RegExp(`/comercial/compras/nova\\?ticket=${entry.id}$`));

  const weighed = new Date(entry.second_weighing_at).toLocaleDateString("pt-BR", { timeZone: "America/Sao_Paulo" });
  await expect(
    page.getByText(
      `Preenchido pelo ticket ${entry.scale_code}, de ${weighed}. Confira antes de registrar: nada foi salvo ainda.`,
    ),
  ).toBeVisible();
  await expect(page.getByRole("combobox", { name: "Produtor" })).toContainText("Produtor E2E");
  await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toContainText("Soja E2E");
  await expect(page.getByRole("combobox", { name: /^Safra/ })).toContainText("Safra Anterior");
  await expect(page.getByRole("textbox", { name: "Quantidade", exact: true })).toHaveValue("330,00");
  expect(await api<Purchase[]>(world, "get", "/purchases")).toEqual([]);
  await checkAccessible(page);
  await picture(page, "compra-do-ticket-01-preenchida");

  await page.getByRole("radio", { name: "Definir depois" }).check();
  await page.getByRole("radio", { name: "Sim, a nota já está aqui" }).check();
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();

  await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("main")).toContainText(/330,00\s*sc/);
  expect(await api<Purchase[]>(world, "get", "/purchases")).toEqual([
    expect.objectContaining({
      producer_id: producer.id,
      product_id: soy.productId,
      harvest_id: older.id,
      quantity: 19_800_000,
    }),
  ]);
  await picture(page, "compra-do-ticket-02-registrada");
});
