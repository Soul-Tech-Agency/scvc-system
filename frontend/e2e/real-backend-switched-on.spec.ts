import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { answerNote } from "./support/producer-note";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  newMember,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

// Needs the release's switches on; with any of them off, its test fails.
test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type Ticket = {
  id: string;
  scale_code: string;
  stock_status: string;
  stock_rejection: string | null;
  manual?: { approval?: { status: string; version: number } | null } | null;
};
type Balance = { product_id: string; owner_id: string | null; harvest_id: string | null; quantity: number };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function choose(page: Page, field: string | RegExp, option: RegExp, exact = false): Promise<void> {
  await page.getByRole("combobox", { name: field, exact }).click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
}

async function send(world: World, method: "post" | "patch" | "delete", path: string, data?: unknown) {
  const response = await world.request[method](`${API_URL}${path}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data,
  });
  const text = await response.text();
  const body = (text ? JSON.parse(text) : {}) as { error?: { code: string; field?: string | null } };
  return { ok: response.ok(), status: response.status(), text, error: body.error };
}

async function done(world: World, method: "post" | "patch", path: string, data?: unknown): Promise<void> {
  const answer = await send(world, method, path, data);
  expect(answer.ok, `${method} ${path}: ${answer.text}`).toBe(true);
}

const balances = async (world: World, productId: string) =>
  (await api<Balance[]>(world, "get", "/stock-balances?per_page=100")).filter((row) => row.product_id === productId);

const total = async (world: World, productId: string) =>
  (await balances(world, productId)).reduce((sum, row) => sum + row.quantity, 0);

const ticketOf = (world: World, id: string) => api<Ticket>(world, "get", `/tickets/${id}`);

async function settled(world: World, id: string, status: "posted" | "rejected"): Promise<Ticket> {
  await expect.poll(async () => (await ticketOf(world, id)).stock_status, { timeout: 90_000 }).toBe(status);
  return ticketOf(world, id);
}

function manualTicket(world: World, productId: string, data: Record<string, unknown>): Promise<Ticket> {
  return api<Ticket>(world, "post", "/manual-tickets", {
    product_id: productId,
    gross_weight_kg: 30_000,
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "ABC1D23",
    ...data,
  });
}

async function approve(world: World, id: string): Promise<void> {
  const version = (await ticketOf(world, id)).manual?.approval?.version;
  await done(world, "post", `/manual-tickets/${id}/approve`, { version });
}

test("lets the company's own grain go below zero, from the scale and from a confirmed sale", async ({
  page,
  browser,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "negativo");
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: 10_000_000 }] });

  const scale = await api<{ id: string }>(world, "post", "/scales", {
    name: "Balança E2E",
    responsible_user_id: world.userId,
  });
  const issued = await world.request.post(`${API_URL}/integration-keys`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data: { name: "Programa da balança E2E", permissions: ["ticket:create", "ticket:read"] },
  });
  expect(issued.status(), await issued.text()).toBe(201);
  const { key } = (await issued.json()) as { key: string };
  const program = await browser.newContext();
  const weighed = new Date(Date.now() - 3_600_000).toISOString();
  const sent = await program.request.post(`${API_URL}/tickets`, {
    headers: { Authorization: `Bearer ${key}` },
    data: {
      scale_id: scale.id,
      external_id: "7001",
      scale_code: "7001",
      direction: "outbound",
      tare_weight_kg: 12_000,
      gross_weight_kg: 32_000,
      first_weighing_at: weighed,
      second_weighing_at: weighed,
      product: { external_id: "10", name: "SOJA EM GRAO" },
      participants: [{ partner_type: "producer", external_id: "1", name: "ESTOQUE PROPRIO" }],
    },
  });
  expect(sent.status(), await sent.text()).toBe(201);
  const { data: ticket } = (await sent.json()) as { data: Ticket };
  await program.close();

  type Alias = { id: string; external_id: string };
  const alias = async (path: string, externalId: string) =>
    (await api<Alias[]>(world, "get", `${path}?per_page=100`)).find((each) => each.external_id === externalId)?.id;
  await done(world, "patch", `/product-aliases/${await alias("/product-aliases", "10")}`, {
    product_id: soy.productId,
  });
  await done(world, "patch", `/participant-aliases/${await alias("/participant-aliases", "1")}`, { own_stock: true });

  await settled(world, ticket.id, "posted");
  expect(await total(world, soy.productId)).toBe(-10_000_000);
  await expect
    .poll(async () => (await api<unknown[]>(world, "get", "/sales")).length, { timeout: 30_000 })
    .toBe(1);
  await open(page, "/estoque/saldos?negativo=sim&safra=todas");
  await expect(page.getByText("Saldo negativo").locator("visible=true").first()).toBeVisible();
  await expect(page.getByText(/^Saiu mais do que havia no estoque\./).locator("visible=true").first()).toBeVisible();
  await checkAccessible(page);
  await picture(page, "on-01-saldo-negativo-da-companhia");

  const owed = (await balances(world, soy.productId)).find((row) => row.quantity < 0);
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ product_id: soy.productId, harvest_id: owed?.harvest_id ?? null, quantity: 15_000_000 }],
  });
  expect(await total(world, soy.productId)).toBe(5_000_000);
  await open(page, "/estoque/saldos?negativo=sim&safra=todas");
  await expect(page.getByText("Nenhum saldo negativo").first()).toBeVisible();

  await newPartner(world, "Compradora E2E", "customer");
  const companyStock = async () =>
    (await balances(world, soy.productId))
      .filter((row) => row.owner_id === null)
      .reduce((sum, row) => sum + row.quantity, 0);
  await open(page, `/estoque/movimentos/novo?tipo=transfer&produto=${soy.productId}`);
  const next = page.getByRole("button", { name: "Continuar", exact: true });
  await page.getByRole("radio", { name: "Venda", exact: true }).check();
  await next.click();
  await page.getByRole("textbox", { name: "Quantidade" }).fill("6000");
  await choose(page, /^Safra/, /Safra E2E/);
  await next.click();
  await choose(page, "Dono", /^Compradora E2E/);
  const price = page.getByRole("textbox", { name: "Preço por saca" });
  if (await price.isVisible()) await price.fill("120,00");
  const submit = page.getByRole("button", { name: "Registrar transferência", exact: true });
  const question = page.getByRole("alertdialog", { name: "O saldo do estoque da companhia vai ficar negativo" });
  await submit.click();
  await checkAccessible(page);
  await question.getByRole("button", { name: "Voltar" }).click();
  expect(await companyStock()).toBe(5_000_000);
  await submit.click();
  await question.getByRole("button", { name: "Lançar assim" }).click();
  await expect.poll(companyStock, { timeout: 30_000 }).toBe(-1_000_000);
});

test("posts two refused loads at once after the missing entry", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "varias");
  // The company's grain is never refused any more; its other products still are.
  const bran = await api<{ id: string }>(world, "post", "/products", {
    name: "Farelo E2E",
    category: "other",
    unit: "kilogram",
  });
  const loads: Ticket[] = [];
  for (const [gross_weight_kg, tractor_plate] of [
    [30_000, "ABC1D23"],
    [25_000, "DEF4G56"],
  ] as const) {
    const sent = await manualTicket(world, bran.id, {
      direction: "outbound",
      own_stock: true,
      gross_weight_kg,
      tractor_plate,
    });
    await approve(world, sent.id);
    const refused = await settled(world, sent.id, "rejected");
    expect(refused.stock_rejection).toBe("insufficient_stock");
    loads.push(refused);
  }
  await api(world, "post", "/movements", {
    kind: "entry",
    reason: "Teste de navegador",
    lines: [{ product_id: bran.id, quantity: 40_000_000, cost: 100_000 }],
  });

  await open(page, "/balanca/tickets/recusados");
  await page.getByRole("button", { name: "Marcar todas", exact: true }).click();
  await page.getByRole("button", { name: "Relançar 2 marcadas", exact: true }).click();
  const dialog = page.getByRole("alertdialog", { name: "Relançar 2 cargas?" });
  await checkAccessible(page);
  await picture(page, "on-02-relancar-varias");
  await dialog.getByRole("button", { name: "Relançar", exact: true }).click();
  for (const load of loads) {
    await expect(page.getByText(`Ticket ${load.scale_code} foi lançado no estoque.`).first()).toBeVisible({
      timeout: 60_000,
    });
    await settled(world, load.id, "posted");
  }
  expect(await total(world, bran.id)).toBe(5_000_000);
});

test("keeps a typed ticket out of the stock until it is approved, also after it changes", async ({
  page,
  browser,
}) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "aprovacao");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const inbound = { direction: "inbound", partners: { producer: producer.id } };
  const good = await manualTicket(world, soy.productId, inbound);
  const wrong = await manualTicket(world, soy.productId, {
    ...inbound,
    gross_weight_kg: 31_000,
    tractor_plate: "DEF4G56",
  });
  for (const { id } of [good, wrong]) {
    expect((await settled(world, id, "rejected")).stock_rejection).toBe("awaiting_approval");
  }
  expect(await total(world, soy.productId)).toBe(0);

  const clerk = await newMember(browser, world, ["ticket:read", "ticket:create", "ticket:update"]);
  await open(clerk.page, `/balanca/tickets/${good.id}`);
  await expect(clerk.page.getByText(/Peça ao dono ou a quem tem a permissão/)).toBeVisible();
  await expect(clerk.page.getByRole("button", { name: "Aprovar", exact: true })).toHaveCount(0);
  await expect(clerk.page.getByRole("button", { name: "Recusar ticket" })).toHaveCount(0);
  const asClerk = { ...world, request: clerk.page.context().request };
  const version = (await ticketOf(world, good.id)).manual?.approval?.version;
  expect((await send(asClerk, "post", `/manual-tickets/${good.id}/approve`, { version })).status).toBe(403);
  expect(
    (await send(asClerk, "post", `/manual-tickets/${good.id}/refuse`, { version, reason: "Peso sem conferir" }))
      .status,
  ).toBe(403);
  await clerk.page.context().close();

  await open(page, `/balanca/tickets/${good.id}`);
  await page.getByRole("button", { name: "Aprovar", exact: true }).click();
  const approval = page.getByRole("alertdialog", { name: `Aprovar o ticket manual ${good.scale_code}?` });
  await checkAccessible(page);
  await approval.getByRole("button", { name: "Aprovar", exact: true }).click();
  await settled(world, good.id, "posted");
  expect(await total(world, soy.productId)).toBe(20_000_000);

  await open(page, `/balanca/tickets/${wrong.id}`);
  await page.getByRole("button", { name: "Recusar ticket", exact: true }).click();
  const refusal = page.getByRole("alertdialog", { name: `Recusar o ticket manual ${wrong.scale_code}?` });
  await refusal.getByRole("textbox", { name: "Motivo da recusa" }).fill("Peso diferente do papel");
  await checkAccessible(page);
  await refusal.getByRole("button", { name: "Recusar ticket", exact: true }).click();
  await expect(page.getByText("Um responsável recusou este ticket. Ele não entra no estoque.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Relançar/ })).toHaveCount(0);
  await picture(page, "on-03-ticket-recusado");
  const reposted = await send(world, "post", `/tickets/${wrong.id}/repost`, {});
  expect(reposted.status, reposted.text).toBe(422);
  expect(reposted.error?.code).toBe("manual_ticket_refused");
  expect(await total(world, soy.productId)).toBe(20_000_000);

  await done(world, "post", `/tickets/${good.id}/revert`, { reason: "Peso lançado errado" });
  await expect.poll(() => total(world, soy.productId), { timeout: 30_000 }).toBe(0);
  await done(world, "patch", `/tickets/${good.id}`, { gross_weight_kg: 32_000, reason: "Peso conferido no papel" });
  await done(world, "post", `/tickets/${good.id}/repost`, {});
  await expect
    .poll(async () => (await ticketOf(world, good.id)).manual?.approval?.status, { timeout: 30_000 })
    .toBe("waiting");
  expect(await total(world, soy.productId)).toBe(0);
  await approve(world, good.id);
  await expect.poll(() => total(world, soy.productId), { timeout: 30_000 }).toBe(22_000_000);
});

test("follows a contract by value in reais and warns when a load passes it", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "porvalor");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(600) }],
  });
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    ...line,
    kind: "purchase",
    partner_id: producer.id,
    agreed_value: 5_000_000,
    pricing: "fixed",
    price_per_sack: 10_000,
    payment_modality: "on_delivery",
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
  });
  type Progress = { quantity: number | null; delivered_value: number | null; missing_value: number | null };
  const progress = async () => {
    const read = await api<Progress>(world, "get", `/contracts/${contract.id}`);
    return [read.quantity, read.delivered_value, read.missing_value];
  };
  await api(world, "post", "/purchases", {
    ...line,
    producer_id: producer.id,
    quantity: sacks(200),
    purchased_on: dayInBrasilia(),
    contract: { contract_id: contract.id },
  });
  await expect.poll(progress, { timeout: 30_000 }).toEqual([null, 2_000_000, 3_000_000]);

  await open(page, `/comercial/contratos/${contract.id}`);
  await expect(page.getByRole("img", { name: "Entregue R$ 20.000,00 de R$ 50.000,00" })).toBeVisible();
  await expect(page.getByRole("main")).toContainText("R$ 30.000,00");
  await checkAccessible(page);
  await picture(page, "on-04-contrato-por-valor");

  await open(page, `/comercial/compras/nova?contrato=${contract.id}`);
  await page.getByRole("textbox", { name: "Quantidade" }).fill("400");
  await expect(
    page.getByText("Esta carga passa R$ 10.000,00 do contrato. Ela entra inteira.").first(),
  ).toBeVisible();
  await answerNote(page);
  await checkAccessible(page);
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  await expect.poll(async () => (await progress())[1], { timeout: 30_000 }).toBe(6_000_000);
  await open(page, `/comercial/contratos/${contract.id}`);
  await expect(page.getByText("Acima do contrato: R$ 10.000,00").first()).toBeVisible();
  await picture(page, "on-05-acima-do-contrato");
});

test("registers a contract by value on the screen and closes it short, charging nothing", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "valortela");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ ...line, owner_id: producer.id, quantity: sacks(300) }],
  });
  const goTo = async (step: string) => {
    await page.getByRole("button", { name: "Continuar", exact: true }).click();
    await expect(page.getByRole("heading", { level: 2, name: step })).toBeVisible();
  };

  await open(
    page,
    `/comercial/contratos/novo?tipo=purchase&parceiro=${producer.id}&produto=${soy.productId}&safra=${soy.harvestId}`,
  );
  await page.getByRole("radio", { name: "Valor em reais" }).click();
  await page.getByRole("textbox", { name: "Valor do contrato" }).fill("100000,00");
  await page.getByRole("radio", { name: "Preço fixo" }).click();
  await page.getByRole("textbox", { name: "Preço por saca" }).fill("118,00");
  await checkAccessible(page);
  await picture(page, "on-07-novo-contrato-por-valor");
  await goTo("Pagamento");
  await page.getByRole("radio", { name: "Sobre rodas" }).click();
  await goTo("Entrega");
  await goTo("Corretor (opcional)");
  await page.getByRole("button", { name: "Cadastrar contrato", exact: true }).click();
  await expect(page.getByText(/^Contrato .+ cadastrado\.$/).first()).toBeVisible();

  type Registered = { id: string; status: string; quantity: number | null; missing_value: number | null };
  const contracts = await api<Registered[]>(world, "get", "/contracts");
  expect(contracts).toEqual([expect.objectContaining({ quantity: null, missing_value: 10_000_000 })]);
  const [{ id }] = contracts;
  const read = () => api<Registered>(world, "get", `/contracts/${id}`);
  await api(world, "post", "/purchases", {
    ...line,
    producer_id: producer.id,
    quantity: sacks(300),
    purchased_on: dayInBrasilia(),
    contract: { contract_id: id },
  });
  await expect.poll(async () => (await read()).missing_value, { timeout: 30_000 }).toBe(6_460_000);

  await open(page, `/comercial/contratos/${id}`);
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  await page.getByRole("menuitem", { name: "Encerrar contrato" }).click();
  const dialog = page.getByRole("alertdialog");
  await expect(dialog.getByText("Faltam R$ 64.600,00. O contrato fecha sem cobrar essa diferença.")).toBeVisible();
  await expect(dialog.getByRole("checkbox", { name: "Cobrar a diferença" })).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "on-08-encerrar-contrato-por-valor");
  await dialog.getByRole("button", { name: "Encerrar contrato" }).click();
  await expect(page.getByText("Contrato encerrado.", { exact: true }).first()).toBeVisible();
  await expect(page.getByText("Faltaram R$ 64.600,00").first()).toBeVisible();
  expect((await read()).status).toBe("closed");
  expect(await api<unknown[]>(world, "get", "/titles?kind=receivable")).toHaveLength(0);
});

test("asks the reason to reverse a statement entry, on the screen and in the API", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "motivo");
  const account = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 0,
    opening_on: dayInBrasilia(-30),
  });
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const entry = await api<{ id: string }>(world, "post", "/transactions", {
    account_id: account.id,
    category_id: categories.find((category) => category.name === "Energia")?.id,
    description: "Conta de luz",
    direction: "out",
    amount: 15_000,
    occurred_on: dayInBrasilia(),
  });
  const balance = async () => (await api<{ balance: number }>(world, "get", `/accounts/${account.id}`)).balance;

  const bare = await send(world, "delete", `/transactions/${entry.id}`);
  expect(bare.status, bare.text).toBe(422);
  expect(bare.error?.field).toBe("reason");
  expect(await balance()).toBe(-15_000);

  await open(page, `/financeiro/lancamentos?conta=${account.id}`);
  await page.getByRole("button", { name: "Ações do lançamento Conta de luz" }).click();
  await page.getByRole("menuitem", { name: "Estornar", exact: true }).click();
  const dialog = page.getByRole("alertdialog", { name: "Estornar o lançamento “Conta de luz”?" });
  const confirm = dialog.getByRole("button", { name: "Estornar", exact: true });
  await confirm.click();
  await expect(dialog.getByText("Escreva o motivo do estorno (pelo menos 10 caracteres).")).toBeVisible();
  expect(await balance()).toBe(-15_000);
  await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançado na conta errada");
  await checkAccessible(page);
  await picture(page, "on-06-motivo-do-estorno");
  await confirm.click();
  await expect(page.getByText("Lançamento estornado.")).toBeVisible();
  expect(await balance()).toBe(0);
});
