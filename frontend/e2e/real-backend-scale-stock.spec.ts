import { expect, test, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import {
  BACKEND_LOG,
  codeFor,
  logInViaApi,
  newPerson,
  registerViaApi,
  waitForAuthLimit,
} from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  monthsAgo,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type Ticket = {
  id: string;
  scale_code: string;
  stock_status: string;
  stock_rejection: string | null;
  harvest_id: string | null;
};
type Balance = { product_id: string; owner_id: string | null; harvest_id: string | null; quantity: number };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

const balances = async (world: World, productId: string) =>
  (await api<Balance[]>(world, "get", "/stock-balances?per_page=100")).filter((row) => row.product_id === productId);

const total = async (world: World, productId: string) =>
  (await balances(world, productId)).reduce((sum, row) => sum + row.quantity, 0);

async function settled(world: World, ticketId: string, status: "posted" | "rejected"): Promise<Ticket> {
  await expect
    .poll(async () => (await api<Ticket>(world, "get", `/tickets/${ticketId}`)).stock_status, { timeout: 30_000 })
    .toBe(status);
  return api<Ticket>(world, "get", `/tickets/${ticketId}`);
}

async function approve(world: World, ticketId: string): Promise<void> {
  const { manual } = await api<{ manual: { approval: { version: number } } }>(world, "get", `/tickets/${ticketId}`);
  await api(world, "post", `/manual-tickets/${ticketId}/approve`, { version: manual.approval.version }, 200);
}

const bran = async (world: World) =>
  (await api<{ id: string }>(world, "post", "/products", { name: "Farelo E2E", category: "other", unit: "kilogram" })).id;

async function manualTicket(world: World, productId: string, data: Record<string, unknown>): Promise<Ticket> {
  const sent = await api<Ticket>(world, "post", "/manual-tickets", {
    product_id: productId,
    gross_weight_kg: 30_000,
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "ABC1D23",
    ...data,
  });
  await approve(world, sent.id);
  return sent;
}

async function fillShortTicket(page: Page, productName: RegExp): Promise<void> {
  await open(page, "/balanca/tickets/novo");
  await page.getByRole("radio", { name: "Entrada" }).check();
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option", { name: productName }).click();
  await page.getByRole("combobox", { name: "Produtor" }).click();
  await page.getByRole("option", { name: /^Produtor E2E/ }).click();
  await page.getByRole("textbox", { name: "Placa do cavalo" }).fill("ABC1D23");
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("textbox", { name: "Peso bruto" }).fill("30000");
  await page.getByRole("textbox", { name: "Tara" }).fill("12000");
  await page.getByRole("textbox", { name: "Hora da 2ª pesagem" }).fill("00:01");
}

async function register(page: Page): Promise<string> {
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("button", { name: "Registrar ticket", exact: true }).click();
  await expect(page).toHaveURL(/\/balanca\/tickets\/[0-9a-f-]{36}$/);
  return page.url().split("/").at(-1) ?? "";
}

test("registers the short manual ticket and the net weight enters the producer's stock", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "curto");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");

  await fillShortTicket(page, /^Soja E2E/);
  const ticketId = await register(page);
  await approve(world, ticketId);

  await settled(world, ticketId, "posted");
  expect(await balances(world, soy.productId)).toEqual([
    expect.objectContaining({ owner_id: producer.id, quantity: 18_000_000 }),
  ]);
  await expect(page.getByRole("table", { name: "Pesos do ticket" })).toContainText("18.000");
  await open(page, `/estoque/saldos?produto=${soy.productId}&safra=todas`);
  await expect(page.getByText(/18\.000/).locator("visible=true").first()).toBeVisible();
  await checkAccessible(page);
  await picture(page, "er3-01-saldo-do-ticket-curto");
});

test("sends again a load the stock refused, after the missing entry is posted", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "recusada");
  // The company's grain is no longer refused for lack of balance; its other products still are.
  const productId = await bran(world);
  const sent = await manualTicket(world, productId, { direction: "outbound", own_stock: true });
  const refused = await settled(world, sent.id, "rejected");
  expect(refused.stock_rejection).not.toBeNull();
  const code = refused.scale_code;
  const relaunch = page.getByRole("button", { name: `Relançar o ticket ${code}`, exact: true });

  await open(page, "/balanca/tickets/recusados");
  await expect(page.getByRole("heading", { level: 1, name: "Cargas recusadas pelo estoque" })).toBeVisible();
  await expect(page.getByText(/Hoje o estoque recusaria de novo/).locator("visible=true").first()).toBeVisible();
  await expect(relaunch).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "er3-02-carga-recusada");

  await api(world, "post", "/movements", {
    kind: "entry",
    reason: "Teste de navegador",
    lines: [{ product_id: productId, quantity: 25_000_000, cost: 100_000 }],
  });
  await open(page, "/balanca/tickets/recusados");
  await expect(page.getByText(/25\.000/).locator("visible=true").first()).toBeVisible();
  await relaunch.click();
  const dialog = page.getByRole("alertdialog", { name: `Relançar o ticket ${code} no estoque?` });
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Relançar", exact: true }).click();

  await expect(page.getByText(`Ticket ${code} foi lançado no estoque.`).first()).toBeVisible({ timeout: 30_000 });
  await settled(world, sent.id, "posted");
  expect(await total(world, productId)).toBe(5_000_000);
  await expect(relaunch).toHaveCount(0);
});

test("takes the company's grain below zero instead of refusing the load", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "negativa");
  const soy = await grain(world);
  const sent = await manualTicket(world, soy.productId, { direction: "outbound", own_stock: true });

  await settled(world, sent.id, "posted");
  expect(await total(world, soy.productId)).toBe(-20_000_000);
  await open(page, "/balanca/tickets/recusados");
  await expect(page.getByText("Nenhuma carga recusada agora")).toBeVisible();
});

test("confirms both numbers of received tickets to mark a discount as moisture", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "umidade");
  const scale = await api<{ id: string }>(world, "post", "/scales", {
    name: "Balança E2E",
    responsible_user_id: world.userId,
  });
  const weighed = new Date(Date.now() - 3_600_000).toISOString();
  const send = (externalId: string, codes: string[]) =>
    api(world, "post", "/tickets", {
      scale_id: scale.id,
      external_id: externalId,
      scale_code: externalId,
      direction: "inbound",
      tare_weight_kg: 12_000,
      gross_weight_kg: 32_000,
      first_weighing_at: weighed,
      second_weighing_at: weighed,
      discounts: codes.map((code) => ({
        external_id: code,
        name: code === "1" ? "Umidade" : "Umidade do secador",
        measured_value: "16.0",
        discount_percentage: "2.0",
        weight_kg: "400",
      })),
    });
  type Alias = { id: string; external_id: string; moisture: boolean };
  const aliases = () => api<Alias[]>(world, "get", "/discount-aliases?per_page=100");
  const aliasId = async (code: string) => (await aliases()).find((alias) => alias.external_id === code)?.id ?? "";

  await send("9001", ["1"]);
  await send("9002", ["2"]);
  const first = await aliasId("1");
  await api(world, "patch", `/discount-aliases/${await aliasId("2")}`, { moisture: true });
  await send("9003", ["1", "2"]);

  expect(await api(world, "get", `/discount-aliases/${first}/received-tickets?moisture=true`)).toEqual({
    tickets: 2,
    with_two_moistures: 1,
  });
  const stale = await world.request.patch(`${API_URL}/discount-aliases/${first}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data: { moisture: true, received_tickets: 1, received_with_two_moistures: 0 },
  });
  expect(stale.status()).toBe(409);
  expect(((await stale.json()) as { error: { code: string } }).error.code).toBe("received_tickets_changed");
  expect((await aliases()).find((alias) => alias.id === first)?.moisture).toBe(false);
  await api(world, "patch", `/discount-aliases/${first}`, {
    moisture: true,
    received_tickets: 2,
    received_with_two_moistures: 1,
  });

  await open(page, "/balanca/codigos/descontos");
  await expect(page.getByRole("switch", { name: "É umidade: Umidade (código 1)" })).toBeChecked();
  await checkAccessible(page);
  await picture(page, "er3-03-descontos-marcados");
});

test("puts the ticket in the harvest chosen on it, not in the newest one", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "escolha");
  const soy = await grain(world);
  const older = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra Anterior",
    crop: "soybean",
    season: "second",
    starts_on: dayInBrasilia(-400),
    ends_on: dayInBrasilia(10),
  });
  await newPartner(world, "Produtor E2E", "producer");

  await fillShortTicket(page, /^Soja E2E/);
  await expect(page.getByRole("button", { name: /^Mais dados/ })).toHaveAttribute("aria-expanded", "true");
  await page.getByRole("combobox", { name: /^Safra/ }).click();
  await page.getByRole("option", { name: /^Safra Anterior/ }).click();
  await checkAccessible(page);
  await picture(page, "er3-04-safra-escolhida");
  const ticketId = await register(page);
  await approve(world, ticketId);

  expect((await settled(world, ticketId, "posted")).harvest_id).toBe(older.id);
  expect(await balances(world, soy.productId)).toEqual([
    expect.objectContaining({ harvest_id: older.id, quantity: 18_000_000 }),
  ]);
  await open(page, `/balanca/tickets/${ticketId}`);
  await expect(page.getByText("Safra Anterior").locator("visible=true").first()).toBeVisible();
});

test("saves the residue product and posts no residue while the switch is off", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "residuo");
  const soy = await grain(world);
  const residue = await api<{ id: string }>(world, "post", "/products", {
    name: "Resíduo E2E",
    category: "other",
    unit: "kilogram",
  });
  const producer = await newPartner(world, "Produtor E2E", "producer");

  await open(page, "/estoque/residuo-da-limpeza");
  await expect(
    page.getByText("O resíduo ainda não entra no estoque. A escolha fica guardada para quando começar."),
  ).toBeVisible();
  await page.getByRole("combobox", { name: /^Produto do resíduo de Soja E2E/ }).click();
  await page.getByRole("option", { name: /^Resíduo E2E/ }).click();
  await page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page.getByText("Produto do resíduo salvo.")).toBeVisible();
  await checkAccessible(page);
  await picture(page, "er3-05-produto-do-residuo");
  type Setting = { grain_product_id: string; residue_product_id: string | null };
  expect(await api<Setting[]>(world, "get", "/residue-settings")).toContainEqual(
    expect.objectContaining({ grain_product_id: soy.productId, residue_product_id: residue.id }),
  );

  const sent = await manualTicket(world, soy.productId, {
    direction: "inbound",
    partners: { producer: producer.id },
    manual_discounts: { impurity: "1" },
  });
  await settled(world, sent.id, "posted");
  expect(await total(world, soy.productId)).toBe(19_800_000);
  expect(await balances(world, residue.id)).toEqual([]);
});

async function newFarm(page: Page): Promise<World> {
  const request = page.context().request;
  const owner = await registerViaApi(request, newPerson("fazenda"));
  await logInViaApi(request, owner, owner.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name: "Fazenda E2E Publicação", document: randomCpf(), kind: "farm" },
        });
        if (created.status() === 201) companyId = ((await created.json()) as { data: { id: string } }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
  return { request, companyId, userId: owner.id };
}

test("reverses a farm's withdrawal and the grain returns to the partner", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newFarm(page);
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const move = (kind: "entry" | "exit", count: number) =>
    api<{ id: string }>(world, "post", "/movements", {
      kind,
      reason: "Teste de navegador",
      lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id: producer.id, quantity: sacks(count) }],
    });
  await move("entry", 100);
  const withdrawal = await move("exit", 40);
  expect(await total(world, soy.productId)).toBe(sacks(60));

  await open(page, `/estoque/movimentos/${withdrawal.id}`);
  await page.getByRole("button", { name: "Estornar", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Estornar a saída de Soja E2E?" });
  await expect(dialog).toContainText("O financeiro cancela a retirada.");
  await expect(dialog).not.toContainText("taxa");
  await dialog.getByRole("textbox", { name: /^Motivo do estorno/ }).fill("Retirada lançada por engano");
  await checkAccessible(page);
  await picture(page, "er3-06-estorno-retirada-fazenda");
  await dialog.getByRole("button", { name: "Estornar", exact: true }).click();

  await expect(page.getByText("Saída estornada.").first()).toBeVisible();
  await expect.poll(() => total(world, soy.productId), { timeout: 30_000 }).toBe(sacks(100));
});

test("refuses to undo a purchase of a closed harvest and links to the harvest", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "desfaz");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  await api(world, "post", "/movements", {
    kind: "entry",
    reason: "Teste de navegador",
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id: producer.id, quantity: sacks(100) }],
  });
  const purchase = await api<{ id: string }>(world, "post", "/purchases", {
    producer_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(10),
    purchased_on: dayInBrasilia(),
  });
  type Purchase = { status: string; stock_movement_id: string | null };
  const read = () => api<Purchase>(world, "get", `/purchases/${purchase.id}`);
  await expect.poll(async () => (await read()).stock_movement_id !== null, { timeout: 30_000 }).toBe(true);
  await api(world, "post", "/harvest-closings", { harvest_id: soy.harvestId, products: [] });
  const before = await read();

  await open(page, `/comercial/compras/${purchase.id}`);
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  await page.getByRole("menuitem", { name: "Estornar compra" }).click();
  const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja E2E?" });
  await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
  await dialog.getByRole("button", { name: "Estornar", exact: true }).click();
  await expect(dialog).toContainText(
    "A Safra E2E está fechada. Reabra o fechamento da safra antes de estornar esta compra.",
  );
  const link = dialog.getByRole("link", { name: "Ver a safra" });
  await expect(link).toBeVisible();
  expect((await read()).status).toBe(before.status);
  expect(await total(world, soy.productId)).toBe(sacks(100));
  await checkAccessible(page);
  await picture(page, "er3-07-estorno-safra-fechada");

  await link.click();
  await expect(page).toHaveURL(new RegExp(`/estoque/safras/${soy.harvestId}$`));
  await expect(page.getByText(/^Safra fechada em /)).toBeVisible();
  await expect(page.getByRole("link", { name: "Ver o fechamento" })).toBeVisible();
});

test("invites an employee to the time clock and releases it after the account exists", async ({ page, browser }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "convite");
  const person = newPerson("convidado");
  const partner = await api<{ id: string }>(world, "post", "/partners", {
    name: "Ajudante Inventado",
    document: randomCpf(),
    phone: person.phone,
    types: ["employee"],
  });
  const employee = await api<{ id: string }>(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "day_laborer",
    job_title: "Ajudante",
    admitted_on: `${monthsAgo(2)}-01`,
  });
  const state = async () => (await api<{ state: string }>(world, "get", `/employees/${employee.id}/time-clock`)).state;
  await page.context().route("https://wa.me/**", (route) => route.fulfill({ body: "ok" }));

  await open(page, `/funcionarios/${employee.id}`);
  await page.getByRole("button", { name: "Convidar para bater o ponto" }).click();
  const invite = page.getByRole("dialog", { name: "Convidar Ajudante Inventado para bater o ponto" });
  await expect(invite.getByRole("textbox", { name: "Celular do funcionário" })).not.toHaveValue("");
  await checkAccessible(page);
  const popup = page.waitForEvent("popup");
  await invite.getByRole("button", { name: "Abrir o WhatsApp" }).click();
  const whatsApp = await popup;
  await whatsApp.waitForURL(new RegExp(`wa\\.me/55${person.mobile}\\?text=`));
  await whatsApp.close();
  await expect(page.getByText(/^Convidado em .* Ainda não criou a conta\.$/)).toBeVisible();
  expect(await state()).toBe("invited");
  await picture(page, "er3-08-funcionario-convidado");

  const phone = await browser.newContext();
  await waitForAuthLimit();
  const created = await phone.request.post(`${API_URL}/users`, {
    data: {
      name: person.name,
      document: person.document,
      email: person.email,
      phone: person.phone,
      confirmation_channel: "whatsapp",
    },
  });
  expect(created.status()).toBe(201);
  const userId = ((await created.json()) as { data: { id: string } }).data.id;
  const session = await phone.request.post(`${API_URL}/auth/sessions`, {
    data: { contact: person.phone, code: await codeFor(userId, "sign_up") },
  });
  expect(session.status()).toBe(201);
  await phone.close();

  await open(page, `/funcionarios/${employee.id}`);
  await page.getByRole("button", { name: "Liberar o ponto", exact: true }).click();
  const release = page.getByRole("alertdialog", { name: "Liberar o ponto para Ajudante Inventado?" });
  await checkAccessible(page);
  await release.getByRole("button", { name: "É esta pessoa, liberar" }).click();

  await expect.poll(state, { timeout: 30_000 }).toBe("ready");
  await expect(page.getByText(/^Pronto (para bater ponto|a partir de)/).first()).toBeVisible();
});
